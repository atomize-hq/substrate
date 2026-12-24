//! Native live-World authority and peer coordination. No request body supplies a grant.
use super::*;
use owner::native_lanes::worlds::{State, Store};
use sha2::Digest;
use transport_api_types::{
    NativeLaneWorldEnvelopeV1, NativeLaneWorldOperationV1 as W,
    NativeLaneWorldOutcomeV1 as Outcome, NativeLaneWorldRequestV1 as Request,
    NativeLaneWorldResponseV1 as Response, NativeLaneWorldSelectionV1 as Selection,
    NativeLaneWorldStatusV1 as Status,
};
use world::session::lane_worlds as backend;

pub struct NativeLaneWorldCoordinatorV1 {
    context: WorkspaceNativeSettingsContextV1,
    request: Request,
}
/// A producer remains pending until this exact accepted operation records a terminal fact.
/// Dropping this value releases physical custody but never clears its durable launch hold.
pub struct NativeLaneWorldProbeV1 {
    coordinator: NativeLaneWorldCoordinatorV1,
    custody: backend::NativeLaneWorldCustodyV1,
    selected: Selection,
}
pub enum NativeLaneWorldPreparationV1 {
    Response(Box<Response>),
    Probe(Box<NativeLaneWorldProbeV1>),
}
impl NativeLaneWorldCoordinatorV1 {
    pub(crate) fn from_native_context(
        context: WorkspaceNativeSettingsContextV1,
        request: Request,
    ) -> Result<Self, F> {
        request.validate().map_err(|_| F::InvalidRequest)?;
        let authority = NativeLaneAuthorizationV1::hold_resource(
            &context,
            &request.resource,
            is_write(&request.operation),
        )?;
        if authority.grant.world_read != Some(Allow) {
            return Err(F::Denied);
        }
        drop(authority);
        Ok(Self { context, request })
    }
    /// Called only with the kernel-authenticated peer of this accepted Unix connection.
    pub fn for_peer(
        peer: &WorkspaceNativePeerV1,
        envelope: NativeLaneWorldEnvelopeV1,
    ) -> Result<Self, F> {
        let configured = config_projection::ConfiguredAcceptedHomeAuthorityV1::from_installed_bootstrap_authority()
            .map_err(|_| F::Denied)?;
        let context = WorkspaceNativeSettingsContextV1::from_peer_invocation(
            &envelope.native_context,
            peer,
            std::sync::Arc::new(configured),
        )
        .map_err(|_| F::Denied)?;
        Self::from_native_context(context, envelope.request)
    }
    fn with_store_detailed<T>(
        &self,
        action: impl FnOnce(
            &Store,
            &WorkspaceSettingsObservationV1,
            &NativeLaneAuthorizationV1,
        ) -> Result<T, F>,
    ) -> Result<(T, bool), F> {
        let authorization = NativeLaneAuthorizationV1::hold_resource(
            &self.context,
            &self.request.resource,
            is_write(&self.request.operation),
        )?;
        if authorization.grant.world_read != Some(Allow) {
            return Err(F::Denied);
        }
        let mut action = Some(action);
        let mut result = Err(F::Unavailable);
        let loaded = WorkspaceOpenAdapter::with_native_operation_v1(
            Path::new(&self.request.resource.workspace_path),
            &self.context,
            &mut |observation, boundary, current| {
                result = Store::open(
                    boundary,
                    &self.context,
                    &authorization,
                    &self.request,
                    current,
                    is_write(&self.request.operation),
                )
                .and_then(|store| {
                    action.take().ok_or(F::Changed)?(&store, observation, &authorization)
                });
                Ok(())
            },
        );
        let current = matches!(loaded, WorkspaceSettingsLoadV1::SettingsObserved(_))
            && authorization
                .revalidate(&self.context, &self.request.resource)
                .is_ok();
        result.map(|value| (value, current))
    }
    fn with_store<T>(
        &self,
        action: impl FnOnce(
            &Store,
            &WorkspaceSettingsObservationV1,
            &NativeLaneAuthorizationV1,
        ) -> Result<T, F>,
    ) -> Result<T, F> {
        let (value, current) = self.with_store_detailed(action)?;
        if current {
            Ok(value)
        } else {
            Err(F::Changed)
        }
    }
    /// Service holds its process-wide non-E3 producer lease before calling prepare.
    pub fn prepare(self) -> NativeLaneWorldPreparationV1 {
        let work = self.with_store_detailed(|store, observation, authorization| {
            self.prepare_held(store, observation, authorization)
        });
        match work {
            Ok((work, false)) => {
                let effected = match &work {
                    Prepared::Probe(..) => true,
                    Prepared::Reply(response) => matches!(
                        **response,
                        Response::Applied { .. } | Response::Uncertain { .. }
                    ),
                };
                NativeLaneWorldPreparationV1::Response(Box::new(if effected {
                    Response::Uncertain {
                        operation_key: self
                            .request
                            .operation
                            .operation_key()
                            .unwrap_or_default()
                            .into(),
                        world: None,
                    }
                } else {
                    Response::Refused { reason: F::Changed }
                }))
            }
            Ok((Prepared::Reply(response), true)) => {
                NativeLaneWorldPreparationV1::Response(response)
            }
            Ok((Prepared::Probe(probe), true)) => {
                let (custody, selected) = *probe;
                NativeLaneWorldPreparationV1::Probe(Box::new(NativeLaneWorldProbeV1 {
                    coordinator: self,
                    custody,
                    selected,
                }))
            }
            Err(reason) => {
                NativeLaneWorldPreparationV1::Response(Box::new(Response::Refused { reason }))
            }
        }
    }
    fn prepare_held(
        &self,
        store: &Store,
        observation: &WorkspaceSettingsObservationV1,
        authorization: &NativeLaneAuthorizationV1,
    ) -> Result<Prepared, F> {
        let all = store.all()?;
        let operation = &self.request.operation;
        // Read authorization precedes existence lookup; original immutable results precede
        // fresh mutation grants and current CAS. Reusing a key cannot change its input.
        if let Some(key) = operation.operation_key() {
            for state in &all {
                if let Some(entry) = state.entries.iter().find(|e| e.result.operation_key == key) {
                    if !matches!(operation, W::Original { .. } | W::Recover { .. })
                        && &entry.input != operation
                    {
                        return Err(F::Conflict);
                    }
                    if operation_world(operation).is_some_and(|w| *w != state.world) {
                        return Err(F::Conflict);
                    }
                    if store.pending_publication(state)? {
                        let affected =
                            state
                                .pending
                                .as_ref()
                                .and_then(W::operation_key)
                                .or_else(|| {
                                    state
                                        .entries
                                        .last()
                                        .map(|e| e.result.operation_key.as_str())
                                });
                        if affected != Some(key) {
                            if let Some(result) = store.committed_original(state, key)? {
                                return Ok(reply(Response::Original { result }));
                            }
                        }
                        if matches!(operation, W::Recover { .. }) {
                            if state
                                .pending
                                .as_ref()
                                .and_then(W::operation_key)
                                .or_else(|| {
                                    state
                                        .entries
                                        .last()
                                        .map(|e| e.result.operation_key.as_str())
                                })
                                != Some(key)
                            {
                                return Err(F::Conflict);
                            }
                            require(authorization.grant.world_recover)?;
                            let recovered =
                                self.recover_publication(store, state, observation, authorization)?;
                            let entry = recovered
                                .entries
                                .iter()
                                .find(|e| e.result.operation_key == key)
                                .ok_or(F::Corrupt)?;
                            return Ok(reply(Response::Original {
                                result: entry.result.clone(),
                            }));
                        }
                        return Ok(reply(uncertain(operation, state)));
                    }
                    return Ok(reply(Response::Original {
                        result: entry.result.clone(),
                    }));
                }
                if state.pending.as_ref().and_then(W::operation_key) == Some(key) {
                    if !matches!(operation, W::Original { .. } | W::Recover { .. })
                        && state.pending.as_ref() != Some(operation)
                    {
                        return Err(F::Conflict);
                    }
                    if operation_world(operation).is_some_and(|w| *w != state.world) {
                        return Err(F::Conflict);
                    }
                    if matches!(operation, W::Recover { .. }) {
                        require(authorization.grant.world_recover)?;
                        let state = if store.pending_publication(state)? {
                            self.recover_publication(store, state, observation, authorization)?
                        } else {
                            state.clone()
                        };
                        return self.recover(store, state, authorization);
                    }
                    return Ok(reply(uncertain(operation, state)));
                }
            }
        }
        match operation {
            W::Create { operation_key } => {
                require(authorization.grant.world_create)?;
                let spec = profile(observation)?;
                let mut state = store.initial(operation_key, spec)?;
                let reference = state.backend_ref();
                let owner = store.owner();
                // This exact ID/key is durable before any physical resource allocation.
                if store.commit(state.clone()).is_err() {
                    return Ok(reply(uncertain(operation, &state)));
                }
                if backend::provision_native_lane_world_v1(
                    &reference,
                    &owner,
                    &state.spec,
                    backend::NativeLaneWorldProvisionModeV1::Fresh,
                )
                .is_err()
                {
                    return Ok(reply(uncertain(operation, &state)));
                }
                let outcome = Outcome::Created {
                    world: state.world.clone(),
                };
                let result = state.complete(operation.clone(), outcome)?;
                publish(store, state, result)
            }
            W::List {
                lane,
                cut,
                after,
                limit,
            } => {
                if let Some(lane) = lane {
                    store.lane(lane)?;
                }
                let now = format!(
                    "{:x}",
                    sha2::Sha256::digest(serde_json::to_vec(&all).map_err(|_| F::Corrupt)?)
                );
                if cut.as_ref().is_some_and(|c| c != &now) {
                    return Err(F::Changed);
                }
                let mut page = Vec::new();
                for state in &all {
                    if store.pending_publication(state)? {
                        return Err(F::PendingPublication);
                    }
                    if lane
                        .as_ref()
                        .is_none_or(|l| state.selected.as_ref().is_some_and(|s| s.lane == *l))
                        && after.as_ref().is_none_or(|a| state.world.world_id > *a)
                    {
                        page.push(state.observe());
                    }
                }
                let more = page.len() > usize::from(*limit);
                page.truncate(usize::from(*limit));
                let next_after = if more {
                    page.last().map(|s| s.world.world_id.clone())
                } else {
                    None
                };
                Ok(reply(Response::Listed {
                    cut: now,
                    worlds: page,
                    next_after,
                }))
            }
            W::Original { .. } | W::Recover { .. } => Err(F::NotFound),
            _ => {
                let world = operation_world(operation).ok_or(F::InvalidRequest)?;
                let mut state = all
                    .into_iter()
                    .find(|s| s.world == *world)
                    .ok_or(F::NotFound)?;
                if store.pending_publication(&state)? {
                    return Err(F::PendingPublication);
                }
                match operation {
                    W::Get { .. } => Ok(reply(Response::Current {
                        world: state.observe(),
                    })),
                    W::History {
                        after_revision,
                        limit,
                        ..
                    } => {
                        let mut entries = state
                            .entries
                            .iter()
                            .map(|e| e.result.clone())
                            .filter(|r| r.owner_revision > *after_revision)
                            .take(usize::from(*limit) + 1)
                            .collect::<Vec<_>>();
                        let more = entries.len() > usize::from(*limit);
                        entries.truncate(usize::from(*limit));
                        let next_after_revision = if more {
                            entries.last().map(|e| e.owner_revision)
                        } else {
                            None
                        };
                        Ok(reply(Response::History {
                            entries,
                            next_after_revision,
                        }))
                    }
                    W::Bind { lane, .. }
                    | W::Move {
                        destination: lane, ..
                    } => {
                        require(if matches!(operation, W::Bind { .. }) {
                            authorization.grant.world_bind
                        } else {
                            authorization.grant.world_move
                        })?;
                        if state.pending.is_some() {
                            return Ok(reply(Response::Busy));
                        }
                        if matches!(state.status, Status::Retired) {
                            return Err(F::Conflict);
                        }
                        let custody = match backend::acquire_native_lane_world_v1(
                            &state.backend_ref(),
                            &store.owner(),
                            &state.spec,
                        ) {
                            Ok(v) => v,
                            Err(_) => return Ok(reply(Response::Busy)),
                        };
                        custody.require_drained().map_err(|_| F::Conflict)?;
                        custody.require_view_unmounted().map_err(|_| F::Conflict)?;
                        store.lane(lane)?;
                        let previous = state.selected.clone();
                        match operation {
                            W::Bind { .. } if previous.is_some() => return Err(F::Conflict),
                            W::Move { selected, .. } if previous.as_ref() != Some(selected) => {
                                return Err(F::Conflict)
                            }
                            _ => {}
                        }
                        state.association_revision = state
                            .association_revision
                            .checked_add(1)
                            .ok_or(F::Capacity)?;
                        let selected = Selection {
                            world: state.world.clone(),
                            lane: lane.clone(),
                            association_incarnation: previous
                                .as_ref()
                                .map(|s| Ok(s.association_incarnation.clone()))
                                .unwrap_or_else(|| {
                                    owner::native_lanes::worlds::association_incarnation()
                                })?,
                            association_revision: state.association_revision,
                        };
                        state.selected = Some(selected.clone());
                        let outcome = match previous {
                            Some(previous) => Outcome::Moved { previous, selected },
                            None => Outcome::Bound { selected },
                        };
                        let result = state.complete(operation.clone(), outcome)?;
                        let response = publish(store, state, result);
                        drop(custody);
                        response
                    }
                    W::Inspect { selected, .. } => {
                        require(authorization.grant.world_execute)?;
                        require(authorization.grant.world_retain)?;
                        profile(observation)?;
                        if state.pending.is_some() {
                            return Ok(reply(Response::Busy));
                        }
                        if state.selected.as_ref() != Some(selected) {
                            return Err(F::Conflict);
                        }
                        store.lane(&selected.lane)?;
                        let custody = match backend::acquire_native_lane_world_v1(
                            &state.backend_ref(),
                            &store.owner(),
                            &state.spec,
                        ) {
                            Ok(v) => v,
                            Err(_) => return Ok(reply(Response::Busy)),
                        };
                        custody.require_drained().map_err(|_| F::Conflict)?;
                        custody.require_view_unmounted().map_err(|_| F::Conflict)?;
                        owner::native_lanes::worlds::reserve_completion(
                            &state,
                            operation.clone(),
                            Outcome::Inspected {
                                selected: selected.clone(),
                                exit_code: -1,
                                view_metadata: "\n".repeat(128),
                                process_telemetry: transport_api_types::ProcessTelemetry::default(),
                            },
                            128 * 1024,
                        )?;
                        state.pending = Some(operation.clone());
                        state.status = Status::LaunchPending;
                        state.revision = state.revision.checked_add(1).ok_or(F::Capacity)?;
                        if store.commit(state.clone()).is_err() {
                            return Ok(reply(uncertain(operation, &state)));
                        }
                        Ok(Prepared::Probe(Box::new((custody, selected.clone()))))
                    }
                    W::Retire { selected, .. } => {
                        require(authorization.grant.world_retire)?;
                        if state.pending.is_some() {
                            return Ok(reply(Response::Busy));
                        }
                        if selected != &state.selected || matches!(state.status, Status::Retired) {
                            return Err(F::Conflict);
                        }
                        let mut custody = match backend::acquire_native_lane_world_v1(
                            &state.backend_ref(),
                            &store.owner(),
                            &state.spec,
                        ) {
                            Ok(v) => v,
                            Err(_) => return Ok(reply(Response::Busy)),
                        };
                        custody.require_drained().map_err(|_| F::Conflict)?;
                        custody.require_view_unmounted().map_err(|_| F::Conflict)?;
                        owner::native_lanes::worlds::reserve_completion(
                            &state,
                            operation.clone(),
                            Outcome::Retired {
                                world: state.world.clone(),
                            },
                            0,
                        )?;
                        state.pending = Some(operation.clone());
                        state.status = Status::Retiring;
                        state.revision = state.revision.checked_add(1).ok_or(F::Capacity)?;
                        if store.commit(state.clone()).is_err() {
                            return Ok(reply(uncertain(operation, &state)));
                        }
                        if custody.retire_drained().is_err() {
                            return Ok(reply(uncertain(operation, &state)));
                        }
                        let outcome = Outcome::Retired {
                            world: state.world.clone(),
                        };
                        let result = state.complete(operation.clone(), outcome)?;
                        publish(store, state, result)
                    }
                    _ => Err(F::InvalidRequest),
                }
            }
        }
    }
    fn recover_publication(
        &self,
        store: &Store,
        state: &State,
        observation: &WorkspaceSettingsObservationV1,
        authorization: &NativeLaneAuthorizationV1,
    ) -> Result<State, F> {
        let input = state
            .pending
            .as_ref()
            .or_else(|| state.entries.last().map(|e| &e.input))
            .ok_or(F::Corrupt)?;
        let mut custody = None;
        match input {
            W::Bind { lane, .. }
            | W::Move {
                destination: lane, ..
            } => {
                require(if matches!(input, W::Bind { .. }) {
                    authorization.grant.world_bind
                } else {
                    authorization.grant.world_move
                })?;
                store.lane(lane)?;
                let held = backend::acquire_native_lane_world_v1(
                    &state.backend_ref(),
                    &store.owner(),
                    &state.spec,
                )
                .map_err(|_| F::PendingPublication)?;
                held.require_drained().map_err(|_| F::PendingPublication)?;
                held.require_view_unmounted()
                    .map_err(|_| F::PendingPublication)?;
                custody = Some(held);
            }
            W::Create { .. } if state.pending.is_some() => {
                require(authorization.grant.world_create)?;
                profile(observation)?;
            }
            W::Retire { .. } if state.pending.is_some() => {
                require(authorization.grant.world_retire)?;
            }
            _ => {}
        }
        let result = store.recover_publication(state);
        drop(custody);
        result
    }
    fn recover(
        &self,
        store: &Store,
        mut state: State,
        authorization: &NativeLaneAuthorizationV1,
    ) -> Result<Prepared, F> {
        let input = state.pending.clone().ok_or(F::Corrupt)?;
        let outcome = match &input {
            W::Create { .. } => {
                require(authorization.grant.world_create)?;
                if backend::provision_native_lane_world_v1(
                    &state.backend_ref(),
                    &store.owner(),
                    &state.spec,
                    backend::NativeLaneWorldProvisionModeV1::Recover,
                )
                .is_err()
                {
                    return Ok(reply(uncertain(&input, &state)));
                }
                Outcome::Created {
                    world: state.world.clone(),
                }
            }
            W::Inspect { selected, .. } => {
                let custody = match backend::acquire_native_lane_world_v1(
                    &state.backend_ref(),
                    &store.owner(),
                    &state.spec,
                ) {
                    Ok(v) => v,
                    Err(_) => return Ok(reply(Response::Busy)),
                };
                if custody.require_drained().is_err()
                    || custody.recover_readonly_mount_disposition().is_err()
                {
                    return Ok(reply(uncertain(&input, &state)));
                }
                Outcome::InterruptedInspection {
                    selected: selected.clone(),
                    outcome_unknown: true,
                    descendants_drained: true,
                    readonly_state_preserved: true,
                }
            }
            W::Retire { .. } => {
                require(authorization.grant.world_retire)?;
                if let Ok(mut custody) = backend::acquire_native_lane_world_v1(
                    &state.backend_ref(),
                    &store.owner(),
                    &state.spec,
                ) {
                    if custody.retire_drained().is_err() {
                        return Ok(reply(uncertain(&input, &state)));
                    }
                } else if backend::verify_retired_native_lane_world_v1(
                    &state.backend_ref(),
                    &store.owner(),
                    &state.spec,
                )
                .is_err()
                {
                    return Ok(reply(uncertain(&input, &state)));
                }
                Outcome::Retired {
                    world: state.world.clone(),
                }
            }
            _ => return Err(F::Corrupt),
        };
        let result = state.complete(input, outcome)?;
        publish(store, state, result)
    }
}
enum Prepared {
    Reply(Box<Response>),
    Probe(Box<(backend::NativeLaneWorldCustodyV1, Selection)>),
}
fn reply(response: Response) -> Prepared {
    Prepared::Reply(Box::new(response))
}
fn require(decision: Option<substrate_broker::WorkspaceAuthorityDecisionV1>) -> Result<(), F> {
    if decision == Some(Allow) {
        Ok(())
    } else {
        Err(F::Denied)
    }
}
fn is_write(operation: &W) -> bool {
    !matches!(
        operation,
        W::Get { .. } | W::List { .. } | W::Original { .. } | W::History { .. }
    )
}
fn operation_world(operation: &W) -> Option<&transport_api_types::NativeLaneWorldRefV1> {
    match operation {
        W::Bind { world, .. }
        | W::Get { world }
        | W::Retire { world, .. }
        | W::History { world, .. } => Some(world),
        W::Move { selected, .. } | W::Inspect { selected, .. } => Some(&selected.world),
        W::Original { world, .. } | W::Recover { world, .. } => world.as_ref(),
        _ => None,
    }
}
fn uncertain(operation: &W, state: &State) -> Response {
    Response::Uncertain {
        operation_key: operation
            .operation_key()
            .unwrap_or(&state.create_key)
            .into(),
        world: Some(state.world.clone()),
    }
}
fn publish(
    store: &Store,
    state: State,
    result: transport_api_types::NativeLaneWorldResultV1,
) -> Result<Prepared, F> {
    match store.commit(state.clone()) {
        Err(F::Capacity) => Err(F::Capacity),
        Err(_) => Ok(reply(Response::Uncertain {
            operation_key: result.operation_key,
            world: Some(state.world),
        })),
        Ok(()) => Ok(reply(Response::Applied { result })),
    }
}
fn profile(observation: &WorkspaceSettingsObservationV1) -> Result<world_api::WorldSpec, F> {
    let p = &observation.policy;
    // This first producer has no caller code/environment/network, and supports only
    // unrestricted discovery/read of its project. Stronger policy is refused explicitly.
    let unrestricted = |v: &Option<substrate_broker::WorldFsDimensionPolicy>| {
        v.as_ref().is_none_or(|v| {
            v.deny_list.is_empty() && (v.allow_list == ["*"] || v.allow_list == ["**"])
        })
    };
    if !observation.config.world.enabled
        || observation.config.world.caged
        || observation.config.world.net.filter
        || p.world_fs_enforcement.is_some()
        || p.world_fs_deny_enforcement.is_some()
        || p.world_fs_caged_required
        || !p.world_fs_host_visible
        || p.world_fs_isolation != substrate_broker::WorldFsIsolation::Workspace
        || !unrestricted(&p.world_fs_read)
        || !unrestricted(&p.world_fs_discover)
        || !(p.fs_read == ["*"] || p.fs_read == ["**"])
        || p.require_approval
        || p.limits.max_memory_mb.is_some()
        || p.limits.max_cpu_percent.is_some()
        || p.limits.max_runtime_ms.is_some()
        || p.limits.max_egress_bytes.is_some()
    {
        return Err(F::Unsupported);
    }
    let broker = substrate_broker::Broker::for_effective_policy(p.clone());
    if !matches!(
        broker
            .quick_check(
                &[
                    "/usr/bin/stat".into(),
                    "-c".into(),
                    "%d:%i".into(),
                    ".".into()
                ],
                observation.root.to_str().ok_or(F::Unsupported)?
            )
            .map_err(|_| F::Denied)?,
        substrate_broker::Decision::Allow
    ) {
        return Err(F::Denied);
    }
    Ok(world_api::WorldSpec {
        reuse_session: true,
        reuse_mode: world_api::WorldReuseMode::ReplReserved,
        isolate_network: false,
        allowed_domains: Vec::new(),
        always_isolate: true,
        project_dir: observation.root.clone(),
        fs_mode: world_api::WorldFsMode::ReadOnly,
        ..Default::default()
    })
}
impl NativeLaneWorldProbeV1 {
    /// Run once in the dedicated native-Lane service process while its process-wide
    /// producer gate/non-E3 lease is held. This never accepts caller command or environment.
    pub fn run(mut self) -> Response {
        let admitted = self
            .coordinator
            .with_store(|store, observation, authorization| {
                require(authorization.grant.world_execute)?;
                require(authorization.grant.world_retain)?;
                profile(observation)?;
                let state = store
                    .all()?
                    .into_iter()
                    .find(|s| s.world == self.selected.world)
                    .ok_or(F::Changed)?;
                if store.pending_publication(&state)?
                    || state.selected.as_ref() != Some(&self.selected)
                    || state.pending.as_ref() != Some(&self.coordinator.request.operation)
                {
                    return Err(F::Changed);
                }
                store.lane(&self.selected.lane)?;
                self.custody.require_drained().map_err(|_| F::Changed)?;
                self.custody
                    .require_view_unmounted()
                    .map_err(|_| F::Changed)?;
                Ok(())
            });
        if admitted.is_err() {
            return self.finish(Outcome::NotLaunched {
                selected: self.selected.clone(),
            });
        }
        match self.custody.run_fixed_readonly_probe() {
            Ok(output) => {
                let bytes = output.output.stdout;
                if serde_json::to_vec(&output.process_telemetry)
                    .map_or(true, |v| v.len() > 128 * 1024)
                {
                    return self.uncertain();
                }
                if bytes.len() > 128
                    || !bytes
                        .iter()
                        .all(|b| b.is_ascii_digit() || matches!(b, b':' | b'\n'))
                {
                    return self.uncertain();
                }
                self.finish(Outcome::Inspected {
                    selected: self.selected.clone(),
                    exit_code: output.output.status.code().unwrap_or(-1),
                    view_metadata: String::from_utf8(bytes).unwrap_or_default(),
                    process_telemetry: output.process_telemetry,
                })
            }
            Err(_) => self.uncertain(),
        }
    }
    fn uncertain(&self) -> Response {
        Response::Uncertain {
            operation_key: self
                .coordinator
                .request
                .operation
                .operation_key()
                .unwrap_or_default()
                .into(),
            world: Some(self.selected.world.clone()),
        }
    }
    fn finish(&self, outcome: Outcome) -> Response {
        let result = self.coordinator.with_store(|store, _, _| {
            let mut state = store
                .all()?
                .into_iter()
                .find(|s| s.world == self.selected.world)
                .ok_or(F::Changed)?;
            if store.pending_publication(&state)?
                || state.pending.as_ref() != Some(&self.coordinator.request.operation)
                || state.selected.as_ref() != Some(&self.selected)
            {
                return Err(F::Changed);
            }
            self.custody.require_drained().map_err(|_| F::Changed)?;
            self.custody
                .require_view_unmounted()
                .map_err(|_| F::Changed)?;
            let result = state.complete(self.coordinator.request.operation.clone(), outcome)?;
            store.commit(state)?;
            Ok(result)
        });
        match result {
            Ok(result) => Response::Applied { result },
            Err(_) => self.uncertain(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[serial_test::serial]
    fn test_native_world_journal_exact_key_and_no_read_repair() {
        for phase in [
            "LaneWorldIntentSealed",
            "LaneWorldBeforeRename",
            "LaneWorldPublished",
        ] {
            let (_temp, context, request) =
                crate::execution::workspace_open::tests::lane_world_store_fixture();
            let coordinator =
                NativeLaneWorldCoordinatorV1::from_native_context(context, request).unwrap();
            let world = coordinator
                .with_store(|store, _, _| {
                    let state = store.initial(
                        "birth",
                        world_api::WorldSpec {
                            reuse_session: true,
                            reuse_mode: world_api::WorldReuseMode::ReplReserved,
                            isolate_network: false,
                            allowed_domains: Vec::new(),
                            always_isolate: true,
                            project_dir: PathBuf::from(
                                &coordinator.request.resource.workspace_path,
                            ),
                            fs_mode: world_api::WorldFsMode::ReadOnly,
                            ..Default::default()
                        },
                    )?;
                    let chosen = phase.to_string();
                    owner::set_publication_hook(Some(Box::new(move |at| {
                        if at == chosen {
                            Err(owner::WorkspaceOwnerBlockerV1::Unavailable)
                        } else {
                            Ok(())
                        }
                    })));
                    assert_eq!(store.commit(state.clone()), Err(F::Unavailable));
                    owner::set_publication_hook(None);
                    let observed = store.all()?;
                    assert_eq!(observed.len(), 1);
                    assert_eq!(observed[0].world, state.world);
                    assert!(store.pending_publication(&observed[0])?);
                    // Repeated reads leave the exact journal visible and never allocate a backend.
                    assert_eq!(store.all()?[0].revision, 1);
                    let recovered = store.recover_publication(&observed[0])?;
                    assert_eq!(recovered.world, state.world);
                    assert!(!store.pending_publication(&recovered)?);
                    Ok(recovered.world)
                })
                .unwrap();
            assert!(world.world_id.starts_with("wld_lane_"));
        }
    }
}
