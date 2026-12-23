use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{ensure, Context, Result};

use crate::execution::agent_runtime::control::{
    accept_authority_managed_stop, apply_runtime_stop_closeout, complete_authority_managed_stop,
    durable_start_stop_transport_path, AuthorityManagedStopAcceptanceV1, PrivateStopOutcome,
    PrivateStopRequestPayloadV1, PrivateStopRequestReceiver,
};
use crate::execution::agent_runtime::host_session_authority::stop::HostSessionStopDeliveryV1;
use crate::execution::prompt_fulfillment::NativeAttemptCustody;

use super::{
    AgentRuntimeSessionManifest, AgentRuntimeSessionState, OrchestrationSessionRecord,
    OrchestrationSessionState, ResolvedCurrentAuthorityV1, LOCAL_RETAINED_STOP_COMPLETION_TIMEOUT,
};

/// Only the attached native owner can settle this session. Re-resolve after
/// passive registrations, which advance authority without replacing the owner.
pub(super) async fn stop_on_exit(
    runtime: &super::AsyncReplAgentRuntime,
    context: Option<&super::RuntimeOrchestrationContext>,
    handoff_only: bool,
) -> Result<bool> {
    use super::{RetainedRunControl, RuntimeAuthorityContext};
    use crate::execution::agent_runtime::host_session_authority::schema::HostSessionPostureV1;

    let RetainedRunControl::Local(control) = &runtime.retained_control else {
        return Ok(false);
    };
    let Some(owner) = control.stop_owner.clone() else {
        return Ok(false);
    };
    let Some(RuntimeAuthorityContext::Bound(bound)) = context.map(|ctx| &ctx.authority) else {
        anyhow::bail!("attached Host is missing its bound authority");
    };
    let selection = context.and_then(|ctx| ctx.ordinary_selection.clone());
    let bound = Arc::clone(bound);
    let manifest = super::runtime_manifest_snapshot(runtime);
    let endpoint = runtime
        .stop_transport
        .as_ref()
        .context("missing REPL Stop transport")?
        .path()
        .to_owned();
    // The public Stop client drives a blocking wait. Keep the single-threaded
    // REPL executor free to accept delivery and settle the exact native attempt.
    let parked = tokio::task::spawn_blocking(move || {
        let authority = super::reopen_bound_host_session_authority(&bound)
            .map_err(|error| anyhow::anyhow!(error.message))?;
        let session = &manifest.handle.orchestration_session_id;
        let participant = &manifest.handle.participant_id;
        let current = authority
            .resolve_current_exact(session, None)
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        ensure!(
            current.observation.authority_store_id == bound.observation.authority_store_id
                && current.observation.bootstrap_home == bound.observation.bootstrap_home
                && *session == bound.observation.orchestration_session_id
                && *participant == bound.caller.participant_id
                && *participant == current.caller.participant_id,
            "current Host differs from the exiting REPL owner"
        );
        if current.authority.lifecycle_posture == HostSessionPostureV1::Terminal {
            return Ok(None);
        }
        ensure!(
            current.authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached
                && durable_start_stop_transport_path(session, participant)? == endpoint,
            "exiting REPL no longer owns the attached Host"
        );
        let pending = if let Some(s) = selection.as_deref() {
            crate::execution::agent_runtime::host_continuation::Queue::for_selection(s)?
                .armed_for_exit(s)?
        } else {
            false
        };
        if pending || !current.authority.retained_worker_refs.is_empty() {
            let selection = selection.context("retained REPL Host lost its original selection")?;
            if pending || !crate::execution::agent_runtime::retained_worker_runtime::repl_workers_settled_for_exit(
                    &selection, &current,
                )? {
                    let (registration, terminal) = owner.inaugural.get()
                        .context("retained REPL Host has no checked inaugural terminal")?;
                    let run = authority.observe_attached_repl_host_run_v1(
                        session, participant, &manifest.handle.backend_id,
                        manifest.internal.latest_run_id.as_deref().context("missing REPL Host run")?,
                    )?;
                    ensure!(run.native_session_id() == registration.internal_uaa_session_id
                        && terminal.thread_id == registration.internal_uaa_session_id,
                        "REPL continuation differs from the exiting owner");
                    run.park_for_retained_workers(
                        &current, &selection, pending, &registration.resume_handle_ref,
                        super::start_turn_evidence_id(registration, terminal),
                        &terminal.turn_id, &terminal.provider_event_kind, &terminal.raw_event_sha256,
                    )?;
                    super::write_best_effort_stderr_line(&format!(
                        "substrate: retained work preserved. Resume control with substrate agent reattach --session {session}"
                    ));
                    return Ok(Some(current));
                }
        }
        if !handoff_only {
            crate::execution::stop_hsa_session(&authority, &current)?;
        }
        Ok(None)
    })
    .await??;
    if let Some(before) = parked {
        if let Some(selection) = context.and_then(|ctx| ctx.ordinary_selection.as_ref()) {
            // Parking closes ingress, but this runtime still owns the observers
            // for accepted work, even when no Host continuation is permitted.
            // The wake checks its own queue. Give urgent work a chance to run
            // before waiting for slower peers, then recheck after publication.
            use crate::execution::agent_runtime::host_continuation::wake_on_observation;
            wake_on_observation(selection);
            if let Err(error) = selection.join_issued_world_observers().await {
                tracing::warn!("parked World observation unresolved: {error:#}");
            }
            wake_on_observation(selection);
            // The last Worker notification may have been consumed while
            // attached. Check once after draining owned observers. A winner
            // or a changed caller invalidates the original parked cut.
            let original = Arc::clone(selection);
            let check = tokio::task::spawn_blocking(move || -> Result<()> {
                use crate::execution::{
                    agent_runtime::state_store::AgentRuntimeStateStore,
                    install_bootstrap::checked_install_bootstrap_context_from_projections,
                    orchestrator_world_dispatch::run_ordinary_router_auto_attach_discovery_once,
                };
                let carrier = checked_install_bootstrap_context_from_projections()?;
                let current =
                    crate::execution::agent_runtime::control::recover_ordinary_public_selection(
                        &carrier,
                        original.original_session_id(),
                    )?;
                let resolved = current.revalidate_current()?;
                if resolved.authority.lifecycle_posture == HostSessionPostureV1::ParkedResumable
                    && current.authority_store_id() == original.authority_store_id()
                    && current.original_start_intent_id() == original.original_start_intent_id()
                    && resolved.caller == before.caller
                    && resolved.authority.world_binding == before.authority.world_binding
                    && resolved.authority.authoritative_participant_lineage
                        == before.authority.authoritative_participant_lineage
                    && resolved.current_policy == before.current_policy
                    && before.observation.authority_revision.checked_add(1)
                        == Some(resolved.observation.authority_revision)
                {
                    run_ordinary_router_auto_attach_discovery_once(
                        &AgentRuntimeStateStore::new()?,
                        &current,
                        &carrier,
                        "park",
                    )?;
                }
                Ok(())
            })
            .await;
            if !matches!(check, Ok(Ok(()))) {
                tracing::warn!(
                    session = selection.original_session_id(),
                    stage = "park",
                    reason = "check_unconfirmed",
                    "parked router check deferred"
                );
            }
        }
        return Ok(true);
    }
    Ok(false)
}

