use anyhow::{ensure, Result};
use substrate_broker::{Policy, WorldDispatchPolicy};

use crate::execution::agent_runtime::{
    host_session_authority::{ReplTerminalWorldInputProofV1, ReplTerminalWorldOperationV1},
    validator::backend_allowed,
};

/// Project one verified typed terminal operation onto retained admission.
pub(crate) fn terminal_world_steering(
    policy: &Policy,
    proof: &ReplTerminalWorldInputProofV1,
) -> Result<WorldDispatchPolicy> {
    let backend = proof.target_backend_id();
    ensure!(
        backend_allowed(policy, backend),
        "explicit REPL World backend is not allowlisted by effective policy"
    );
    let action = match proof.operation() {
        ReplTerminalWorldOperationV1::Spawn => "spawn_world_worker",
        ReplTerminalWorldOperationV1::Continue { .. } => "continue_world_worker",
    };
    let configured = policy.world_dispatch_policy();
    let max_live_retained_workers =
        if !configured.enabled && configured.max_live_retained_workers == 0 {
            // A direct terminal grant still permits one retained worker when no
            // separate Host-to-World dispatch policy supplies capacity.
            1
        } else {
            configured.max_live_retained_workers
        };
    Ok(WorldDispatchPolicy {
        enabled: true,
        allowed_backends: vec![backend.to_owned()],
        allowed_actions: vec![action.to_owned()],
        allowed_modes: vec!["retained".to_owned()],
        same_session_only: true,
        same_world_binding_only: true,
        allow_capability_narrowing: false,
        max_live_retained_workers,
        max_concurrent_ephemeral: 0,
        ..configured
    })
}

pub(crate) fn read_configured_spawn_terminal_proof(
    selection: &crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1,
    request: &crate::execution::agent_runtime::retained_worker_runtime::CanonicalValidatedSpawnRequestV1,
) -> Result<Option<ReplTerminalWorldInputProofV1>> {
    use crate::execution::agent_runtime::host_session_authority::ReplTerminalWorldInputLookupV1;

    if !ReplTerminalWorldInputLookupV1::is_terminal_request_id(&request.request_id) {
        return Ok(None);
    }
    let operation = ReplTerminalWorldOperationV1::Spawn;
    selection
        .read_repl_terminal_world_input_v1(ReplTerminalWorldInputLookupV1 {
            request_id: &request.request_id,
            idempotency_key: &request.idempotency_key,
            orchestration_session_id: &request.orchestration_session_id,
            caller_participant_id: &request.caller_participant_id,
            world_id: &request.world_id,
            world_generation: request.world_generation,
            operation: &operation,
            target_backend_id: &request.target_backend_id,
            prompt: &request.payload.prompt,
        })
        .map(Some)
}
