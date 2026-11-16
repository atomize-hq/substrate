#![cfg(unix)]

#[path = "common.rs"]
mod common;

use clap::Parser;
use common::substrate_shell_driver;
use predicates::prelude::*;
#[cfg(not(target_os = "linux"))]
use serde_json::json;
#[cfg(not(target_os = "linux"))]
use serde_json::Value as JsonValue;
use std::fs;
#[cfg(not(target_os = "linux"))]
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
#[cfg(not(target_os = "linux"))]
use std::os::unix::net::UnixStream;
#[cfg(not(target_os = "linux"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_os = "linux"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "linux"))]
use std::thread;
#[cfg(not(target_os = "linux"))]
use std::time::{Duration, Instant};
use substrate_shell::execution::{Cli, SubCommands, WorldAction, WorldGatewayAction};
use tempfile::TempDir;
use transport_api_types::{InstallBootstrapContextCarrierV1, InstallBootstrapContextV1};

#[path = "support/socket.rs"]
#[cfg(not(target_os = "linux"))]
mod socket;

#[cfg(not(target_os = "linux"))]
use socket::{AgentSocket, SocketResponse};

#[cfg(not(target_os = "linux"))]
const SOCKET_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
#[cfg(not(target_os = "linux"))]
const REGRESSION_FLOOR_BACKEND_ID: &str = "cli:codex-host";
#[cfg(not(target_os = "linux"))]
const FIRST_ADDITIONAL_BACKEND_ID: &str = "api:openai";
const WORLD_POLICY_BACKEND_ID: &str = "api:openai-world";
const WORLD_POLICY_API_ENV: &str = "SUBSTRATE_TEST_GATEWAY_API_KEY";
const WORLD_POLICY_API_KEY: &str = "synthetic-policy-test-key";

#[test]
fn world_gateway_missing_context_rejects_before_gateway_selection() {
    let fixture = GatewayAuthFixture::new();
    let forbidden_socket = fixture.workspace_root.join("must-not-connect.sock");
    let listener = UnixListener::bind(&forbidden_socket).expect("bind forbidden gateway socket");
    let output = fixture
        .command()
        .env("SUBSTRATE_WORLD_SOCKET", &forbidden_socket)
        .args(["world", "gateway", "status", "--json"])
        .output()
        .expect("run contextless gateway command");

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("installed-product invocation witness or --install-prefix is required"));
    assert!(!stderr.contains(&forbidden_socket.display().to_string()));
    listener
        .set_nonblocking(true)
        .expect("set forbidden listener nonblocking");
    let err = listener
        .accept()
        .expect_err("contextless invocation must not construct or connect a gateway client");
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
}

#[test]
fn world_gateway_environment_only_context_is_not_authority() {
    let fixture = GatewayAuthFixture::new();
    let uid = unsafe { libc::geteuid() };
    let account_output = std::process::Command::new("id")
        .args(["-nu", &uid.to_string()])
        .output()
        .expect("resolve current Unix account");
    assert!(account_output.status.success());
    let account = String::from_utf8(account_output.stdout)
        .expect("UTF-8 Unix account")
        .trim()
        .to_string();
    let carrier = InstallBootstrapContextCarrierV1::from_context(
        InstallBootstrapContextV1::new_unix(
            fixture
                .substrate_home
                .to_str()
                .expect("UTF-8 selected prefix"),
            &account,
            uid,
        )
        .expect("environment-only context"),
    )
    .expect("environment-only carrier");
    let encoded = carrier.encode().expect("encode carrier");

    let output = fixture
        .command()
        .env("SUBSTRATE_INSTALL_BOOTSTRAP_CONTEXT_V1", &encoded)
        .env(
            "SUBSTRATE_INSTALL_HOST_CONTEXT_COMMITMENT",
            &carrier.host_context_commitment,
        )
        .env("SUBSTRATE_INSTALL_PRIMARY_USER", &account)
        .env("SUBSTRATE_INSTALL_PRIMARY_UID", uid.to_string())
        .args(["world", "gateway", "status", "--json"])
        .output()
        .expect("run environment-only gateway command");

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("installed-product invocation witness or --install-prefix is required"));
    assert!(!stderr.contains(&encoded));
    assert!(!stderr.contains(&account));
}

#[test]
fn world_gateway_malformed_hidden_context_rejects_without_client_contact_or_disclosure() {
    let fixture = GatewayAuthFixture::new();
    let forbidden_socket = fixture
        .workspace_root
        .join("malformed-must-not-connect.sock");
    let listener = UnixListener::bind(&forbidden_socket).expect("bind forbidden gateway socket");
    let malformed = "malformed-gateway-carrier-must-not-leak";
    let output = fixture
        .command()
        .env("SUBSTRATE_WORLD_SOCKET", &forbidden_socket)
        .args([
            "--install-bootstrap-context-v1",
            malformed,
            "world",
            "gateway",
            "status",
            "--json",
        ])
        .output()
        .expect("run malformed gateway carrier command");

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid install bootstrap context"));
    assert!(!stderr.contains(malformed));
    assert!(!stderr.contains(&forbidden_socket.display().to_string()));
    listener
        .set_nonblocking(true)
        .expect("set forbidden listener nonblocking");
    let err = listener
        .accept()
        .expect_err("malformed context must reject before gateway client contact");
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
}

fn short_socket_tempdir(prefix: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in("/tmp")
        .expect("create short socket tempdir")
}

struct GatewayAuthFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
    workspace_root: PathBuf,
}

impl GatewayAuthFixture {
    fn new() -> Self {
        let safe_parent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
            })
            .expect("secure gateway fixture requires XDG_RUNTIME_DIR or HOME");
        let temp = tempfile::Builder::new()
            .prefix("substrate-world-gateway-auth-")
            .tempdir_in(safe_parent)
            .expect("create private gateway fixture");
        let home = temp.path().join("home");
        fs::create_dir_all(&home).expect("create HOME fixture");
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).expect("secure HOME fixture");
        let substrate_home = temp.path().join("substrate-home");
        fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME fixture");
        fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
            .expect("secure SUBSTRATE_HOME fixture");
        let workspace_root = temp.path().join("workspace");
        fs::create_dir_all(&workspace_root).expect("create workspace root");
        Self {
            _temp: temp,
            home,
            substrate_home,
            workspace_root,
        }
    }

    fn command(&self) -> assert_cmd::Command {
        self.command_without_install_prefix()
    }

    fn authenticated_command(&self) -> assert_cmd::Command {
        // Keep workspace discovery inside this private fixture: an ancestor
        // workspace can otherwise override its config, policy, or inventory.
        let control = self.workspace_root.join(".substrate");
        fs::create_dir(&control).expect("create private workspace control directory");
        fs::set_permissions(&control, fs::Permissions::from_mode(0o700))
            .expect("secure private workspace control directory");
        let marker = control.join("workspace.yaml");
        fs::write(&marker, "{}\n").expect("write private workspace marker");
        fs::set_permissions(marker, fs::Permissions::from_mode(0o600))
            .expect("secure private workspace marker");
        let mut cmd = self.command_without_install_prefix();
        cmd.arg("--install-prefix").arg(&self.substrate_home);
        cmd
    }

    fn world_api_policy_status_command(&self) -> assert_cmd::Command {
        self.world_api_status_command(&[WORLD_POLICY_API_ENV])
    }

    fn world_api_status_command(&self, auth_env: &[&str]) -> assert_cmd::Command {
        self.write_global_config(&gateway_config_with_default_backend(
            WORLD_POLICY_BACKEND_ID,
        ));
        let auth_env = auth_env.join(", ");
        self.write_global_agent_inventory(
            "openai.yaml",
            &format!(
                r#"version: 3
id: openai
config:
  enabled: true
  kind: api
  placements:
    world:
      enabled: true
      api:
        base_url: https://gateway-test.invalid/v1
        auth: {{env: [{auth_env}]}}
      capabilities: {{llm: true}}
"#
            ),
        );
        let mut cmd = self.authenticated_command();
        // Status evaluates the backend and tuple before checking world routing.
        // Keep transport disabled even if a policy check lets the request through.
        cmd.env_clear()
            .env("HOME", &self.home)
            .env("TMPDIR", &self.home)
            .args(["--no-world", "world", "gateway", "status"]);
        cmd
    }

    fn command_without_install_prefix(&self) -> assert_cmd::Command {
        let mut cmd = substrate_shell_driver();
        cmd.current_dir(&self.workspace_root)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env_remove("OPENAI_API_KEY")
            .env_remove("OPENAI_ORG_ID")
            .env_remove("ANTHROPIC_API_KEY")
            .env_remove("SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID")
            .env_remove("SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN");
        cmd
    }

    fn write_global_config(&self, contents: &str) {
        let path = self.substrate_home.join("config.yaml");
        fs::write(&path, contents).expect("write config.yaml");
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("secure config.yaml");
    }

    fn write_global_policy(&self, contents: &str) {
        let path = self.substrate_home.join("policy.yaml");
        fs::write(&path, contents).expect("write policy.yaml");
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("secure policy.yaml");
    }

    fn write_codex_auth_state(&self, contents: &str) {
        let auth_dir = self.home.join(".codex");
        fs::create_dir_all(&auth_dir).expect("create .codex auth dir");
        fs::write(auth_dir.join("auth.json"), contents).expect("write auth.json");
    }

    fn write_global_agent_inventory(&self, name: &str, contents: &str) {
        let agents_dir = self.substrate_home.join("agents");
        fs::create_dir_all(&agents_dir).expect("create global agent inventory dir");
        fs::set_permissions(&agents_dir, fs::Permissions::from_mode(0o700))
            .expect("secure agent inventory dir");
        let path = agents_dir.join(name);
        fs::write(&path, contents).expect("write agent inventory file");
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .expect("secure agent inventory file");
    }
}

