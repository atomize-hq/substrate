use codex::ThreadEvent;
use serde_json::Value;

use crate::{AgentWrapperEvent, AgentWrapperEventKind, AgentWrapperKind};

use super::TOOLS_FACET_SCHEMA;

pub(super) fn map_thread_event(event: &ThreadEvent) -> AgentWrapperEvent {
    match event {
        ThreadEvent::ModelMetadataFallback => status_event(Some(
            ThreadEvent::MODEL_METADATA_FALLBACK_NOTICE.to_string(),
        )),
        ThreadEvent::ThreadStarted(_) => status_event(None),
        ThreadEvent::TurnStarted(_) => status_event(None),
        ThreadEvent::TurnCompleted(_) => status_event(None),
        ThreadEvent::TurnFailed(_) => status_event(Some("turn failed".to_string())),
        ThreadEvent::Error(err) => error_event(err.message.clone()),
        ThreadEvent::ItemStarted(envelope) => map_item_snapshot_event(envelope, ToolPhase::Start),
        ThreadEvent::ItemCompleted(envelope) => {
            map_item_snapshot_event(envelope, ToolPhase::Complete)
        }
        ThreadEvent::ItemDelta(delta) => map_item_delta_event(delta),
        ThreadEvent::ItemFailed(envelope) => map_item_failed_event(envelope),
    }
}

pub(super) fn status_event(message: Option<String>) -> AgentWrapperEvent {
    AgentWrapperEvent {
        agent_kind: AgentWrapperKind("codex".to_string()),
        kind: AgentWrapperEventKind::Status,
        channel: Some("status".to_string()),
        text: None,
        message,
        data: None,
    }
}

pub(super) fn error_event(message: String) -> AgentWrapperEvent {
    AgentWrapperEvent {
        agent_kind: AgentWrapperKind("codex".to_string()),
        kind: AgentWrapperEventKind::Error,
        channel: Some("error".to_string()),
        text: None,
        message: Some(message),
        data: None,
    }
}

#[derive(Copy, Clone, Debug)]
enum ToolPhase {
    Start,
    Delta,
    Complete,
    Fail,
}

#[derive(Copy, Clone, Debug, Default)]
struct ToolBytes {
    stdout: usize,
    stderr: usize,
    diff: usize,
    result: usize,
}

fn is_toolish_item_type(item_type: &str) -> bool {
    matches!(
        item_type,
        "command_execution" | "file_change" | "mcp_tool_call" | "web_search"
    )
}

#[allow(clippy::too_many_arguments)]
fn tools_facet_data(
    backend_item_id: Option<&str>,
    thread_id: Option<&str>,
    turn_id: Option<&str>,
    kind: &str,
    phase: ToolPhase,
    status: &str,
    exit_code: Option<i32>,
    bytes: ToolBytes,
) -> Value {
    let phase = match phase {
        ToolPhase::Start => "start",
        ToolPhase::Delta => "delta",
        ToolPhase::Complete => "complete",
        ToolPhase::Fail => "fail",
    };

    serde_json::json!({
        "schema": TOOLS_FACET_SCHEMA,
        "tool": {
            "backend_item_id": backend_item_id,
            "thread_id": thread_id,
            "turn_id": turn_id,
            "kind": kind,
            "phase": phase,
            "status": status,
            "exit_code": exit_code,
            "bytes": {
                "stdout": bytes.stdout,
                "stderr": bytes.stderr,
                "diff": bytes.diff,
                "result": bytes.result
            },
            "tool_name": null,
            "tool_use_id": null
        }
    })
}

fn tool_result_bytes(value: &Option<Value>) -> usize {
    let Some(value) = value else {
        return 0;
    };
    serde_json::to_vec(value).map(|v| v.len()).unwrap_or(0)
}

