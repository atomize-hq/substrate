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