#[cfg(not(target_os = "linux"))]
struct RecordedGatewayRequestSocket {
    _temp: TempDir,
    socket_path: PathBuf,
    recorded_request: Arc<Mutex<Option<JsonValue>>>,
    handle: Option<thread::JoinHandle<()>>,
}

#[cfg(not(target_os = "linux"))]
impl RecordedGatewayRequestSocket {
    fn start(response: JsonValue) -> Self {
        let temp = short_socket_tempdir("sub-gwr-");
        let socket_path = temp.path().join("agent.sock");
        let listener = UnixListener::bind(&socket_path).expect("bind gateway capture socket");
        let recorded_request = Arc::new(Mutex::new(None));
        let recorded_request_for_thread = recorded_request.clone();

        let handle = thread::spawn(move || {
            listener
                .set_nonblocking(true)
                .expect("set gateway capture nonblocking");
            let deadline = Instant::now() + SOCKET_REQUEST_TIMEOUT;
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(pair) => break pair,
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            Instant::now() < deadline,
                            "timed out waiting for gateway capture request"
                        );
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(err) => panic!("accept gateway capture request: {err}"),
                }
            };
            // Accepted Unix streams can inherit the listener's nonblocking flag on macOS.
            // Switch back to blocking IO so request reads don't fail mid-body with WouldBlock.
            stream
                .set_nonblocking(false)
                .expect("set gateway capture stream blocking");
            let request = read_http_request(&mut stream).expect("read gateway HTTP request");
            let json: JsonValue =
                serde_json::from_slice(&request.body).expect("parse gateway request JSON");
            *recorded_request_for_thread
                .lock()
                .expect("lock recorded gateway request") = Some(json);

            write_http_json_response(&mut stream, &response.to_string())
                .expect("write gateway capture response");
        });

        Self {
            _temp: temp,
            socket_path,
            recorded_request,
            handle: Some(handle),
        }
    }

    fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    fn recorded_request(&mut self) -> JsonValue {
        if let Some(handle) = self.handle.take() {
            handle.join().expect("join gateway capture thread");
        }
        self.recorded_request
            .lock()
            .expect("lock recorded gateway request")
            .clone()
            .expect("gateway request should be recorded")
    }
}

#[cfg(not(target_os = "linux"))]
impl Drop for RecordedGatewayRequestSocket {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(not(target_os = "linux"))]
#[derive(Debug, Clone, PartialEq)]
struct RecordedGatewayLifecycleRequest {
    path: String,
    body: JsonValue,
}

#[cfg(not(target_os = "linux"))]
struct RecordedGatewayLifecycleSocket {
    _temp: TempDir,
    socket_path: PathBuf,
    recorded_requests: Arc<Mutex<Vec<RecordedGatewayLifecycleRequest>>>,
    handle: Option<thread::JoinHandle<()>>,
}

#[cfg(not(target_os = "linux"))]
impl RecordedGatewayLifecycleSocket {
    fn start(
        status: JsonValue,
        sync: JsonValue,
        restart: JsonValue,
        expected_requests: usize,
    ) -> Self {
        let temp = short_socket_tempdir("sub-gwrl-");
        let socket_path = temp.path().join("agent.sock");
        let listener = UnixListener::bind(&socket_path).expect("bind lifecycle capture socket");
        let recorded_requests = Arc::new(Mutex::new(Vec::new()));
        let recorded_requests_for_thread = recorded_requests.clone();

        let handle = thread::spawn(move || {
            listener
                .set_nonblocking(true)
                .expect("set lifecycle capture nonblocking");
            for (accepted, _) in (0..expected_requests).enumerate() {
                let request_deadline = Instant::now() + SOCKET_REQUEST_TIMEOUT;
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(pair) => break pair,
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                Instant::now() < request_deadline,
                                "timed out waiting for lifecycle capture request {}/{}",
                                accepted + 1,
                                expected_requests
                            );
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(err) => panic!("accept lifecycle capture request: {err}"),
                    }
                };
                // Accepted Unix streams can inherit the listener's nonblocking flag on macOS.
                // Switch back to blocking IO so request reads don't fail mid-body with WouldBlock.
                stream
                    .set_nonblocking(false)
                    .expect("set lifecycle capture stream blocking");
                let request = read_http_request(&mut stream).expect("read lifecycle HTTP request");
                let first_line = request.header.lines().next().unwrap_or_default();
                let path = first_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_string();
                let body =
                    serde_json::from_slice(&request.body).expect("parse lifecycle request JSON");
                recorded_requests_for_thread
                    .lock()
                    .expect("lock recorded lifecycle requests")
                    .push(RecordedGatewayLifecycleRequest {
                        path: path.clone(),
                        body,
                    });

                let response = match path.as_str() {
                    "/v1/gateway/status" => &status,
                    "/v1/gateway/sync" => &sync,
                    "/v1/gateway/restart" => &restart,
                    _ => panic!("unexpected lifecycle path: {path}"),
                };
                write_http_json_response(&mut stream, &response.to_string())
                    .expect("write lifecycle capture response");
            }
        });

        Self {
            _temp: temp,
            socket_path,
            recorded_requests,
            handle: Some(handle),
        }
    }

    fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    fn recorded_requests(&mut self) -> Vec<RecordedGatewayLifecycleRequest> {
        if let Some(handle) = self.handle.take() {
            handle.join().expect("join lifecycle capture thread");
        }
        self.recorded_requests
            .lock()
            .expect("lock recorded lifecycle requests")
            .clone()
    }
}

#[cfg(not(target_os = "linux"))]
impl Drop for RecordedGatewayLifecycleSocket {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(not(target_os = "linux"))]
struct HttpRequest {
    header: String,
    body: Vec<u8>,
}

#[cfg(not(target_os = "linux"))]
fn read_http_request(stream: &mut UnixStream) -> std::io::Result<HttpRequest> {
    let mut header_bytes = Vec::new();
    let mut buf = [0u8; 1];
    loop {
        stream.read_exact(&mut buf)?;
        header_bytes.push(buf[0]);
        if header_bytes.ends_with(b"\r\n\r\n") {
            break;
        }
    }

    let header = String::from_utf8_lossy(&header_bytes).into_owned();
    let content_length = header
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        stream.read_exact(&mut body)?;
    }

    Ok(HttpRequest { header, body })
}

