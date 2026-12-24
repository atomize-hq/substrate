//! Descriptor-bound Lane metadata in the existing native Workspace owner.
//! No execution, World association, migration, pruning or read-side recovery.
use super::*;
#[cfg(target_pointer_width = "64")]
pub(crate) mod worlds;
use crate::execution::workspace_open::native_lanes::NativeLaneAuthorizationV1;
use crate::execution::workspace_read_cut as cut;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use transport_api_types::{
    WorkspaceLaneListCutV1, WorkspaceLaneMetadataRefV1, WorkspaceLaneMetadataV1,
    WorkspaceLaneMutationResultV1, WorkspaceLanesOperationV1 as O, WorkspaceLanesRefusalV1 as F,
    WorkspaceLanesRequestV1, WorkspaceLanesResponseV1 as R,
};

const CATALOG: &str = "workspace-lanes.v1.json";
const PENDING: &str = ".workspace-lanes.v1.pending";
const INTENT: &str = ".workspace-lanes.v1.intent";
const DRAFT: &str = ".workspace-lanes.v1.intent-draft";
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_OPERATIONS: usize = 512;
const MAX_LANES: usize = 256;
type Outcome<T> = Result<T, F>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    input: O,
    result: WorkspaceLaneMutationResultV1,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: u32,
    native_owner: NativeOwnerV1,
    product_home: DirectoryBindingV1,
    workspace_root: DirectoryBindingV1,
    control_root: DirectoryBindingV1,
    workspace_ref: String,
    workspace_incarnation: String,
    incarnation: String,
    identity: FileBindingV1,
    operations: Vec<Operation>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RecordCut {
    identity: FileBindingV1,
    digest: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    version: u32,
    identity: FileBindingV1,
    base: Option<RecordCut>,
    candidate: Catalog,
}
struct HeldRecord {
    file: File,
    initial: StatV1,
    bytes: Vec<u8>,
}
impl HeldRecord {
    fn cut(&self) -> RecordCut {
        RecordCut {
            identity: self.initial.file_binding(),
            digest: format!("{:x}", Sha256::digest(&self.bytes)),
        }
    }
}
fn read(
    boundary: &HeldWorkspaceOwnerBoundaryV1,
    name: &str,
    limit: u64,
) -> Outcome<Option<HeldRecord>> {
    let Some(initial) = named(&boundary.control, name).map_err(|_| F::Unavailable)? else {
        return Ok(None);
    };
    if initial.mode & libc::S_IFMT != libc::S_IFREG || initial.links != 1 {
        return Err(F::Corrupt);
    }
    let file = open_at(&boundary.control, name, libc::O_RDONLY).map_err(|_| F::Corrupt)?;
    boundary
        .validate_file_with_limit(&file, initial, limit)
        .map_err(|_| F::Corrupt)?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let count = file
            .read_at(&mut buffer, bytes.len() as u64)
            .map_err(|_| F::Unavailable)?;
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..count]);
        if bytes.len() as u64 > limit {
            return Err(F::Corrupt);
        }
    }
    if stat(&file).map_err(|_| F::Changed)? != initial
        || named(&boundary.control, name).map_err(|_| F::Changed)? != Some(initial)
    {
        return Err(F::Changed);
    }
    Ok(Some(HeldRecord {
        file,
        initial,
        bytes,
    }))
}
fn current_record(
    boundary: &HeldWorkspaceOwnerBoundaryV1,
    name: &str,
    record: &Option<HeldRecord>,
    limit: u64,
) -> Outcome<()> {
    let observed = read(boundary, name, limit)?;
    if observed.as_ref().map(HeldRecord::cut) != record.as_ref().map(HeldRecord::cut) {
        return Err(F::Changed);
    }
    if let Some(record) = record {
        boundary
            .validate_file_with_limit(&record.file, record.initial, limit)
            .map_err(|_| F::Changed)?;
    }
    Ok(())
}
fn key(operation: &O) -> Option<&str> {
    match operation {
        O::Create { operation_key, .. }
        | O::Update { operation_key, .. }
        | O::Original { operation_key }
        | O::Recover { operation_key } => Some(operation_key),
        _ => None,
    }
}
impl Catalog {
    fn validate(
        &self,
        b: &HeldWorkspaceOwnerBoundaryV1,
        request: &WorkspaceLanesRequestV1,
        identity: &FileBindingV1,
    ) -> Outcome<BTreeMap<String, WorkspaceLaneMetadataV1>> {
        if self.version != 1 {
            return Err(F::Unsupported);
        }
        if self.native_owner != b.native.owner
            || self.product_home != b.native.home
            || self.workspace_root != b.root
            || self.control_root != b.control_binding
            || self.workspace_ref != request.resource.workspace_ref
            || self.workspace_incarnation != request.resource.workspace_incarnation
            || &self.identity != identity
            || !valid_id(&self.incarnation, "lcs_")
            || self.operations.is_empty()
            || self.operations.len() > MAX_OPERATIONS
        {
            return Err(F::Corrupt);
        }
        let mut lanes = BTreeMap::new();
        let mut keys = std::collections::BTreeSet::new();
        for (index, record) in self.operations.iter().enumerate() {
            let input = WorkspaceLanesRequestV1 {
                schema_version: 1,
                resource: request.resource.clone(),
                operation: record.input.clone(),
            };
            if input.validate().is_err()
                || key(&record.input) != Some(record.result.operation_key.as_str())
                || !keys.insert(record.result.operation_key.clone())
                || record.result.catalog_revision != index as u64 + 1
            {
                return Err(F::Corrupt);
            }
            let lane = &record.result.lane;
            if lane.reference.validate_for(&request.resource).is_err()
                || lane.reference.catalog_incarnation != self.incarnation
            {
                return Err(F::Corrupt);
            }
            match &record.input {
                O::Create {
                    expected_catalog,
                    display_name,
                    purpose,
                    ..
                } => {
                    if expected_catalog.as_deref()
                        != if index == 0 {
                            None
                        } else {
                            Some(self.incarnation.as_str())
                        }
                        || lane.metadata_revision != 1
                        || lane.display_name != *display_name
                        || lane.purpose != *purpose
                        || lanes.contains_key(&lane.reference.lane_id)
                    {
                        return Err(F::Corrupt);
                    }
                }
                O::Update {
                    lane: reference,
                    expected_metadata_revision,
                    display_name,
                    purpose,
                    ..
                } => {
                    let old: &WorkspaceLaneMetadataV1 =
                        lanes.get(&reference.lane_id).ok_or(F::Corrupt)?;
                    if &lane.reference != reference
                        || old.reference != *reference
                        || old.metadata_revision != *expected_metadata_revision
                        || old.metadata_revision.checked_add(1) != Some(lane.metadata_revision)
                        || lane.display_name != *display_name
                        || lane.purpose != *purpose
                    {
                        return Err(F::Corrupt);
                    }
                }
                _ => return Err(F::Corrupt),
            }
            lanes.insert(lane.reference.lane_id.clone(), lane.clone());
        }
        if lanes.len() > MAX_LANES {
            return Err(F::Corrupt);
        }
        Ok(lanes)
    }
    fn original(&self, operation: &O) -> Outcome<Option<WorkspaceLaneMutationResultV1>> {
        let Some(key) = key(operation) else {
            return Ok(None);
        };
        let found = self
            .operations
            .iter()
            .find(|o| o.result.operation_key == key);
        match found {
            Some(found)
                if matches!(operation, O::Original { .. } | O::Recover { .. })
                    || &found.input == operation =>
            {
                Ok(Some(found.result.clone()))
            }
            Some(_) => Err(F::Conflict),
            None => Ok(None),
        }
    }
}

