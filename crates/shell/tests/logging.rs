#![cfg(unix)]

mod support;

use predicates::prelude::*;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use support::get_substrate_binary;
#[cfg(target_os = "linux")]
use support::{AgentSocket, SocketResponse};
#[cfg(target_os = "linux")]
use tempfile::Builder;

fn secure_temp_dir(prefix: &str) -> tempfile::TempDir {
    let safe_parent = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        })
        .expect("secure test fixture requires XDG_RUNTIME_DIR or HOME");
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(safe_parent)
        .expect("allocate secure test fixture")
}

fn setup_isolated_home(temp: &tempfile::TempDir) -> PathBuf {
    let home = temp.path().join("home");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(substrate_home.join("shims")).expect("create shims directory");
    fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
        .expect("secure SUBSTRATE_HOME");
    fs::write(
        substrate_home.join("config.yaml"),
        "world:\n  enabled: true\n  anchor_mode: workspace\n  anchor_path: \"\"\n  caged: true\n\npolicy:\n  mode: observe\n\nsync:\n  auto_sync: false\n  direction: from_world\n  conflict_policy: prefer_host\n  exclude: []\n",
    )
    .expect("write default config");
    fs::set_permissions(
        substrate_home.join("config.yaml"),
        fs::Permissions::from_mode(0o600),
    )
    .expect("secure config");
    home
}

#[test]
fn test_wrap_mode_builtin_command_omits_command_body_in_trace() {
    let temp = secure_temp_dir("substrate-test-builtin-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .env("SUBSTRATE_OVERRIDE_WORLD", "disabled")
        .env("SUBSTRATE_ENABLE_PREEXEC", "1")
        .arg("-c")
        .arg("export TOKEN=secret")
        .assert()
        .success();

    let events: Vec<Value> = fs::read_to_string(&log_file)
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("parse trace line"))
        .collect();

    let builtin_events: Vec<&Value> = events
        .iter()
        .filter(|event| {
            event.get("component").and_then(Value::as_str) == Some("shell")
                && event.get("event_type").and_then(Value::as_str) == Some("builtin_command")
        })
        .collect();

    assert!(
        !builtin_events.is_empty(),
        "expected at least one builtin_command event: {events:?}"
    );
    for builtin in builtin_events {
        assert_eq!(
            builtin.get("mode").and_then(Value::as_str),
            Some("wrap"),
            "wrap-mode builtin_command should be tagged with mode=wrap: {builtin:?}"
        );
        assert_eq!(
            builtin.get("command_omitted").and_then(Value::as_bool),
            Some(true),
            "builtin_command must include command_omitted=true: {builtin:?}"
        );
        assert!(
            builtin.get("command").is_none(),
            "builtin_command must omit command bodies: {builtin:?}"
        );
    }
    assert!(
        !events.iter().any(|event| {
            event.get("event_type").and_then(Value::as_str) == Some("builtin_command_raw")
        }),
        "canonical trace must not emit builtin_command_raw payloads: {events:?}"
    );
}

#[test]
fn test_command_start_finish_json_roundtrip() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .arg("-c")
        .arg("echo test")
        .assert()
        .success();

    let log_content = fs::read_to_string(&log_file).unwrap();
    let lines: Vec<&str> = log_content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();

    let events: Vec<Value> = lines
        .iter()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();

    let shell_starts: Vec<&Value> = events
        .iter()
        .filter(|e| e["event_type"] == "command_start" && e["component"] == "shell")
        .collect();
    let shell_completes: Vec<&Value> = events
        .iter()
        .filter(|e| e["event_type"] == "command_complete" && e["component"] == "shell")
        .collect();

    let (starts, completes, component_label) =
        if !shell_starts.is_empty() && !shell_completes.is_empty() {
            (shell_starts, shell_completes, "shell")
        } else {
            let shim_starts: Vec<&Value> = events
                .iter()
                .filter(|e| {
                    e["event_type"] == "command_start"
                        && e["component"] == "shim"
                        && e["command"] == "echo test"
                })
                .collect();
            let shim_completes: Vec<&Value> = events
                .iter()
                .filter(|e| {
                    e["event_type"] == "command_complete"
                        && e["component"] == "shim"
                        && e["command"] == "echo test"
                })
                .collect();
            (shim_starts, shim_completes, "shim")
        };

    assert_eq!(
        starts.len(),
        1,
        "Expected exactly one command_start event from {component_label}"
    );
    assert_eq!(
        completes.len(),
        1,
        "Expected exactly one command_complete event from {component_label}"
    );

    let start_event = starts[0];
    assert_eq!(start_event["command"], "echo test");
    assert!(start_event["session_id"].is_string());
    assert!(start_event["cmd_id"].is_string());

    let complete_event = completes[0];
    match component_label {
        "shell" => {
            assert_eq!(complete_event["exit_code"], 0);
            assert!(complete_event["duration_ms"].is_number());
        }
        "shim" => {
            assert_eq!(complete_event["exit"], 0);
        }
        _ => unreachable!(),
    }
}