#[cfg(not(target_os = "linux"))]
fn write_http_json_response(stream: &mut UnixStream, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
}

fn gateway_config_with_codex_backend() -> &'static str {
    "llm:\n  enabled: true\n  gateway:\n    enabled: true\n  routing:\n    default_backend: cli:codex-host\n"
}

fn gateway_config_with_generic_backend() -> &'static str {
    "llm:\n  enabled: true\n  gateway:\n    enabled: true\n  routing:\n    default_backend: api:openai\n"
}

fn gateway_config_with_gateway_disabled() -> &'static str {
    "llm:\n  enabled: true\n  gateway:\n    enabled: false\n  routing:\n    default_backend: cli:codex-host\n"
}

fn gateway_config_with_empty_backend() -> &'static str {
    "llm:\n  enabled: true\n  gateway:\n    enabled: true\n  routing:\n    default_backend: \"\"\n"
}

fn gateway_config_with_default_backend(default_backend: &str) -> String {
    format!(
        "llm:\n  enabled: true\n  gateway:\n    enabled: true\n  routing:\n    default_backend: {default_backend}\n"
    )
}

#[cfg(not(target_os = "linux"))]
fn assert_gateway_lifecycle_backend(request: &RecordedGatewayLifecycleRequest, backend_id: &str) {
    assert_eq!(
        request.body.pointer("/env/SUBSTRATE_LLM_DEFAULT_BACKEND"),
        Some(&json!(backend_id)),
        "lifecycle request should preserve the selected backend",
    );
}

#[cfg(not(target_os = "linux"))]
fn assert_gateway_lifecycle_no_integrated_auth(request: &RecordedGatewayLifecycleRequest) {
    assert_eq!(
        request.body.pointer("/integrated_auth"),
        None,
        "non-Codex lifecycle requests should not synthesize Codex auth",
    );
}

#[cfg(not(target_os = "linux"))]
fn assert_gateway_lifecycle_cli_codex_auth(
    request: &RecordedGatewayLifecycleRequest,
    account_id: &str,
    access_token: &str,
) {
    assert_eq!(
        request.body.pointer("/integrated_auth/backend_id"),
        Some(&json!(REGRESSION_FLOOR_BACKEND_ID))
    );
    assert_eq!(
        request
            .body
            .pointer("/integrated_auth/cli_codex/account_id"),
        Some(&json!(account_id))
    );
    assert_eq!(
        request
            .body
            .pointer("/integrated_auth/cli_codex/access_token"),
        Some(&json!(access_token))
    );
}

#[cfg(not(target_os = "linux"))]
fn assert_gateway_lifecycle_api_env_auth(request: &RecordedGatewayLifecycleRequest, api_key: &str) {
    assert_eq!(
        request.body.pointer("/integrated_auth/backend_id"),
        Some(&json!(FIRST_ADDITIONAL_BACKEND_ID))
    );
    assert_eq!(
        request
            .body
            .pointer("/integrated_auth/api_env/env/OPENAI_API_KEY"),
        Some(&json!(api_key))
    );
    assert_eq!(
        request.body.pointer("/integrated_auth/cli_codex"),
        None,
        "api backends must not emit the cli_codex auth facet",
    );
}

fn gateway_inventory_for_codex() -> &'static str {
    r#"version: 3
id: codex
config:
  enabled: true
  kind: cli
  protocol: substrate.agent.session
  placements:
    host:
      enabled: true
      cli:
        runtime_family: codex
        binary: codex
        mode: persistent
      capabilities:
        session_start: true
        session_resume: true
        session_fork: true
        session_stop: true
        status_snapshot: true
        event_stream: true
        llm: true
        mcp_client: false
      selection: {harness: codex, provider: test, connection_profile: "global:test", model: test-model}
"#
}

#[cfg(not(target_os = "linux"))]
fn gateway_inventory_for_openai() -> &'static str {
    r#"version: 1
id: openai
config:
  enabled: true
  kind: api
  api:
    base_url: https://api.openai.com/v1
    auth:
      env:
        - OPENAI_API_KEY
  capabilities:
    llm: true
    mcp_client: false
"#
}

fn gateway_inventory_with_id_mismatch() -> &'static str {
    r#"version: 3
id: openai-wrong
config:
  enabled: true
  kind: api
  placements:
    host:
      enabled: true
      api:
        base_url: https://api.openai.com/v1
        auth:
          env:
            - OPENAI_API_KEY
      capabilities:
        llm: true
        mcp_client: false
"#
}

fn gateway_policy_with_codex_host_credentials() -> &'static str {
    r#"id: "gateway-policy"
name: "gateway-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: false
  write:
    enabled: true

llm:
  allowed_backends:
    - "cli:codex-host"

agents:
  host_credentials:
    read:
      allowed_backends:
        - "cli:codex-host"

net_allowed: []
cmd_allowed: []
cmd_denied: []
cmd_isolated: []

require_approval: false
allow_shell_operators: true

limits:
  max_memory_mb: null
  max_cpu_percent: null
  max_runtime_ms: null
  max_egress_bytes: null

metadata: {}
"#
}

fn gateway_policy_with_openai_backend() -> &'static str {
    r#"id: "gateway-policy"
name: "gateway-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: false
  write:
    enabled: true

llm:
  allowed_backends:
    - "api:openai"

net_allowed: []
cmd_allowed: []
cmd_denied: []
cmd_isolated: []

require_approval: false
allow_shell_operators: true

limits:
  max_memory_mb: null
  max_cpu_percent: null
  max_runtime_ms: null
  max_egress_bytes: null

metadata: {}
"#
}

fn gateway_policy_with_openai_env_override() -> &'static str {
    r#"id: "gateway-policy"
name: "gateway-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: false
  write:
    enabled: true

llm:
  allowed_backends:
    - "api:openai"
  secrets:
    env_allowed:
      - "OPENAI_API_KEY"
      - "OPENAI_ORG_ID"

net_allowed: []
cmd_allowed: []
cmd_denied: []
cmd_isolated: []

require_approval: false
allow_shell_operators: true

limits:
  max_memory_mb: null
  max_cpu_percent: null
  max_runtime_ms: null
  max_egress_bytes: null

metadata: {}
"#
}

fn gateway_policy_with_codex_env_override() -> &'static str {
    r#"id: "gateway-policy"
name: "gateway-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: false
  write:
    enabled: true

llm:
  allowed_backends:
    - "cli:codex-host"
  secrets:
    env_allowed:
      - "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID"
      - "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN"

net_allowed: []
cmd_allowed: []
cmd_denied: []
cmd_isolated: []

require_approval: false
allow_shell_operators: true

limits:
  max_memory_mb: null
  max_cpu_percent: null
  max_runtime_ms: null
  max_egress_bytes: null

metadata: {}
"#
}

fn gateway_policy_missing_host_credentials_gate() -> &'static str {
    r#"id: "gateway-policy"
name: "gateway-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: false
  write:
    enabled: true

llm:
  allowed_backends:
    - "cli:codex-host"

net_allowed: []
cmd_allowed: []
cmd_denied: []
cmd_isolated: []

require_approval: false
allow_shell_operators: true

limits:
  max_memory_mb: null
  max_cpu_percent: null
  max_runtime_ms: null
  max_egress_bytes: null

metadata: {}
"#
}

fn yaml_list(items: &[&str], indent: usize) -> String {
    let prefix = " ".repeat(indent);
    if items.is_empty() {
        format!("{prefix}[]\n")
    } else {
        items
            .iter()
            .map(|item| format!("{prefix}- \"{item}\"\n"))
            .collect()
    }
}

