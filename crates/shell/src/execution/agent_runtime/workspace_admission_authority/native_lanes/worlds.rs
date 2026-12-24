//! Live membership extends the existing Workspace owner. Backend birth is immutable.
//! Per-World publication journals do not block unrelated sibling World records.
use super::*;
use transport_api_types::{
    NativeLaneWorldObservationV1 as Observation, NativeLaneWorldOperationV1 as W,
    NativeLaneWorldOutcomeV1 as ResultKind, NativeLaneWorldRefV1 as WorldRef,
    NativeLaneWorldRequestV1 as Request, NativeLaneWorldResultV1 as WorldResult,
    NativeLaneWorldSelectionV1 as Selection, NativeLaneWorldStatusV1 as Status,
};
use world::session::lane_worlds::{NativeLaneWorldOwnerV1, NativeLaneWorldRefV1 as BackendRef};

const PREFIX: &str = "lane-world-";
const SUFFIX: &str = ".v1.json";
const MAX_WORLDS: usize = 16;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub input: W,
    pub result: WorldResult,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct State {
    version: u32,
    native_owner: NativeOwnerV1,
    product_home: DirectoryBindingV1,
    workspace_root: DirectoryBindingV1,
    control_root: DirectoryBindingV1,
    resource: transport_api_types::WorkspaceLaneResourceV1,
    identity: FileBindingV1,
    pub create_key: String,
    pub world: WorldRef,
    pub spec: world_api::WorldSpec,
    pub revision: u64,
    pub status: Status,
    pub selected: Option<Selection>,
    pub association_revision: u64,
    pub entries: Vec<Entry>,
    pub pending: Option<W>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u32,
    identity: FileBindingV1,
    base: Option<RecordCut>,
    candidate: State,
}

