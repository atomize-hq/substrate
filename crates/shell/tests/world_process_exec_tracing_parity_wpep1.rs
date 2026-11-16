#![cfg(all(unix, target_os = "linux"))]

mod support;

use serde_json::{json, Value};
use std::fs;
use support::{get_substrate_binary, temp_dir, AgentSocket, ShellEnvFixture, SocketResponse};
use tempfile::Builder;

fn setup_isolated_home() -> ShellEnvFixture {
    let fixture = ShellEnvFixture::new_secure();
    let substrate_home = fixture.home().join(".substrate");
    fs::write(
        substrate_home.join("config.yaml"),
        "world:\n  enabled: true\n  anchor_mode: workspace\n  anchor_path: \"\"\n  caged: false\n\npolicy:\n  mode: observe\n\nsync:\n  auto_sync: false\n  direction: from_world\n  conflict_policy: prefer_host\n  exclude: []\n",
    )
    .expect("write default config");
    fixture
}

fn read_trace(path: &std::path::Path) -> Vec<Value> {
    fs::read_to_string(path)
        .expect("read trace log")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("parse trace line"))
        .collect()
}

fn shell_command_complete(events: &[Value]) -> &Value {
    events
        .iter()
        .find(|event| {
            event.get("component").and_then(Value::as_str) == Some("shell")
                && event.get("event_type").and_then(Value::as_str) == Some("command_complete")
                && event.get("exit_code").is_some()
        })
        .expect("shell command_complete summary")
}

#[test]
fn world_command_complete_defaults_process_event_diagnostics_when_capture_unavailable() {
    let temp = temp_dir("substrate-wpep1-defaults-");
    let fixture = setup_isolated_home();
    let home = fixture.home();
    let trace_path = temp.path().join("trace.jsonl");
    fs::write(&trace_path, "").expect("seed trace log");

    let socket_dir = Builder::new()
        .prefix("wpep1-")
        .tempdir_in("/tmp")
        .expect("create socket tempdir");
    let socket_path = socket_dir.path().join("world.sock");
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::CapabilitiesAndExecute {
            stdout: "ok\n".to_string(),
            stderr: String::new(),
            exit: 0,
            scopes: vec![],
        },
    );

    get_substrate_binary()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .current_dir(temp.path())
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &trace_path)
        .env("SUBSTRATE_OVERRIDE_WORLD", "enabled")
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .arg("-c")
        .arg("printf wpep1-defaults")
        .assert()
        .success();

    assert!(
        socket.execute_request_count() > 0,
        "expected mock World execution"
    );

    let events = read_trace(&home.join(".substrate/trace.jsonl"));
    let complete = shell_command_complete(&events);
    assert_eq!(
        complete
            .get("process_events_status")
            .and_then(Value::as_str),
        Some("unavailable")
    );
    assert_eq!(
        complete
            .get("process_events_reason")
            .and_then(Value::as_str),
        Some("backend_disabled")
    );
    assert!(
        complete.get("process_events_dropped").is_none(),
        "unavailable summary must not report dropped count: {complete:?}"
    );
}

#[test]
fn world_process_events_append_before_command_complete_summary() {
    let temp = temp_dir("substrate-wpep1-persistence-");
    let fixture = setup_isolated_home();
    let home = fixture.home();
    let trace_path = temp.path().join("trace.jsonl");
    fs::write(&trace_path, "").expect("seed trace log");

    let socket_dir = Builder::new()
        .prefix("wpep1-")
        .tempdir_in("/tmp")
        .expect("create socket tempdir");
    let socket_path = socket_dir.path().join("world.sock");
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::CapabilitiesAndExecuteWithProcessEvents {
            stdout: "ok\n".to_string(),
            stderr: String::new(),
            exit: 0,
            scopes: vec![],
            process_events: vec![
                json!({
                    "ts": "2026-04-01T00:00:00Z",
                    "ts_unix_ns": 1_743_465_600_000_000_000u64,
                    "event_type": "world_process_start",
                    "component": "world-service",
                    "session_id": "ses_wpep1",
                    "world_id": "wld_demo",
                    "pid": 101,
                    "ppid": 100,
                    "cwd": "/project",
                    "argv_omitted": true,
                    "parent_span": "spn_demo",
                    "parent_cmd_id": "cmd_demo"
                }),
                json!({
                    "ts": "2026-04-01T00:00:01Z",
                    "ts_unix_ns": 1_743_465_601_000_000_000u64,
                    "event_type": "world_process_exit",
                    "component": "world-service",
                    "session_id": "ses_wpep1",
                    "world_id": "wld_demo",
                    "pid": 101,
                    "ppid": 100,
                    "cwd": "/project",
                    "argv_omitted": true,
                    "parent_span": "spn_demo",
                    "parent_cmd_id": "cmd_demo",
                    "exit_code": 0,
                    "duration_ms": 12
                }),
            ],
            process_events_status: "truncated".to_string(),
            process_events_reason: Some("capture_overflow".to_string()),
            process_events_dropped: Some(2),
        },
    );

    get_substrate_binary()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .current_dir(temp.path())
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &trace_path)
        .env("SUBSTRATE_OVERRIDE_WORLD", "enabled")
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .arg("-c")
        .arg("printf wpep1-persist")
        .assert()
        .success();

    assert!(
        socket.execute_request_count() > 0,
        "expected mock World execution"
    );

    let events = read_trace(&home.join(".substrate/trace.jsonl"));
    let process_start_idx = events
        .iter()
        .position(|event| {
            event.get("event_type").and_then(Value::as_str) == Some("world_process_start")
        })
        .expect("world_process_start event");
    let process_exit_idx = events
        .iter()
        .position(|event| {
            event.get("event_type").and_then(Value::as_str) == Some("world_process_exit")
        })
        .expect("world_process_exit event");
    let complete_idx = events
        .iter()
        .position(|event| {
            event.get("component").and_then(Value::as_str) == Some("shell")
                && event.get("event_type").and_then(Value::as_str) == Some("command_complete")
                && event.get("exit_code").is_some()
        })
        .expect("shell command_complete index");

    assert!(
        process_start_idx < complete_idx && process_exit_idx < complete_idx,
        "process events must be appended before shell command_complete: {events:?}"
    );

    let complete = shell_command_complete(&events);
    assert_eq!(
        complete
            .get("process_events_status")
            .and_then(Value::as_str),
        Some("truncated")
    );
    assert_eq!(
        complete
            .get("process_events_reason")
            .and_then(Value::as_str),
        Some("capture_overflow")
    );
    assert_eq!(
        complete
            .get("process_events_dropped")
            .and_then(Value::as_u64),
        Some(2)
    );
}