fn gateway_policy_with_openai_runtime_constraints(
    allowed_backends: &[&str],
    env_allowed: &[&str],
    routers: &[&str],
    protocols: &[&str],
    providers: &[&str],
    auth_authorities: &[&str],
) -> String {
    let mut policy = format!(
        r#"id: "gateway-policy"
name: "gateway-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: false
  write:
    enabled: true

llm:
  allowed_backends:
{}  constraints:
    routers:
{}    protocols:
{}    providers:
{}    auth_authorities:
{}"#,
        yaml_list(allowed_backends, 4),
        yaml_list(routers, 6),
        yaml_list(protocols, 6),
        yaml_list(providers, 6),
        yaml_list(auth_authorities, 6),
    );
    if !env_allowed.is_empty() {
        policy.push_str("  secrets:\n    env_allowed:\n");
        policy.push_str(&yaml_list(env_allowed, 6));
    }
    policy.push_str(
        r#"
net_allowed: []
cmd_allowed: []
cmd_denied: []
cmd_isolated: []

require_approval: false
allow_shell_operators: true

limits:
  max_memory_mb: null
  max_cpu_percent: null
  max_runtime_ms: null
  max_egress_bytes: null

metadata: {}
"#,
    );
    policy
}

fn parse_world_gateway_status_json() -> Cli {
    Cli::try_parse_from(["substrate", "world", "gateway", "status", "--json"])
        .expect("gateway status --json should parse")
}

#[cfg(not(target_os = "linux"))]
fn assert_gateway_unavailable(args: &[&str], expected_fragment: &str) {
    let mut cmd = substrate_shell_driver();
    cmd.args(args)
        .assert()
        .code(4)
        .stderr(predicate::str::contains(expected_fragment));
}

#[cfg(not(target_os = "linux"))]
fn assert_gateway_unavailable_json(args: &[&str]) {
    let mut cmd = substrate_shell_driver();
    let assert = cmd
        .args(args)
        .assert()
        .code(4)
        .stderr(predicate::str::is_empty());
    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    let parsed: JsonValue =
        serde_json::from_str(stdout.trim()).expect("parse gateway unavailable json");
    assert_eq!(parsed.pointer("/status"), Some(&json!("unavailable")));
    assert_eq!(parsed.pointer("/client_wiring"), None);
}

#[cfg(not(target_os = "linux"))]
fn gateway_socket_fixture() -> (TempDir, AgentSocket, std::path::PathBuf) {
    let temp = short_socket_tempdir("sub-gw-");
    let socket_path = temp.path().join("agent.sock");
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycle {
            status: json!({
                "status": "available",
                "client_wiring": {
                    "openai_base_url": "http://gateway.test/openai",
                    "anthropic_base_url": "http://gateway.test/anthropic"
                }
            }),
            sync: json!({
                "status": "available",
                "client_wiring": {
                    "openai_base_url": "http://gateway.test/openai",
                    "anthropic_base_url": "http://gateway.test/anthropic"
                }
            }),
            restart: json!({
                "status": "available",
                "client_wiring": {
                    "openai_base_url": "http://gateway.test/openai",
                    "anthropic_base_url": "http://gateway.test/anthropic"
                }
            }),
        },
    );

    (temp, socket, socket_path)
}

#[cfg(not(target_os = "linux"))]
fn gateway_socket_fixture_with_status(
    status: JsonValue,
) -> (TempDir, AgentSocket, std::path::PathBuf) {
    let temp = short_socket_tempdir("sub-gwc-");
    let socket_path = temp.path().join("agent.sock");
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycle {
            status: status.clone(),
            sync: status.clone(),
            restart: status,
        },
    );

    (temp, socket, socket_path)
}

#[cfg(not(target_os = "linux"))]
fn gateway_unavailable_socket_fixture() -> (TempDir, AgentSocket, std::path::PathBuf) {
    let temp = short_socket_tempdir("sub-gwu-");
    let socket_path = temp.path().join("agent.sock");
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycle {
            status: json!({
                "status": "unavailable"
            }),
            sync: json!({
                "status": "unavailable"
            }),
            restart: json!({
                "status": "unavailable"
            }),
        },
    );

    (temp, socket, socket_path)
}

#[cfg(not(target_os = "linux"))]
fn stale_gateway_socket_path() -> (TempDir, std::path::PathBuf) {
    let temp = short_socket_tempdir("sub-gws-");
    let socket_path = temp.path().join("agent.sock");
    let listener = UnixListener::bind(&socket_path).expect("bind stale gateway socket");
    drop(listener);
    (temp, socket_path)
}

#[test]
fn world_gateway_status_accepts_json_leaf() {
    let cli = parse_world_gateway_status_json();

    match cli.sub {
        Some(SubCommands::World(world)) => match world.action {
            WorldAction::Gateway(gateway) => match gateway.action {
                WorldGatewayAction::Status(args) => {
                    assert!(args.json, "status --json leaf should set the json flag");
                }
                _ => panic!("expected world gateway status action"),
            },
            _ => panic!("expected world gateway command family"),
        },
        _ => panic!("expected world subcommand"),
    }
}

