use axum::extract::Query;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub(super) const PATH: &str = "/v1/worker-fork-intents";

#[derive(Deserialize)]
pub(super) struct Request {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ForkIntent {
    reason: String,
    goal: String,
    context_handoff_summary: String,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct ToolPermissions {
    request: bool,
    recommendation: bool,
}

fn call_tool(params: &Value, permissions: ToolPermissions) -> Result<Value, &'static str> {
    let class = match params.get("name").and_then(Value::as_str) {
        Some("request_self_fork") if permissions.request => "fork_request",
        Some("recommend_self_fork") if permissions.recommendation => "fork_recommendation",
        _ => return Err("Worker intent tool is unavailable"),
    };
    let intent: ForkIntent =
        serde_json::from_value(params.get("arguments").cloned().unwrap_or(Value::Null))
            .map_err(|_| "Invalid worker Fork intent")?;
    if [
        &intent.reason,
        &intent.goal,
        &intent.context_handoff_summary,
    ]
    .iter()
    .any(|text| text.trim().is_empty() || text.len() > 1024 || text.chars().any(char::is_control))
    {
        return Err("Worker Fork intent fields must be short, nonempty text");
    }
    Ok(json!({
        "content": [{"type": "text", "text": "Intent submitted for Host policy review."}],
        "structuredContent": {
            "schema_version": 1,
            "event_class": class,
            "intent": intent,
        },
        "isError": false,
    }))
}

fn list_tools(permissions: ToolPermissions) -> Value {
    let text = json!({"type":"string","minLength":1,"maxLength":1024});
    let schema = json!({
        "type": "object",
        "properties": {
            "reason": text,
            "goal": text,
            "context_handoff_summary": text,
        },
        "required": ["reason", "goal", "context_handoff_summary"],
        "additionalProperties": false,
    });
    let mut tools = Vec::new();
    if permissions.request {
        tools.push(json!({"name":"request_self_fork", "description":"Ask the Host to approve a child of this retained worker. The Host decides whether to create a child.", "inputSchema":schema}));
    }
    if permissions.recommendation {
        tools.push(json!({"name":"recommend_self_fork", "description":"Leave a passive recommendation for Host review about a child of this retained worker.", "inputSchema":schema}));
    }
    json!({"tools": tools})
}

/// Stateless submission surface. The admitted native stream supplies every
/// worker and receipt identity. This handler has no access to action authority.
pub(super) async fn handle(
    headers: HeaderMap,
    Query(permissions): Query<ToolPermissions>,
    Json(request): Json<Request>,
) -> Response {
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if request.jsonrpc != "2.0" {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(id) = request.id else {
        return if request.method == "notifications/initialized" {
            StatusCode::ACCEPTED.into_response()
        } else {
            StatusCode::BAD_REQUEST.into_response()
        };
    };
    let result = match request.method.as_str() {
        "initialize" => {
            let version = request
                .params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|version| {
                    matches!(
                        *version,
                        "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                    )
                })
                .unwrap_or("2025-06-18");
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name":"substrate_worker", "version":"1"},
            })
        }
        "ping" => json!({}),
        "tools/list" => list_tools(permissions),
        "tools/call" => match call_tool(&request.params, permissions) {
            Ok(result) => result,
            Err(message) => json!({"content":[{"type":"text","text":message}],"isError":true}),
        },
        _ => {
            return Json(json!({
                "jsonrpc":"2.0", "id": id,
                "error":{"code": -32601, "message": "Method not supported"}
            }))
            .into_response();
        }
    };
    Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_tools_submit_intent_without_target_or_control() {
        let permissions = ToolPermissions {
            request: true,
            recommendation: true,
        };
        let mut request = json!({
            "name":"request_self_fork",
            "arguments":{"reason":"parallel check","goal":"check fixtures","context_handoff_summary":"check the tests"},
        });
        assert!(call_tool(&request, ToolPermissions::default()).is_err());
        assert_eq!(
            call_tool(&request, permissions).unwrap()["structuredContent"]["event_class"],
            "fork_request"
        );
        request["name"] = json!("recommend_self_fork");
        assert_eq!(
            call_tool(&request, permissions).unwrap()["structuredContent"]["event_class"],
            "fork_recommendation"
        );
        request["arguments"]["target_participant_id"] = json!("someone-else");
        assert!(call_tool(&request, permissions).is_err());
        request["arguments"]
            .as_object_mut()
            .unwrap()
            .remove("target_participant_id");
        request["name"] = json!("fork_world_worker");
        assert!(call_tool(&request, permissions).is_err());
    }
}
