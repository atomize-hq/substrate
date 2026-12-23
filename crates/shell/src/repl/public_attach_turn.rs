//! Explicit public input on the exact owner restored by input-free Attach.

use std::collections::BTreeMap;
use std::sync::{atomic::Ordering, Arc};

use agent_api::AgentWrapperRunRequest;
use anyhow::{anyhow, ensure, Context, Result};
use futures::StreamExt;

use crate::execution::{
    agent_runtime::control::{
        build_session_resume_extension, maybe_build_runtime_owned_toolbox_env,
        translate_prompt_wrapper_event, PrivatePromptRequest, PrivatePromptRequestReceiver,
        PromptSubmitAuthorityV1, PromptSubmitRuntime, PublicPromptAction, PublicPromptEnvelope,
        AGENT_API_SESSION_RESUME_V1,
    },
    prompt_fulfillment::PromptFulfillmentBridge,
};

use super::{attached_host_turn, authority_stop::NativeStopOwner};

fn validate_codex_item(
    data: Option<&serde_json::Value>,
    lifecycle: Option<&super::AuthoritativeStartLifecycleStateV1>,
) -> Result<()> {
    let Some(item) = data.filter(|data| {
        data["type"]
            .as_str()
            .is_some_and(|kind| kind.starts_with("item."))
    }) else {
        return Ok(());
    };
    let Some(super::AuthoritativeStartLifecycleStateV1::Started {
        thread_id, turn_id, ..
    }) = lifecycle
    else {
        anyhow::bail!("public Host item arrived outside its native turn");
    };
    ensure!(
        item["thread_id"].as_str() == Some(thread_id) && item["turn_id"].as_str() == Some(turn_id),
        "public Host item differs from the checked native turn"
    );
    Ok(())
}

pub(super) fn spawn(
    runtime: PromptSubmitRuntime,
    owner: Arc<NativeStopOwner>,
    mut requests: PrivatePromptRequestReceiver,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            if let Err(error) = submit(&runtime, &owner, &request).await {
                let _ = request.envelope_tx.send(PublicPromptEnvelope::Failed {
                    version: 1,
                    terminal: true,
                    stage: "runtime".into(),
                    error_code: "submission_outcome_unknown".into(),
                    message: error.to_string(),
                });
            }
        }
    })
}