#[test]
fn world_gateway_rejects_archived_command_ordering() {
    for args in [
        ["substrate", "world", "status", "gateway"],
        ["substrate", "world", "sync", "gateway"],
        ["substrate", "world", "restart", "gateway"],
    ] {
        assert!(
            Cli::try_parse_from(args).is_err(),
            "archived ordering should not parse: {args:?}"
        );
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_absent_state_is_explicit_for_status_sync_and_restart() {
    assert_gateway_unavailable(
        &["world", "gateway", "status"],
        "substrate world gateway status: unavailable (required gateway/world component unavailable)",
    );
    assert_gateway_unavailable_json(&["world", "gateway", "status", "--json"]);
    assert_gateway_unavailable(
        &["world", "gateway", "sync"],
        "substrate world gateway sync: unavailable (required gateway/world component unavailable)",
    );
    assert_gateway_unavailable(
        &["world", "gateway", "restart"],
        "substrate world gateway restart: unavailable (required gateway/world component unavailable)",
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_json_uses_typed_runtime_contract() {
    let (_temp, _socket, socket_path) = gateway_socket_fixture();
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("\"status\":\"available\""))
        .stdout(predicate::str::contains(
            "\"client_wiring\":{\"openai_base_url\":\"http://gateway.test/openai\",\"anthropic_base_url\":\"http://gateway.test/anthropic\"}",
        ))
        .stdout(predicate::str::contains(
            "\"identity_tuple\":{\"client\":\"human\",\"router\":\"substrate_gateway\",\"protocol\":\"openai.responses\",\"provider\":\"openai\"}",
        ))
        .stdout(predicate::str::contains(
            "\"placement_posture\":{\"execution\":\"in_world\"}",
        ))
        .stderr(predicate::str::is_empty());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_json_publishes_tuple_and_posture_as_top_level_siblings() {
    let (_temp, _socket, socket_path) = gateway_socket_fixture_with_status(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        },
        "identity_tuple": {
            "client": "codex",
            "router": "substrate_gateway",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "protocol": "openai.responses"
        },
        "placement_posture": {
            "execution": "in_world"
        }
    }));
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    let assert = cmd
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stderr(predicate::str::is_empty());

    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    let parsed: JsonValue = serde_json::from_str(stdout.trim()).expect("parse gateway status json");

    assert_eq!(parsed.pointer("/status"), Some(&json!("available")));
    assert_eq!(
        parsed.pointer("/identity_tuple/client"),
        Some(&json!("codex"))
    );
    assert_eq!(
        parsed.pointer("/identity_tuple/router"),
        Some(&json!("substrate_gateway"))
    );
    assert_eq!(
        parsed.pointer("/placement_posture/execution"),
        Some(&json!("in_world"))
    );
    assert!(
        parsed.pointer("/client_wiring/identity_tuple").is_none(),
        "identity tuple must stay top-level, not nested under client_wiring: {parsed}"
    );
    assert!(
        parsed.pointer("/client_wiring/placement_posture").is_none(),
        "placement posture must stay top-level, not nested under client_wiring: {parsed}"
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_allow_path_omits_deny_only_policy_detail_fields() {
    let (_temp, _socket, socket_path) = gateway_socket_fixture_with_status(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        },
        "identity_tuple": {
            "client": "codex",
            "router": "substrate_gateway",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "protocol": "openai.responses"
        },
        "placement_posture": {
            "execution": "in_world"
        }
    }));
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    let assert = cmd
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stderr(predicate::str::is_empty());

    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    let parsed: JsonValue = serde_json::from_str(stdout.trim()).expect("parse gateway status json");

    assert_eq!(parsed.pointer("/status"), Some(&json!("available")));
    assert_eq!(
        parsed.pointer("/identity_tuple/router"),
        Some(&json!("substrate_gateway"))
    );
    assert_eq!(
        parsed.pointer("/placement_posture/execution"),
        Some(&json!("in_world"))
    );
    for deny_only_pointer in ["/tuple_policy", "/denied_by", "/detail", "/policy_decision"] {
        assert!(
            parsed.pointer(deny_only_pointer).is_none(),
            "allow-path status output must omit deny-only field `{deny_only_pointer}`: {parsed}"
        );
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_json_preserves_unavailable_shape_from_runtime() {
    let (_temp, _socket, socket_path) = gateway_unavailable_socket_fixture();
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(4)
        .stdout(predicate::str::contains("\"status\":\"unavailable\""))
        .stdout(predicate::str::contains(
            "\"identity_tuple\":{\"client\":\"human\",\"router\":\"substrate_gateway\",\"protocol\":\"openai.responses\",\"provider\":\"openai\"}",
        ))
        .stdout(predicate::str::contains(
            "\"placement_posture\":{\"execution\":\"in_world\"}",
        ))
        .stderr(predicate::str::is_empty());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_json_keeps_tuple_metadata_when_runtime_is_unavailable() {
    let (_temp, _socket, socket_path) = gateway_socket_fixture_with_status(json!({
        "status": "unavailable",
        "identity_tuple": {
            "client": "codex",
            "router": "substrate_gateway",
            "protocol": "openai.responses"
        },
        "placement_posture": {
            "execution": "in_world"
        }
    }));
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    let assert = cmd
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(4)
        .stderr(predicate::str::is_empty());

    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    let parsed: JsonValue = serde_json::from_str(stdout.trim()).expect("parse gateway status json");

    assert_eq!(parsed.pointer("/status"), Some(&json!("unavailable")));
    assert_eq!(parsed.pointer("/client_wiring"), None);
    assert_eq!(
        parsed.pointer("/identity_tuple/client"),
        Some(&json!("codex"))
    );
    assert_eq!(
        parsed.pointer("/placement_posture/execution"),
        Some(&json!("in_world"))
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_human_output_uses_contract_label_order() {
    let (_temp, _socket, socket_path) = gateway_socket_fixture_with_status(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        },
        "identity_tuple": {
            "client": "codex",
            "router": "substrate_gateway",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "protocol": "openai.responses"
        },
        "placement_posture": {
            "execution": "in_world",
            "host_to_world_bridge": true
        }
    }));
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    let assert = cmd
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(0)
        .stderr(predicate::str::is_empty());

    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    let ordered_lines = [
        "originating client: codex",
        "routing authority: substrate_gateway",
        "fulfillment provider: openai",
        "auth authority: codex_subscription",
        "protocol: openai.responses",
        "deployment posture: in_world",
        "bridge transport: host_to_world_bridge",
    ];
    let mut cursor = 0usize;
    for line in ordered_lines {
        let relative = stdout[cursor..]
            .find(line)
            .unwrap_or_else(|| panic!("missing ordered status line `{line}` in stdout: {stdout}"));
        cursor += relative + line.len();
    }
    assert!(
        !stdout.contains("backend:"),
        "human-readable status must not rename routing authority to backend: {stdout}"
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_human_output_omits_missing_optional_fields_without_placeholders() {
    let (_temp, _socket, socket_path) = gateway_socket_fixture_with_status(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        },
        "identity_tuple": {
            "client": "codex",
            "router": "substrate_gateway",
            "protocol": "openai.responses"
        },
        "placement_posture": {
            "execution": "host_only"
        }
    }));
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    let assert = cmd
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(0)
        .stderr(predicate::str::is_empty());

    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    for expected in [
        "originating client: codex",
        "routing authority: substrate_gateway",
        "protocol: openai.responses",
        "deployment posture: host_only",
    ] {
        assert!(
            stdout.contains(expected),
            "missing expected status line `{expected}` in stdout: {stdout}"
        );
    }
    for unexpected in [
        "fulfillment provider:",
        "auth authority:",
        "bridge transport:",
        "unknown",
        "n/a",
        "host gateway",
        "backend:",
    ] {
        assert!(
            !stdout.contains(unexpected),
            "stdout must omit placeholder or renamed fields `{unexpected}`: {stdout}"
        );
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_disabled_state_skips_typed_runtime_bootstrap() {
    let (_temp, socket, socket_path) = gateway_socket_fixture();
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config("world:\n  enabled: false\nllm:\n  enabled: true\n  gateway: {enabled: true, mode: in_world}\n  routing: {default_backend: 'cli:codex-host'}\n");
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    fixture.write_global_policy(
        r#"id: gateway-policy
llm:
  allowed_backends: [cli:codex-host]
  secrets:
    env_allowed: [SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN, SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID]
agents:
  host_credentials:
    read:
      allowed_backends: []
net_allowed: []
"#,
    );

    let mut cmd = fixture.authenticated_command();
    let assert = cmd
        .env_clear()
        .env("HOME", &fixture.home)
        .env("TMPDIR", &fixture.home)
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
            "synthetic-disabled-token",
        )
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
            "synthetic-disabled-account",
        )
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["--no-world", "world", "gateway", "status", "--json"])
        .assert()
        .code(4)
        .stderr(predicate::str::is_empty());

    let stdout =
        String::from_utf8(assert.get_output().stdout.clone()).expect("gateway status stdout utf8");
    let parsed: JsonValue = serde_json::from_str(stdout.trim()).expect("parse gateway status json");

    assert_eq!(parsed.pointer("/status"), Some(&json!("unavailable")));
    assert_eq!(parsed.pointer("/client_wiring"), None);
    assert_eq!(
        parsed.pointer("/identity_tuple/router"),
        Some(&json!("substrate_gateway"))
    );
    assert_eq!(
        parsed.pointer("/identity_tuple/provider"),
        Some(&json!("openai"))
    );
    assert_eq!(
        parsed.pointer("/identity_tuple/auth_authority"),
        Some(&json!("codex_subscription"))
    );
    assert_eq!(
        parsed.pointer("/placement_posture/execution"),
        Some(&json!("in_world"))
    );
    assert_eq!(
        socket.connection_count(),
        0,
        "disabled state must not connect the legacy fixture listener",
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_missing_socket_is_classified_as_absent_state() {
    let temp = short_socket_tempdir("sub-gwm-");
    let missing_socket_path = temp.path().join("missing.sock");
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &missing_socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(4)
        .stderr(predicate::str::contains(
            "substrate world gateway status: unavailable (required gateway/world component unavailable)",
        ));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_connection_refused_is_classified_as_transient_runtime_failure() {
    let (_temp, socket_path) = stale_gateway_socket_path();
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains(
            "substrate world gateway status: transient runtime failure",
        ));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_http_failures_bubble_as_errors() {
    let temp = short_socket_tempdir("sub-gwe-");
    let socket_path = temp.path().join("agent.sock");
    let _socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycleHttpError {
            status: 500,
            body: "{\"error\":\"internal\"}".to_string(),
        },
    );
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("substrate world gateway:"));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_invalid_integration_uses_exit_code_2() {
    let temp = short_socket_tempdir("sub-gwi-");
    let socket_path = temp.path().join("agent.sock");
    let _socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycleHttpError {
            status: 500,
            body: "{\"error\":\"internal: gateway_invalid_integration: unsupported integrated backend\"}".to_string(),
        },
    );
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "sync"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "substrate world gateway sync: invalid integration",
        ));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_transient_runtime_failures_use_exit_code_3() {
    let temp = short_socket_tempdir("sub-gwt-");
    let socket_path = temp.path().join("agent.sock");
    let _socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycleHttpError {
            status: 500,
            body: "{\"error\":\"internal: gateway_transient_failure: gateway did not become ready before timeout\"}".to_string(),
        },
    );
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "restart"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains(
            "substrate world gateway restart: transient runtime failure",
        ));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_policy_failures_use_exit_code_5() {
    let temp = short_socket_tempdir("sub-gwp-");
    let socket_path = temp.path().join("agent.sock");
    let _socket = AgentSocket::start(
        &socket_path,
        SocketResponse::GatewayLifecycleHttpError {
            status: 500,
            body: "{\"error\":\"internal: gateway_policy_blocked: gateway lifecycle is disabled by effective config\"}".to_string(),
        },
    );
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ));
}