pub(super) struct NativeStopOwner {
    state: Mutex<NativeStopState>,
    recovered_prompt_drained: Option<tokio::sync::watch::Receiver<bool>>,
    // Keep the checked native identifiers in owner memory until the Start
    // is settled. The durable attached ledger stores only their commitments.
    pub(super) inaugural: std::sync::OnceLock<(
        super::StartContinuationRegistrationV1,
        super::AuthoritativeStartTerminalEvidenceV1,
    )>,
}

struct NativeStopState {
    current: NativeAttemptCustody,
    accepted: Option<HostSessionStopDeliveryV1>,
}

impl NativeStopOwner {
    pub(super) fn new(current: NativeAttemptCustody) -> Self {
        Self {
            inaugural: std::sync::OnceLock::new(),
            recovered_prompt_drained: None,
            state: Mutex::new(NativeStopState {
                current,
                accepted: None,
            }),
        }
    }

    pub(super) fn new_recovered_attach(prompt_drained: tokio::sync::watch::Receiver<bool>) -> Self {
        // Attach itself starts no process or gateway acquisition. The empty
        // custody can be sealed and settled by Stop even before the first Turn.
        let mut owner = Self::new(NativeAttemptCustody::codex());
        owner.recovered_prompt_drained = Some(prompt_drained);
        owner
    }

    /// Publish the new native custody together with input admission. Stop can
    /// then seal this exact attempt even before asynchronous launch starts.
    pub(super) fn admit<T>(
        &self,
        attempt: NativeAttemptCustody,
        admit_input: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let mut state = self
            .state
            .lock()
            .ok()
            .context("REPL native Stop owner lost")?;
        ensure!(state.accepted.is_none(), "attached REPL Host is stopping");
        let permit = admit_input()?;
        state.current = attempt;
        Ok(permit)
    }