async fn submit(
    runtime: &PromptSubmitRuntime,
    owner: &NativeStopOwner,
    request: &PrivatePromptRequest,
) -> Result<()> {
    ensure!(
        request.action == PublicPromptAction::Turn,
        "Attach accepts only public Turn input"
    );
    let request_id = request
        .public_input_request_id
        .as_deref()
        .context("selected ordinary private prompt requires guarded current-run submission")?;
    let PromptSubmitAuthorityV1::Ordinary(original) = &runtime.authority else {
        anyhow::bail!("public Attach input requires original configured authority");
    };
    let selected = Arc::new(original.refresh_original_selection()?);
    let manifest = runtime
        .manifest
        .lock()
        .map_err(|_| anyhow!("Host manifest poisoned"))?
        .clone();
    let applied_run = manifest
        .internal
        .latest_run_id
        .as_deref()
        .context("Attach run absent")?;
    let authority = selected.held_authority();
    let run = authority.observe_public_attached_host_run(
        &selected,
        &manifest.handle.orchestration_session_id,
        &manifest.handle.participant_id,
        &manifest.handle.backend_id,
        applied_run,
    )?;
    let applied_run = run.run_id();
    ensure!(
        run.native_session_id() == runtime.uaa_session_handle_id,
        "Attach native history changed"
    );
    let bridge = PromptFulfillmentBridge::for_ordinary_descriptor(
        &runtime.descriptor,
        Arc::clone(&selected),
        transport_api_types::OrdinaryGatewayRuntimeIdentityV1::HostActor {
            orchestration_session_id: manifest.handle.orchestration_session_id.clone(),
            participant_id: manifest.handle.participant_id.clone(),
            backend_id: manifest.handle.backend_id.clone(),
            run_id: applied_run.to_owned(),
        },
    )?;
    let native_request = AgentWrapperRunRequest {
        prompt: request.prompt.clone(),
        env: maybe_build_runtime_owned_toolbox_env(
            &manifest.handle.orchestration_session_id,
            runtime
                .host_toolbox_surface_authoritative
                .load(Ordering::SeqCst),
        )?,
        extensions: BTreeMap::from([(
            AGENT_API_SESSION_RESUME_V1.to_owned(),
            build_session_resume_extension(run.native_session_id()),
        )]),
        ..AgentWrapperRunRequest::default()
    };
    let attempt = bridge.native_attempt();
    let permit = owner.admit(attempt.clone(), || {
        run.accept_input(request_id, &request.prompt)
    })?;
    permit.revalidate_before_effect()?;
    request
        .envelope_tx
        .send(PublicPromptEnvelope::Accepted {
            version: 1,
            action: PublicPromptAction::Turn,
            orchestration_session_id: manifest.handle.orchestration_session_id.clone(),
            backend_id: manifest.handle.backend_id.clone(),
            participant_id: Some(manifest.handle.participant_id.clone()),
            scope: "host".into(),
        })
        .map_err(|_| anyhow!("public input response closed after durable acceptance"))?;
    // Stop can seal the attempt between this check and gateway admission. The
    // native custody then refuses startup and retains the no-replay record.
    permit.revalidate_before_effect()?;
    let control = match bridge
        .run_authority_managed_resume_one_turn_control(
            run.native_session_id(),
            native_request,
            &attempt,
        )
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
    let mut terminal = None;
    let mut failure = None;
    while let Some(event) = events.next().await {
        if failure.is_none()
            && runtime.descriptor.backend_kind
                == crate::execution::agent_runtime::mapping::AgentRuntimeBackendKind::Codex
        {
            if let Err(error) = validate_codex_item(event.data.as_ref(), lifecycle.as_ref()) {
                failure = Some(error);
                control.cancel.cancel();
            }
        }
        if failure.is_none() {
            match attached_host_turn::advance_resumed_turn(
                &event,
                runtime.descriptor.backend_kind,
                run.native_session_id(),
                &mut lifecycle,
            ) {
                Ok(Some(evidence)) => terminal = Some(evidence),
                Ok(None) => {}
                Err(error) => {
                    failure = Some(error);
                    control.cancel.cancel();
                }
            }
        }
        if failure.is_some() || lifecycle.is_none() {
            continue;
        }
        let session = runtime
            .orchestration_session
            .lock()
            .map_err(|_| anyhow!("Host session poisoned"))?
            .clone();
        let translated = translate_prompt_wrapper_event(&manifest, &session, applied_run, event);
        let _ = request.envelope_tx.send(PublicPromptEnvelope::Event {
            version: 1,
            event_kind: "message".into(),
            data: serde_json::to_value(translated)?,
        });
    }
    let completion = control.handle.completion.await;
    control.terminal.wait().await.require_checked()?;
    if let Some(error) = failure {
        return Err(error);
    }
    completion?;
    let evidence = terminal.context("public Attach input omitted native terminal evidence")?;
    let exit = permit
        .complete(
            &control.terminal,
            attached_host_turn::terminal_evidence(&evidence),
        )
        .await?;
    let _ = request.envelope_tx.send(PublicPromptEnvelope::Completed {
        version: 1,
        action: PublicPromptAction::Turn,
        orchestration_session_id: manifest.handle.orchestration_session_id,
        backend_id: manifest.handle.backend_id,
        participant_id: Some(manifest.handle.participant_id),
        turn_outcome: match exit {
            0 => "success",
            130 => "cancelled",
            _ => "nonzero_exit",
        }
        .into(),
        session_posture: crate::execution::agent_runtime::control::PublicSessionPosture::Active,
        state: "active".into(),
        warnings: Vec::new(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_codex_items_require_exact_active_native_turn() {
        let item = json!({"type":"item.completed", "thread_id":"thread-a", "turn_id":"turn-a"});
        let active = super::super::AuthoritativeStartLifecycleStateV1::Started {
            provider: "codex".into(),
            thread_id: "thread-a".into(),
            turn_id: "turn-a".into(),
        };
        assert!(validate_codex_item(Some(&item), Some(&active)).is_ok());
        assert!(validate_codex_item(Some(&item), None).is_err());
        assert!(validate_codex_item(
            Some(&item),
            Some(&super::super::AuthoritativeStartLifecycleStateV1::Terminal)
        )
        .is_err());
        for field in ["thread_id", "turn_id"] {
            let mut changed = item.clone();
            changed[field] = json!("substituted");
            assert!(validate_codex_item(Some(&changed), Some(&active)).is_err());
            changed.as_object_mut().unwrap().remove(field);
            assert!(validate_codex_item(Some(&changed), Some(&active)).is_err());
        }
    }
}