#[test]
fn world_gateway_missing_inventory_uses_exit_code_2_before_socket_dispatch() {
    let temp = short_socket_tempdir("sub-gwmiss-");
    let missing_socket_path = temp.path().join("missing.sock");
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());

    let mut cmd = fixture.authenticated_command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &missing_socket_path)
        .args(["world", "gateway", "status"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "substrate world gateway status: invalid integration",
        ));
}

#[test]
fn world_gateway_inventory_filename_id_mismatch_uses_exit_code_2() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_with_id_mismatch());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut cmd = fixture.authenticated_command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .args(["world", "gateway", "status"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "substrate world gateway status: invalid integration",
        ));
}

#[test]
fn world_gateway_allowlist_denial_uses_exit_code_5() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(gateway_policy_with_codex_host_credentials());

    fixture
        .world_api_policy_status_command()
        .env(WORLD_POLICY_API_ENV, WORLD_POLICY_API_KEY)
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ))
        .stderr(predicate::str::contains(
            "api:openai-world is not allowlisted by effective policy llm.allowed_backends",
        ));
}

#[test]
fn world_gateway_backend_allowlist_denial_happens_before_tuple_narrowing() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(&gateway_policy_with_openai_runtime_constraints(
        &["cli:codex-host"],
        &[],
        &["direct_provider_path"],
        &["anthropic.messages"],
        &["anthropic"],
        &["anthropic_api_key"],
    ));

    fixture
        .world_api_policy_status_command()
        .env(WORLD_POLICY_API_ENV, WORLD_POLICY_API_KEY)
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "api:openai-world is not allowlisted by effective policy llm.allowed_backends",
        ))
        .stderr(predicate::str::contains("llm.constraints.routers").not())
        .stderr(predicate::str::contains("llm.constraints.protocols").not())
        .stderr(predicate::str::contains("llm.constraints.providers").not())
        .stderr(predicate::str::contains("llm.constraints.auth_authorities").not())
        .stderr(predicate::str::contains("required gateway/world component unavailable").not());
}

#[test]
fn world_gateway_tuple_narrowing_denies_router_before_deeper_axes() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(&gateway_policy_with_openai_runtime_constraints(
        &[WORLD_POLICY_BACKEND_ID],
        &[],
        &["direct_provider_path"],
        &["anthropic.messages"],
        &["anthropic"],
        &["anthropic_api_key"],
    ));

    fixture
        .world_api_policy_status_command()
        .env(WORLD_POLICY_API_ENV, WORLD_POLICY_API_KEY)
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "effective gateway routing authority 'substrate_gateway' is not allowlisted by llm.constraints.routers",
        ))
        .stderr(predicate::str::contains("llm.constraints.protocols").not())
        .stderr(predicate::str::contains("llm.constraints.providers").not())
        .stderr(predicate::str::contains("llm.constraints.auth_authorities").not())
        .stderr(predicate::str::contains(
            "required gateway/world component unavailable",
        )
        .not());
}

#[test]
fn world_gateway_tuple_narrowing_denies_protocol_before_provider_and_auth() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(&gateway_policy_with_openai_runtime_constraints(
        &[WORLD_POLICY_BACKEND_ID],
        &[],
        &["substrate_gateway"],
        &["anthropic.messages"],
        &["anthropic"],
        &["anthropic_api_key"],
    ));

    fixture
        .world_api_policy_status_command()
        .env(WORLD_POLICY_API_ENV, WORLD_POLICY_API_KEY)
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "effective gateway protocol 'openai.responses' is not allowlisted by llm.constraints.protocols",
        ))
        .stderr(predicate::str::contains("llm.constraints.providers").not())
        .stderr(predicate::str::contains("llm.constraints.auth_authorities").not())
        .stderr(predicate::str::contains(
            "required gateway/world component unavailable",
        )
        .not());
}

#[test]
fn world_gateway_tuple_narrowing_denies_provider_before_auth() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(&gateway_policy_with_openai_runtime_constraints(
        &[WORLD_POLICY_BACKEND_ID],
        &[],
        &["substrate_gateway"],
        &["openai.responses"],
        &["anthropic"],
        &["anthropic_api_key"],
    ));

    fixture
        .world_api_policy_status_command()
        .env(WORLD_POLICY_API_ENV, WORLD_POLICY_API_KEY)
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ))
        .stderr(predicate::str::contains(
            "effective gateway provider 'openai' is not allowlisted by llm.constraints.providers",
        ))
        .stderr(predicate::str::contains("llm.constraints.auth_authorities").not())
        .stderr(predicate::str::contains("required gateway/world component unavailable").not());
}

