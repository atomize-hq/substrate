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
) -> Result<()> {
    use super::{RetainedRunControl, RuntimeAuthorityContext};
    use crate::execution::agent_runtime::host_session_authority::schema::HostSessionPostureV1;

    if !matches!(&runtime.retained_control, RetainedRunControl::Local(control) if control.stop_owner.is_some())
    {
        return Ok(());
    }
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
    tokio::task::spawn_blocking(move || {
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
            return Ok(());
        }
        ensure!(
            current.authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached
                && durable_start_stop_transport_path(session, participant)? == endpoint,
            "exiting REPL no longer owns the attached Host"
        );
        if !current.authority.retained_worker_refs.is_empty() {
            let selection = selection.context("retained REPL Host lost its original selection")?;
            if !crate::execution::agent_runtime::retained_worker_runtime::repl_workers_settled_for_exit(
                &selection, &current,
            )? {
                super::write_best_effort_stderr_line(
                    "substrate: warning: retained workers have no confirmed Stop. Host cleanup deferred. The local control connection will close.",
                );
                return Ok(());
            }
        }
        crate::execution::stop_hsa_session(&authority, &current)
    })
    .await?
}

pub(super) struct NativeStopOwner {
    state: Mutex<NativeStopState>,
}

struct NativeStopState {
    current: NativeAttemptCustody,
    accepted: Option<HostSessionStopDeliveryV1>,
}

impl NativeStopOwner {
    pub(super) fn new(current: NativeAttemptCustody) -> Self {
        Self {
            state: Mutex::new(NativeStopState {
                current,
                accepted: None,
            }),
        }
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
                        shutdown_requested.store(true, Ordering::SeqCst);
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
                let _ = request.response_tx.send(PrivateStopOutcome::Accepted);
                if settlement.as_ref().is_none_or(|task| task.is_finished()) {
                    let session = Arc::clone(&session);
                    let manifest = Arc::clone(&manifest);
                    settlement = Some(tokio::spawn(async move {
                        match finish_stop(&closeout, &attempt).await {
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
) -> Result<()> {
    tokio::time::timeout(LOCAL_RETAINED_STOP_COMPLETION_TIMEOUT, attempt.settlement())
        .await
        .context("REPL native settlement timed out")??;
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