/// Called only with a permit constructed by the genuine native settings boundary.
pub(crate) fn operate(
    boundary: HeldWorkspaceOwnerBoundaryV1,
    context: &WorkspaceNativeSettingsContextV1,
    authorization: &NativeLaneAuthorizationV1,
    request: &WorkspaceLanesRequestV1,
    sources_current: &dyn Fn() -> OwnerResult<()>,
) -> R {
    let mut effected = false;
    let outcome = (|| -> Outcome<R> {
        let write = matches!(
            request.operation,
            O::Create { .. } | O::Update { .. } | O::Recover { .. }
        );
        if !authorization.protects_control(&boundary.control, write)? {
            boundary.lock(write).map_err(|_| F::Unavailable)?;
        }
        let (owner_file, owner_stat, owner_bytes, identity) =
            boundary.collect().map_err(|_| F::Corrupt)?;
        let WorkspaceIdentityObservationV1::OwnerStateObserved(identity) = identity else {
            return Err(F::NotFound);
        };
        if identity.workspace_ref != request.resource.workspace_ref
            || identity.store_incarnation != request.resource.workspace_incarnation
            || boundary.root.physical_path != request.resource.workspace_path
        {
            return Err(F::Denied);
        }
        let verify = || -> Outcome<()> {
            if named(&boundary.control, ".workspace-init.v1.pending")
                .map_err(|_| F::Changed)?
                .is_some()
            {
                return Err(F::PendingPublication);
            }
            boundary.revalidate(context).map_err(|_| F::Changed)?;
            boundary
                .revalidate_record(&owner_file, owner_stat, &owner_bytes)
                .map_err(|_| F::Changed)?;
            sources_current().map_err(|_| F::Changed)?;
            authorization.revalidate(context, &request.resource)
        };
        verify()?;
        let current = read(&boundary, CATALOG, MAX_BYTES)?;
        let catalog: Option<Catalog> = current
            .as_ref()
            .map(|r| serde_json::from_slice(&r.bytes).map_err(|_| F::Corrupt))
            .transpose()?;
        let lanes = match (&catalog, &current) {
            (Some(c), Some(r)) => c.validate(&boundary, request, &r.initial.file_binding())?,
            _ => BTreeMap::new(),
        };
        let pending = named(&boundary.control, PENDING)
            .map_err(|_| F::Unavailable)?
            .is_some();
        let intent = named(&boundary.control, INTENT)
            .map_err(|_| F::Unavailable)?
            .is_some();
        // Historical lookup is allowed without repair, even while an acknowledgement is uncertain.
        if !matches!(request.operation, O::Recover { .. }) {
            if let Some(original) = catalog
                .as_ref()
                .map(|c| c.original(&request.operation))
                .transpose()?
                .flatten()
            {
                if intent {
                    let journal = read_intent(&boundary, request)?;
                    let last = journal.candidate.operations.last().ok_or(F::Corrupt)?;
                    if current.as_ref().map(HeldRecord::cut) != journal.base
                        && !catalog
                            .as_ref()
                            .is_some_and(|c| logical_match(c, &journal.candidate))
                    {
                        return Err(F::Changed);
                    }
                    if last.result.operation_key == original.operation_key {
                        verify()?;
                        current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                        return Ok(R::Uncertain {
                            operation_key: original.operation_key,
                        });
                    }
                    if journal.base.is_none() {
                        return Err(F::Corrupt);
                    }
                }
                verify()?;
                current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                return Ok(R::Original { result: original });
            }
        }
        if matches!(request.operation, O::Recover { .. }) {
            if !intent {
                if pending {
                    return Err(F::PendingPublication);
                }
                return match catalog
                    .as_ref()
                    .map(|c| c.original(&request.operation))
                    .transpose()?
                    .flatten()
                {
                    Some(result) => {
                        verify()?;
                        Ok(R::Original { result })
                    }
                    None => Err(F::NotFound),
                };
            }
            let journal = read_intent(&boundary, request)?;
            let last = journal.candidate.operations.last().ok_or(F::Corrupt)?;
            if key(&request.operation) != Some(last.result.operation_key.as_str()) {
                return Err(F::Conflict);
            }
            if !authorization.allows_mutation(&last.input) {
                return Err(F::Denied);
            }
            if catalog
                .as_ref()
                .is_some_and(|c| logical_match(c, &journal.candidate))
            {
                if pending {
                    return Err(F::Corrupt);
                }
                verify()?;
                current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                effected = true;
                boundary.control.sync_all().map_err(|_| F::Unavailable)?;
                cut::unlink(&boundary.control, INTENT).map_err(|_| F::Unavailable)?;
                return Ok(R::Original {
                    result: last.result.clone(),
                });
            }
            if journal.base != current.as_ref().map(HeldRecord::cut) {
                return Err(F::Changed);
            }
            let history = &journal.candidate.operations;
            let extends_base = match &catalog {
                Some(base) => {
                    journal.candidate.incarnation == base.incarnation
                        && history.len() == base.operations.len() + 1
                        && history[..history.len() - 1] == base.operations
                }
                None => history.len() == 1,
            };
            if !extends_base {
                return Err(F::Corrupt);
            }
            verify()?;
            current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
            effected = true;
            // A previously visible INTENT may follow a failed rename directory sync.
            // Confirm its name before creating any candidate that depends on it.
            boundary.control.sync_all().map_err(|_| F::Unavailable)?;
            write_candidate(&boundary, &journal.candidate)?;
            verify()?;
            publish(&boundary, current.is_none())?;
            return Ok(R::Applied {
                result: last.result.clone(),
            });
        }
        if pending || intent {
            return Err(F::PendingPublication);
        }
        match &request.operation {
            O::Original { .. } => Err(F::NotFound),
            O::Get { lane } => {
                let found = lanes
                    .get(&lane.lane_id)
                    .filter(|l| l.reference == *lane)
                    .ok_or(F::NotFound)?;
                verify()?;
                current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                Ok(R::Current {
                    lane: found.clone(),
                })
            }
            O::List { cut, after, limit } => {
                let Some(catalog) = &catalog else {
                    verify()?;
                    current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                    return if cut.is_some() {
                        Err(F::Changed)
                    } else {
                        Ok(R::Uninitialized)
                    };
                };
                let now = WorkspaceLaneListCutV1 {
                    catalog_incarnation: catalog.incarnation.clone(),
                    revision: catalog.operations.len() as u64,
                };
                if cut.as_ref().is_some_and(|cut| cut != &now) {
                    return Err(F::Changed);
                }
                let mut page = lanes
                    .values()
                    .filter(|l| after.as_ref().is_none_or(|a| l.reference.lane_id > *a))
                    .take(usize::from(*limit) + 1)
                    .cloned()
                    .collect::<Vec<_>>();
                let more = page.len() > usize::from(*limit);
                page.truncate(usize::from(*limit));
                let next_after = more.then(|| {
                    page.last()
                        .expect("nonzero limit")
                        .reference
                        .lane_id
                        .clone()
                });
                verify()?;
                current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                Ok(R::Listed {
                    cut: now,
                    lanes: page,
                    next_after,
                })
            }
            O::History {
                lane,
                after_revision,
                limit,
            } => {
                if !lanes
                    .get(&lane.lane_id)
                    .is_some_and(|l| l.reference == *lane)
                {
                    return Err(F::NotFound);
                }
                let mut entries = catalog
                    .as_ref()
                    .ok_or(F::NotFound)?
                    .operations
                    .iter()
                    .map(|o| &o.result)
                    .filter(|r| {
                        r.lane.reference == *lane && r.lane.metadata_revision > *after_revision
                    })
                    .take(usize::from(*limit) + 1)
                    .cloned()
                    .collect::<Vec<_>>();
                let more = entries.len() > usize::from(*limit);
                entries.truncate(usize::from(*limit));
                let next_after_revision = more.then(|| {
                    entries
                        .last()
                        .expect("nonzero limit")
                        .lane
                        .metadata_revision
                });
                verify()?;
                current_record(&boundary, CATALOG, &current, MAX_BYTES)?;
                Ok(R::History {
                    entries,
                    next_after_revision,
                })
            }
            O::Create {
                operation_key,
                expected_catalog,
                display_name,
                purpose,
            } => {
                if !authorization.allows_mutation(&request.operation) {
                    return Err(F::Denied);
                }
                if expected_catalog.as_deref() != catalog.as_ref().map(|c| c.incarnation.as_str()) {
                    return Err(F::Changed);
                }
                if lanes.len() >= MAX_LANES {
                    return Err(F::Capacity);
                }
                let mut candidate = match catalog {
                    Some(c) => c,
                    None => Catalog {
                        version: 1,
                        native_owner: boundary.native.owner.clone(),
                        product_home: boundary.native.home.clone(),
                        workspace_root: boundary.root.clone(),
                        control_root: boundary.control_binding.clone(),
                        workspace_ref: identity.workspace_ref,
                        workspace_incarnation: identity.store_incarnation,
                        incarnation: random_id("lcs_").map_err(|_| F::Unavailable)?,
                        identity: FileBindingV1 {
                            device_id: u64::MAX,
                            inode: u64::MAX,
                        },
                        operations: Vec::new(),
                    },
                };
                let lane = WorkspaceLaneMetadataV1 {
                    reference: WorkspaceLaneMetadataRefV1 {
                        workspace_ref: candidate.workspace_ref.clone(),
                        workspace_incarnation: candidate.workspace_incarnation.clone(),
                        catalog_incarnation: candidate.incarnation.clone(),
                        lane_id: random_id("lane_").map_err(|_| F::Unavailable)?,
                    },
                    metadata_revision: 1,
                    display_name: display_name.clone(),
                    purpose: purpose.clone(),
                };
                let result = WorkspaceLaneMutationResultV1 {
                    operation_key: operation_key.clone(),
                    lane,
                    catalog_revision: candidate.operations.len() as u64 + 1,
                };
                candidate.operations.push(Operation {
                    input: request.operation.clone(),
                    result: result.clone(),
                });
                stage(&boundary, &current, candidate, &verify, &mut effected)?;
                Ok(R::Applied { result })
            }
            O::Update {
                operation_key,
                lane,
                expected_metadata_revision,
                display_name,
                purpose,
            } => {
                if !authorization.allows_mutation(&request.operation) {
                    return Err(F::Denied);
                }
                let old = lanes
                    .get(&lane.lane_id)
                    .filter(|l| l.reference == *lane)
                    .ok_or(F::NotFound)?;
                if old.metadata_revision != *expected_metadata_revision {
                    return Err(F::Changed);
                }
                let mut updated = old.clone();
                updated.metadata_revision =
                    old.metadata_revision.checked_add(1).ok_or(F::Capacity)?;
                updated.display_name = display_name.clone();
                updated.purpose = purpose.clone();
                let mut candidate = catalog.ok_or(F::NotFound)?;
                let result = WorkspaceLaneMutationResultV1 {
                    operation_key: operation_key.clone(),
                    lane: updated,
                    catalog_revision: candidate.operations.len() as u64 + 1,
                };
                candidate.operations.push(Operation {
                    input: request.operation.clone(),
                    result: result.clone(),
                });
                stage(&boundary, &current, candidate, &verify, &mut effected)?;
                Ok(R::Applied { result })
            }
            O::Recover { .. } => unreachable!(),
        }
    })();
    match outcome {
        Ok(response) => response,
        Err(reason) => {
            if effected {
                R::Uncertain {
                    operation_key: key(&request.operation).unwrap_or_default().into(),
                }
            } else {
                R::Refused { reason }
            }
        }
    }
}
fn logical_match(left: &Catalog, right: &Catalog) -> bool {
    let mut left = left.clone();
    left.identity = right.identity.clone();
    left == *right
}
fn read_intent(
    boundary: &HeldWorkspaceOwnerBoundaryV1,
    request: &WorkspaceLanesRequestV1,
) -> Outcome<Intent> {
    let held = read(boundary, INTENT, MAX_BYTES * 2)?.ok_or(F::Corrupt)?;
    let journal: Intent = serde_json::from_slice(&held.bytes).map_err(|_| F::Corrupt)?;
    if journal.version != 1
        || journal.identity != held.initial.file_binding()
        || journal.candidate.identity
            != (FileBindingV1 {
                device_id: u64::MAX,
                inode: u64::MAX,
            })
    {
        return Err(F::Corrupt);
    }
    journal
        .candidate
        .validate(boundary, request, &journal.candidate.identity)?;
    Ok(journal)
}
fn write_candidate(boundary: &HeldWorkspaceOwnerBoundaryV1, logical: &Catalog) -> Outcome<()> {
    let flags = if named(&boundary.control, PENDING)
        .map_err(|_| F::Unavailable)?
        .is_some()
    {
        libc::O_WRONLY
    } else {
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL
    };
    let mut file = open_at(&boundary.control, PENDING, flags).map_err(|_| F::Unavailable)?;
    if flags & libc::O_CREAT != 0 && unsafe { libc::fchmod(file.as_raw_fd(), 0o600) } != 0 {
        return Err(F::Unavailable);
    }
    let initial = stat(&file).map_err(|_| F::Unavailable)?;
    boundary
        .validate_file_with_limit(&file, initial, MAX_BYTES)
        .map_err(|_| F::Corrupt)?;
    let mut candidate = logical.clone();
    candidate.identity = initial.file_binding();
    let bytes = serde_json::to_vec(&candidate).map_err(|_| F::Corrupt)?;
    file.set_len(0).map_err(|_| F::Unavailable)?;
    let halfway = bytes.len() / 2;
    file.write_all(&bytes[..halfway])
        .map_err(|_| F::Unavailable)?;
    checkpoint("LaneStagingPartial").map_err(|_| F::Unavailable)?;
    file.write_all(&bytes[halfway..])
        .map_err(|_| F::Unavailable)?;
    file.sync_all().map_err(|_| F::Unavailable)?;
    checkpoint("LaneStagingSynced").map_err(|_| F::Unavailable)
}
fn publish(boundary: &HeldWorkspaceOwnerBoundaryV1, absent: bool) -> Outcome<()> {
    checkpoint("LaneBeforeRename").map_err(|_| F::Unavailable)?;
    cut::rename(&boundary.control, PENDING, CATALOG, absent).map_err(|_| F::Unavailable)?;
    checkpoint("LanePublished").map_err(|_| F::Unavailable)?;
    cut::unlink(&boundary.control, INTENT).map_err(|_| F::Unavailable)
}
fn stage(
    boundary: &HeldWorkspaceOwnerBoundaryV1,
    base: &Option<HeldRecord>,
    mut candidate: Catalog,
    verify: &dyn Fn() -> Outcome<()>,
    effected: &mut bool,
) -> Outcome<()> {
    if candidate.operations.len() > MAX_OPERATIONS {
        return Err(F::Capacity);
    }
    candidate.identity = FileBindingV1 {
        device_id: u64::MAX,
        inode: u64::MAX,
    };
    let mut journal = Intent {
        version: 1,
        identity: candidate.identity.clone(),
        base: base.as_ref().map(HeldRecord::cut),
        candidate,
    };
    if serde_json::to_vec(&journal.candidate)
        .map_err(|_| F::Corrupt)?
        .len() as u64
        > MAX_BYTES
        || serde_json::to_vec(&journal).map_err(|_| F::Corrupt)?.len() as u64 > MAX_BYTES * 2
    {
        return Err(F::Capacity);
    }
    verify()?;
    current_record(boundary, CATALOG, base, MAX_BYTES)?;
    // An unpublished draft is inert. Only a new authorized mutation may discard it;
    // observations never clean up, prepare an operation or adopt a partial draft.
    if read(boundary, DRAFT, MAX_BYTES * 2)?.is_some() {
        *effected = true;
        cut::unlink(&boundary.control, DRAFT).map_err(|_| F::Unavailable)?;
    }
    let mut draft = open_at(
        &boundary.control,
        DRAFT,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
    )
    .map_err(|_| F::Unavailable)?;
    *effected = true;
    if unsafe { libc::fchmod(draft.as_raw_fd(), 0o600) } != 0 {
        return Err(F::Unavailable);
    }
    let initial = stat(&draft).map_err(|_| F::Unavailable)?;
    boundary
        .validate_file_with_limit(&draft, initial, MAX_BYTES * 2)
        .map_err(|_| F::Corrupt)?;
    journal.identity = stat(&draft).map_err(|_| F::Unavailable)?.file_binding();
    let bytes = serde_json::to_vec(&journal).map_err(|_| F::Corrupt)?;
    let halfway = bytes.len() / 2;
    draft
        .write_all(&bytes[..halfway])
        .map_err(|_| F::Unavailable)?;
    checkpoint("LaneIntentDraftPartial").map_err(|_| F::Unavailable)?;
    draft
        .write_all(&bytes[halfway..])
        .map_err(|_| F::Unavailable)?;
    draft.sync_all().map_err(|_| F::Unavailable)?;
    checkpoint("LaneIntentDraftSynced").map_err(|_| F::Unavailable)?;
    let written = stat(&draft).map_err(|_| F::Changed)?;
    boundary
        .validate_file_with_limit(&draft, written, MAX_BYTES * 2)
        .map_err(|_| F::Changed)?;
    if written.file_binding() != journal.identity
        || named(&boundary.control, DRAFT).map_err(|_| F::Changed)? != Some(written)
    {
        return Err(F::Changed);
    }
    verify()?;
    current_record(boundary, CATALOG, base, MAX_BYTES)?;
    // Only this sealed, durably renamed intent fixes the original logical operation.
    cut::rename(&boundary.control, DRAFT, INTENT, true).map_err(|_| F::Unavailable)?;
    checkpoint("LaneIntentSynced").map_err(|_| F::Unavailable)?;
    write_candidate(boundary, &journal.candidate)?;
    verify()?;
    current_record(boundary, CATALOG, base, MAX_BYTES)?;
    publish(boundary, base.is_none())
}
