#![cfg(unix)]

mod support;

use assert_cmd::Command;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use support::{binary_path, ensure_substrate_built, ShellEnvFixture};

struct VerifyFixture {
    shell: ShellEnvFixture,
    fake_socket_path: PathBuf,
    launcher: PathBuf,
}

impl VerifyFixture {
    fn new() -> Self {
        let shell = ShellEnvFixture::new_secure();
        let fake_socket_path = shell.home().join("fake-world.sock");
        let prefix = shell.home().join(".substrate");
        let public_bin = prefix.join("bin");
        let release_bin = prefix.join("versions/fixture/bin");
        fs::create_dir_all(&public_bin).expect("create fixture public bin");
        fs::create_dir_all(&release_bin).expect("create fixture release bin");
        ensure_substrate_built();
        fs::copy(binary_path(), release_bin.join("substrate"))
            .expect("copy fixture release binary");
        let launcher = public_bin.join("substrate");
        symlink("../versions/fixture/bin/substrate", &launcher)
            .expect("link fixture release binary");
        Self {
            shell,
            fake_socket_path,
            launcher,
        }
    }

    fn command(&self) -> Command {
        // Verify invokes doctor through current_exe(), which needs the release witness.
        let mut cmd = Command::new(&self.launcher);
        cmd.current_dir(self.shell.home())
            .env("HOME", self.shell.home())
            .env("USERPROFILE", self.shell.home())
            .arg("world")
            .arg("verify")
            .env("SUBSTRATE_OVERRIDE_WORLD", "disabled")
            .env("SUBSTRATE_WORLD", "enabled")
            .env("SUBSTRATE_WORLD_ENABLED", "1")
            .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
            .env("SUBSTRATE_WORLD_SOCKET", &self.fake_socket_path);
        cmd
    }
}

fn assert_verify_json_schema(payload: &Value) {
    let schema_version = payload
        .get("schema_version")
        .and_then(Value::as_u64)
        .expect("verify json missing schema_version");
    assert_eq!(schema_version, 1, "unexpected schema_version: {payload}");

    payload
        .get("ok")
        .and_then(Value::as_bool)
        .expect("verify json missing ok bool");

    let summary = payload
        .get("summary")
        .expect("verify json missing summary object");
    let total = summary
        .get("total")
        .and_then(Value::as_u64)
        .expect("summary.total missing");
    let passed = summary
        .get("passed")
        .and_then(Value::as_u64)
        .expect("summary.passed missing");
    let failed = summary
        .get("failed")
        .and_then(Value::as_u64)
        .expect("summary.failed missing");
    let skipped = summary
        .get("skipped")
        .and_then(Value::as_u64)
        .expect("summary.skipped missing");
    summary
        .get("exit_code")
        .and_then(Value::as_i64)
        .expect("summary.exit_code missing");

    let checks = payload
        .get("checks")
        .and_then(Value::as_array)
        .expect("verify json missing checks array");
    assert_eq!(
        total as usize,
        checks.len(),
        "summary.total should equal checks length: {payload}"
    );
    assert_eq!(
        (passed + failed + skipped) as usize,
        checks.len(),
        "summary counts should add up to checks length: {payload}"
    );

    let mut ids = Vec::new();
    for check in checks {
        let id = check
            .get("id")
            .and_then(Value::as_str)
            .expect("check missing id string");
        check
            .get("description")
            .and_then(Value::as_str)
            .expect("check missing description string");
        let status = check
            .get("status")
            .and_then(Value::as_str)
            .expect("check missing status string");
        assert!(
            matches!(status, "pass" | "fail" | "skip"),
            "unexpected check status {status:?}: {check}"
        );
        ids.push(id.to_string());
    }

    for expected in [
        "world_backend",
        "read_only_relative_write",
        "read_only_absolute_write",
        "full_isolation_host_isolation",
    ] {
        assert!(
            ids.iter().any(|id| id == expected),
            "verify json missing expected check id {expected:?}: {payload}"
        );
    }
}

#[test]
fn world_verify_help_mentions_json_flag() {
    let fixture = VerifyFixture::new();
    let assert = fixture.command().arg("--help").assert().success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout);
    assert!(
        stdout.contains("--json"),
        "verify help should mention --json: {stdout}"
    );
}

#[test]
fn world_verify_json_is_stable_when_world_backend_unavailable() {
    let fixture = VerifyFixture::new();
    let output = fixture
        .command()
        .arg("--json")
        .output()
        .expect("failed to run substrate world verify --json");

    assert!(
        matches!(output.status.code(), Some(3) | Some(4)),
        "expected dependency-unavailable exit code (3|4) when world backend is missing: status={:?} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let payload: Value = serde_json::from_slice(&output.stdout)
        .expect("world verify --json should write a JSON report even on failure");
    assert_verify_json_schema(&payload);
    assert_eq!(
        payload.get("ok").and_then(Value::as_bool),
        Some(false),
        "verify json ok should be false when world backend is missing: {payload}"
    );

    let checks = payload["checks"]
        .as_array()
        .expect("verify checks should be an array");
    assert!(
        checks
            .iter()
            .any(|check| check["id"] == "world_backend" && check["status"] == "fail"),
        "expected world_backend to be fail when world backend is missing: {payload}"
    );
    assert!(
        checks.iter().all(|check| {
            check["id"] == "world_backend" || check["status"] == "skip"
        }),
        "expected every non-world_backend check to be skipped when world backend is missing: {payload}"
    );
}