// Display metadata is not an authority assertion. These IDs are the exact
// already-normalized SDK values and may have been inherited or generated.
fn world_lane_completed_message_facet_v1(
    envelope: &codex::ItemEnvelope<codex::ItemSnapshot>,
    text: &str,
) -> Value {
    let eligible = serde_json::json!({
        "event_class": "reply",
        "completed_agent_message": {
            "schema_version": 1,
            "kind": "completed_agent_message",
            "id_origin": "sdk_normalized",
            "thread_id": envelope.thread_id,
            "turn_id": envelope.turn_id,
            "item_id": envelope.item.item_id,
            "text": text
        }
    });
    if serde_json::to_vec(&eligible).is_ok_and(|bytes| bytes.len() <= 16_384) {
        eligible
    } else {
        serde_json::json!({
            "event_class": "reply",
            "completed_agent_message": {
                "schema_version": 1,
                "kind": "completed_agent_message_unavailable",
                "reason": "representation_limit"
            }
        })
    }
}

fn native_worker_fork_intent(
    state: &codex::McpToolCallState,
    phase: ToolPhase,
) -> Option<(&'static str, &Value)> {
    if !matches!(phase, ToolPhase::Complete)
        || state.status != codex::ToolCallStatus::Completed
        || state.server_name != "substrate_worker"
    {
        return None;
    }
    let class = match state.tool_name.as_str() {
        "request_self_fork" => "fork_request",
        "recommend_self_fork" => "fork_recommendation",
        _ => return None,
    };
    let result = state.result.as_ref()?;
    if result.get("isError").or_else(|| result.get("is_error")).and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let content = result.get("structuredContent").or_else(|| result.get("structured_content"))?;
    let intent = content.get("intent")?;
    if content.as_object()?.len() != 3
        || content.get("schema_version").and_then(Value::as_u64) != Some(1)
        || content.get("event_class").and_then(Value::as_str) != Some(class)
        || state.arguments.as_ref()? != intent
        || intent.as_object()?.len() != 3
        || !["reason", "goal", "context_handoff_summary"].into_iter().all(|key| {
            intent.get(key).and_then(Value::as_str).is_some_and(|value| {
                !value.trim().is_empty() && value.len() <= 1024 && !value.chars().any(char::is_control)
            })
        })
    {
        return None;
    }
    Some((class, intent))
}

#[cfg(test)]
mod world_lane_completed_message_tests_v1 {
    use super::*;

    #[test]
    fn authenticated_worker_fork_tool_result_carries_only_the_matching_intent() {
        let intent = serde_json::json!({
            "reason": "independent review", "goal": "review tests",
            "context_handoff_summary": "focus on this worker's hypotheses",
        });
        for (tool, label) in [
            ("request_self_fork", "fork_request"),
            ("recommend_self_fork", "fork_recommendation"),
        ] {
            let mut state: codex::McpToolCallState = serde_json::from_value(serde_json::json!({
                "server_name": "substrate_worker",
                "tool_name": tool,
                "status": "completed",
                "arguments": intent,
                "result": {"structured_content": {
                    "schema_version": 1, "event_class": label, "intent": intent,
                }},
            })).unwrap();
            assert_eq!(native_worker_fork_intent(&state, ToolPhase::Complete), Some((label, &intent)));
            assert!(native_worker_fork_intent(&state, ToolPhase::Start).is_none());
            state.arguments.as_mut().unwrap()["goal"] = serde_json::json!("altered");
            assert!(native_worker_fork_intent(&state, ToolPhase::Complete).is_none());
            state.arguments = Some(intent.clone());
            state.server_name = "workspace_mcp".into();
            assert!(native_worker_fork_intent(&state, ToolPhase::Complete).is_none());
        }
    }

    fn world_lane_item(event_type: &str, item_type: &str, text: &str, turn: &str) -> ThreadEvent {
        serde_json::from_value(serde_json::json!({
            "type": event_type,
            "thread_id": "thread-1",
            "turn_id": turn,
            "item_id": "item-1",
            "item_type": item_type,
            "content": {"text": text}
        }))
        .unwrap()
    }

