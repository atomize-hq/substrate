//! Opt-in observation of completed calls on the Codex exec JSONL path.
//! Native values are private to this consumer and never enter the event envelope.
use super::{backend, CodexBackend, CodexBackendEvent};
use crate::{
    backend_harness::ControlEvent, AgentWrapperCancelHandle, AgentWrapperError, AgentWrapperEvent,
    AgentWrapperEventKind, AgentWrapperRunRequest, DynAgentWrapperCompletion,
};
use serde_json::Value;

/// A native MCP completion. Arguments and results can contain sensitive data.
/// The identifiers are SDK-normalized and are not proof of identity or delivery.
/// This type deliberately has no serialization or Debug implementation.
pub struct CodexMcpCompletion {
    pub thread_id: String,
    pub turn_id: String,
    pub item_id: String,
    pub server: String,
    pub tool: String,
    pub arguments: Value,
    pub result: Value,
}

/// One ordered delivery. The private completion is present only on its own
/// metadata-only tool result, never on a synthetic status or another event.
pub struct CodexObservedEvent {
    pub event: AgentWrapperEvent,
    pub mcp: Option<Box<CodexMcpCompletion>>,
}

/// Ordered delivery of private observations with the usual completion gate.
/// Drain or drop the stream before awaiting completion.
pub struct CodexObservedRunHandle {
    pub events: std::pin::Pin<Box<dyn futures_core::Stream<Item = CodexObservedEvent> + Send>>,
    pub completion: DynAgentWrapperCompletion,
}

impl std::fmt::Debug for CodexObservedRunHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodexObservedRunHandle")
            .finish_non_exhaustive()
    }
}

/// The private observation stream and its ordinary cancellation handle.
#[derive(Debug)]
pub struct CodexObservedRunControl {
    pub handle: CodexObservedRunHandle,
    pub cancel: AgentWrapperCancelHandle,
}

impl std::fmt::Debug for CodexObservedEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodexObservedEvent")
            .field("kind", &self.event.kind)
            .field("has_mcp", &self.mcp.is_some())
            .finish()
    }
}

impl From<AgentWrapperEvent> for CodexObservedEvent {
    fn from(event: AgentWrapperEvent) -> Self {
        Self { event, mcp: None }
    }
}

impl ControlEvent<super::harness::CodexHarnessAdapter> for CodexObservedEvent {
    type Observation = Box<CodexMcpCompletion>;
    type Control = CodexObservedRunControl;

    fn control(
        events: crate::run_handle_gate::EventStream<Self>,
        completion: DynAgentWrapperCompletion,
        cancel: AgentWrapperCancelHandle,
    ) -> Self::Control {
        CodexObservedRunControl {
            handle: CodexObservedRunHandle { events, completion },
            cancel,
        }
    }

    fn observe(
        adapter: &super::harness::CodexHarnessAdapter,
        event: &CodexBackendEvent,
    ) -> Option<Self::Observation> {
        let CodexBackendEvent::Thread(event) = event else {
            return None;
        };
        let codex::ThreadEvent::ItemCompleted(envelope) = event.as_ref() else {
            return None;
        };
        let codex::ItemPayload::McpToolCall(call) = &envelope.item.payload else {
            return None;
        };
        let result = call.result.as_ref()?.as_object()?;
        if adapter.observed_mcp_server.as_deref() != Some(call.server_name.as_str())
            || call.status != codex::ToolCallStatus::Completed
            || call.extra.get("error").is_some_and(|e| !e.is_null())
            || ["isError", "is_error"]
                .iter()
                .any(|k| result.get(*k).is_some_and(|v| v.as_bool() != Some(false)))
        {
            return None;
        }
        Some(Box::new(CodexMcpCompletion {
            thread_id: envelope.thread_id.clone(),
            turn_id: envelope.turn_id.clone(),
            item_id: envelope.item.item_id.clone(),
            server: call.server_name.clone(),
            tool: call.tool_name.clone(),
            arguments: call.arguments.clone()?,
            result: Value::Object(result.clone()),
        }))
    }

    fn pair(event: AgentWrapperEvent, observation: Option<Self::Observation>) -> Self {
        let mcp = observation.filter(|_| event.kind == AgentWrapperEventKind::ToolResult);
        Self { event, mcp }
    }
}

/// Run with private, in-band MCP observations for a trusted host and one exact server name. Uses the
/// same policy checks, launch, event bounds, cancellation and settlement as
/// normal controlled runs. Only exec and resume JSONL supply observations.
/// App-server traffic and unsuccessful or incomplete calls carry none.
/// Validate server, tool, application result and execution scope before use.
///
/// ```no_run
/// # async fn example() -> Result<(), agent_api::AgentWrapperError> {
/// use agent_api::backends::codex::{CodexBackend, run_control_with_mcp_observations};
/// use futures_util::StreamExt;
/// let backend = CodexBackend::new(Default::default());
/// let mut run = run_control_with_mcp_observations(&backend, "my_server",
///     agent_api::AgentWrapperRunRequest { prompt: "hello".into(), ..Default::default() }).await?;
/// while let Some(delivery) = run.handle.events.next().await {
///     if let Some(_private_call) = delivery.mcp { /* validate privately */ }
/// }
/// run.handle.completion.await?;
/// # Ok(()) }
/// ```
pub async fn run_control_with_mcp_observations(
    backend: &CodexBackend,
    server: &str,
    request: AgentWrapperRunRequest,
) -> Result<CodexObservedRunControl, AgentWrapperError> {
    if server.trim().is_empty() {
        return Err(AgentWrapperError::Backend {
            message: "MCP observation requires a server name".into(),
        });
    }
    backend::control::<CodexObservedEvent>(backend, request, Some(server.to_owned())).await
}
