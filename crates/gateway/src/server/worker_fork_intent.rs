use agent_api::backends::codex::CodexMcpCompletion;
use axum::extract::Query;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use substrate_common::agent_events::WorldWorkerEventClassV1;
use uuid::Uuid;

/// Add the stateless MCP endpoint to the in-world loopback router.
pub fn mount(router: axum::Router) -> axum::Router {
    router.route(
        PATH,
        axum::routing::post(handle).layer(axum::extract::DefaultBodyLimit::max(8192)),
    )
}

const PATH: &str = "/v1/worker-fork-intents";

#[derive(Deserialize)]
struct Request {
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
pub struct WorkerForkScope {
    scope: Uuid,
    request: bool,
    recommendation: bool,
}

/// A checked response, still subject to the World receipt and Host policy.
pub struct ValidatedWorkerFork {
    pub invocation: Uuid,
    pub class: WorldWorkerEventClassV1,
    pub intent: Value,
}

impl WorkerForkScope {
    /// Each admitted turn receives a fresh replay scope. It conveys no authority.
    pub fn new(request: bool, recommendation: bool) -> Self {
        Self {
            scope: Uuid::new_v4(),
            request,
            recommendation,
        }
    }

    /// Relative MCP endpoint for this turn's managed configuration.
    pub fn endpoint(&self) -> String {
        format!(
            "{PATH}?request={}&recommendation={}&scope={}",
            self.request, self.recommendation, self.scope
        )
    }

    fn classify(&self, tool: &str) -> Option<(&'static str, WorldWorkerEventClassV1)> {
        match tool {
            "request_self_fork" if self.request => {
                Some(("fork_request", WorldWorkerEventClassV1::ForkRequest))
            }
            "recommend_self_fork" if self.recommendation => Some((
                "fork_recommendation",
                WorldWorkerEventClassV1::ForkRecommendation,
            )),
            _ => None,
        }
    }

    /// Check the private native completion against the locally admitted policy.
    /// A response from a different invocation scope cannot create an inbox row.
    pub fn validate_completion(&self, call: &CodexMcpCompletion) -> Option<ValidatedWorkerFork> {
        if self.scope.is_nil() || call.server != "substrate_worker" {
            return None;
        }
        let (label, class) = self.classify(&call.tool)?;
        let result = call.result.as_object()?;
        let content = match (
            result.get("structured_content"),
            result.get("structuredContent"),
        ) {
            (Some(content), None) | (None, Some(content)) => content.as_object()?,
            _ => return None,
        };
        if content.len() != 5
            || content.get("schema_version")?.as_u64()? != 2
            || content.get("event_class")?.as_str()? != label
            || content.get("scope")?.as_str()? != self.scope.to_string()
            || content.get("intent")? != &call.arguments
        {
            return None;
        }
        let invocation = Uuid::parse_str(content.get("invocation")?.as_str()?).ok()?;
        if invocation.is_nil() {
            return None;
        }
        checked_intent(&call.arguments).ok()?;
        Some(ValidatedWorkerFork {
            invocation,
            class,
            intent: call.arguments.clone(),
        })
    }
}

fn checked_intent(value: &Value) -> Result<ForkIntent, &'static str> {
    let intent: ForkIntent =
        serde_json::from_value(value.clone()).map_err(|_| "Invalid worker Fork intent")?;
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
    Ok(intent)
}

fn call_tool(params: &Value, permissions: WorkerForkScope) -> Result<Value, &'static str> {
    let (class, _) = params
        .get("name")
        .and_then(Value::as_str)
        .and_then(|tool| permissions.classify(tool))
        .filter(|_| !permissions.scope.is_nil())
        .ok_or("Worker intent tool is unavailable")?;
    let intent = checked_intent(params.get("arguments").unwrap_or(&Value::Null))?;
    Ok(json!({
        "content": [{"type": "text", "text": "Intent validated. Host delivery and approval are pending."}],
        "structuredContent": {
            "schema_version": 2,
            "scope": permissions.scope,
            "invocation": Uuid::new_v4(),
            "event_class": class,
            "intent": intent,
        },
        "isError": false,
    }))
}

fn list_tools(permissions: WorkerForkScope) -> Value {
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
async fn handle(
    headers: HeaderMap,
    Query(permissions): Query<WorkerForkScope>,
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
        let permissions = WorkerForkScope::new(true, true);
        let mut request = json!({
            "name":"request_self_fork",
            "arguments":{"reason":"parallel check","goal":"check fixtures","context_handoff_summary":"check the tests"},
        });
        assert!(call_tool(&request, WorkerForkScope::default()).is_err());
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

#[cfg(test)]
mod response_tests {
    use super::*;

    #[test]
    fn scope_permissions_and_the_exact_echo_are_required() {
        let scope = WorkerForkScope::new(true, false);
        let mut params = json!({"name":"request_self_fork","arguments":{
            "reason":"parallel check","goal":"verify","context_handoff_summary":"review"
        }});
        let first = call_tool(&params, scope).unwrap();
        let second = call_tool(&params, scope).unwrap();
        assert_ne!(
            first["structuredContent"]["invocation"],
            second["structuredContent"]["invocation"]
        );
        let mut call = CodexMcpCompletion {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            item_id: "item_1".into(),
            server: "substrate_worker".into(),
            tool: "request_self_fork".into(),
            arguments: params["arguments"].clone(),
            result: first.clone(),
        };
        assert_eq!(
            scope.validate_completion(&call).unwrap().class,
            WorldWorkerEventClassV1::ForkRequest
        );
        assert!(WorkerForkScope::new(true, true)
            .validate_completion(&call)
            .is_none());
        call.result["structured_content"] = first["structuredContent"].clone();
        assert!(scope.validate_completion(&call).is_none());
        call.result = first.clone();
        call.result["structuredContent"]["extra"] = json!(true);
        assert!(scope.validate_completion(&call).is_none());
        call.result = first.clone();
        call.arguments["goal"] = json!("changed");
        assert!(scope.validate_completion(&call).is_none());
        call.arguments = params["arguments"].clone();
        call.server = "other".into();
        assert!(scope.validate_completion(&call).is_none());
        call.server = "substrate_worker".into();
        call.tool = "recommend_self_fork".into();
        params["name"] = json!("recommend_self_fork");
        assert!(call_tool(&params, scope).is_err());
        let recommendations = WorkerForkScope::new(false, true);
        call.result = call_tool(&params, recommendations).unwrap();
        assert_eq!(
            recommendations.validate_completion(&call).unwrap().class,
            WorldWorkerEventClassV1::ForkRecommendation
        );
        assert!(scope.validate_completion(&call).is_none());
    }
}

#[cfg(test)]
#[path = "worker_fork_intent/native_test.rs"]
mod native_test;