#[test]
fn world_gateway_tuple_narrowing_denies_unresolved_auth_authority() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(&gateway_policy_with_openai_runtime_constraints(
        &[WORLD_POLICY_BACKEND_ID],
        &[],
        &["substrate_gateway"],
        &["openai.responses"],
        &["openai"],
        &["openai_api_key"],
    ));

    fixture
        .world_api_policy_status_command()
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "effective gateway auth authority is unresolved while llm.constraints.auth_authorities is constrained",
        ))
        .stderr(predicate::str::contains(
            "required gateway/world component unavailable",
        )
        .not());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_sync_builds_integrated_auth_payload_from_host_auth_file() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_codex_backend());
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    fixture.write_global_policy(gateway_policy_with_codex_host_credentials());
    fixture.write_codex_auth_state(
        r#"{
  "account_id": "acct_file_explicit",
  "access_token": "token-from-file"
}"#,
    );

    let mut socket = RecordedGatewayRequestSocket::start(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        }
    }));

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .args(["world", "gateway", "sync"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "substrate world gateway sync: available",
        ));

    let request = socket.recorded_request();
    assert_eq!(
        request.pointer("/integrated_auth/backend_id"),
        Some(&json!("cli:codex-host"))
    );
    assert_eq!(
        request.pointer("/integrated_auth/cli_codex/account_id"),
        Some(&json!("acct_file_explicit"))
    );
    assert_eq!(
        request.pointer("/integrated_auth/cli_codex/access_token"),
        Some(&json!("token-from-file"))
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_builds_integrated_auth_payload_from_allowed_env_override() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_codex_backend());
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    fixture.write_global_policy(gateway_policy_with_codex_env_override());

    let mut socket = RecordedGatewayRequestSocket::start(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        }
    }));

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
            "acct_env_explicit",
        )
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
            "token-from-env",
        )
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("\"status\":\"available\""));

    let request = socket.recorded_request();
    assert_eq!(
        request.pointer("/integrated_auth/backend_id"),
        Some(&json!("cli:codex-host"))
    );
    assert_eq!(
        request.pointer("/integrated_auth/cli_codex/account_id"),
        Some(&json!("acct_env_explicit"))
    );
    assert_eq!(
        request.pointer("/integrated_auth/cli_codex/access_token"),
        Some(&json!("token-from-env"))
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_prefers_allowed_env_auth_over_host_auth_file() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_codex_backend());
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    fixture.write_global_policy(gateway_policy_with_codex_env_override());
    fixture.write_codex_auth_state(
        r#"{
  "account_id": "acct_file_explicit",
  "access_token": "token-from-file"
}"#,
    );

    let mut socket = RecordedGatewayRequestSocket::start(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        }
    }));

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
            "acct_env_explicit",
        )
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
            "token-from-env",
        )
        .args(["world", "gateway", "status"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "substrate world gateway status: available",
        ));

    let request = socket.recorded_request();
    assert_eq!(
        request.pointer("/integrated_auth/backend_id"),
        Some(&json!("cli:codex-host"))
    );
    assert_eq!(
        request.pointer("/integrated_auth/cli_codex/account_id"),
        Some(&json!("acct_env_explicit"))
    );
    assert_eq!(
        request.pointer("/integrated_auth/cli_codex/access_token"),
        Some(&json!("token-from-env"))
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_status_normalizes_originating_client_with_shared_helper() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let mut socket = RecordedGatewayRequestSocket::start(json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        }
    }));

    let mut cmd = fixture.command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .env("SUBSTRATE_AGENT_ID", "codex-host")
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("\"status\":\"available\""));

    let request = socket.recorded_request();
    assert_eq!(
        request.pointer("/identity_tuple/client"),
        Some(&json!("codex_host"))
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_lifecycle_requests_preserve_selected_backend_without_codex_fallback() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_backend());

    let available = json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        }
    });
    let mut socket =
        RecordedGatewayLifecycleSocket::start(available.clone(), available.clone(), available, 3);

    let mut status = fixture.command();
    status
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("\"status\":\"available\""));

    let mut sync = fixture.command();
    sync.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .args(["world", "gateway", "sync"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "substrate world gateway sync: available",
        ));

    let mut restart = fixture.command();
    restart
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .args(["world", "gateway", "restart"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "substrate world gateway restart: available",
        ));

    let requests = socket.recorded_requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].path, "/v1/gateway/status");
    assert_eq!(requests[1].path, "/v1/gateway/sync");
    assert_eq!(requests[2].path, "/v1/gateway/restart");

    for request in requests {
        assert_gateway_lifecycle_backend(&request, FIRST_ADDITIONAL_BACKEND_ID);
        assert_gateway_lifecycle_no_integrated_auth(&request);
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_lifecycle_requests_emit_api_env_auth_when_allowed() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_generic_backend());
    fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
    fixture.write_global_policy(gateway_policy_with_openai_env_override());

    let available = json!({
        "status": "available",
        "client_wiring": {
            "openai_base_url": "http://gateway.test/openai",
            "anthropic_base_url": "http://gateway.test/anthropic"
        }
    });
    let mut socket =
        RecordedGatewayLifecycleSocket::start(available.clone(), available.clone(), available, 3);

    let mut status = fixture.command();
    status
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .env("OPENAI_API_KEY", "sk-openai-proof")
        .args(["world", "gateway", "status", "--json"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("\"status\":\"available\""));

    let mut sync = fixture.command();
    sync.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .env("OPENAI_API_KEY", "sk-openai-proof")
        .args(["world", "gateway", "sync"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "substrate world gateway sync: available",
        ));

    let mut restart = fixture.command();
    restart
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
        .env("OPENAI_API_KEY", "sk-openai-proof")
        .args(["world", "gateway", "restart"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "substrate world gateway restart: available",
        ));

    let requests = socket.recorded_requests();
    assert_eq!(requests.len(), 3);
    for request in requests {
        assert_gateway_lifecycle_api_env_auth(&request, "sk-openai-proof");
    }
}

#[test]
fn world_gateway_openai_env_auth_blocked_by_policy_uses_exit_code_5() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(
        &gateway_policy_with_openai_backend().replace("api:openai", WORLD_POLICY_BACKEND_ID),
    );

    fixture
        .world_api_status_command(&["OPENAI_API_KEY"])
        .env("OPENAI_API_KEY", "sk-openai-proof")
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "OPENAI_API_KEY is not allowlisted by effective policy llm.secrets.env_allowed",
        ))
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ));
}

#[test]
fn world_gateway_openai_incomplete_env_auth_uses_exit_code_2() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_policy(
        &gateway_policy_with_openai_env_override().replace("api:openai", WORLD_POLICY_BACKEND_ID),
    );

    fixture
        .world_api_status_command(&["OPENAI_API_KEY", "OPENAI_ORG_ID"])
        .env("OPENAI_API_KEY", "sk-openai-proof")
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "integrated API env auth for api:openai-world is incomplete: missing OPENAI_ORG_ID",
        ))
        .stderr(predicate::str::contains(
            "substrate world gateway status: invalid integration",
        ))
        .stderr(
            predicate::str::contains(
                "installed-product invocation witness or --install-prefix is required",
            )
            .not(),
        );
}

#[test]
fn world_gateway_host_credential_policy_denials_use_exit_code_5() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_codex_backend());
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    fixture.write_global_policy(gateway_policy_missing_host_credentials_gate());
    fixture.write_codex_auth_state(
        r#"{
  "account_id": "acct_file_explicit",
  "access_token": "token-from-file"
}"#,
    );

    let mut cmd = fixture.authenticated_command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .args(["world", "gateway", "status"])
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ));
}

#[test]
fn world_gateway_config_disabled_stays_policy_blocked() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_gateway_disabled());
    fixture.write_global_policy(gateway_policy_with_codex_host_credentials());

    let mut cmd = fixture.authenticated_command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .args(["world", "gateway", "status"])
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ));
}

#[test]
fn world_gateway_incomplete_env_override_uses_exit_code_2() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_codex_backend());
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    // Keep the file-read policy gate closed if env auth falls through.
    fixture.write_global_policy(&format!(
        "{}\nagents:\n  host_credentials:\n    read:\n      allowed_backends: []\n",
        gateway_policy_with_codex_env_override(),
    ));

    let mut cmd = fixture.authenticated_command();
    cmd.env_clear()
        .env("HOME", &fixture.home)
        .env("TMPDIR", &fixture.home)
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
            "acct_env_explicit",
        )
        .args(["--no-world", "world", "gateway", "status"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "integrated Codex auth handoff is incomplete: SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID is set without SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
        ))
        .stderr(predicate::str::contains(
            "substrate world gateway status: invalid integration",
        ))
        .stderr(
            predicate::str::contains(
                "installed-product invocation witness or --install-prefix is required",
            )
            .not(),
        );
}

#[test]
fn world_gateway_env_auth_blocked_by_policy_denies_without_file_fallback() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_codex_backend());
    fixture.write_global_agent_inventory("codex.yaml", gateway_inventory_for_codex());
    // Keep the file-read policy gate closed if env auth falls through.
    fixture.write_global_policy(&format!(
        "{}\nagents:\n  host_credentials:\n    read:\n      allowed_backends: []\n",
        gateway_policy_missing_host_credentials_gate(),
    ));

    let mut cmd = fixture.authenticated_command();
    cmd.env_clear()
        .env("HOME", &fixture.home)
        .env("TMPDIR", &fixture.home)
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
            "acct_env_blocked",
        )
        .env(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
            "token-from-env",
        )
        .args(["--no-world", "world", "gateway", "status"])
        .assert()
        .code(5)
        .stderr(predicate::str::contains(
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN is not allowlisted by effective policy llm.secrets.env_allowed",
        ))
        .stderr(predicate::str::contains("failed to read Codex auth state").not())
        .stderr(predicate::str::contains("failed to read committed Codex auth state").not())
        .stderr(predicate::str::contains(
            "substrate world gateway status: policy or safety failure",
        ));
}

#[test]
fn world_gateway_empty_default_backend_uses_exit_code_2() {
    let fixture = GatewayAuthFixture::new();
    fixture.write_global_config(gateway_config_with_empty_backend());
    fixture.write_global_policy(gateway_policy_with_codex_host_credentials());

    let mut cmd = fixture.authenticated_command();
    cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .args(["world", "gateway", "status"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "substrate world gateway status: invalid integration",
        ));
}