#[test]
fn test_log_directory_creation() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let nested_log = temp.path().join("subdir").join("logs").join("trace.jsonl");
    fs::create_dir(temp.path().join("subdir")).expect("create trusted prefix ancestor");
    fs::set_permissions(
        temp.path().join("subdir"),
        fs::Permissions::from_mode(0o700),
    )
    .expect("secure prefix ancestor");

    assert!(!nested_log.parent().unwrap().exists());

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(nested_log.parent().unwrap())
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &nested_log)
        .arg("-c")
        .arg("true")
        .assert()
        .success();

    assert!(nested_log.exists());
    assert!(fs::read_to_string(&nested_log)
        .unwrap()
        .contains("command_start"));
}

#[test]
fn test_pipe_mode_detection() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .write_stdin("echo piped\n")
        .assert()
        .success()
        .stdout(predicate::str::contains("piped"));

    let log_content = fs::read_to_string(&log_file).unwrap();
    assert!(log_content.contains("\"mode\":\"pipe\""));
}

#[test]
fn test_log_rotation() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    let large_content = "x".repeat(2 * 1024 * 1024);
    fs::write(&log_file, &large_content).unwrap();

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .env("TRACE_LOG_MAX_MB", "1")
        .arg("-c")
        .arg("echo test")
        .assert()
        .success();

    let rotated = log_file.with_extension("jsonl.1");
    assert!(rotated.exists());
    assert_eq!(
        fs::read_to_string(&rotated).unwrap().len(),
        large_content.len()
    );

    let new_content = fs::read_to_string(&log_file).unwrap();
    assert!(
        new_content.len() < 8192,
        "New log file should be much smaller than original. Size: {}",
        new_content.len()
    );
    assert!(new_content.contains("echo test"));
}

#[test]
fn test_pty_field_in_logs() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .arg("-c")
        .arg("echo test")
        .assert()
        .success();

    let log_content = fs::read_to_string(&log_file).unwrap();
    assert!(log_content.contains("\"pty\":false"));
}

#[test]
fn test_process_group_signal_handling() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .arg("-c")
        .arg("sleep 0.1 | cat")
        .assert()
        .success();

    let log_content = fs::read_to_string(&log_file).unwrap();
    assert!(log_content.contains("command_complete"));
}

#[test]
#[cfg(target_os = "linux")]
fn command_logs_include_socket_activation_flag() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");
    let socket_temp = Builder::new()
        .prefix("substrate-activation-")
        .tempdir_in("/tmp")
        .expect("failed to create socket tempdir");
    let socket_path = socket_temp.path().join("activation.sock");
    let _socket = AgentSocket::start(&socket_path, SocketResponse::Capabilities);

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "socket_activation")
        .arg("-c")
        .arg("true")
        .assert()
        .success();

    let log_content = fs::read_to_string(&log_file).unwrap();
    let events: Vec<Value> = log_content
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let start = events
        .iter()
        .find(|event| event["event_type"] == "command_start" && event["component"] == "shell")
        .expect("missing shell command_start event");
    assert_eq!(
        start.get("socket_activation"),
        Some(&Value::Bool(true)),
        "expected socket_activation flag in telemetry event: {start:?}"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn command_logs_mark_manual_mode_without_socket_activation() {
    let temp = secure_temp_dir("substrate-test-");
    let home = setup_isolated_home(&temp);
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .arg("-c")
        .arg("true")
        .assert()
        .success();

    let log_content = fs::read_to_string(&log_file).unwrap();
    let events: Vec<Value> = log_content
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let start = events
        .iter()
        .find(|event| event["event_type"] == "command_start" && event["component"] == "shell")
        .expect("missing shell command_start event");
    assert_eq!(
        start.get("socket_activation"),
        Some(&Value::Bool(false)),
        "manual runs should report socket_activation=false: {start:?}"
    );
}
