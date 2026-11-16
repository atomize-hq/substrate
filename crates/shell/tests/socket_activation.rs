#![cfg(all(unix, target_os = "linux"))]

mod support;

use assert_cmd::Command;
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use support::{AgentSocket, ShellEnvFixture, SocketResponse};
use tempfile::{Builder, TempDir};

struct ActivationFixture {
    shell: ShellEnvFixture,
    _socket_dir: TempDir,
    socket_path: PathBuf,
    installed_witness: PathBuf,
}

impl ActivationFixture {
    fn new() -> Self {
        let shell = ShellEnvFixture::new_secure();
        support::ensure_substrate_built();
        let bin = shell.home().join(".substrate/bin");
        fs::create_dir_all(&bin).expect("create installed witness bin");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755))
            .expect("secure installed witness bin");
        let installed_witness = bin.join("substrate");
        std::os::unix::fs::symlink(support::binary_path(), &installed_witness)
            .expect("create installed product witness");
        let socket_dir = Builder::new()
            .prefix("substrate-activation-sock-")
            .tempdir_in("/tmp")
            .expect("failed to create socket tempdir");
        let socket_path = socket_dir.path().join("substrate.sock");
        Self {
            shell,
            _socket_dir: socket_dir,
            socket_path,
            installed_witness,
        }
    }

    fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    fn socket_path_str(&self) -> String {
        self.socket_path().to_string_lossy().into_owned()
    }

    fn base_command(&self) -> Command {
        let mut cmd = Command::new(&self.installed_witness);
        let substrate_home = self.shell.home().join(".substrate");
        cmd.env("HOME", self.shell.home())
            .env("USERPROFILE", self.shell.home())
            .env("SHELL", "/bin/bash")
            .env("TMPDIR", self.shell.home())
            .current_dir(self.shell.home())
            .env("SUBSTRATE_HOME", &substrate_home)
            .env("SUBSTRATE_ROOT", &substrate_home)
            .env("SUBSTRATE_OVERRIDE_WORLD", "enabled")
            .env_remove("SUBSTRATE_NO_SHIMS")
            .env_remove("SUBSTRATE_SHIM_PATH")
            .env_remove("SUBSTRATE_SHIM_ORIGINAL_PATH")
            .env_remove("SUBSTRATE_SHIM_DEPLOY_DIR")
            .env_remove("SHIM_ORIGINAL_PATH")
            .env_remove("PATH_BEFORE_SUBSTRATE_SHIM")
            .env_remove("SUBSTRATE_WORLD_ID")
            .env("SUBSTRATE_WORLD_SOCKET", &self.socket_path)
            .env("SUBSTRATE_WORLD", "enabled")
            .env("SUBSTRATE_WORLD_ENABLED", "1");
        cmd
    }

    fn command_with_mode(&self, mode: &str) -> Command {
        let mut cmd = self.base_command();
        cmd.env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", mode);
        cmd
    }

    fn seed_shims(&self) {
        let shims_dir = self.shell.home().join(".substrate").join("shims");
        fs::create_dir_all(&shims_dir).expect("failed to create shims dir");
        let version_file = shims_dir.join(".version");
        let payload = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "deployed_at": {
                "secs_since_epoch": 1_700_000_000u64,
                "nanos_since_epoch": 0u32
            },
            "commands": ["git", "cargo"]
        });
        fs::write(
            &version_file,
            serde_json::to_string_pretty(&payload).unwrap(),
        )
        .expect("failed to write version file");
        for cmd in ["git", "cargo"] {
            let shim = shims_dir.join(cmd);
            fs::write(&shim, "#!/usr/bin/env bash\nexit 0\n").expect("failed to write shim");
            let mut perms = fs::metadata(&shim).expect("shim metadata").permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&shim, perms).expect("failed to set shim perms");
        }
    }
}

fn socket_field(payload: &Value) -> &Value {
    payload
        .get("host")
        .and_then(|host| host.get("world_socket"))
        .or_else(|| payload.get("world_socket"))
        .or_else(|| payload.get("agent_socket"))
        .expect("socket activation field missing in payload")
}

fn assert_socket_metadata(socket: &Value, expected_path: &Path) {
    let expected = expected_path.to_string_lossy();
    let actual_socket_path = socket
        .get("socket_path")
        .and_then(Value::as_str)
        .or_else(|| socket.get("path").and_then(Value::as_str))
        .expect("socket JSON missing socket_path/path");
    assert_eq!(
        actual_socket_path,
        expected.as_ref(),
        "socket JSON missing expected socket path"
    );
    assert_eq!(
        socket.get("socket_exists").and_then(Value::as_bool),
        Some(true),
        "socket JSON should report socket_exists=true"
    );
}