    #[test]
    fn world_lane_completed_message_preserves_empty_and_normalized_ids() {
        for text in ["", "quoted \"text\"\n"] {
            let mapped = map_thread_event(&world_lane_item(
                "item.completed",
                "agent_message",
                text,
                "synthetic-turn-1",
            ));
            assert_eq!(mapped.text.as_deref(), Some(text));
            let data = mapped.data.unwrap();
            assert_eq!(data["event_class"], "reply");
            let facet = &data["completed_agent_message"];
            assert_eq!(facet["id_origin"], "sdk_normalized");
            assert_eq!(facet["turn_id"], "synthetic-turn-1");
            assert_eq!(facet["text"], text);
        }
        for (event_type, item_type) in [
            ("item.started", "agent_message"),
            ("item.completed", "reasoning"),
        ] {
            assert!(
                map_thread_event(&world_lane_item(event_type, item_type, "text", "turn-1"))
                    .data
                    .is_none()
            );
        }
    }

    #[test]
    fn world_lane_oversize_facet_stays_unavailable_after_sdk_split() {
        let text = "x".repeat(65_537);
        let mapped = map_thread_event(&world_lane_item(
            "item.completed",
            "agent_message",
            &text,
            "turn-1",
        ));
        let expected = serde_json::json!({"event_class":"reply", "completed_agent_message": {
            "schema_version":1, "kind":"completed_agent_message_unavailable", "reason":"representation_limit"
        }});
        assert_eq!(mapped.data.as_ref(), Some(&expected));
        let chunks = crate::bounds::enforce_event_bounds(mapped);
        assert_eq!(chunks.len(), 2);
        assert!(chunks
            .iter()
            .all(|chunk| chunk.data.as_ref() == Some(&expected)));
        assert_eq!(
            chunks
                .iter()
                .map(|chunk| chunk.text.as_deref().unwrap())
                .collect::<String>(),
            text
        );
    }

    #[test]
    fn world_lane_facet_bound_counts_outer_envelope_and_escaping() {
        let empty = map_thread_event(&world_lane_item(
            "item.completed",
            "agent_message",
            "",
            "turn-1",
        ));
        let overhead = serde_json::to_vec(empty.data.as_ref().unwrap())
            .unwrap()
            .len();
        let at_limit = "x".repeat(16_384 - overhead);
        let mapped = map_thread_event(&world_lane_item(
            "item.completed",
            "agent_message",
            &at_limit,
            "turn-1",
        ));
        assert_eq!(
            serde_json::to_vec(mapped.data.as_ref().unwrap())
                .unwrap()
                .len(),
            16_384
        );
        assert_eq!(
            mapped.data.as_ref().unwrap()["completed_agent_message"]["text"],
            at_limit
        );
        let too_large = format!("{at_limit}\n");
        let mapped = map_thread_event(&world_lane_item(
            "item.completed",
            "agent_message",
            &too_large,
            "turn-1",
        ));
        assert_eq!(
            mapped.data.unwrap()["completed_agent_message"]["kind"],
            "completed_agent_message_unavailable"
        );
        let oversized_id = "i".repeat(16_384);
        let mapped = map_thread_event(&world_lane_item(
            "item.completed",
            "agent_message",
            "text",
            &oversized_id,
        ));
        assert_eq!(
            mapped.data.unwrap()["completed_agent_message"]["kind"],
            "completed_agent_message_unavailable"
        );
    }
}