    pub(super) fn spawn(
        self: Arc<Self>,
        bound: Arc<ResolvedCurrentAuthorityV1>,
        endpoint: PathBuf,
        shutdown_requested: Arc<AtomicBool>,
        session: Arc<Mutex<OrchestrationSessionRecord>>,
        manifest: Arc<Mutex<AgentRuntimeSessionManifest>>,
        mut requests: PrivateStopRequestReceiver,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut settlement: Option<tokio::task::JoinHandle<()>> = None;
            while let Some(request) = requests.recv().await {
                let PrivateStopRequestPayloadV1::AuthorityManaged(delivery) = request.payload
                else {
                    let _ = request.response_tx.send(PrivateStopOutcome::ProtocolError);
                    continue;
                };
                let outcome = (|| {
                    let mut state = self
                        .state
                        .lock()
                        .ok()
                        .context("REPL native Stop owner lost")?;
                    ensure!(
                        delivery.authority_store_id == bound.observation.authority_store_id
                            && delivery.bootstrap_home == bound.observation.bootstrap_home
                            && delivery.orchestration_session_id
                                == bound.observation.orchestration_session_id
                            && delivery.authoritative_participant_id == bound.caller.participant_id,
                        "Stop delivery differs from the published REPL owner"
                    );
                    match state.accepted.as_ref() {
                        Some(accepted) => ensure!(
                            accepted == delivery.as_ref(),
                            "Stop does not match the accepted REPL delivery"
                        ),
                        None => ensure!(
                            durable_start_stop_transport_path(
                                &delivery.orchestration_session_id,
                                &delivery.authoritative_participant_id,
                            )? == endpoint,
                            "Stop delivery differs from the published REPL endpoint"
                        ),
                    }
                    let accepted = accept_authority_managed_stop(&delivery)?;
                    if matches!(&accepted, AuthorityManagedStopAcceptanceV1::Accepted(_)) {
                        state.accepted = Some(*delivery);
                        let mut session = session.lock().expect("REPL session poisoned");
                        let mut manifest = manifest.lock().expect("REPL runtime poisoned");
                        if session.state == OrchestrationSessionState::Active {
                            session.transition_state(OrchestrationSessionState::Stopping);
                        }
                        if manifest.handle.state.is_live()
                            && manifest.handle.state != AgentRuntimeSessionState::Stopping
                        {
                            manifest.transition_state(AgentRuntimeSessionState::Stopping);
                            manifest.touch_heartbeat();
                        }
                        if self.recovered_prompt_drained.is_none() {
                            shutdown_requested.store(true, Ordering::SeqCst);
                        }
                    }
                    Ok::<_, anyhow::Error>((accepted, state.current.clone()))
                })();
                let (closeout, attempt) = match outcome {
                    Ok((AuthorityManagedStopAcceptanceV1::Accepted(closeout), attempt)) => {
                        (closeout, attempt)
                    }
                    Ok((AuthorityManagedStopAcceptanceV1::AlreadyTerminal, _)) => {
                        let _ = request
                            .response_tx
                            .send(PrivateStopOutcome::AlreadyTerminal);
                        continue;
                    }
                    Err(error) => {
                        tracing::debug!(%error, "REPL Stop delivery refused");
                        let _ = request.response_tx.send(PrivateStopOutcome::ProtocolError);
                        continue;
                    }
                };
                attempt.request_termination();
                if self.recovered_prompt_drained.is_some() {
                    shutdown_requested.store(true, Ordering::SeqCst);
                }
                let _ = request.response_tx.send(PrivateStopOutcome::Accepted);
                if settlement.as_ref().is_none_or(|task| task.is_finished()) {
                    let session = Arc::clone(&session);
                    let manifest = Arc::clone(&manifest);
                    let prompt_drained = self.recovered_prompt_drained.clone();
                    settlement = Some(tokio::spawn(async move {
                        match finish_stop(&closeout, &attempt, prompt_drained).await {
                            Ok(()) => apply_runtime_stop_closeout(
                                &mut session.lock().expect("REPL session poisoned"),
                                &mut manifest.lock().expect("REPL runtime poisoned"),
                            ),
                            Err(error) => eprintln!(
                                "substrate: REPL Stop has no committed terminal closeout: {error:#}"
                            ),
                        }
                    }));
                }
            }
            if let Some(task) = settlement {
                let _ = task.await;
            }
        })
    }
}

async fn finish_stop(
    closeout: &crate::execution::agent_runtime::control::AuthorityManagedStopCloseoutV1,
    attempt: &NativeAttemptCustody,
    recovered_prompt_drained: Option<tokio::sync::watch::Receiver<bool>>,
) -> Result<()> {
    tokio::time::timeout(LOCAL_RETAINED_STOP_COMPLETION_TIMEOUT, attempt.settlement())
        .await
        .context("REPL native settlement timed out")??;
    if let Some(mut drained) = recovered_prompt_drained {
        // The accepted input owner may still be publishing its checked result
        // after process/gateway settlement. Keep authority until it has drained.
        tokio::time::timeout(
            LOCAL_RETAINED_STOP_COMPLETION_TIMEOUT,
            drained.wait_for(|drained| *drained),
        )
        .await
        .context("attached Host prompt owner drain timed out")?
        .context("attached Host prompt owner did not drain")?;
    }
    for retry in 0..8 {
        match complete_authority_managed_stop(closeout) {
            Err(error)
                if retry < 7
                    && error.to_string()
                        == "locked V3 authority root differs from exact observed root" =>
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            result => return result,
        }
    }
    unreachable!("last completion attempt returns its result")
}