#[test]
fn world_doctor_reports_socket_activation_in_json() {
    let fixture = ActivationFixture::new();
    let socket_server = AgentSocket::start(fixture.socket_path(), SocketResponse::Capabilities);

    let assert = fixture
        .command_with_mode("socket_activation")
        .arg("world")
        .arg("doctor")
        .arg("--json")
        .assert()
        .success();
    let payload: Value = serde_json::from_slice(&assert.get_output().stdout).expect("doctor json");
    let socket = socket_field(&payload);
    assert_eq!(
        socket.get("mode").and_then(Value::as_str),
        Some("socket_activation"),
        "doctor output missing socket activation mode: {payload:?}"
    );
    assert_socket_metadata(socket, fixture.socket_path());
    assert!(
        socket_server.connection_count() >= 2,
        "doctor must probe and request the world report"
    );
}

#[test]
fn world_doctor_fails_when_socket_activation_unresponsive() {
    let fixture = ActivationFixture::new();
    let socket_server = AgentSocket::start(fixture.socket_path(), SocketResponse::Silent);

    let assert = fixture
        .command_with_mode("socket_activation")
        .arg("world")
        .arg("doctor")
        .arg("--json")
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);
    assert!(
        stderr.contains("socket activation") || stderr.contains("world-service readiness"),
        "expected socket activation error messaging in doctor stderr: {stderr}"
    );
    assert!(
        socket_server.connection_count() >= 1,
        "doctor must probe the unresponsive socket"
    );
}

#[test]
fn shim_status_text_includes_socket_activation_details() {
    let fixture = ActivationFixture::new();
    fixture.seed_shims();
    let socket_server = AgentSocket::start(fixture.socket_path(), SocketResponse::Capabilities);

    let assert = fixture
        .command_with_mode("socket_activation")
        .arg("--shim-status")
        .assert()
        .success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout);
    assert!(
        stdout.contains("World socket: socket activation"),
        "shim status text missing socket activation summary: {stdout}"
    );
    assert!(
        stdout.contains(&fixture.socket_path_str()),
        "shim status text missing socket path: {stdout}"
    );
    let mut probe = UnixStream::connect(fixture.socket_path()).expect("connect to mock");
    probe
        .write_all(b"GET /v1/capabilities HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .expect("probe mock");
    let mut response = String::new();
    probe
        .read_to_string(&mut response)
        .expect("read mock response");
    assert!(response.contains(" 200 "), "mock must answer the probe");
    assert_eq!(
        socket_server.connection_count(),
        1,
        "shim status only reports socket metadata"
    );
}

#[test]
fn shim_status_json_reports_socket_activation_mode() {
    let fixture = ActivationFixture::new();
    fixture.seed_shims();
    let socket_server = AgentSocket::start(fixture.socket_path(), SocketResponse::Capabilities);

    let assert = fixture
        .command_with_mode("socket_activation")
        .arg("--shim-status-json")
        .assert()
        .success();
    let payload: Value =
        serde_json::from_slice(&assert.get_output().stdout).expect("shim status json");
    let socket = socket_field(&payload);
    assert_eq!(
        socket.get("mode").and_then(Value::as_str),
        Some("socket_activation"),
        "shim status JSON missing activation mode"
    );
    assert_socket_metadata(socket, fixture.socket_path());
    let mut probe = UnixStream::connect(fixture.socket_path()).expect("connect to mock");
    probe
        .write_all(b"GET /v1/capabilities HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .expect("probe mock");
    let mut response = String::new();
    probe
        .read_to_string(&mut response)
        .expect("read mock response");
    assert!(response.contains(" 200 "), "mock must answer the probe");
    assert_eq!(
        socket_server.connection_count(),
        1,
        "shim status only reports socket metadata"
    );
}

#[test]
fn shim_status_json_marks_manual_mode_when_socket_absent() {
    let fixture = ActivationFixture::new();
    fixture.seed_shims();
    let assert = fixture
        .command_with_mode("manual")
        .arg("--shim-status-json")
        .assert()
        .success();
    let payload: Value =
        serde_json::from_slice(&assert.get_output().stdout).expect("shim status json");
    let socket = socket_field(&payload);
    assert_eq!(
        socket.get("mode").and_then(Value::as_str),
        Some("manual"),
        "shim status JSON should report manual mode when no socket is present"
    );
    assert_eq!(
        socket.get("socket_exists").and_then(Value::as_bool),
        Some(false)
    );
}

#[test]
fn world_doctor_text_reports_socket_activation_summary() {
    let fixture = ActivationFixture::new();
    let socket_server = AgentSocket::start(fixture.socket_path(), SocketResponse::Capabilities);

    let assert = fixture
        .command_with_mode("socket_activation")
        .arg("world")
        .arg("doctor")
        .assert()
        .success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout);
    assert!(
        stdout.contains("world-service socket: systemd-managed"),
        "doctor text output missing socket activation summary: {stdout}"
    );
    assert!(
        socket_server.connection_count() >= 2,
        "doctor must probe and request the world report"
    );
}
