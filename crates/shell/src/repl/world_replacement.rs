use std::path::PathBuf;

use anyhow::{ensure, Result};
use transport_api_types::OrdinaryReplWorldAdoptionRequestV1;

use crate::execution::agent_runtime::control::PromptSubmitAuthorityV1;

use super::{
    build_world_restarted_alert, format_event_line, open_world_session,
    ordinary_runtime_authority_input, write_best_effort_stdout_line, OpenWorldSessionRequest,
    WorldDriftRequest, WorldSession,
};

pub(super) async fn restart(
    old: WorldSession,
    request: WorldDriftRequest<'_>,
) -> Result<WorldSession> {
    let selected = request
        .startup_context
        .map(ordinary_runtime_authority_input)
        .transpose()?
        .map(|authority| match authority {
            PromptSubmitAuthorityV1::Ordinary(selection) => Ok(selection),
            PromptSubmitAuthorityV1::Existing => {
                anyhow::bail!("installed REPL World replacement requires typed Host authority")
            }
        })
        .transpose()?;
    let previous_id = old.world_id.clone();
    let previous_generation = old.world_generation;
    let on_stdout = old.on_stdout.clone();
    let (pending, unbound_previous) = if let Some(selection) = &selected {
        ensure!(
            request.live_runtime_established,
            "attached Host is not established"
        );
        let pending = selection
            .begin_installed_repl_world_replacement(&old.client, &request.snapshot_hash)?;
        (Some(pending), Some(old))
    } else {
        old.client
            .retire_failed_bootstrap(previous_generation)
            .await?;
        (None, None)
    };

    let path = PathBuf::from(&request.requested_cwd);
    let next = open_world_session(OpenWorldSessionRequest {
        requested_cwd: request.requested_cwd,
        requested_path: &path,
        resolved_policy_snapshot: request.policy_snapshot,
        shared_world_request: None,
        snapshot_hash: request.snapshot_hash,
        workspace_root: request.workspace_root,
        on_stdout,
        agent_printer: request.agent_printer,
        world_generation: pending
            .as_ref()
            .map_or(0, |wire| wire.next_world_generation),
        restarted: true,
        reserve_for_ordinary_repl: true,
        replacement: pending.clone(),
    })
    .await?;
    if let (Some(selection), Some(pending), Some(previous)) = (selected, pending, unbound_previous)
    {
        selection.commit_installed_repl_world_replacement(&pending, &next.client)?;
        let adoption = OrdinaryReplWorldAdoptionRequestV1 {
            start: pending.start,
            session_nonce: next.client.ready().session_nonce.clone(),
        };
        transport_api_client::AgentClient::unix_socket("/run/substrate.sock")?
            .adopt_ordinary_repl_world(&adoption)
            .await?;
        previous.client.close().await?;
        let alert = build_world_restarted_alert(
            selection.original_session_id(),
            &previous_id,
            previous_generation,
            &next.world_id,
            next.world_generation,
            request.reason,
        );
        // A targeted turn can await a new native worker before the REPL drains
        // queued events. Record and print the committed replacement now.
        request.telemetry.persist_agent_event(&alert);
        request.telemetry.record_agent_event();
        write_best_effort_stdout_line(&format_event_line(&alert));
    }
    Ok(next)
}
