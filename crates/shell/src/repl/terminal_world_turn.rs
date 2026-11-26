use std::sync::Arc;

use anyhow::{anyhow, bail, ensure, Result};

use crate::execution::agent_runtime::{
    dispatch_contract::{
        WorkerContinuePayloadV1, WorkerSpawnPayloadV1, WorldDispatchActionV1, WorldDispatchModeV1,
        WorldDispatchOutcomeV1, WorldDispatchPayloadV1, WorldDispatchRequestV1,
    },
    host_session_authority::{
        terminal_world_input::LocalReplTerminalWorldInputV1, ReplTerminalWorldInputProofV1,
        ReplTerminalWorldOperationV1,
    },
    native_launch_context::AuthenticatedOrdinarySelectionV1,
    retained_worker_runtime::{RetainedWorkerRuntime, WorldLanePublicTurnTargetObservationV1},
};

use crate::execution::orchestrator_world_dispatch::{
    continue_ordinary_repl_member_turn, world_lane_fresh_stdio_channel_v1, WorldLaneFreshStdioV1,
};

use super::{
    handle_ordinary_spawn_world_worker_request, ReplPrinter, ReplSessionTelemetry,
    RetainedMemberRuntimeMap, RuntimeOrchestrationContext, TargetedTurn, WorldSession,
};

#[allow(clippy::too_many_arguments)]
pub(super) async fn dispatch_ordinary_repl_world_input(
    context: &RuntimeOrchestrationContext,
    selection: Arc<AuthenticatedOrdinarySelectionV1>,
    world: Option<&WorldSession>,
    input_id: &str,
    turn: TargetedTurn<'_>,
    member_runtimes: &mut RetainedMemberRuntimeMap,
    agent_printer: &ReplPrinter,
    telemetry: &mut ReplSessionTelemetry,
) -> Result<()> {
    let world = world.ok_or_else(|| anyhow!("targeted REPL World has no persistent producer"))?;
    ensure!(
        world.client.uses_installed_service()
            && selection.current_world_binding()
                == Some((world.world_id.as_str(), world.world_generation))
            && selection.requested_selection().backend_id == turn.backend_id,
        "targeted REPL World does not match its active Host and pinned backend"
    );
    let target = match RetainedWorkerRuntime
        .resolve_ordinary_public_turn_target_by_backend(&selection, turn.backend_id)
    {
        WorldLanePublicTurnTargetObservationV1::Absent => None,
        WorldLanePublicTurnTargetObservationV1::Unique { participant } => Some(participant),
        WorldLanePublicTurnTargetObservationV1::Ambiguous => {
            bail!("targeted REPL World backend has multiple retained workers")
        }
        WorldLanePublicTurnTargetObservationV1::Detached => {
            bail!("targeted REPL World requires its attached Host")
        }
        WorldLanePublicTurnTargetObservationV1::Unknown { reason } => {
            bail!("targeted REPL World worker truth is unavailable: {reason}")
        }
    };
    let (operation, action, payload) = match target.as_ref() {
        Some(participant_id) => (
            ReplTerminalWorldOperationV1::Continue {
                participant_id: participant_id.clone(),
            },
            WorldDispatchActionV1::ContinueWorldWorker,
            WorldDispatchPayloadV1::WorkerContinue(WorkerContinuePayloadV1 {
                prompt: turn.prompt.to_owned(),
                thread_id: None,
            }),
        ),
        None => (
            ReplTerminalWorldOperationV1::Spawn,
            WorldDispatchActionV1::SpawnWorldWorker,
            WorldDispatchPayloadV1::WorkerSpawn(WorkerSpawnPayloadV1 {
                prompt: turn.prompt.to_owned(),
            }),
        ),
    };
    let input = LocalReplTerminalWorldInputV1::from_accepted_line(
        input_id,
        turn.backend_id,
        turn.prompt,
        operation,
    )?;
    let origin = selection.record_repl_terminal_world_input_v1(&input, &world.client)?;
    ensure!(
        origin.is_new_record(),
        "targeted REPL World input was already recorded"
    );
    let request = WorldDispatchRequestV1 {
        request_id: Some(origin.request_id().to_owned()),
        idempotency_key: Some(origin.idempotency_key().to_owned()),
        orchestration_session_id: Some(selection.original_session_id().to_owned()),
        caller_participant_id: Some(selection.current_participant_id().to_owned()),
        action,
        mode: WorldDispatchModeV1::Retained,
        target_backend_id: Some(turn.backend_id.to_owned()),
        task_run_id: None,
        target_participant_id: target.clone(),
        world_id: Some(world.world_id.clone()),
        world_generation: Some(world.world_generation),
        dispatch_policy_narrowing: None,
        payload,
    };
    if let Some(target) = target {
        return continue_retained_turn(
            context,
            selection,
            request,
            &origin,
            &target,
            agent_printer,
        )
        .await;
    }
    let outcome = handle_ordinary_spawn_world_worker_request(
        request,
        context,
        selection,
        member_runtimes,
        agent_printer,
        telemetry,
    )
    .await?;
    match outcome {
        WorldDispatchOutcomeV1::SpawnWorldWorker(_) => Ok(()),
        other => bail!("targeted REPL World worker was not registered: {other:?}"),
    }
}

async fn continue_retained_turn(
    context: &RuntimeOrchestrationContext,
    selection: Arc<AuthenticatedOrdinarySelectionV1>,
    request: WorldDispatchRequestV1,
    origin: &ReplTerminalWorldInputProofV1,
    target: &str,
    printer: &ReplPrinter,
) -> Result<()> {
    let install = context
        .ordinary_install_context
        .clone()
        .ok_or_else(|| anyhow!("targeted REPL World turn lost its checked install context"))?;
    let (sink, mut output) = world_lane_fresh_stdio_channel_v1();
    let submit = continue_ordinary_repl_member_turn(
        &context.store,
        Arc::clone(&selection),
        install,
        request,
        origin,
        Some(sink),
    );
    let drain = async {
        while let Some(event) = output.receiver.recv().await {
            match event {
                WorldLaneFreshStdioV1::Stdout(text) | WorldLaneFreshStdioV1::Stderr(text) => {
                    printer.print(text);
                }
            }
        }
    };
    let (submitted, ()) = tokio::join!(submit, drain);
    let joined = selection.join_issued_world_observers().await;
    let observed = submitted?;
    joined?;
    let latest = selection
        .held_authority()
        .observe_existing_ordinary_world_work_v1(&observed.accepted)
        .map_err(|error| anyhow!("{error}"))?;
    ensure!(
        latest.interruption.is_none(),
        "authenticated REPL World observation was interrupted"
    );
    let terminal = latest
        .terminal
        .ok_or_else(|| anyhow!("targeted REPL World turn has no authenticated terminal"))?;
    crate::execution::verify_public_world_turn_completion(&selection, &observed.accepted, target)?;
    ensure!(
        output.world_lane_observer_launched() && !output.world_lane_unavailable(),
        "targeted REPL World turn reached terminal status {}. Fresh output is unavailable",
        terminal.exit_code
    );
    if terminal.exit_code != 0 {
        printer.print(format!(
            "targeted World turn exited with status {} for {}",
            terminal.exit_code,
            origin.target_backend_id()
        ));
    }
    Ok(())
}
