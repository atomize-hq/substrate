use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use agent_api::AgentWrapperRunRequest;
use anyhow::{anyhow, ensure, Result};
use futures::StreamExt;

use crate::execution::agent_runtime::{
    control::{build_session_resume_extension, AGENT_API_SESSION_RESUME_V1},
    host_session_authority::repl_attached_turn::ReplAttachedNativeTerminalV1,
    mapping::AgentRuntimeBackendKind,
};
use crate::execution::prompt_fulfillment::{
    build_runtime_owned_toolbox_env, NativeTerminalObservation,
};

use super::{
    advance_authoritative_turn_phase, claims_turn_lifecycle_schema,
    reopen_bound_host_session_authority, runtime_manifest_snapshot,
    selected_prompt_bridge_for_runtime, turn_lifecycle_observation, AsyncReplAgentRuntime,
    AuthoritativeStartLifecycleStateV1, AuthoritativeStartTerminalEvidenceV1, ReplPrinter,
    ResolvedCurrentAuthorityV1, RetainedRunControl, RuntimeAuthorityContext,
    RuntimeOrchestrationContext, TurnLifecyclePhaseV1,
};

fn terminal_evidence(event: &AuthoritativeStartTerminalEvidenceV1) -> ReplAttachedNativeTerminalV1 {
    ReplAttachedNativeTerminalV1 {
        thread_id: event.thread_id.clone(),
        turn_id: event.turn_id.clone(),
        provider_event_kind: event.provider_event_kind.clone(),
        raw_event_sha256: event.raw_event_sha256.clone(),
    }
}

pub(super) async fn record_inaugural_terminal(
    resolved: &ResolvedCurrentAuthorityV1,
    run_id: &str,
    event: &AuthoritativeStartTerminalEvidenceV1,
    terminal: &NativeTerminalObservation,
) -> Result<()> {
    let authority =
        reopen_bound_host_session_authority(resolved).map_err(|error| anyhow!(error.message))?;
    let run = authority.observe_attached_repl_host_run_v1(
        &resolved.authority.orchestration_session_id,
        &resolved.caller.participant_id,
        &resolved.caller.descriptor.backend_id,
        run_id,
    )?;
    run.record_inaugural_terminal(terminal, terminal_evidence(event))
        .await
}

fn advance_resumed_turn(
    event: &agent_api::AgentWrapperEvent,
    backend: AgentRuntimeBackendKind,
    session_id: &str,
    lifecycle: &mut Option<AuthoritativeStartLifecycleStateV1>,
) -> Result<Option<AuthoritativeStartTerminalEvidenceV1>> {
    let Some(observation) = turn_lifecycle_observation(event.data.as_ref()) else {
        ensure!(
            !claims_turn_lifecycle_schema(event.data.as_ref()),
            "targeted Host continuation emitted malformed lifecycle evidence"
        );
        return Ok(None);
    };
    if observation.phase == TurnLifecyclePhaseV1::ExchangeOpened {
        let (provider, exchange_kind) = match backend {
            AgentRuntimeBackendKind::Codex => ("codex", "thread.resumed"),
            AgentRuntimeBackendKind::ClaudeCode => ("claude_code", "system.init"),
        };
        ensure!(
            lifecycle.is_none()
                && observation.provider == provider
                && observation.provider_event_kind == exchange_kind
                && observation.thread_id == session_id,
            "targeted Host continuation opened a different native exchange"
        );
        *lifecycle = Some(AuthoritativeStartLifecycleStateV1::ExchangeOpened {
            provider: observation.provider,
            thread_id: observation.thread_id,
        });
        Ok(None)
    } else {
        advance_authoritative_turn_phase(event, session_id, lifecycle).map_err(anyhow::Error::msg)
    }
}

