//! Offline, opt-in provider contract test. Start with an empty home and
//! environment. Only the loopback fixture supplies model responses.
use super::*;
use crate::adapter_runtime::{GatewayAdapterBackendKind, GatewayAdapterRuntime};
use agent_api::AgentWrapperRunRequest;
use axum::routing::post;
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Duration};

fn sse(item: Value, id: &str) -> String {
    let mut events = vec![json!({"type":"response.created","response":{"id":id,
        "object":"response","status":"in_progress","output":[]}})];
    events.push(json!({"type":"response.output_item.done","output_index":0,"item":item}));
    events.push(json!({"type":"response.completed","response":{"id":id,"object":"response",
        "status":"completed","output":[item],"usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}}}));
    events
        .into_iter()
        .map(|v| format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap()))
        .collect()
}

async fn responses(Json(body): Json<Value>) -> impl IntoResponse {
    let inputs = body["input"].to_string();
    let resumed = inputs.contains("fixture-resume");
    let called = |id: &str| {
        body["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["type"] == "function_call_output" && v["call_id"] == id)
    };
    let (item, id) = if resumed && !called("call_recommend") {
        let (tool, call, id) = if called("call_request") {
            ("recommend_self_fork", "call_recommend", "resp_recommend")
        } else {
            ("request_self_fork", "call_request", "resp_request")
        };
        let arguments = json!({"reason":"parallel review","goal":"private-test-goal","context_handoff_summary":"check fixtures"});
        (
            json!({"type":"function_call","namespace":"mcp__substrate_worker","name":tool,
            "call_id":call,"arguments":arguments.to_string()}),
            id,
        )
    } else {
        let id = if resumed { "resp_done" } else { "resp_initial" };
        (
            json!({"type":"message","id":format!("msg_{id}"),"role":"assistant","status":"completed",
            "content":[{"type":"output_text","text":"fixture complete","annotations":[]}]}),
            id,
        )
    };
    ([(header::CONTENT_TYPE, "text/event-stream")], sse(item, id))
}

#[tokio::test]
#[ignore = "requires the verified 0.156.1 pair and isolated empty environment"]
async fn native_worker_fork_start_and_resume() {
    assert!(
        std::env::vars_os().all(|(name, _)| matches!(
            name.to_str(),
            Some("HOME" | "LANG" | "PATH" | "SUBSTRATE_NATIVE_CODEX_0156_PACKAGE_DIR")
        )),
        "run the test binary with an empty environment and isolated HOME"
    );
    let package =
        PathBuf::from(std::env::var_os("SUBSTRATE_NATIVE_CODEX_0156_PACKAGE_DIR").unwrap());
    let pins = config_projection::Codex0156ReleaseBundleV1::pinned();
    for (name, pin) in [
        ("codex", pins.main),
        ("codex-code-mode-host", pins.code_mode_host),
    ] {
        let mut hasher = Sha256::new();
        std::io::copy(
            &mut fs::File::open(package.join(name)).unwrap(),
            &mut hasher,
        )
        .unwrap();
        assert_eq!(
            format!("{:x}", hasher.finalize()),
            pin.extracted_executable_sha256
        );
    }
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    fs::create_dir(&home).unwrap();
    let scope = WorkerForkScope::new(true, true);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let app = mount(axum::Router::new()).route("/v1/responses", post(responses));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    fs::write(
        home.join("config.toml"),
        format!(
            r#"model = "gpt-6.1-terra"
model_provider = "local-fixture"
check_for_update_on_startup = false
otel.metrics_exporter = "none"
features.plugins = false
cli_auth_credentials_store = "ephemeral"
[model_providers.local-fixture]
name = "local-fixture"
base_url = "{origin}/v1"
wire_api = "responses"
requires_openai_auth = false
supports_websockets = false
[mcp_servers.substrate_worker]
url = "{origin}{}"
"#,
            scope.endpoint()
        ),
    )
    .unwrap();
    let runtime =
        GatewayAdapterRuntime::for_backend(GatewayAdapterBackendKind::Codex, package.join("codex"))
            .unwrap();
    let mut request = AgentWrapperRunRequest {
        working_dir: Some(temp.path().to_owned()),
        timeout: Some(Duration::from_secs(30)),
        prompt: "fixture-initial".into(),
        ..Default::default()
    };
    for key in ["CODEX_HOME", "HOME"] {
        request.env.insert(key.into(), home.display().to_string());
    }
    let mut initial = runtime.run_control(request.clone()).await.unwrap();
    let mut session = None;
    while let Some(ev) = initial.handle.events.next().await {
        if let Some(data) = ev.data {
            if data["schema"] == "agent_api.session.handle.v1" {
                session = Some(data);
            }
        }
    }
    assert!(initial.handle.completion.await.unwrap().status.success());
    let session = session.unwrap();
    let id = session["session"]["id"].as_str().expect("session handle");
    request.prompt = "fixture-resume".into();
    request.extensions.insert(
        "agent_api.session.resume.v1".into(),
        json!({"selector":"id","id":id}),
    );
    let mut control = runtime.run_codex_member_control(request).await.unwrap();
    let mut observed = Vec::new();
    while let Some(ev) = control.handle.events.next().await {
        assert!(!format!("{:?}", ev.event).contains("private-test-goal"));
        if let Some(call) = ev.mcp {
            let tool = &ev.event.data.as_ref().unwrap()["tool"];
            assert_eq!(tool["thread_id"], id);
            assert_eq!(tool["turn_id"], call.turn_id);
            assert_eq!(tool["backend_item_id"], call.item_id);
            assert_eq!(tool["status"], "completed");
            assert_eq!(call.thread_id, id);
            let checked = scope
                .validate_completion(&call)
                .expect("native structured result");
            assert_eq!(checked.intent["goal"], "private-test-goal");
            observed.push(checked.class);
        }
    }
    assert!(control.handle.completion.await.unwrap().status.success());
    server.abort();
    assert_eq!(
        observed,
        [
            WorldWorkerEventClassV1::ForkRequest,
            WorldWorkerEventClassV1::ForkRecommendation
        ]
    );
}
