#![cfg(unix)]

use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Command;
use substrate_trace::TraceContext;

// Each scenario runs in a child: umask and rotation environment are process-wide.
fn run_with_umask(scenario: &str) {
    let output = Command::new("/bin/sh")
        .args(["-c", "umask 000; exec \"$@\"", "sh"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "permission_scenario", "--nocapture"])
        .env("TRACE_PERMISSION_SCENARIO", scenario)
        .env("TRACE_LOG_MAX_MB", "1")
        .env("TRACE_LOG_KEEP", "2")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "scenario {scenario} failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn product_initial_creation_is_private() {
    run_with_umask("initial");
}
#[test]
fn product_startup_rotation_is_private_and_retains_history() {
    run_with_umask("startup");
}
#[test]
fn product_write_rotation_is_private_and_retains_history() {
    run_with_umask("write");
}
#[test]
fn product_append_preserves_existing_file() {
    run_with_umask("existing");
}
#[test]
fn unbound_explicit_path_retains_default_creation_mode() {
    run_with_umask("unbound");
}

#[test]
fn unbound_rotation_retains_default_creation_mode() {
    run_with_umask("unbound-startup");
    run_with_umask("unbound-write");
}

#[test]
fn permission_scenario() {
    let Ok(scenario) = std::env::var("TRACE_PERMISSION_SCENARIO") else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let prefix = temp.path().join("selected");
    fs::create_dir(&prefix).unwrap();
    let path = prefix.join("trace.jsonl");
    let first = prefix.join("trace.jsonl.1");
    let second = prefix.join("trace.jsonl.2");
    let third = prefix.join("trace.jsonl.3");
    let unbound = scenario.starts_with("unbound");
    let startup = scenario == "startup" || scenario == "unbound-startup";
    let write = scenario == "write" || scenario == "unbound-write";
    let context = if unbound {
        TraceContext::default()
    } else {
        TraceContext::explicit_product(&prefix).unwrap()
    };
    let initial = vec![b'x'; 1024 * 1024];
    if startup || scenario == "existing" {
        fs::write(&path, if startup { &initial[..] } else { b"sentinel\n" }).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
    }
    if startup || write {
        fs::write(&first, b"old-one").unwrap();
        fs::set_permissions(&first, Permissions::from_mode(0o604)).unwrap();
        fs::write(&second, b"old-two").unwrap();
        fs::write(&third, b"outside-retention").unwrap();
    }
    let before = fs::metadata(&path).ok();
    context
        .init_trace(if unbound { Some(path.clone()) } else { None })
        .unwrap();
    if write {
        // The writer is already open; growing its path triggers rotation on the next append.
        fs::write(&path, &initial).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
    }
    context
        .append_to_trace(&serde_json::json!({"event": "new"}))
        .unwrap();
    let active = fs::metadata(&path).unwrap();
    if unbound {
        assert_eq!(active.mode() & 0o777, 0o666);
    } else if scenario == "existing" {
        let before = before.unwrap();
        assert_eq!(active.ino(), before.ino());
        assert_eq!(active.dev(), before.dev());
        assert_eq!(active.mode() & 0o777, 0o640);
        assert_eq!(fs::read(&path).unwrap(), b"sentinel\n{\"event\":\"new\"}\n");
    } else {
        assert_eq!(
            active.mode() & 0o777,
            0o600,
            "active trace mode for {scenario}"
        );
    }
    if startup || write {
        assert_eq!(fs::read(&path).unwrap(), b"{\"event\":\"new\"}\n");
        assert_eq!(fs::read(&first).unwrap(), initial);
        assert_eq!(fs::metadata(&first).unwrap().mode() & 0o777, 0o640);
        assert_eq!(fs::read(&second).unwrap(), b"old-one");
        assert_eq!(fs::metadata(&second).unwrap().mode() & 0o777, 0o604);
        assert_eq!(fs::read(&third).unwrap(), b"outside-retention");
    }
}