#[test]
fn world_gateway_status_and_sync_reject_retired_selectors_with_migration_guidance() {
    let temp = short_socket_tempdir("sub-gw-retired-");
    let missing_socket_path = temp.path().join("missing.sock");
    let selector_cases = [
        (
            "cli:codex",
            "legacy exact backend 'cli:codex' is retired; use 'cli:codex-host' or 'cli:codex-world'",
        ),
        (
            "cli:claude_code",
            "legacy exact backend 'cli:claude_code' is retired; use 'cli:claude_code-host' or 'cli:claude_code-world'",
        ),
        (
            "cli:codex_world",
            "legacy exact backend 'cli:codex_world' is retired; use 'cli:codex-world'",
        ),
        (
            "cli:claude_code_world",
            "legacy exact backend 'cli:claude_code_world' is retired; use 'cli:claude_code-world'",
        ),
    ];
    let command_cases = [
        (
            "status",
            ["world", "gateway", "status"],
            "substrate world gateway status: invalid integration",
        ),
        (
            "sync",
            ["world", "gateway", "sync"],
            "substrate world gateway sync: invalid integration",
        ),
    ];

    for (selector, guidance) in selector_cases {
        for (command_name, args, surface_error) in command_cases {
            let fixture = GatewayAuthFixture::new();
            let config = gateway_config_with_default_backend(selector);
            fixture.write_global_config(&config);
            fixture.write_global_policy(gateway_policy_with_codex_host_credentials());

            let output = fixture
                .authenticated_command()
                .env_remove("SUBSTRATE_OVERRIDE_WORLD")
                .env("SUBSTRATE_WORLD_ENABLED", "1")
                .env("SUBSTRATE_WORLD", "enabled")
                .env("SUBSTRATE_WORLD_SOCKET", &missing_socket_path)
                .args(args)
                .output()
                .expect("run world gateway retired selector command");

            assert_eq!(
                output.status.code(),
                Some(2),
                "{command_name} must fail closed for retired selector {selector}: {output:?}"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains(surface_error),
                "{command_name} must classify retired selector {selector} as invalid integration: {stderr}"
            );
            assert!(
                stderr.contains(guidance),
                "{command_name} must publish migration guidance for retired selector {selector}: {stderr}"
            );
            assert!(
                !stderr.contains("required gateway/world component unavailable"),
                "{command_name} must fail closed on retired selector {selector} before world socket fallback: {stderr}"
            );
        }
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_backend_matrix_keeps_regression_floor_and_first_proof_target_visible() {
    let cases = [
        (
            REGRESSION_FLOOR_BACKEND_ID,
            gateway_config_with_codex_backend(),
            gateway_inventory_for_codex(),
            gateway_policy_with_codex_host_credentials(),
            None,
        ),
        (
            FIRST_ADDITIONAL_BACKEND_ID,
            gateway_config_with_generic_backend(),
            gateway_inventory_for_openai(),
            gateway_policy_with_openai_env_override(),
            Some("sk-openai-proof"),
        ),
    ];

    for (backend_id, config, inventory, policy, api_key) in cases {
        let fixture = GatewayAuthFixture::new();
        fixture.write_global_config(config);
        fixture.write_global_agent_inventory(
            if backend_id == REGRESSION_FLOOR_BACKEND_ID {
                "codex.yaml"
            } else {
                "openai.yaml"
            },
            inventory,
        );
        fixture.write_global_policy(policy);
        if let Some(api_key) = api_key {
            let available = json!({
                "status": "available",
                "client_wiring": {
                    "openai_base_url": "http://gateway.test/openai",
                    "anthropic_base_url": "http://gateway.test/anthropic"
                }
            });
            let mut socket = RecordedGatewayLifecycleSocket::start(
                available.clone(),
                available.clone(),
                available,
                1,
            );

            let mut cmd = fixture.command();
            cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
                .env("SUBSTRATE_WORLD_ENABLED", "1")
                .env("SUBSTRATE_WORLD", "enabled")
                .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
                .env("OPENAI_API_KEY", api_key)
                .args(["world", "gateway", "status"])
                .assert()
                .code(0);

            let requests = socket.recorded_requests();
            assert_eq!(requests.len(), 1);
            assert_gateway_lifecycle_backend(&requests[0], backend_id);
            assert_gateway_lifecycle_api_env_auth(&requests[0], api_key);
        } else {
            fixture.write_codex_auth_state(
                r#"{
  "account_id": "acct_file_explicit",
  "access_token": "token-from-file"
}"#,
            );

            let available = json!({
                "status": "available",
                "client_wiring": {
                    "openai_base_url": "http://gateway.test/openai",
                    "anthropic_base_url": "http://gateway.test/anthropic"
                }
            });
            let mut socket = RecordedGatewayLifecycleSocket::start(
                available.clone(),
                available.clone(),
                available,
                1,
            );

            let mut cmd = fixture.command();
            cmd.env_remove("SUBSTRATE_OVERRIDE_WORLD")
                .env("SUBSTRATE_WORLD_ENABLED", "1")
                .env("SUBSTRATE_WORLD", "enabled")
                .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
                .args(["world", "gateway", "status"])
                .assert()
                .code(0);

            let requests = socket.recorded_requests();
            assert_eq!(requests.len(), 1);
            assert_gateway_lifecycle_backend(&requests[0], backend_id);
            assert_gateway_lifecycle_cli_codex_auth(
                &requests[0],
                "acct_file_explicit",
                "token-from-file",
            );
        }
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn world_gateway_empty_tuple_constraints_preserve_backend_selection_and_operator_workflow() {
    let empty_constraints_policy = gateway_policy_with_openai_runtime_constraints(
        &["api:openai"],
        &["OPENAI_API_KEY"],
        &[],
        &[],
        &[],
        &[],
    );
    let cases = [
        (
            "constraints absent",
            gateway_policy_with_openai_env_override().to_string(),
        ),
        ("constraints empty", empty_constraints_policy),
    ];

    for (case_name, policy) in cases {
        let fixture = GatewayAuthFixture::new();
        fixture.write_global_config(gateway_config_with_generic_backend());
        fixture.write_global_agent_inventory("openai.yaml", gateway_inventory_for_openai());
        fixture.write_global_policy(&policy);

        let available = json!({
            "status": "available",
            "client_wiring": {
                "openai_base_url": "http://gateway.test/openai",
                "anthropic_base_url": "http://gateway.test/anthropic"
            }
        });
        let mut socket = RecordedGatewayLifecycleSocket::start(
            available.clone(),
            available.clone(),
            available,
            1,
        );

        let mut cmd = fixture.command();
        let assert = cmd
            .env_remove("SUBSTRATE_OVERRIDE_WORLD")
            .env("SUBSTRATE_WORLD_ENABLED", "1")
            .env("SUBSTRATE_WORLD", "enabled")
            .env("SUBSTRATE_WORLD_SOCKET", socket.socket_path())
            .env("OPENAI_API_KEY", "sk-openai-proof")
            .args(["world", "gateway", "status", "--json"])
            .assert()
            .code(0)
            .stderr(predicate::str::is_empty());

        let stdout = String::from_utf8(assert.get_output().stdout.clone())
            .expect("gateway status stdout utf8");
        let parsed: JsonValue =
            serde_json::from_str(stdout.trim()).expect("parse gateway status json");
        assert_eq!(
            parsed.pointer("/status"),
            Some(&json!("available")),
            "{case_name} should preserve status availability"
        );
        assert_eq!(
            parsed.pointer("/identity_tuple/router"),
            Some(&json!("substrate_gateway")),
            "{case_name} should preserve tuple-aware routing metadata"
        );
        assert_eq!(
            parsed.pointer("/identity_tuple/provider"),
            Some(&json!("openai")),
            "{case_name} should preserve tuple-aware provider metadata"
        );
        assert_eq!(
            parsed.pointer("/identity_tuple/protocol"),
            Some(&json!("openai.responses")),
            "{case_name} should preserve tuple-aware protocol metadata"
        );
        assert_eq!(
            parsed.pointer("/placement_posture/execution"),
            Some(&json!("in_world")),
            "{case_name} should preserve operator-visible placement posture"
        );

        let requests = socket.recorded_requests();
        assert_eq!(
            requests.len(),
            1,
            "{case_name} should dispatch one status request"
        );
        assert_gateway_lifecycle_backend(&requests[0], FIRST_ADDITIONAL_BACKEND_ID);
        assert_gateway_lifecycle_api_env_auth(&requests[0], "sk-openai-proof");
    }
}