pub(super) async fn submit(
    runtime: &AsyncReplAgentRuntime,
    context: &RuntimeOrchestrationContext,
    input_id: &str,
    prompt: &str,
    printer: &ReplPrinter,
) -> Result<()> {
    let RuntimeAuthorityContext::Bound(resolved) = &context.authority else {
        anyhow::bail!("targeted Host continuation requires its bound REPL authority");
    };
    let runtime_manifest = runtime_manifest_snapshot(runtime);
    let applied_run = runtime_manifest
        .internal
        .latest_run_id
        .as_deref()
        .ok_or_else(|| anyhow!("targeted Host continuation omitted its applied run"))?;
    let authority =
        reopen_bound_host_session_authority(resolved).map_err(|error| anyhow!(error.message))?;
    let run = authority.observe_attached_repl_host_run_v1(
        &runtime_manifest.handle.orchestration_session_id,
        &runtime_manifest.handle.participant_id,
        &runtime_manifest.handle.backend_id,
        applied_run,
    )?;
    ensure!(
        run.native_session_id() == runtime.uaa_session_handle_id,
        "targeted Host continuation changed its registered native history"
    );
    let bridge = selected_prompt_bridge_for_runtime(
        context,
        &runtime.descriptor,
        &runtime.manifest,
        run.run_id(),
        None,
    )?
    .ok_or_else(|| anyhow!("targeted Host continuation omitted its exact native bridge"))?;
    let env = if runtime
        .host_toolbox_surface_authoritative
        .load(Ordering::SeqCst)
    {
        let transport = runtime
            .toolbox_transport
            .as_ref()
            .ok_or_else(|| anyhow!("targeted Host continuation lost its Toolbox endpoint"))?;
        build_runtime_owned_toolbox_env(format!("unix://{}", transport.path.display()))
    } else {
        BTreeMap::new()
    };
    let request = AgentWrapperRunRequest {
        prompt: prompt.to_owned(),
        env,
        extensions: BTreeMap::from([(
            AGENT_API_SESSION_RESUME_V1.to_owned(),
            build_session_resume_extension(run.native_session_id()),
        )]),
        ..AgentWrapperRunRequest::default()
    };
    let RetainedRunControl::Local(retained) = &runtime.retained_control else {
        anyhow::bail!("attached REPL Host must own its native attempt");
    };
    let stop_owner = retained
        .stop_owner
        .as_ref()
        .ok_or_else(|| anyhow!("attached REPL Host has no exact native Stop owner"))?;
    let attempt = bridge.native_attempt();
    let permit = stop_owner.admit(attempt.clone(), || run.admit_input(input_id, prompt))?;
    permit.revalidate_before_effect()?;
    printer.print(format!(
        "submitted targeted follow-up turn to {}",
        runtime.descriptor.backend_id
    ));
    let control = match bridge
        .run_authority_managed_resume_one_turn_control(run.native_session_id(), request, &attempt)
        .await
    {
        Ok(control) => control,
        Err(error) => {
            attempt.request_termination();
            attempt.settlement().await?;
            return Err(error.into());
        }
    };
    let mut events = control.handle.events;
    let mut lifecycle = None;
    let mut evidence = None;
    let mut failure = None;
    while let Some(event) = events.next().await {
        if failure.is_none() {
            match advance_resumed_turn(
                &event,
                runtime.descriptor.backend_kind,
                run.native_session_id(),
                &mut lifecycle,
            ) {
                Ok(Some(terminal)) => evidence = Some(terminal),
                Ok(None) => {}
                Err(error) => {
                    failure = Some(error);
                    control.cancel.cancel();
                }
            }
        }
        if let Some(text) = event.text {
            printer.print(text);
        }
    }
    let completion = control.handle.completion.await;
    control.terminal.wait().await.require_checked()?;
    if let Some(error) = failure {
        return Err(error);
    }
    completion?;
    let evidence =
        evidence.ok_or_else(|| anyhow!("targeted Host continuation omitted terminal evidence"))?;
    let status = permit
        .complete(&control.terminal, terminal_evidence(&evidence))
        .await?;
    if status == 0 {
        printer.print(format!(
            "targeted follow-up turn completed for {}",
            runtime.descriptor.backend_id
        ));
    } else {
        printer.print(format!(
            "targeted follow-up turn exited with status {status} for {}",
            runtime.descriptor.backend_id
        ));
    }
    Ok(())
}