pub(crate) struct Store {
    boundary: HeldWorkspaceOwnerBoundaryV1,
    request: Request,
}
impl Store {
    pub fn open(
        boundary: HeldWorkspaceOwnerBoundaryV1,
        context: &WorkspaceNativeSettingsContextV1,
        authorization: &NativeLaneAuthorizationV1,
        request: &Request,
        sources_current: &dyn Fn() -> OwnerResult<()>,
        write: bool,
    ) -> Outcome<Self> {
        if !authorization.protects_control(&boundary.control, write)? {
            boundary.lock(write).map_err(|_| F::Unavailable)?;
        }
        Self::validate_boundary(&boundary, context, request, sources_current)?;
        authorization.revalidate(context, &request.resource)?;
        Ok(Self {
            boundary,
            request: request.clone(),
        })
    }
    fn validate_boundary(
        boundary: &HeldWorkspaceOwnerBoundaryV1,
        context: &WorkspaceNativeSettingsContextV1,
        request: &Request,
        sources_current: &dyn Fn() -> OwnerResult<()>,
    ) -> Outcome<()> {
        boundary.revalidate(context).map_err(|_| F::Changed)?;
        sources_current().map_err(|_| F::Changed)?;
        let (_, _, _, observed) = boundary.collect().map_err(|_| F::Corrupt)?;
        let WorkspaceIdentityObservationV1::OwnerStateObserved(identity) = observed else {
            return Err(F::NotFound);
        };
        if identity.workspace_ref != request.resource.workspace_ref
            || identity.store_incarnation != request.resource.workspace_incarnation
            || boundary.root.physical_path != request.resource.workspace_path
        {
            return Err(F::Denied);
        }
        Ok(())
    }
    pub fn owner(&self) -> NativeLaneWorldOwnerV1 {
        NativeLaneWorldOwnerV1 {
            uid: self.boundary.native.owner.uid,
            workspace_ref: self.request.resource.workspace_ref.clone(),
            workspace_incarnation: self.request.resource.workspace_incarnation.clone(),
            home_identity: [
                self.boundary.native.home.device_id,
                self.boundary.native.home.inode,
            ],
            workspace_identity: [self.boundary.root.device_id, self.boundary.root.inode],
        }
    }
    pub fn lane(&self, reference: &WorkspaceLaneMetadataRefV1) -> Outcome<()> {
        if named(&self.boundary.control, INTENT)
            .map_err(|_| F::Changed)?
            .is_some()
            || named(&self.boundary.control, PENDING)
                .map_err(|_| F::Changed)?
                .is_some()
        {
            return Err(F::PendingPublication);
        }
        let record = read(&self.boundary, CATALOG, MAX_BYTES)?.ok_or(F::NotFound)?;
        let catalog: Catalog = serde_json::from_slice(&record.bytes).map_err(|_| F::Corrupt)?;
        let request = WorkspaceLanesRequestV1 {
            schema_version: 1,
            resource: self.request.resource.clone(),
            operation: O::Get {
                lane: reference.clone(),
            },
        };
        let lanes = catalog.validate(&self.boundary, &request, &record.initial.file_binding())?;
        if lanes
            .get(&reference.lane_id)
            .is_some_and(|l| l.reference == *reference)
        {
            Ok(())
        } else {
            Err(F::NotFound)
        }
    }
    fn filename(key: &str) -> String {
        format!("{PREFIX}{:x}{SUFFIX}", Sha256::digest(key.as_bytes()))
    }
    fn validate(&self, state: &State, identity: &FileBindingV1) -> Outcome<()> {
        if state.version != 1
            || state.native_owner != self.boundary.native.owner
            || state.product_home != self.boundary.native.home
            || state.workspace_root != self.boundary.root
            || state.control_root != self.boundary.control_binding
            || state.resource != self.request.resource
            || &state.identity != identity
            || state.world.validate().is_err()
            || state.revision == 0
            || state.entries.len() > MAX_OPERATIONS
            || state.spec.project_dir != Path::new(&self.boundary.root.physical_path)
            || state.spec.fs_mode != world_api::WorldFsMode::ReadOnly
            || state.spec.reuse_mode != world_api::WorldReuseMode::ReplReserved
            || !state.spec.reuse_session
            || state.spec.isolate_network
            || !state.spec.always_isolate
            || !state.spec.allowed_domains.is_empty()
        {
            return Err(F::Corrupt);
        }
        let mut keys = std::collections::BTreeSet::new();
        let mut revision = 0;
        let mut selected = None;
        let mut association_revision = 0;
        let mut retired = false;
        for entry in &state.entries {
            if entry.input.operation_key() != Some(entry.result.operation_key.as_str())
                || !keys.insert(entry.result.operation_key.clone())
                || entry.result.owner_revision <= revision
                || entry.result.owner_revision > state.revision
            {
                return Err(F::Corrupt);
            }
            Request {
                schema_version: 1,
                resource: state.resource.clone(),
                operation: entry.input.clone(),
            }
            .validate()
            .map_err(|_| F::Corrupt)?;
            if retired {
                return Err(F::Corrupt);
            }
            match (&entry.input, &entry.result.outcome) {
                (W::Create { operation_key }, ResultKind::Created { world })
                    if operation_key == &state.create_key
                        && world == &state.world
                        && revision == 0 => {}
                (W::Bind { world, lane, .. }, ResultKind::Bound { selected: next })
                    if world == &state.world && selected.is_none() && next.lane == *lane =>
                {
                    association_revision += 1;
                    if next.world != state.world
                        || next.association_revision != association_revision
                    {
                        return Err(F::Corrupt);
                    }
                    selected = Some(next.clone());
                }
                (
                    W::Move {
                        selected: old,
                        destination,
                        ..
                    },
                    ResultKind::Moved {
                        previous,
                        selected: next,
                    },
                ) if selected.as_ref() == Some(old)
                    && old == previous
                    && next.lane == *destination =>
                {
                    association_revision += 1;
                    if next.world != state.world
                        || next.association_revision != association_revision
                        || next.association_incarnation != old.association_incarnation
                    {
                        return Err(F::Corrupt);
                    }
                    selected = Some(next.clone());
                }
                (
                    W::Inspect { selected: old, .. },
                    ResultKind::Inspected { selected: got, .. }
                    | ResultKind::InterruptedInspection { selected: got, .. }
                    | ResultKind::NotLaunched { selected: got },
                ) if selected.as_ref() == Some(old) && old == got => {}
                (
                    W::Retire {
                        world,
                        selected: old,
                        ..
                    },
                    ResultKind::Retired { world: got },
                ) if world == &state.world && got == world && old == &selected => {
                    retired = true;
                }
                _ => return Err(F::Corrupt),
            }
            revision = entry.result.owner_revision;
        }
        if selected != state.selected
            || association_revision != state.association_revision
            || state
                .selected
                .as_ref()
                .is_some_and(|s| s.validate_for(&state.resource).is_err())
        {
            return Err(F::Corrupt);
        }
        match (&state.pending, &state.status) {
            (Some(W::Create { operation_key }), Status::Creating)
                if operation_key == &state.create_key && state.entries.is_empty() => {}
            (Some(W::Inspect { selected: old, .. }), Status::LaunchPending)
                if Some(old) == state.selected.as_ref() => {}
            (
                Some(W::Retire {
                    world,
                    selected: old,
                    ..
                }),
                Status::Retiring,
            ) if world == &state.world && old == &state.selected => {}
            (None, Status::Retired) if retired => {}
            (None, Status::Associated) if selected.is_some() && !retired => {}
            (None, Status::Unbound)
                if selected.is_none() && !retired && !state.entries.is_empty() => {}
            _ => return Err(F::Corrupt),
        }
        Ok(())
    }
    pub fn all(&self) -> Outcome<Vec<State>> {
        // Descriptor-relative walk of this existing owner; immutable filenames are bounded.
        let path = format!("/proc/self/fd/{}", self.boundary.control.as_raw_fd());
        let mut names = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(path).map_err(|_| F::Unavailable)? {
            let entry = entry.map_err(|_| F::Unavailable)?;
            let name = entry.file_name().into_string().map_err(|_| F::Corrupt)?;
            if name.starts_with(PREFIX) && name.ends_with(SUFFIX) {
                names.insert(name);
            } else if name.starts_with(&format!(".{PREFIX}")) && name.ends_with(".intent") {
                names.insert(
                    name.trim_start_matches('.')
                        .trim_end_matches(".intent")
                        .to_string(),
                );
            }
        }
        if names.len() > MAX_WORLDS {
            return Err(F::Capacity);
        }
        let mut states = Vec::new();
        for name in names {
            if named(&self.boundary.control, &format!(".{name}.intent"))
                .map_err(|_| F::Changed)?
                .is_some()
            {
                let journal = self.journal(&name)?;
                let base = read(&self.boundary, &name, MAX_BYTES)?;
                if let Some(held) = &base {
                    let old: State = serde_json::from_slice(&held.bytes).map_err(|_| F::Corrupt)?;
                    self.validate(&old, &held.initial.file_binding())?;
                    if !logical(&old, &journal.candidate)
                        && (base.as_ref().map(HeldRecord::cut) != journal.base
                            || !extends(&old, &journal.candidate))
                    {
                        return Err(F::Changed);
                    }
                } else if journal.base.is_some() || journal.candidate.revision != 1 {
                    return Err(F::Corrupt);
                }
                states.push(journal.candidate);
            } else if let Some(held) = read(&self.boundary, &name, MAX_BYTES)? {
                let state: State = serde_json::from_slice(&held.bytes).map_err(|_| F::Corrupt)?;
                self.validate(&state, &held.initial.file_binding())?;
                if name != Self::filename(&state.create_key) {
                    return Err(F::Corrupt);
                }
                states.push(state);
            } else {
                let journal = self.journal(&name)?;
                self.validate(&journal.candidate, &journal.candidate.identity)?;
                states.push(journal.candidate);
            }
        }
        states.sort_by(|a, b| a.world.world_id.cmp(&b.world.world_id));
        let mut worlds = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        for state in &states {
            if !worlds.insert(&state.world.world_id) {
                return Err(F::Corrupt);
            }
            for key in state
                .entries
                .iter()
                .map(|e| e.result.operation_key.as_str())
                .chain(state.pending.iter().filter_map(W::operation_key))
            {
                if !keys.insert(key) {
                    return Err(F::Corrupt);
                }
            }
        }
        Ok(states)
    }
    pub fn committed_original(&self, state: &State, key: &str) -> Outcome<Option<WorldResult>> {
        let name = Self::filename(&state.create_key);
        let Some(held) = read(&self.boundary, &name, MAX_BYTES)? else {
            return Ok(None);
        };
        let committed: State = serde_json::from_slice(&held.bytes).map_err(|_| F::Corrupt)?;
        self.validate(&committed, &held.initial.file_binding())?;
        Ok(committed
            .entries
            .iter()
            .find(|e| e.result.operation_key == key)
            .map(|e| e.result.clone()))
    }
    pub fn pending_publication(&self, state: &State) -> Outcome<bool> {
        let name = Self::filename(&state.create_key);
        Ok(named(&self.boundary.control, &format!(".{name}.intent"))
            .map_err(|_| F::Changed)?
            .is_some()
            || named(&self.boundary.control, &format!(".{name}.pending"))
                .map_err(|_| F::Changed)?
                .is_some())
    }
    pub fn initial(&self, key: &str, spec: world_api::WorldSpec) -> Outcome<State> {
        if self.all()?.len() >= MAX_WORLDS {
            return Err(F::Capacity);
        }
        let reference = BackendRef::issue();
        Ok(State {
            version: 1,
            native_owner: self.boundary.native.owner.clone(),
            product_home: self.boundary.native.home.clone(),
            workspace_root: self.boundary.root.clone(),
            control_root: self.boundary.control_binding.clone(),
            resource: self.request.resource.clone(),
            identity: FileBindingV1 {
                device_id: u64::MAX,
                inode: u64::MAX,
            },
            create_key: key.into(),
            world: WorldRef {
                backend_id: "linux_local".into(),
                world_id: reference.world_id,
                generation: reference.generation,
                incarnation: reference.incarnation,
            },
            spec,
            revision: 1,
            status: Status::Creating,
            selected: None,
            association_revision: 0,
            entries: Vec::new(),
            pending: Some(W::Create {
                operation_key: key.into(),
            }),
        })
    }
    fn journal(&self, name: &str) -> Outcome<Journal> {
        let record = read(&self.boundary, &format!(".{name}.intent"), MAX_BYTES * 2)?
            .ok_or(F::PendingPublication)?;
        let journal: Journal = serde_json::from_slice(&record.bytes).map_err(|_| F::Corrupt)?;
        if journal.version != 1
            || journal.identity != record.initial.file_binding()
            || Self::filename(&journal.candidate.create_key) != name
        {
            return Err(F::Corrupt);
        }
        self.validate(&journal.candidate, &journal.candidate.identity)?;
        Ok(journal)
    }
    fn new_file(&self, name: &str) -> Outcome<File> {
        let file = open_at(
            &self.boundary.control,
            name,
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
        )
        .map_err(|_| F::Unavailable)?;
        // Finalize mode while the service still owns this fresh file; the parked
        // installed capability profile deliberately does not grant CAP_FOWNER.
        if unsafe { libc::fchmod(file.as_raw_fd(), 0o600) } != 0
            || unsafe { libc::fchown(file.as_raw_fd(), self.boundary.native.owner.uid, u32::MAX) }
                != 0
        {
            return Err(F::Unavailable);
        }
        self.boundary
            .validate_file_with_limit(
                &file,
                stat(&file).map_err(|_| F::Unavailable)?,
                MAX_BYTES * 2,
            )
            .map_err(|_| F::Corrupt)?;
        Ok(file)
    }
    pub fn commit(&self, mut candidate: State) -> Outcome<()> {
        let name = Self::filename(&candidate.create_key);
        let base = read(&self.boundary, &name, MAX_BYTES)?;
        if self.pending_publication(&candidate)? {
            return Err(F::PendingPublication);
        }
        if let Some(held) = &base {
            let old: State = serde_json::from_slice(&held.bytes).map_err(|_| F::Corrupt)?;
            self.validate(&old, &held.initial.file_binding())?;
            if !extends(&old, &candidate) {
                return Err(F::Conflict);
            }
        } else if candidate.revision != 1 || !matches!(candidate.status, Status::Creating) {
            return Err(F::Corrupt);
        }
        candidate.identity = FileBindingV1 {
            device_id: u64::MAX,
            inode: u64::MAX,
        };
        self.validate(&candidate, &candidate.identity)?;
        if serde_json::to_vec(&candidate)
            .map_err(|_| F::Corrupt)?
            .len() as u64
            > MAX_BYTES
        {
            return Err(F::Capacity);
        }
        let draft = format!(".{name}.draft");
        if read(&self.boundary, &draft, MAX_BYTES * 2)?.is_some() {
            cut::unlink(&self.boundary.control, &draft).map_err(|_| F::Unavailable)?;
        }
        let mut file = self.new_file(&draft)?;
        let journal = Journal {
            version: 1,
            identity: stat(&file).map_err(|_| F::Unavailable)?.file_binding(),
            base: base.as_ref().map(HeldRecord::cut),
            candidate,
        };
        let bytes = serde_json::to_vec(&journal).map_err(|_| F::Corrupt)?;
        if bytes.len() as u64 > MAX_BYTES * 2 {
            return Err(F::Capacity);
        }
        file.write_all(&bytes).map_err(|_| F::Unavailable)?;
        file.sync_all().map_err(|_| F::Unavailable)?;
        current_record(&self.boundary, &name, &base, MAX_BYTES)?;
        cut::rename(
            &self.boundary.control,
            &draft,
            &format!(".{name}.intent"),
            true,
        )
        .map_err(|_| F::Unavailable)?;
        checkpoint("LaneWorldIntentSealed").map_err(|_| F::Unavailable)?;
        self.finish_publication(&name, journal)
    }
    pub fn recover_publication(&self, state: &State) -> Outcome<State> {
        let name = Self::filename(&state.create_key);
        let journal = self.journal(&name)?;
        let candidate = journal.candidate.clone();
        self.finish_publication(&name, journal)?;
        Ok(candidate)
    }
    fn finish_publication(&self, name: &str, journal: Journal) -> Outcome<()> {
        let current = read(&self.boundary, name, MAX_BYTES)?;
        if let Some(held) = &current {
            let old: State = serde_json::from_slice(&held.bytes).map_err(|_| F::Corrupt)?;
            self.validate(&old, &held.initial.file_binding())?;
            if logical(&old, &journal.candidate) {
                if named(&self.boundary.control, &format!(".{name}.pending"))
                    .map_err(|_| F::Changed)?
                    .is_some()
                {
                    return Err(F::Corrupt);
                }
                self.boundary
                    .control
                    .sync_all()
                    .map_err(|_| F::Unavailable)?;
                return cut::unlink(&self.boundary.control, &format!(".{name}.intent"))
                    .map_err(|_| F::Unavailable);
            }
            if !extends(&old, &journal.candidate) {
                return Err(F::Corrupt);
            }
        } else if journal.candidate.revision != 1 {
            return Err(F::Corrupt);
        }
        if current.as_ref().map(HeldRecord::cut) != journal.base {
            return Err(F::Changed);
        }
        self.boundary
            .control
            .sync_all()
            .map_err(|_| F::Unavailable)?;
        let pending = format!(".{name}.pending");
        let mut file = if let Some(held) = read(&self.boundary, &pending, MAX_BYTES)? {
            // A partial candidate may be rewritten only from the sealed exact journal.
            let file = open_at(&self.boundary.control, &pending, libc::O_RDWR)
                .map_err(|_| F::Unavailable)?;
            if stat(&file).map_err(|_| F::Changed)? != held.initial {
                return Err(F::Changed);
            }
            file
        } else {
            self.new_file(&pending)?
        };
        let mut candidate = journal.candidate;
        candidate.identity = stat(&file).map_err(|_| F::Unavailable)?.file_binding();
        let bytes = serde_json::to_vec(&candidate).map_err(|_| F::Corrupt)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(F::Capacity);
        }
        file.set_len(0).map_err(|_| F::Unavailable)?;
        file.write_all(&bytes).map_err(|_| F::Unavailable)?;
        file.sync_all().map_err(|_| F::Unavailable)?;
        current_record(&self.boundary, name, &current, MAX_BYTES)?;
        checkpoint("LaneWorldBeforeRename").map_err(|_| F::Unavailable)?;
        cut::rename(&self.boundary.control, &pending, name, current.is_none())
            .map_err(|_| F::Unavailable)?;
        checkpoint("LaneWorldPublished").map_err(|_| F::Unavailable)?;
        cut::unlink(&self.boundary.control, &format!(".{name}.intent")).map_err(|_| F::Unavailable)
    }
}
fn logical(a: &State, b: &State) -> bool {
    let mut a = a.clone();
    a.identity = b.identity.clone();
    serde_json::to_vec(&a).ok() == serde_json::to_vec(b).ok()
}
fn extends(old: &State, new: &State) -> bool {
    let transition = match &old.pending {
        Some(pending) => {
            new.pending.is_none()
                && new.entries.len() == old.entries.len() + 1
                && new.entries.last().is_some_and(|e| &e.input == pending)
        }
        None => {
            if new.pending.is_some() {
                new.entries == old.entries
                    && old.selected == new.selected
                    && old.association_revision == new.association_revision
            } else {
                new.entries.len() == old.entries.len() + 1
                    && new
                        .entries
                        .last()
                        .is_some_and(|e| matches!(e.input, W::Bind { .. } | W::Move { .. }))
            }
        }
    };
    transition
        && old.world == new.world
        && old.create_key == new.create_key
        && serde_json::to_vec(&old.spec).ok() == serde_json::to_vec(&new.spec).ok()
        && old.native_owner == new.native_owner
        && old.product_home == new.product_home
        && old.workspace_root == new.workspace_root
        && old.control_root == new.control_root
        && old.resource == new.resource
        && old.revision.checked_add(1) == Some(new.revision)
        && new.entries.starts_with(&old.entries)
        && new.entries.len() <= old.entries.len() + 1
}
impl State {
    pub fn backend_ref(&self) -> BackendRef {
        BackendRef {
            world_id: self.world.world_id.clone(),
            generation: self.world.generation,
            incarnation: self.world.incarnation.clone(),
        }
    }
    pub fn observe(&self) -> Observation {
        Observation {
            world: self.world.clone(),
            status: self.status.clone(),
            selection: self.selected.clone(),
            owner_revision: self.revision,
        }
    }
    pub fn complete(&mut self, input: W, outcome: ResultKind) -> Outcome<WorldResult> {
        if self.entries.len() >= MAX_OPERATIONS {
            return Err(F::Capacity);
        }
        self.revision = self.revision.checked_add(1).ok_or(F::Capacity)?;
        let result = WorldResult {
            operation_key: input.operation_key().ok_or(F::Corrupt)?.into(),
            owner_revision: self.revision,
            outcome,
        };
        self.entries.push(Entry {
            input,
            result: result.clone(),
        });
        self.pending = None;
        self.status = if matches!(result.outcome, ResultKind::Retired { .. }) {
            Status::Retired
        } else if self.selected.is_some() {
            Status::Associated
        } else {
            Status::Unbound
        };
        Ok(result)
    }
}

pub(crate) fn association_incarnation() -> Outcome<String> {
    random_id("asi_").map_err(|_| F::Unavailable)
}

pub(crate) fn reserve_completion(
    state: &State,
    input: W,
    outcome: ResultKind,
    extra_bytes: u64,
) -> Outcome<()> {
    let mut completed = state.clone();
    completed.identity = FileBindingV1 {
        device_id: u64::MAX,
        inode: u64::MAX,
    };
    completed.revision = completed.revision.checked_add(1).ok_or(F::Capacity)?;
    completed.complete(input, outcome)?;
    let size = serde_json::to_vec(&completed)
        .map_err(|_| F::Corrupt)?
        .len() as u64;
    if size.checked_add(extra_bytes).is_none_or(|n| n > MAX_BYTES) {
        Err(F::Capacity)
    } else {
        Ok(())
    }
}
