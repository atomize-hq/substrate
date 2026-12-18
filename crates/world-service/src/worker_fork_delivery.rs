//! One instance per accepted, submitted member turn. The native response is
//! consumed synchronously with its metadata. Only the checked Worker facet
//! crosses the durable publication boundary.
use super::*;

pub(super) struct WorkerForkDelivery {
    scope: Option<WorkerForkScope>,
    responses: BTreeMap<uuid::Uuid, [u8; 32]>,
}

impl WorkerForkDelivery {
    pub(super) fn new(scope: Option<WorkerForkScope>) -> Self {
        Self {
            scope,
            responses: BTreeMap::new(),
        }
    }

    // Outer None suppresses an exact replay before allocating a frame sequence.
    // Some(None) forwards ordinary metadata without a Worker intent.
    pub(super) fn prepare(
        &mut self,
        context: &MemberStreamContext,
        event: &AgentWrapperEvent,
        call: Option<&agent_api::backends::codex::CodexMcpCompletion>,
    ) -> Result<Option<Option<ValidatedWorkerFork>>> {
        let Some(call) = call.filter(|call| call.server == "substrate_worker") else {
            return Ok(Some(None));
        };
        let scope = self
            .scope
            .context("Worker Fork observation outside an admitted turn")?;
        let tool = event
            .data
            .as_ref()
            .and_then(|v| v.get("tool"))
            .context("missing native tool metadata")?;
        anyhow::ensure!(
            event.agent_kind.as_str() == "codex"
                && event.kind == AgentWrapperEventKind::ToolResult
                && context.acceptance_context.is_some()
                && context.authenticated_thread_id.as_deref() == Some(call.thread_id.as_str())
                && !call.thread_id.trim().is_empty()
                && !call.turn_id.trim().is_empty()
                && !call.item_id.trim().is_empty()
                && tool["kind"] == "mcp_tool_call"
                && tool["phase"] == "complete"
                && tool["status"] == "completed"
                && tool["thread_id"] == call.thread_id
                && tool["turn_id"] == call.turn_id
                && tool["backend_item_id"] == call.item_id,
            "Worker Fork completion differs from the admitted delivery"
        );
        let checked = scope
            .validate_completion(call)
            .context("invalid Worker Fork completion")?;
        // Codex can assign another item id to a repeated completion. The Gateway
        // issues a distinct id per validated response, even for identical calls.
        let digest: [u8; 32] =
            Sha256::digest(serde_json::to_vec(&(&call.tool, &checked.intent))?).into();
        if let Some(previous) = self.responses.get(&checked.invocation) {
            anyhow::ensure!(
                *previous == digest,
                "conflicting Worker Fork response replay"
            );
            return Ok(None);
        }
        self.responses.insert(checked.invocation, digest);
        Ok(Some(Some(checked)))
    }
}

pub(super) fn apply(
    facet: &mut NormalizedWorldWorkerEventFacetV1,
    checked: ValidatedWorkerFork,
) -> Result<()> {
    anyhow::ensure!(
        facet.event_class == WorldWorkerEventClassV1::ProgressUpdate,
        "Worker Fork completion must replace ordinary tool progress"
    );
    facet.event_class = checked.class;
    facet.attention_required = checked.class.attention_required_by_default();
    let payload = json!({"fork_intent": checked.intent});
    facet.payload = normalized_world_worker_sanitized_value(&payload);
    facet.validate().map_err(anyhow::Error::msg)
}