fn map_item_snapshot_event(
    envelope: &codex::ItemEnvelope<codex::ItemSnapshot>,
    phase: ToolPhase,
) -> AgentWrapperEvent {
    match &envelope.item.payload {
        codex::ItemPayload::AgentMessage(content) | codex::ItemPayload::Reasoning(content) => {
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: AgentWrapperEventKind::TextOutput,
                channel: Some("assistant".to_string()),
                text: Some(content.text.clone()),
                message: None,
                data: if matches!(phase, ToolPhase::Complete)
                    && matches!(&envelope.item.payload, codex::ItemPayload::AgentMessage(_))
                {
                    Some(world_lane_completed_message_facet_v1(
                        envelope,
                        &content.text,
                    ))
                } else {
                    None
                },
            }
        }
        codex::ItemPayload::CommandExecution(state) => {
            let (status, event_kind) = match phase {
                ToolPhase::Complete => ("completed", AgentWrapperEventKind::ToolResult),
                ToolPhase::Start | ToolPhase::Delta | ToolPhase::Fail => {
                    ("running", AgentWrapperEventKind::ToolCall)
                }
            };
            let bytes = ToolBytes {
                stdout: state.stdout.len(),
                stderr: state.stderr.len(),
                diff: 0,
                result: 0,
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: event_kind,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(envelope.item.item_id.as_str()),
                    Some(envelope.thread_id.as_str()),
                    Some(envelope.turn_id.as_str()),
                    "command_execution",
                    phase,
                    status,
                    state.exit_code,
                    bytes,
                )),
            }
        }
        codex::ItemPayload::FileChange(state) => {
            let (status, event_kind) = match phase {
                ToolPhase::Complete => ("completed", AgentWrapperEventKind::ToolResult),
                ToolPhase::Start | ToolPhase::Delta | ToolPhase::Fail => {
                    ("running", AgentWrapperEventKind::ToolCall)
                }
            };
            let bytes = ToolBytes {
                stdout: state.stdout.len(),
                stderr: state.stderr.len(),
                diff: state.diff.as_ref().map(|s| s.len()).unwrap_or(0),
                result: 0,
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: event_kind,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(envelope.item.item_id.as_str()),
                    Some(envelope.thread_id.as_str()),
                    Some(envelope.turn_id.as_str()),
                    "file_change",
                    phase,
                    status,
                    state.exit_code,
                    bytes,
                )),
            }
        }
        codex::ItemPayload::McpToolCall(state) => {
            let (status, event_kind) = match phase {
                ToolPhase::Complete => ("completed", AgentWrapperEventKind::ToolResult),
                ToolPhase::Start | ToolPhase::Delta | ToolPhase::Fail => {
                    ("running", AgentWrapperEventKind::ToolCall)
                }
            };
            let bytes = ToolBytes {
                stdout: 0,
                stderr: 0,
                diff: 0,
                // Count only MCP tool output (`result`), never `arguments`.
                result: tool_result_bytes(&state.result),
            };
            let mut data = tools_facet_data(
                Some(envelope.item.item_id.as_str()),
                Some(envelope.thread_id.as_str()),
                Some(envelope.turn_id.as_str()),
                "mcp_tool_call",
                phase,
                status,
                None,
                bytes,
            );
            if let Some((class, intent)) = native_worker_fork_intent(state, phase) {
                data["event_class"] = serde_json::json!(class);
                data["thread_id"] = serde_json::json!(&envelope.thread_id);
                data["payload"] = serde_json::json!({"fork_intent": intent});
            }
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: event_kind,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(data),
            }
        }
        codex::ItemPayload::WebSearch(state) => {
            let (status, event_kind) = match phase {
                ToolPhase::Complete => ("completed", AgentWrapperEventKind::ToolResult),
                ToolPhase::Start | ToolPhase::Delta | ToolPhase::Fail => {
                    ("running", AgentWrapperEventKind::ToolCall)
                }
            };
            let bytes = ToolBytes {
                stdout: 0,
                stderr: 0,
                diff: 0,
                // Count only web search output (`results`), never `query`.
                result: tool_result_bytes(&state.results),
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: event_kind,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(envelope.item.item_id.as_str()),
                    Some(envelope.thread_id.as_str()),
                    Some(envelope.turn_id.as_str()),
                    "web_search",
                    phase,
                    status,
                    None,
                    bytes,
                )),
            }
        }
        codex::ItemPayload::TodoList(_) => status_event(None),
        codex::ItemPayload::Error(err) => error_event(err.message.clone()),
    }
}

