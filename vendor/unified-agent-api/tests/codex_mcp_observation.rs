#![cfg(all(unix, feature = "codex"))]

use agent_api::backends::codex::{
    run_control_with_mcp_observations, CodexBackend, CodexBackendConfig,
};
use agent_api::{AgentWrapperBackend, AgentWrapperEventKind, AgentWrapperRunRequest};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

fn fixture(records: &[Value]) -> (tempfile::TempDir, CodexBackend, AgentWrapperRunRequest) {
    let home = tempfile::tempdir().unwrap();
    let binary = home.path().join("fixture");
    let body = records
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        &binary,
        format!(
            r#"#!/bin/sh
cat >/dev/null
cat <<'JSONL'
{{"type":"thread.started","thread_id":"session"}}
{{"type":"turn.started"}}
{body}
{{"type":"turn.completed","usage":{{"input_tokens":1,"cached_input_tokens":0,"output_tokens":1}}}}
JSONL
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let backend = CodexBackend::new(CodexBackendConfig {
        binary: Some(binary),
        codex_home: Some(home.path().join("codex")),
        ..Default::default()
    });
    let request = AgentWrapperRunRequest {
        prompt: "offline fixture".into(),
        working_dir: Some(home.path().to_owned()),
        timeout: Some(Duration::from_secs(5)),
        ..Default::default()
    };
    (home, backend, request)
}

fn call(id: &str) -> Value {
    json!({"type":"item.completed", "item": {
        "id":id,"type":"mcp_tool_call","server":"private-server","tool":"private-tool",
        "arguments":{"input":"private-argument"},"status":"completed","error":null,
        "result":{"content":[],"structured_content":{"key":"private-result"}}
    }})
}

#[tokio::test]
async fn native_results_stay_paired_and_private_on_exec_and_resume() {
    let mut failed = call("item_2");
    failed["item"]["status"] = json!("failed");
    let mut error = call("item_3");
    error["item"]["error"] = json!({"message":"private-error"});
    let mut rejection = call("item_4");
    rejection["item"]["result"]["isError"] = json!(true);
    let mut malformed = call("item_5");
    malformed["item"]["result"]["is_error"] = json!("false");
    let mut started = call("item_0");
    started["type"] = json!("item.started");
    let mut other = call("item_7");
    other["item"]["server"] = json!("unrelated");
    let (_home, backend, mut request) = fixture(&[
        started,
        call("item_1"),
        failed,
        error,
        rejection,
        malformed,
        call("item_6"),
        other,
    ]);
    for resume in [false, true] {
        if resume {
            request.extensions.insert(
                "agent_api.session.resume.v1".into(),
                json!({"selector":"id","id":"session"}),
            );
        }
        let observed =
            run_control_with_mcp_observations(&backend, "private-server", request.clone())
                .await
                .unwrap();
        let deliveries: Vec<_> = observed.handle.events.collect().await;
        assert!(observed.handle.completion.await.unwrap().status.success());
        assert!(!format!("{deliveries:?}").contains("private-"));
        let mut paired = Vec::new();
        for delivery in &deliveries {
            let event = &delivery.event;
            assert!(!format!("{event:?}").contains("private-"));
            if let Some(call) = &delivery.mcp {
                assert_eq!(event.kind, AgentWrapperEventKind::ToolResult);
                let tool = &event.data.as_ref().unwrap()["tool"];
                assert_eq!(tool["backend_item_id"], call.item_id);
                assert_eq!(tool["turn_id"], call.turn_id);
                assert_eq!(tool["thread_id"], call.thread_id);
                assert_eq!(call.arguments["input"], "private-argument");
                assert_eq!(call.result["structured_content"]["key"], "private-result");
                paired.push(call.item_id.as_str());
            }
        }
        assert_eq!(paired, ["item_1", "item_6"]);
        let normal = backend.run_control(request.clone()).await.unwrap();
        let events: Vec<_> = normal.handle.events.collect().await;
        assert!(normal.handle.completion.await.unwrap().status.success());
        assert_eq!(events.len(), deliveries.len());
        for (event, delivery) in events.iter().zip(deliveries) {
            assert_eq!(event.data, delivery.event.data);
            assert!(!format!("{event:?}").contains("private-"));
        }
    }
}