fn map_item_delta_event(delta: &codex::ItemDelta) -> AgentWrapperEvent {
    match &delta.delta {
        codex::ItemDeltaPayload::AgentMessage(content)
        | codex::ItemDeltaPayload::Reasoning(content) => AgentWrapperEvent {
            agent_kind: AgentWrapperKind("codex".to_string()),
            kind: AgentWrapperEventKind::TextOutput,
            channel: Some("assistant".to_string()),
            text: Some(content.text_delta.clone()),
            message: None,
            data: None,
        },
        codex::ItemDeltaPayload::CommandExecution(state) => {
            let bytes = ToolBytes {
                stdout: state.stdout.len(),
                stderr: state.stderr.len(),
                diff: 0,
                result: 0,
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: AgentWrapperEventKind::ToolCall,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(delta.item_id.as_str()),
                    Some(delta.thread_id.as_str()),
                    Some(delta.turn_id.as_str()),
                    "command_execution",
                    ToolPhase::Delta,
                    "running",
                    state.exit_code,
                    bytes,
                )),
            }
        }
        codex::ItemDeltaPayload::FileChange(state) => {
            let bytes = ToolBytes {
                stdout: state.stdout.len(),
                stderr: state.stderr.len(),
                diff: state.diff.as_ref().map(|s| s.len()).unwrap_or(0),
                result: 0,
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: AgentWrapperEventKind::ToolCall,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(delta.item_id.as_str()),
                    Some(delta.thread_id.as_str()),
                    Some(delta.turn_id.as_str()),
                    "file_change",
                    ToolPhase::Delta,
                    "running",
                    state.exit_code,
                    bytes,
                )),
            }
        }
        codex::ItemDeltaPayload::McpToolCall(state) => {
            let bytes = ToolBytes {
                stdout: 0,
                stderr: 0,
                diff: 0,
                // Count only MCP tool output (`result`), never `arguments`.
                result: tool_result_bytes(&state.result),
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: AgentWrapperEventKind::ToolCall,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(delta.item_id.as_str()),
                    Some(delta.thread_id.as_str()),
                    Some(delta.turn_id.as_str()),
                    "mcp_tool_call",
                    ToolPhase::Delta,
                    "running",
                    None,
                    bytes,
                )),
            }
        }
        codex::ItemDeltaPayload::WebSearch(state) => {
            let bytes = ToolBytes {
                stdout: 0,
                stderr: 0,
                diff: 0,
                // Count only web search output (`results`), never `query`.
                result: tool_result_bytes(&state.results),
            };
            AgentWrapperEvent {
                agent_kind: AgentWrapperKind("codex".to_string()),
                kind: AgentWrapperEventKind::ToolCall,
                channel: Some("tool".to_string()),
                text: None,
                message: None,
                data: Some(tools_facet_data(
                    Some(delta.item_id.as_str()),
                    Some(delta.thread_id.as_str()),
                    Some(delta.turn_id.as_str()),
                    "web_search",
                    ToolPhase::Delta,
                    "running",
                    None,
                    bytes,
                )),
            }
        }
        codex::ItemDeltaPayload::TodoList(_) => status_event(None),
        codex::ItemDeltaPayload::Error(err) => error_event(err.message.clone()),
    }
}

fn map_item_failed_event(envelope: &codex::ItemEnvelope<codex::ItemFailure>) -> AgentWrapperEvent {
    // IMPORTANT: `ItemFailure.extra["item_type"]` is populated from a *top-level* `item_type` field
    // on the `item.failed` JSON object, not from a nested `{ "extra": { ... } }` object.
    let item_type = envelope.item.extra.get("item_type").and_then(Value::as_str);
    let Some(item_type) = item_type else {
        return error_event(envelope.item.error.message.clone());
    };
    if !is_toolish_item_type(item_type) {
        return error_event(envelope.item.error.message.clone());
    }

    AgentWrapperEvent {
        agent_kind: AgentWrapperKind("codex".to_string()),
        kind: AgentWrapperEventKind::ToolResult,
        channel: Some("tool".to_string()),
        text: None,
        message: None,
        data: Some(tools_facet_data(
            Some(envelope.item.item_id.as_str()),
            Some(envelope.thread_id.as_str()),
            Some(envelope.turn_id.as_str()),
            // Failed ToolResult kind is derived from the deterministically-attributable item_type.
            item_type,
            ToolPhase::Fail,
            "failed",
            // Failure attribution is metadata-only: no exit_code, and all byte counts are zero.
            None,
            ToolBytes::default(),
        )),
    }
}
