#![cfg(unix)]

mod common;

#[cfg(target_os = "linux")]
#[path = "support/repl_world_service.rs"]
mod repl_world_service;

use common::substrate_shell_driver;
use parking_lot::{ReentrantMutex, ReentrantMutexGuard};
use serde_json::{json, Value};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::OnceLock;
use substrate_broker::Policy;
use tempfile::{Builder, TempDir};

const PURE_AGENT_PROTOCOL: &str = "substrate.agent.session";
const TOOLBOX_UNIX_PATH_FALLBACK_THRESHOLD: usize = 100;
const TEST_CODEX_WORLD_GUEST_ENTRYPOINT: &str = "/var/lib/substrate/world-deps/bin/codex";

static AUTHORITY_ENV_LOCK: OnceLock<ReentrantMutex<()>> = OnceLock::new();

struct AuthorityEnvGuard {
    previous_home: Option<OsString>,
    previous_world_socket: Option<OsString>,
    _lock: ReentrantMutexGuard<'static, ()>,
}

impl AuthorityEnvGuard {
    fn preserve() -> Self {
        let lock = AUTHORITY_ENV_LOCK
            .get_or_init(|| ReentrantMutex::new(()))
            .lock();
        let previous_home = std::env::var_os("SUBSTRATE_HOME");
        let previous_world_socket = std::env::var_os("SUBSTRATE_WORLD_SOCKET");
        Self {
            previous_home,
            previous_world_socket,
            _lock: lock,
        }
    }

    fn install_home(&self, value: impl AsRef<OsStr>) {
        std::env::set_var("SUBSTRATE_HOME", value);
    }
}

impl Drop for AuthorityEnvGuard {
    fn drop(&mut self) {
        match self.previous_home.as_deref() {
            Some(value) => std::env::set_var("SUBSTRATE_HOME", value),
            None => std::env::remove_var("SUBSTRATE_HOME"),
        }
        match self.previous_world_socket.as_deref() {
            Some(value) => std::env::set_var("SUBSTRATE_WORLD_SOCKET", value),
            None => std::env::remove_var("SUBSTRATE_WORLD_SOCKET"),
        }
    }
}

#[derive(Clone, Copy)]
enum CapabilityOverride<'a> {
    ForceFalse(&'a str),
    Omit(&'a str),
}

#[derive(Clone, Copy)]
struct SessionContractOptions<'a> {
    protocol: Option<&'a str>,
    capability_override: Option<CapabilityOverride<'a>>,
    cli_mode: &'a str,
    binary: &'a str,
    runtime_family: Option<&'a str>,
}

impl SessionContractOptions<'_> {
    const fn default() -> Self {
        Self {
            protocol: Some(PURE_AGENT_PROTOCOL),
            capability_override: None,
            cli_mode: "persistent",
            binary: "sh",
            runtime_family: None,
        }
    }
}

fn runtime_family_for_fixture_agent(agent_id: &str) -> &'static str {
    match agent_id {
        "claude_code" | "claude_code-host" | "claude_code-world" => "claude_code",
        "codex" | "codex-host" | "codex-world" | "helper" | "helper-host" | "helper-world" => {
            "codex"
        }
        other => panic!("fixture runtime_family is not specified for agent `{other}`"),
    }
}

fn canonical_fixture_agent_id_ref(agent_id: &str, scope: &str) -> &'static str {
    match (agent_id, scope) {
        ("claude_code", "host") | ("claude_code-host", _) => "claude_code-host",
        ("claude_code", "world") | ("claude_code-world", _) => "claude_code-world",
        ("codex", "host") | ("codex-host", _) => "codex-host",
        ("codex", "world") | ("codex-world", _) => "codex-world",
        ("helper", "host") | ("helper-host", _) => "helper-host",
        ("helper", "world") | ("helper-world", _) => "helper-world",
        _ => panic!("fixture canonical agent id is not specified for `{agent_id}` in `{scope}`"),
    }
}

fn fixture_backend_id(agent_id: &str, scope: &str) -> &'static str {
    match (agent_id, scope) {
        ("claude_code", "host") | ("claude_code-host", _) => "cli:claude_code-host",
        ("claude_code", "world") | ("claude_code-world", _) => "cli:claude_code-world",
        ("codex", "host") | ("codex-host", _) => "cli:codex-host",
        ("codex", "world") | ("codex-world", _) => "cli:codex-world",
        ("helper", "host") | ("helper-host", _) => "cli:helper-host",
        ("helper", "world") | ("helper-world", _) => "cli:helper-world",
        _ => panic!("fixture canonical backend id is not specified for `{agent_id}` in `{scope}`"),
    }
}

fn canonical_fixture_file_name(file_name: &str, contents: &str) -> String {
    contents
        .lines()
        .find_map(|line| line.strip_prefix("id: "))
        .map(|agent_id| format!("{agent_id}.yaml"))
        .unwrap_or_else(|| file_name.to_string())
}

fn expected_toolbox_endpoint(substrate_home: &Path, orchestration_session_id: &str) -> String {
    let socket_name = format!("{orchestration_session_id}.sock");
    let preferred = substrate_home
        .join("run")
        .join("agent-toolbox")
        .join(&socket_name);
    let path = if preferred.as_os_str().len() > TOOLBOX_UNIX_PATH_FALLBACK_THRESHOLD {
        PathBuf::from("/tmp")
            .join("substrate-agent-toolbox")
            .join(socket_name)
    } else {
        preferred
    };

    format!("unix://{}", path.display())
}

fn expected_toolbox_endpoint_template(substrate_home: &Path) -> String {
    expected_toolbox_endpoint(substrate_home, "<orchestration_session_id>")
}

struct AgentSuccessorFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
    workspace_root: PathBuf,
    world_deps_bin: PathBuf,
}

impl AgentSuccessorFixture {
    fn new() -> Self {
        let parent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .expect("fixture requires a private parent");
        let metadata = fs::symlink_metadata(&parent).expect("inspect fixture parent");
        assert!(
            parent.is_absolute()
                && metadata.is_dir()
                && metadata.uid() == unsafe { libc::geteuid() }
                && metadata.mode() & 0o022 == 0,
            "fixture parent must be an owned, non-writable directory: {parent:?}"
        );
        let temp = Builder::new()
            .prefix("substrate-agent-successor-")
            .tempdir_in(&parent)
            .expect("failed to allocate integration test temp dir");
        let home = temp.path().join("home");
        fs::create_dir_all(&home).expect("failed to create HOME fixture");
        let substrate_home = temp.path().join("substrate-home");
        fs::create_dir_all(&substrate_home).expect("failed to create SUBSTRATE_HOME fixture");
        fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
            .expect("secure SUBSTRATE_HOME fixture");
        let workspace_root = temp.path().join("workspace");
        fs::create_dir_all(&workspace_root).expect("failed to create workspace root");
        let world_deps_bin = temp.path().join("world-deps-bin");
        fs::create_dir_all(&world_deps_bin).expect("failed to create world deps bin");
        let guest_codex = world_deps_bin.join("codex");
        fs::write(&guest_codex, "#!/bin/sh\nexit 0\n").expect("failed to create fake guest codex");
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&guest_codex)
                .expect("failed to stat fake guest codex")
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&guest_codex, perms).expect("failed to chmod fake guest codex");
        }
        Self {
            _temp: temp,
            home,
            substrate_home,
            workspace_root,
            world_deps_bin,
        }
    }

    fn command(&self) -> assert_cmd::Command {
        let mut cmd = substrate_shell_driver();
        cmd.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env("SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR", &self.world_deps_bin)
            .arg("--install-prefix")
            .arg(&self.substrate_home);
        cmd
    }

    fn init_workspace(&self) {
        let output = self
            .command()
            .arg("workspace")
            .arg("init")
            .arg(&self.workspace_root)
            .arg("--force")
            .output()
            .expect("failed to run workspace init");
        assert!(
            output.status.success(),
            "workspace init should succeed: {output:?}"
        );
    }

    fn write_global_config_patch(&self, contents: &str) {
        fs::write(self.substrate_home.join("config.yaml"), contents)
            .expect("failed to write config.yaml");
    }

    fn write_global_policy_patch(&self, contents: &str) {
        fs::write(self.substrate_home.join("policy.yaml"), contents)
            .expect("failed to write policy.yaml");
    }

    fn write_agent_file(&self, file_name: &str, contents: &str) {
        let agents_dir = self.substrate_home.join("agents");
        fs::create_dir_all(&agents_dir).expect("failed to create agents directory");
        fs::write(
            agents_dir.join(canonical_fixture_file_name(file_name, contents)),
            contents,
        )
        .expect("failed to write agent file");
    }

    fn write_trace_events(&self, events: &[Value]) {
        let trace = self.substrate_home.join("trace.jsonl");
        let body = events
            .iter()
            .map(|event| serde_json::to_string(event).expect("serialize trace event"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(trace, format!("{body}\n")).expect("failed to write trace.jsonl");
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command()
            .current_dir(&self.workspace_root)
            .args(args)
            .output()
            .expect("failed to run substrate command")
    }

    fn seed_inventory_for_list_and_status_contracts(&self) {
        self.write_global_config_patch(
            r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
        );
        self.write_global_policy_patch(
            r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:codex-world
"#,
        );
        self.write_agent_file(
            "claude_code.yaml",
            &cli_agent_file_v3("claude_code", "host", true, true, true),
        );
        self.write_agent_file(
            "codex.yaml",
            &cli_agent_file_v3("codex", "world", true, false, true),
        );
    }

    fn seed_inventory_for_doctor_contract(&self) {
        self.seed_doctor_prereqs();
        self.write_agent_file(
            "claude_code.yaml",
            &cli_agent_file_v3("claude_code", "host", true, true, true),
        );
        self.write_agent_file(
            "helper.yaml",
            &cli_agent_file_v3("helper", "host", false, true, true),
        );
    }

    fn seed_doctor_prereqs(&self) {
        self.write_global_config_patch(
            r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
        );
        self.write_global_policy_patch(
            r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:helper-host
"#,
        );
    }

    fn seed_inventory_for_toolbox_contracts(&self, transport: &str) {
        self.write_global_config_patch(&format!(
            r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
  toolbox:
    enabled: true
    bind:
      transport: {transport}
"#
        ));
        self.write_global_policy_patch(
            r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:codex-world
"#,
        );
        self.write_agent_file(
            "claude_code.yaml",
            &cli_agent_file_v3("claude_code", "host", true, true, true),
        );
        self.write_agent_file(
            "codex.yaml",
            &cli_agent_file_v3("codex", "world", true, false, true),
        );
    }
}

fn cli_agent_file_v3(
    agent_id: &str,
    placement: &str,
    llm: bool,
    mcp_client: bool,
    enabled: bool,
) -> String {
    let selection = match runtime_family_for_fixture_agent(agent_id) {
        "codex" => "{harness: codex, provider: openai, connection_profile: \"built_in:codex-subscription\", model: codex-mini-latest}",
        "claude_code" => "{harness: claude_code, provider: anthropic, connection_profile: \"built_in:claude-existing\", model: claude-sonnet-4-5-20250929}",
        _ => unreachable!("fixture runtime family must be supported"),
    };
    cli_agent_file_v2(agent_id, placement, llm, mcp_client, enabled)
        .replacen("version: 2\n", "version: 3\n", 1)
        .replacen(
            "      cli:\n",
            &format!("      selection: {selection}\n      cli:\n"),
            1,
        )
}

fn cli_agent_file_v3_with_session_contract<'a>(
    agent_id: &str,
    placement: &str,
    llm: bool,
    mcp_client: bool,
    enabled: bool,
    runtime_family: &'a str,
    options: SessionContractOptions<'a>,
) -> String {
    let family = options.runtime_family.unwrap_or(runtime_family);
    let selection = fixture_v3_selection(family);
    cli_agent_file_v2_with_session_contract(
        agent_id,
        placement,
        llm,
        mcp_client,
        enabled,
        runtime_family,
        options,
    )
    .replacen("version: 2\n", "version: 3\n", 1)
    .replacen(
        "      cli:\n",
        &format!("      selection: {selection}\n      cli:\n"),
        1,
    )
}

fn cli_agent_file_v3_host_and_world(agent_id: &str, llm: bool, mcp_client: bool) -> String {
    let selection = fixture_v3_selection(runtime_family_for_fixture_agent(agent_id));
    cli_agent_file_v2_host_and_world(agent_id, llm, mcp_client)
        .replacen("version: 2\n", "version: 3\n", 1)
        .replace(
            "      cli:\n",
            &format!("      selection: {selection}\n      cli:\n"),
        )
}

fn fixture_v3_selection(family: &str) -> &'static str {
    match family {
        "codex" => "{harness: codex, provider: openai, connection_profile: \"built_in:codex-subscription\", model: codex-mini-latest}",
        "claude_code" => "{harness: claude_code, provider: anthropic, connection_profile: \"built_in:claude-existing\", model: claude-sonnet-4-5-20250929}",
        _ => panic!("unsupported fixture runtime family: {family}"),
    }
}

fn cli_agent_file_v2(
    agent_id: &str,
    placement: &str,
    llm: bool,
    mcp_client: bool,
    enabled: bool,
) -> String {
    cli_agent_file_v2_with_session_contract(
        agent_id,
        placement,
        llm,
        mcp_client,
        enabled,
        runtime_family_for_fixture_agent(agent_id),
        SessionContractOptions::default(),
    )
}

fn cli_agent_file_v2_with_session_contract<'a>(
    agent_id: &str,
    placement: &str,
    llm: bool,
    mcp_client: bool,
    enabled: bool,
    runtime_family: &'a str,
    options: SessionContractOptions<'a>,
) -> String {
    let runtime_family = options.runtime_family.unwrap_or(runtime_family);
    let binary = if placement == "world" && runtime_family == "codex" {
        TEST_CODEX_WORLD_GUEST_ENTRYPOINT
    } else {
        options.binary
    };
    let mut body =
        format!("version: 2\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: {enabled}\n");
    if let Some(protocol) = options.protocol {
        body.push_str(&format!("  protocol: {protocol}\n"));
    }
    body.push_str(&format!(
        "  placements:\n    {placement}:\n      enabled: true\n"
    ));
    body.push_str(&format!(
        "      cli:\n        runtime_family: {runtime_family}\n        binary: {}\n        mode: {}\n      capabilities:\n",
        binary, options.cli_mode
    ));

    for capability in [
        "session_start",
        "session_resume",
        "session_fork",
        "session_stop",
        "status_snapshot",
        "event_stream",
    ] {
        if let Some(override_kind) = options.capability_override {
            match override_kind {
                CapabilityOverride::ForceFalse(name) if name == capability => {
                    body.push_str(&format!("        {capability}: false\n"));
                    continue;
                }
                CapabilityOverride::Omit(name) if name == capability => continue,
                _ => {}
            }
        }
        body.push_str(&format!("        {capability}: true\n"));
    }
    body.push_str(&format!(
        "        llm: {llm}\n        mcp_client: {mcp_client}\n"
    ));
    body
}

fn cli_agent_file_v2_host_and_world(agent_id: &str, llm: bool, mcp_client: bool) -> String {
    let runtime_family = runtime_family_for_fixture_agent(agent_id);
    format!(
        "version: 2\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: true\n  protocol: {PURE_AGENT_PROTOCOL}\n  placements:\n    host:\n      enabled: true\n      cli:\n        runtime_family: {runtime_family}\n        binary: sh\n        mode: persistent\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: {llm}\n        mcp_client: {mcp_client}\n    world:\n      enabled: true\n      cli:\n        runtime_family: {runtime_family}\n        binary: {TEST_CODEX_WORLD_GUEST_ENTRYPOINT}\n        mode: persistent\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: {llm}\n        mcp_client: false\n"
    )
}

fn write_live_runtime_manifest(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    participant_id: &str,
    ts: &str,
) {
    write_runtime_participant(
        fixture,
        participant_id,
        agent_id,
        orchestration_session_id,
        RuntimeParticipantOptions::host_orchestrator("running", true, ts),
    );
}

fn write_invalidated_runtime_manifest(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    participant_id: &str,
    ts: &str,
) {
    write_runtime_participant(
        fixture,
        participant_id,
        agent_id,
        orchestration_session_id,
        RuntimeParticipantOptions::host_orchestrator("invalidated", false, ts),
    );
}

#[allow(clippy::too_many_arguments)]
fn write_invalidated_world_member_manifest(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    participant_id: &str,
    orchestrator_participant_id: &str,
    world_id: &str,
    world_generation: u64,
    resumed_from_participant_id: Option<&str>,
    ts: &str,
) {
    write_runtime_participant(
        fixture,
        participant_id,
        agent_id,
        orchestration_session_id,
        RuntimeParticipantOptions::world_member(
            "invalidated",
            false,
            ts,
            world_id,
            world_generation,
            orchestrator_participant_id,
        )
        .with_resumed_from_participant_id(resumed_from_participant_id),
    );
}

#[allow(clippy::too_many_arguments)]
fn write_replacement_world_member_manifest(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    participant_id: &str,
    orchestrator_participant_id: &str,
    world_id: &str,
    world_generation: u64,
    resumed_from_participant_id: &str,
    ts: &str,
) {
    write_runtime_participant(
        fixture,
        participant_id,
        agent_id,
        orchestration_session_id,
        RuntimeParticipantOptions::world_member(
            "ready",
            true,
            ts,
            world_id,
            world_generation,
            orchestrator_participant_id,
        )
        .with_resumed_from_participant_id(Some(resumed_from_participant_id)),
    );
}

#[derive(Clone, Copy)]
struct RuntimeParticipantOptions<'a> {
    role: &'a str,
    scope: &'a str,
    state: &'a str,
    ownership_mode: &'a str,
    ownership_valid: bool,
    ts: &'a str,
    world_binding: Option<(&'a str, u64)>,
    parent_participant_id: Option<&'a str>,
    resumed_from_participant_id: Option<&'a str>,
    orchestrator_participant_id: Option<&'a str>,
}

impl<'a> RuntimeParticipantOptions<'a> {
    fn host_orchestrator(state: &'a str, ownership_valid: bool, ts: &'a str) -> Self {
        Self {
            role: "orchestrator",
            scope: "host",
            state,
            ownership_mode: "attached_control",
            ownership_valid,
            ts,
            world_binding: None,
            parent_participant_id: None,
            resumed_from_participant_id: None,
            orchestrator_participant_id: None,
        }
    }

    fn world_member(
        state: &'a str,
        ownership_valid: bool,
        ts: &'a str,
        world_id: &'a str,
        world_generation: u64,
        orchestrator_participant_id: &'a str,
    ) -> Self {
        Self {
            role: "member",
            scope: "world",
            state,
            ownership_mode: "member_runtime",
            ownership_valid,
            ts,
            world_binding: Some((world_id, world_generation)),
            parent_participant_id: None,
            resumed_from_participant_id: None,
            orchestrator_participant_id: Some(orchestrator_participant_id),
        }
    }

    fn with_resumed_from_participant_id(
        mut self,
        resumed_from_participant_id: Option<&'a str>,
    ) -> Self {
        self.resumed_from_participant_id = resumed_from_participant_id;
        self
    }
}

fn write_runtime_participant(
    fixture: &AgentSuccessorFixture,
    participant_id: &str,
    agent_id: &str,
    orchestration_session_id: &str,
    options: RuntimeParticipantOptions<'_>,
) {
    write_json_file(
        &canonical_participant_manifest_path(fixture, orchestration_session_id, participant_id),
        &runtime_participant_manifest(
            fixture,
            participant_id,
            agent_id,
            orchestration_session_id,
            options,
        ),
    );
}

fn write_flat_runtime_participant_compatibility(
    fixture: &AgentSuccessorFixture,
    participant_id: &str,
    agent_id: &str,
    orchestration_session_id: &str,
    options: RuntimeParticipantOptions<'_>,
) {
    write_json_file(
        &flat_participant_manifest_path(fixture, participant_id),
        &runtime_participant_manifest(
            fixture,
            participant_id,
            agent_id,
            orchestration_session_id,
            options,
        ),
    );
}

fn runtime_participant_manifest(
    _fixture: &AgentSuccessorFixture,
    participant_id: &str,
    agent_id: &str,
    orchestration_session_id: &str,
    options: RuntimeParticipantOptions<'_>,
) -> Value {
    let is_host_orchestrator = options.role == "orchestrator" && options.scope == "host";
    let attached_client_present = is_host_orchestrator && options.ownership_valid;
    let resume_eligible = is_host_orchestrator
        && options.state != "invalidated"
        && options.state != "stopped"
        && options.state != "failed";
    let effective_agent_id = canonical_fixture_agent_id_ref(agent_id, options.scope);
    let mut manifest = serde_json::Map::new();
    manifest.insert("participant_id".to_string(), json!(participant_id));
    manifest.insert(
        "orchestration_session_id".to_string(),
        json!(orchestration_session_id),
    );
    manifest.insert("agent_id".to_string(), json!(effective_agent_id));
    manifest.insert(
        "backend_id".to_string(),
        json!(fixture_backend_id(agent_id, options.scope)),
    );
    manifest.insert("role".to_string(), json!(options.role));
    manifest.insert("protocol".to_string(), json!(PURE_AGENT_PROTOCOL));
    manifest.insert("execution".to_string(), json!({ "scope": options.scope }));
    manifest.insert("state".to_string(), json!(options.state));
    manifest.insert("opened_at".to_string(), json!(options.ts));
    manifest.insert("last_transition_at".to_string(), json!(options.ts));
    if let Some((world_id, world_generation)) = options.world_binding {
        manifest.insert("world_id".to_string(), json!(world_id));
        manifest.insert("world_generation".to_string(), json!(world_generation));
    }
    if let Some(parent_participant_id) = options.parent_participant_id {
        manifest.insert(
            "parent_participant_id".to_string(),
            json!(parent_participant_id),
        );
    }
    if let Some(resumed_from_participant_id) = options.resumed_from_participant_id {
        manifest.insert(
            "resumed_from_participant_id".to_string(),
            json!(resumed_from_participant_id),
        );
    }
    if let Some(orchestrator_participant_id) = options.orchestrator_participant_id {
        manifest.insert(
            "orchestrator_participant_id".to_string(),
            json!(orchestrator_participant_id),
        );
    }
    manifest.insert(
        "internal".to_string(),
        json!({
            "resolved_agent_kind": runtime_family_for_fixture_agent(effective_agent_id),
            "resolved_binary_path": "sh",
            "shell_owner_pid": std::process::id(),
            "lease_token": format!("lease-{participant_id}"),
            "uaa_session_id": if options.ownership_valid || resume_eligible { Value::String("external-session-1".to_string()) } else { Value::Null },
            "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
            "cancel_supported": true,
            "control_owner_retained": options.ownership_valid,
            "event_stream_active": options.ownership_valid,
            "completion_observer_retained": options.ownership_valid,
            "ownership_mode": options.ownership_mode,
            "ownership_valid": options.ownership_valid,
            "ownership_verified_at": options.ts,
            "last_heartbeat_at": options.ts,
            "last_event_at": options.ts,
            "terminal_observed_at": if options.state == "invalidated" || options.state == "stopped" || options.state == "failed" { json!(options.ts) } else { Value::Null },
            "termination_reason": if options.state == "invalidated" || options.state == "stopped" || options.state == "failed" { json!("attached control exited") } else { Value::Null },
            "attached_client_present": attached_client_present,
            "last_attached_at": if is_host_orchestrator { json!(options.ts) } else { Value::Null },
            "last_detached_at": if is_host_orchestrator && !attached_client_present && resume_eligible { json!(options.ts) } else { Value::Null },
            "detach_reason": if is_host_orchestrator && !attached_client_present && resume_eligible { json!("owner detached cleanly") } else { Value::Null },
            "resume_eligible": resume_eligible,
            "last_error_bucket": null,
            "last_error_message": null
        }),
    );
    Value::Object(manifest)
}

fn participant_manifest_path(fixture: &AgentSuccessorFixture, participant_id: &str) -> PathBuf {
    let participant_dirs = fixture
        .substrate_home
        .join("run")
        .join("agent-hub")
        .join("sessions");
    fs::read_dir(&participant_dirs)
        .expect("canonical sessions dir should exist")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .find_map(|path| {
            let candidate = path
                .join("participants")
                .join(format!("{participant_id}.json"));
            candidate.is_file().then_some(candidate)
        })
        .unwrap_or_else(|| {
            panic!("expected canonical participant manifest for `{participant_id}` to exist")
        })
}

fn canonical_participant_manifest_path(
    fixture: &AgentSuccessorFixture,
    orchestration_session_id: &str,
    participant_id: &str,
) -> PathBuf {
    fixture
        .substrate_home
        .join("run")
        .join("agent-hub")
        .join("sessions")
        .join(orchestration_session_id)
        .join("participants")
        .join(format!("{participant_id}.json"))
}

fn flat_participant_manifest_path(
    fixture: &AgentSuccessorFixture,
    participant_id: &str,
) -> PathBuf {
    fixture
        .substrate_home
        .join("run")
        .join("agent-hub")
        .join("participants")
        .join(format!("{participant_id}.json"))
}

fn canonical_orchestration_session_path(
    fixture: &AgentSuccessorFixture,
    orchestration_session_id: &str,
) -> PathBuf {
    fixture
        .substrate_home
        .join("run")
        .join("agent-hub")
        .join("sessions")
        .join(orchestration_session_id)
        .join("session.json")
}

fn flat_orchestration_session_path(
    fixture: &AgentSuccessorFixture,
    orchestration_session_id: &str,
) -> PathBuf {
    fixture
        .substrate_home
        .join("run")
        .join("agent-hub")
        .join("sessions")
        .join(format!("{orchestration_session_id}.json"))
}

fn write_active_orchestration_session(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    ts: &str,
) {
    write_orchestration_session(
        fixture,
        agent_id,
        orchestration_session_id,
        active_session_handle_id,
        "active",
        ts,
    );
}

fn write_active_orchestration_session_with_world_binding(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    ts: &str,
    world_id: &str,
    world_generation: u64,
) {
    write_orchestration_session_with_world_binding(
        fixture,
        agent_id,
        orchestration_session_id,
        active_session_handle_id,
        "active",
        ts,
        (world_id, world_generation),
    );
}

fn write_inactive_orchestration_session(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    ts: &str,
) {
    write_orchestration_session(
        fixture,
        agent_id,
        orchestration_session_id,
        active_session_handle_id,
        "stopped",
        ts,
    );
}

fn write_orchestration_session_with_world_binding(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    state: &str,
    ts: &str,
    world_binding: (&str, u64),
) {
    write_orchestration_session_impl(
        fixture,
        agent_id,
        orchestration_session_id,
        active_session_handle_id,
        state,
        ts,
        Some(world_binding),
    );
}

fn write_orchestration_session(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    state: &str,
    ts: &str,
) {
    write_orchestration_session_impl(
        fixture,
        agent_id,
        orchestration_session_id,
        active_session_handle_id,
        state,
        ts,
        None,
    );
}

fn write_orchestration_session_impl(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    state: &str,
    ts: &str,
    world_binding: Option<(&str, u64)>,
) {
    write_orchestration_session_with_manifest_options(
        fixture,
        OrchestrationSessionManifestSpec {
            agent_id,
            orchestration_session_id,
            active_session_handle_id,
            state,
            ts,
            world_binding,
        },
        OrchestrationSessionManifestOptions::default(),
    );
}

#[derive(Clone, Copy)]
struct OrchestrationSessionManifestSpec<'a> {
    agent_id: &'a str,
    orchestration_session_id: &'a str,
    active_session_handle_id: Option<&'a str>,
    state: &'a str,
    ts: &'a str,
    world_binding: Option<(&'a str, u64)>,
}

#[derive(Clone, Copy, Default)]
struct OrchestrationSessionManifestOptions<'a> {
    posture: Option<&'a str>,
    attached_participant_id: Option<Option<&'a str>>,
    pending_inbox_count: Option<u64>,
    last_parked_at: Option<Option<&'a str>>,
    last_attention_at: Option<Option<&'a str>>,
    parked_reason: Option<Option<&'a str>>,
    host_attach_contract: Option<Option<&'a str>>,
}

fn write_orchestration_session_with_manifest_options(
    fixture: &AgentSuccessorFixture,
    spec: OrchestrationSessionManifestSpec<'_>,
    options: OrchestrationSessionManifestOptions<'_>,
) {
    write_json_file(
        &canonical_orchestration_session_path(fixture, spec.orchestration_session_id),
        &orchestration_session_manifest_with_options(fixture, spec, options),
    );
}

fn write_flat_orchestration_session_compatibility(
    fixture: &AgentSuccessorFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    state: &str,
    ts: &str,
    world_binding: Option<(&str, u64)>,
) {
    write_json_file(
        &flat_orchestration_session_path(fixture, orchestration_session_id),
        &orchestration_session_manifest(
            fixture,
            OrchestrationSessionManifestSpec {
                agent_id,
                orchestration_session_id,
                active_session_handle_id,
                state,
                ts,
                world_binding,
            },
        ),
    );
}

fn orchestration_session_manifest(
    fixture: &AgentSuccessorFixture,
    spec: OrchestrationSessionManifestSpec<'_>,
) -> Value {
    orchestration_session_manifest_with_options(
        fixture,
        spec,
        OrchestrationSessionManifestOptions::default(),
    )
}

fn orchestration_session_manifest_with_options(
    fixture: &AgentSuccessorFixture,
    spec: OrchestrationSessionManifestSpec<'_>,
    options: OrchestrationSessionManifestOptions<'_>,
) -> Value {
    let OrchestrationSessionManifestSpec {
        agent_id,
        orchestration_session_id,
        active_session_handle_id,
        state,
        ts,
        world_binding,
    } = spec;
    let host_agent_id = canonical_fixture_agent_id_ref(agent_id, "host");
    let (world_id, world_generation) = match world_binding {
        Some((world_id, world_generation)) => (json!(world_id), json!(world_generation)),
        None => (Value::Null, Value::Null),
    };
    let (default_posture, default_attached_participant_id, closed_at) =
        match (state, active_session_handle_id) {
            ("active", Some(active_session_handle_id)) => (
                "active_attached",
                Value::String(active_session_handle_id.to_string()),
                Value::Null,
            ),
            ("active", None) => ("parked_resumable", Value::Null, Value::Null),
            ("stopped", _) | ("failed", _) | ("invalidated", _) => {
                ("terminal", Value::Null, json!(ts))
            }
            _ => (
                "active_attached",
                active_session_handle_id
                    .map(Value::from)
                    .unwrap_or(Value::Null),
                if state == "active" {
                    Value::Null
                } else {
                    json!(ts)
                },
            ),
        };
    let posture = options.posture.unwrap_or(default_posture);
    let attached_participant_id = match options.attached_participant_id {
        Some(Some(participant_id)) => Value::String(participant_id.to_string()),
        Some(None) => Value::Null,
        None => default_attached_participant_id,
    };
    let pending_inbox_count = options.pending_inbox_count.unwrap_or(0);
    let last_parked_at = match options.last_parked_at {
        Some(Some(value)) => json!(value),
        Some(None) => Value::Null,
        None => Value::Null,
    };
    let last_attention_at = match options.last_attention_at {
        Some(Some(value)) => json!(value),
        Some(None) => Value::Null,
        None => Value::Null,
    };
    let parked_reason = match options.parked_reason {
        Some(Some(value)) => json!(value),
        Some(None) => Value::Null,
        None => Value::Null,
    };
    let host_attach_contract = match options.host_attach_contract {
        Some(Some(continuity_uaa_session_id)) => {
            host_attach_contract_manifest(host_agent_id, continuity_uaa_session_id)
        }
        Some(None) => Value::Null,
        None => {
            host_attach_contract_manifest(host_agent_id, &format!("uaa-{orchestration_session_id}"))
        }
    };
    json!({
        "orchestration_session_id": orchestration_session_id,
        "shell_trace_session_id": "ses_agent_hub",
        "workspace_root": fixture.workspace_root.display().to_string(),
        "shell_owner_pid": std::process::id(),
        "state": state,
        "posture": posture,
        "posture_changed_at": ts,
        "opened_at": ts,
        "last_active_at": ts,
        "orchestrator_agent_id": host_agent_id,
        "orchestrator_backend_id": fixture_backend_id(agent_id, "host"),
        "orchestrator_protocol": PURE_AGENT_PROTOCOL,
        "active_session_handle_id": active_session_handle_id,
        "attached_participant_id": attached_participant_id,
        "pending_inbox_count": pending_inbox_count,
        "last_parked_at": last_parked_at,
        "last_attention_at": last_attention_at,
        "parked_reason": parked_reason,
        "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
        "world_id": world_id,
        "world_generation": world_generation,
        "invalidation_reason": if state == "active" { Value::Null } else { json!("fixture stopped parent") },
        "closed_at": closed_at,
        "host_attach_contract": host_attach_contract
    })
}

fn host_attach_contract_manifest(agent_id: &str, continuity_uaa_session_id: &str) -> Value {
    let host_agent_id = canonical_fixture_agent_id_ref(agent_id, "host");
    let backend_kind = runtime_family_for_fixture_agent(host_agent_id);
    json!({
        "backend_id": fixture_backend_id(agent_id, "host"),
        "execution_scope": "host",
        "protocol": PURE_AGENT_PROTOCOL,
        "launch_descriptor": {
            "agent_id": host_agent_id,
            "backend_id": fixture_backend_id(agent_id, "host"),
            "backend_kind": backend_kind,
            "protocol": PURE_AGENT_PROTOCOL,
            "execution_scope": "host",
            "binary_path": "sh"
        },
        "capabilities": {
            "session_resume": true,
            "session_fork": true,
            "session_stop": true,
            "status_snapshot": true,
            "event_stream": true
        },
        "attach_launch_knobs": {
            "requested_execution_scope": "host",
            "host_execution_client_start": "start_now",
            "attach_mode_preference": "continuity_required"
        },
        "effective_policy": serde_json::to_value(Policy {
            agents_allowed_backends: vec![fixture_backend_id(agent_id, "host").to_string()],
            ..Policy::default()
        }).expect("serialize effective policy"),
        "continuity_uaa_session_id": continuity_uaa_session_id
    })
}

fn write_json_file(path: &Path, value: &Value) {
    let parent = path
        .parent()
        .expect("json fixture path should have a parent");
    fs::create_dir_all(parent)
        .unwrap_or_else(|err| panic!("failed to create fixture dir {}: {err}", parent.display()));
    fs::write(
        path,
        serde_json::to_vec_pretty(value).expect("serialize fixture json"),
    )
    .unwrap_or_else(|err| panic!("failed to write fixture json {}: {err}", path.display()));
}

// The recorded path checks bound, but do not eliminate, the exec path race.
fn toolbox_lane_capture_cli<T: std::fmt::Debug>(
    fixture: &AgentSuccessorFixture,
    label: &str,
    operation: impl FnOnce() -> T,
) -> T {
    fn fingerprint() -> (PathBuf, u64, u64, String) {
        use sha2::{Digest, Sha256};
        use std::io::Read;

        let path = PathBuf::from(common::binary_path())
            .canonicalize()
            .expect("resolve fixture CLI path");
        let mut file = fs::File::open(&path).expect("open fixture CLI");
        let metadata = file.metadata().expect("inspect opened fixture CLI");
        assert!(metadata.is_file(), "fixture CLI must be a regular file");
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).expect("hash fixture CLI");
        let hash = format!("{:x}", Sha256::digest(&bytes));
        (path, metadata.dev(), metadata.ino(), hash)
    }

    let before = fingerprint();
    let mut argv = vec![
        OsString::from("--install-prefix"),
        fixture.substrate_home.clone().into(),
    ];
    let cwd = if label == "workspace init --force" {
        argv.extend([
            OsString::from("workspace"),
            OsString::from("init"),
            fixture.workspace_root.clone().into(),
            OsString::from("--force"),
        ]);
        std::env::current_dir().expect("read test cwd")
    } else {
        argv.extend(label.split_ascii_whitespace().map(OsString::from));
        fixture.workspace_root.clone()
    };
    eprintln!(
        "TOOLBOX_LANE_CLI_COMMAND executable_argument={:?} resolved={:?} argv={argv:?} cwd={cwd:?} home={:?} substrate_home={:?} world_deps_bin={:?}",
        common::binary_path(), before.0, fixture.home, fixture.substrate_home, fixture.world_deps_bin
    );
    eprintln!("TOOLBOX_LANE_CLI_BEFORE {label} {before:?}");
    let result = operation();
    let after = fingerprint();
    eprintln!("TOOLBOX_LANE_CLI_AFTER {label} {after:?}");
    eprintln!("TOOLBOX_LANE_CLI_RESULT {label} {result:?}");
    assert_eq!(before, after, "fixture CLI identity changed during {label}");
    result
}

// A3 compatibility reads do not publish authority. The CLI's separate HSA-first
// probe may create this empty lock layout. The owned fixture is serialized;
// path-based directory enumeration still has a replacement race.
fn toolbox_lane_has_only_empty_guard_layout(fixture: &AgentSuccessorFixture) -> bool {
    use std::os::unix::fs::OpenOptionsExt;

    fn check_directory(path: &Path, expected: &[&str]) {
        let metadata = fs::symlink_metadata(path).expect("inspect fixture guard directory");
        assert!(metadata.is_dir() && !metadata.file_type().is_symlink());
        assert_eq!(metadata.mode() & 0o7777, 0o700);
        let opened = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
            .expect("open fixture guard directory without following links");
        let opened = opened.metadata().expect("inspect opened guard directory");
        assert_eq!(
            (metadata.dev(), metadata.ino()),
            (opened.dev(), opened.ino())
        );
        let mut names = fs::read_dir(path)
            .expect("read fixture guard directory")
            .map(|entry| entry.expect("read fixture guard entry").file_name())
            .collect::<Vec<_>>();
        names.sort();
        let mut expected = expected
            .iter()
            .map(|name| OsString::from(*name))
            .collect::<Vec<_>>();
        expected.sort();
        assert_eq!(names, expected, "unexpected authority layout entry");
        let after = fs::symlink_metadata(path).expect("reinspect fixture guard directory");
        assert_eq!((opened.dev(), opened.ino()), (after.dev(), after.ino()));
    }

    let root = fixture.substrate_home.join("authority-v1");
    match fs::symlink_metadata(&root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return false,
        Err(error) => panic!("inspect fixture authority layout: {error}"),
        Ok(metadata) => assert!(metadata.is_dir() && !metadata.file_type().is_symlink()),
    }
    check_directory(&root, &["keys", "lock", "objects", "tmp"]);
    for name in ["keys", "objects", "tmp"] {
        check_directory(&root.join(name), &[]);
    }
    check_directory(&root.join("lock"), &["root.lock"]);
    let lock = root.join("lock/root.lock");
    let before = fs::symlink_metadata(&lock).expect("inspect fixture root lock");
    assert!(before.is_file() && !before.file_type().is_symlink());
    assert_eq!(before.mode() & 0o7777, 0o600);
    assert_eq!(before.len(), 0);
    let opened = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&lock)
        .expect("open fixture root lock without following links");
    let opened = opened.metadata().expect("inspect opened root lock");
    assert_eq!((before.dev(), before.ino()), (opened.dev(), opened.ino()));
    assert_eq!(opened.len(), 0);
    true
}

// Snapshot only the fixture's diagnostic artifacts, including directory names.
fn toolbox_lane_snapshot_diagnostics(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    fn visit(root: &Path, path: &Path, snapshot: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
        let metadata = fs::symlink_metadata(path).expect("inspect diagnostic fixture artifact");
        let relative = path
            .strip_prefix(root)
            .expect("diagnostic artifact under root");
        if metadata.is_dir() {
            snapshot.push((relative.to_path_buf(), None));
            for entry in fs::read_dir(path).expect("read diagnostic fixture directory") {
                visit(
                    root,
                    &entry.expect("read diagnostic fixture entry").path(),
                    snapshot,
                );
            }
        } else {
            assert!(
                metadata.is_file(),
                "diagnostic artifact must be a regular file"
            );
            snapshot.push((
                relative.to_path_buf(),
                Some(fs::read(path).expect("read diagnostic fixture bytes")),
            ));
        }
    }
    let mut snapshot = Vec::new();
    visit(root, root, &mut snapshot);
    snapshot.sort_by(|left, right| left.0.cmp(&right.0));
    snapshot
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root should exist")
}

fn read_repo_file(path: &str) -> String {
    fs::read_to_string(repo_root().join(path))
        .unwrap_or_else(|err| panic!("failed to read {path}: {err}"))
}

fn read_production_shell_source_without_inline_tests(path: &Path) -> String {
    let source = fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("failed to read production source {}: {err}", path.display()));
    let cutoff = source.find("#[cfg(test)]").unwrap_or(source.len());
    source[..cutoff].to_string()
}

fn collect_rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let entries = fs::read_dir(&path)
            .unwrap_or_else(|err| panic!("failed to read directory {}: {err}", path.display()));
        for entry in entries {
            let entry = entry.unwrap_or_else(|err| {
                panic!("failed to enumerate directory {}: {err}", path.display())
            });
            let entry_path = entry.path();
            if entry_path.is_dir() {
                stack.push(entry_path);
            } else if entry_path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                files.push(entry_path);
            }
        }
    }
    files.sort();
    files
}

fn parse_json_output(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON")
}

fn assert_malformed_world_identity_failure(
    output: &Output,
    agent_id: &str,
    orchestration_session_id: &str,
    run_id: &str,
    ts: &str,
) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "status should fail closed on malformed world identity: {output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).trim().is_empty(),
        "malformed world identity failures should not print stdout: {output:?}"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    for needle in [
        "malformed world identity",
        &format!("agent_id={agent_id}"),
        &format!("orchestration_session_id={orchestration_session_id}"),
        &format!("run_id={run_id}"),
        &format!("ts={ts}"),
    ] {
        assert!(
            stderr.contains(needle),
            "stderr must contain `{needle}` for malformed world identity failures: {stderr}"
        );
    }
}

fn assert_doctor_fails_at_orchestrator_selection(output: &Output, expected_reason: &str) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "doctor should fail closed at orchestrator_selection: {output:?}"
    );

    let json = parse_json_output(output);
    assert_eq!(json.get("healthy").and_then(Value::as_bool), Some(false));
    assert_eq!(json.get("fail_closed").and_then(Value::as_bool), Some(true));

    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    let observed: Vec<&str> = checks
        .iter()
        .map(|check| {
            check
                .pointer("/check")
                .and_then(Value::as_str)
                .expect("check id should be a string")
        })
        .collect();
    assert_eq!(
        observed,
        vec!["inventory_scan", "orchestrator_selection"],
        "doctor must stop before policy_allowlist/world_boundary on orchestrator failures: {json}"
    );
    assert_eq!(
        checks[1].pointer("/status").and_then(Value::as_str),
        Some("fail")
    );
    assert_eq!(
        checks[1].pointer("/reason").and_then(Value::as_str),
        Some(expected_reason),
        "doctor must publish the exact orchestrator denial reason: {json}"
    );
    assert!(
        json.get("orchestrator").is_none() || json["orchestrator"].is_null(),
        "failed orchestrator selection must not publish an orchestrator summary: {json}"
    );
}

fn assert_parent_resolution_fail_closed(
    output: &Output,
    command: &str,
    expected_stderr_fragments: &[&str],
) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "{command} must fail closed on broken orchestrator parent resolution: {output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).trim().is_empty(),
        "{command} failures must not emit stdout: {output:?}"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    for needle in expected_stderr_fragments {
        assert!(
            stderr.contains(needle),
            "{command} stderr must contain `{needle}`: {stderr}"
        );
    }
}

fn assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
    fixture: &AgentSuccessorFixture,
    expected_stderr_fragments: &[&str],
) {
    for args in [
        vec!["agent", "toolbox", "status", "--json"],
        vec!["agent", "toolbox", "env", "--json"],
    ] {
        let output = fixture.run(&args);
        assert_parent_resolution_fail_closed(&output, &args.join(" "), expected_stderr_fragments);
    }
}

fn assert_status_succeeds_with_expected_warnings(
    output: &Output,
    expected_warning_fragments: &[&str],
) -> Value {
    assert!(
        output.status.success(),
        "agent status should stay readable on degraded parent/session state: {output:?}"
    );
    let json = parse_json_output(output);
    let warnings = json["warnings"]
        .as_array()
        .expect("warnings should be an array");
    for needle in expected_warning_fragments {
        assert!(
            warnings
                .iter()
                .filter_map(Value::as_str)
                .any(|warning| warning.contains(needle)),
            "status warnings must contain `{needle}`: {json}"
        );
    }
    json
}

fn assert_status_fails_closed_with_stderr(
    output: &Output,
    agent_id: &str,
    orchestration_session_id: &str,
    run_id: &str,
    expected_stderr_fragments: &[&str],
) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "agent status must fail closed for malformed selected-surface fixtures: {output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).trim().is_empty(),
        "fail-closed selected-surface status fixtures must not emit stdout: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    for needle in [
        format!("agent_id={agent_id}"),
        format!("orchestration_session_id={orchestration_session_id}"),
        format!("run_id={run_id}"),
    ] {
        assert!(
            stderr.contains(&needle),
            "stderr must contain `{needle}`: {stderr}"
        );
    }
    for needle in expected_stderr_fragments {
        assert!(
            stderr.contains(needle),
            "stderr must contain `{needle}`: {stderr}"
        );
    }
}

fn find_session_by_agent<'a>(sessions: &'a [Value], agent_id: &str) -> &'a Value {
    sessions
        .iter()
        .find(|session| session.pointer("/agent_id").and_then(Value::as_str) == Some(agent_id))
        .unwrap_or_else(|| panic!("expected session row for agent `{agent_id}`"))
}

fn find_session_by_agent_and_orchestration_session<'a>(
    sessions: &'a [Value],
    agent_id: &str,
    orchestration_session_id: &str,
) -> &'a Value {
    let matches_agent = |session: &&Value| {
        session.pointer("/agent_id").and_then(Value::as_str) == Some(agent_id)
            && session
                .pointer("/orchestration_session_id")
                .and_then(Value::as_str)
                == Some(orchestration_session_id)
    };

    sessions.iter().find(matches_agent).unwrap_or_else(|| {
        panic!(
            "expected session row for agent `{agent_id}` in orchestration session `{orchestration_session_id}`"
        )
    })
}

fn find_session_by_participant<'a>(sessions: &'a [Value], participant_id: &str) -> &'a Value {
    sessions
        .iter()
        .find(|session| {
            session.pointer("/participant_id").and_then(Value::as_str) == Some(participant_id)
        })
        .unwrap_or_else(|| panic!("expected session row for participant `{participant_id}`"))
}

fn find_text_session_line<'a>(stdout: &'a str, agent_id: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| {
            line.split_whitespace()
                .any(|field| field == format!("agent_id={agent_id}"))
        })
        .unwrap_or_else(|| panic!("expected text session row for agent `{agent_id}`"))
}

fn assert_substrings_in_order(haystack: &str, needles: &[&str]) {
    let mut search_from = 0;
    for needle in needles {
        let relative = haystack[search_from..]
            .find(needle)
            .unwrap_or_else(|| panic!("expected `{needle}` in order within `{haystack}`"));
        search_from += relative + needle.len();
    }
}

fn seed_nested_gateway_status_fixture(fixture: &AgentSuccessorFixture) {
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-world
"#,
    );
    fixture.write_global_policy_patch(
        r#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

agents:
  allowed_backends:
    - "cli:claude_code-world"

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
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "world", true, true, true),
    );
}

#[test]
fn plural_agents_namespace_keeps_validate_as_the_only_compatibility_leaf() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "codex.yaml",
        &cli_agent_file_v3("codex", "world", true, false, true),
    );

    let validate = fixture.run(&["agents", "validate"]);
    assert!(
        validate.status.success(),
        "substrate agents validate must remain supported: {validate:?}"
    );

    for alias in [
        ["agents", "list"],
        ["agents", "status"],
        ["agents", "doctor"],
    ] {
        let output = fixture.run(&alias);
        assert_eq!(
            output.status.code(),
            Some(2),
            "`substrate {}` must remain an invalid plural alias: {output:?}",
            alias.join(" ")
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("unrecognized subcommand")
                || stderr.contains("unexpected argument")
                || stderr.contains("Usage:"),
            "plural alias failure should be a CLI usage error\nstderr: {stderr}"
        );
    }
}

#[test]
fn agent_list_json_locks_backend_id_derivation_role_and_omission_rules() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();

    let output = fixture.run(&["agent", "list", "--json"]);
    assert!(
        output.status.success(),
        "substrate agent list --json should succeed for a valid successor fixture: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.get("disabled").and_then(Value::as_bool),
        Some(false),
        "list output must report agents enabled: {json}"
    );
    assert_eq!(
        json.pointer("/scope_filter").and_then(Value::as_str),
        Some("any"),
        "default list scope filter must be `any`: {json}"
    );
    assert!(
        json.pointer("/role_filter")
            .is_some_and(serde_json::Value::is_null),
        "list output must publish a null role filter when --role is absent: {json}"
    );

    let agents = json["agents"]
        .as_array()
        .expect("agents should be an array");
    assert_eq!(
        agents.len(),
        2,
        "fixture should produce exactly two agents: {json}"
    );

    let orchestrator = agents
        .iter()
        .find(|agent| {
            agent.pointer("/agent_id").and_then(Value::as_str) == Some("claude_code-host")
        })
        .expect("orchestrator row should exist");
    assert_eq!(
        orchestrator.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:claude_code-host"),
        "backend_id must be derived as <kind>:<agent_id>: {orchestrator}"
    );
    assert_eq!(
        orchestrator.pointer("/role").and_then(Value::as_str),
        Some("orchestrator"),
        "role must remain a separate field from backend_id: {orchestrator}"
    );
    assert_eq!(
        orchestrator
            .pointer("/execution/scope")
            .and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        orchestrator
            .pointer("/capabilities_summary/llm")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        orchestrator
            .pointer("/capabilities_summary/mcp_client")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        orchestrator.pointer("/protocol").and_then(Value::as_str),
        Some("substrate.agent.session")
    );

    let member = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-world"))
        .expect("member row should exist");
    assert_eq!(
        member.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-world"),
        "member backend_id must be derived as <kind>:<agent_id>: {member}"
    );
    assert!(
        member
            .pointer("/role")
            .is_some_and(serde_json::Value::is_null),
        "non-orchestrator rows must keep role separate and unassigned: {member}"
    );
    assert_eq!(
        member.pointer("/execution/scope").and_then(Value::as_str),
        Some("world")
    );

    for agent in agents {
        for forbidden in ["provider", "auth_authority", "world_id", "world_generation"] {
            assert!(
                agent.get(forbidden).is_none(),
                "agent list rows must omit `{forbidden}`: {agent}"
            );
        }
    }
}

#[test]
fn agent_list_json_materializes_workspace_version_3_single_placement_shadow() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:codex-world
"#,
    );
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    fixture.write_agent_file(
        "codex.yaml",
        &cli_agent_file_v3("codex", "host", true, false, true),
    );
    let workspace_agents_dir = fixture.workspace_root.join(".substrate").join("agents");
    fs::create_dir_all(&workspace_agents_dir).expect("create workspace agents directory");
    fs::write(
        workspace_agents_dir.join("codex.yaml"),
        cli_agent_file_v3("codex", "world", true, false, true),
    )
    .expect("write workspace version 3 agent file");

    let output = fixture.run(&["agent", "list", "--json"]);
    assert!(
        output.status.success(),
        "agent list should surface the workspace version 3 single-placement shadow: {output:?}"
    );

    let json = parse_json_output(&output);
    let agents = json["agents"]
        .as_array()
        .expect("agents should be an array");
    assert!(
        agents.iter().all(|agent| !matches!(
            agent.pointer("/agent_id").and_then(Value::as_str),
            Some("codex") | Some("codex-host")
        )),
        "workspace version 3 world truth must suppress the stale host-scoped codex row: {agents:?}"
    );
    let codex = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-world"))
        .expect("shadowed codex world row should exist");
    assert_eq!(
        codex.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-world"),
        "Packet 2 must surface the placement-qualified exact backend id for single-placement version 3 inventory: {codex}"
    );
    assert_eq!(
        codex.pointer("/display_label").and_then(Value::as_str),
        Some("codex (world)")
    );
    assert_eq!(
        codex.pointer("/execution/scope").and_then(Value::as_str),
        Some("world"),
        "workspace version 3 shadow must surface the selected world placement through the placement-qualified row: {codex}"
    );
}

#[test]
fn agent_list_json_host_only_workspace_version_3_shadow_suppresses_stale_global_world_row() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:codex-host
    - cli:codex-world
"#,
    );
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    fixture.write_agent_file(
        "codex.yaml",
        &cli_agent_file_v3_host_and_world("codex", true, false),
    );
    let workspace_agents_dir = fixture.workspace_root.join(".substrate").join("agents");
    fs::create_dir_all(&workspace_agents_dir).expect("create workspace agents directory");
    fs::write(
        workspace_agents_dir.join("codex.yaml"),
        cli_agent_file_v3("codex", "host", true, false, true),
    )
    .expect("write workspace version 3 host agent file");

    let output = fixture.run(&["agent", "list", "--json"]);
    assert!(
        output.status.success(),
        "agent list should surface the workspace host-only version 3 shadow: {output:?}"
    );

    let json = parse_json_output(&output);
    let agents = json["agents"]
        .as_array()
        .expect("agents should be an array");
    let codex = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-host"))
        .expect("shadowed codex host row should exist");
    assert_eq!(
        codex.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-host"),
        "Packet 2 must surface the placement-qualified exact backend id for single-placement version 3 inventory: {codex}"
    );
    assert_eq!(
        codex.pointer("/display_label").and_then(Value::as_str),
        Some("codex (host)")
    );
    assert_eq!(
        codex.pointer("/execution/scope").and_then(Value::as_str),
        Some("host"),
        "workspace version 3 shadow must surface the selected host placement through the placement-qualified row: {codex}"
    );
    assert!(
        agents
            .iter()
            .all(|agent| agent.pointer("/agent_id").and_then(Value::as_str) != Some("codex-world")),
        "workspace host-only version 3 truth must suppress the stale global world row: {agents:?}"
    );
}

#[test]
fn agent_list_json_host_only_workspace_version_3_shadow_suppresses_lower_root_v3_world_row() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:codex-host
    - cli:codex-world
"#,
    );
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    fixture.write_agent_file(
        "codex.yaml",
        r#"version: 3
id: codex
config:
  kind: cli
  enabled: true
  protocol: substrate.agent.session
  placements:
    host:
      enabled: true
      selection: {harness: codex, provider: openai, connection_profile: "built_in:codex-subscription", model: codex-mini-latest}
      cli:
        runtime_family: codex
        binary: sh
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
    world:
      enabled: true
      selection: {harness: codex, provider: openai, connection_profile: "built_in:codex-subscription", model: codex-mini-latest}
      cli:
        runtime_family: codex
        binary: /var/lib/substrate/world-deps/bin/codex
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
"#,
    );
    let workspace_agents_dir = fixture.workspace_root.join(".substrate").join("agents");
    fs::create_dir_all(&workspace_agents_dir).expect("create workspace agents directory");
    fs::write(
        workspace_agents_dir.join("codex.yaml"),
        cli_agent_file_v3("codex", "host", true, false, true),
    )
    .expect("write workspace host-only v3 agent file");

    let output = fixture.run(&["agent", "list", "--json"]);
    assert!(
        output.status.success(),
        "agent list should surface the workspace host-only version 3 shadow over lower-root v3 truth: {output:?}"
    );

    let json = parse_json_output(&output);
    let agents = json["agents"]
        .as_array()
        .expect("agents should be an array");
    let codex = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-host"))
        .expect("workspace codex-host row should exist");
    assert_eq!(
        codex.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert!(
        agents
            .iter()
            .all(|agent| agent.pointer("/agent_id").and_then(Value::as_str) != Some("codex-world")),
        "workspace host-only version 3 truth must suppress the stale lower-root v3 world row: {agents:?}"
    );
}

#[test]
fn agent_list_surfaces_multi_enabled_version_3_inventory_with_exact_backend_ids() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:claude_code-host
"#,
    );
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    fixture.write_agent_file(
        "codex.yaml",
        r#"version: 3
id: codex
config:
  kind: cli
  enabled: true
  protocol: substrate.agent.session
  placements:
    host:
      enabled: true
      selection: {harness: codex, provider: openai, connection_profile: "built_in:codex-subscription", model: codex-mini-latest}
      cli:
        runtime_family: codex
        binary: sh
        mode: persistent
      capabilities:
        llm: true
    world:
      enabled: true
      selection: {harness: codex, provider: openai, connection_profile: "built_in:codex-subscription", model: codex-mini-latest}
      cli:
        runtime_family: codex
        binary: /var/lib/substrate/world-deps/bin/codex
        mode: persistent
      capabilities:
        llm: true
"#,
    );

    let output = fixture.run(&["agent", "list", "--json"]);
    assert!(
        output.status.success(),
        "agent list should surface both placement-qualified version 3 rows after Packet 2: {output:?}"
    );

    let json = parse_json_output(&output);
    let agents = json["agents"]
        .as_array()
        .expect("agents should be an array");
    let codex_host = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-host"))
        .expect("codex-host row should exist");
    let codex_member = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-world"))
        .expect("codex-world row should exist");
    assert!(
        agents.iter().all(|agent| {
            !matches!(
                agent.pointer("/agent_id").and_then(Value::as_str),
                Some("codex") | Some("codex_world")
            )
        }),
        "legacy split ids must not remain live once placement-qualified exact ids are surfaced: {agents:?}"
    );
    assert_eq!(
        codex_host.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(
        codex_host.pointer("/display_label").and_then(Value::as_str),
        Some("codex (host)")
    );
    assert_eq!(
        codex_host
            .pointer("/eligibility/state")
            .and_then(Value::as_str),
        Some("denied")
    );
    assert_eq!(
        codex_host
            .pointer("/eligibility/reason")
            .and_then(Value::as_str),
        Some("cli:codex-host is not allowlisted by effective policy agents.allowed_backends")
    );
    assert_eq!(
        codex_member.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        codex_member
            .pointer("/display_label")
            .and_then(Value::as_str),
        Some("codex (world)")
    );
    assert_eq!(
        codex_member
            .pointer("/eligibility/state")
            .and_then(Value::as_str),
        Some("denied")
    );
    assert_eq!(
        codex_member
            .pointer("/eligibility/reason")
            .and_then(Value::as_str),
        Some("cli:codex-world is not allowlisted by effective policy agents.allowed_backends")
    );
}

#[test]
fn agent_status_json_uses_locked_top_level_field_names() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "substrate agent status --json should succeed for a valid successor fixture: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.get("disabled").and_then(Value::as_bool),
        Some(false),
        "status output must report agents enabled: {json}"
    );
    assert_eq!(
        json.pointer("/scope_filter").and_then(Value::as_str),
        Some("any"),
        "default status scope filter must be `any`: {json}"
    );
    assert!(
        json.pointer("/role_filter")
            .is_some_and(serde_json::Value::is_null),
        "status output must publish a null role filter when --role is absent: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator_agent_id")
            .and_then(Value::as_str),
        Some("claude_code-host"),
        "status output must report orchestrator_agent_id as the selected inventory id: {json}"
    );
    assert!(
        json.get("sessions").is_some_and(Value::is_array),
        "status output must expose `sessions` as an array: {json}"
    );
    assert!(
        json.get("nested_llm_records").is_some_and(Value::is_array),
        "status output must expose `nested_llm_records` as an array: {json}"
    );
}

#[test]
fn agent_toolbox_status_json_reports_template_when_no_active_orchestrator_session_exists() {
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_toolbox_contracts("uds");
    let expected_template = if cfg!(target_os = "linux") {
        use sha2::{Digest, Sha256};
        fn toolbox_lane_digest(domain: &str, parts: &[&[u8]]) -> String {
            let mut hash = Sha256::new();
            hash.update(domain.as_bytes());
            for part in parts {
                hash.update((part.len() as u64).to_be_bytes());
                hash.update(part);
            }
            hash.finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        }
        let home = fixture.substrate_home.as_os_str().as_encoded_bytes();
        let uid = unsafe { libc::geteuid() };
        let uid_bytes = uid.to_be_bytes();
        let store = toolbox_lane_digest(
            "substrate.host-execution-episode.legacy-store-path.v1",
            &[home],
        );
        let namespace = toolbox_lane_digest(
            "substrate.host-execution-episode.store-path.v1",
            &[home, &uid_bytes, store.as_bytes()],
        );
        let endpoint = toolbox_lane_digest(
            "substrate.host-execution-episode.toolbox-path.v1",
            &[
                home,
                &uid_bytes,
                store.as_bytes(),
                b"<orchestration_session_id>",
                b"legacy-participant-projection",
                b"legacy-toolbox-projection",
            ],
        );
        let suffix = PathBuf::from(format!("u{uid}"))
            .join(&namespace[..16])
            .join(format!("{}.sock", &endpoint[..32]));
        let preferred = fixture
            .substrate_home
            .join("run/agent-toolbox")
            .join(&suffix);
        let path = if preferred.as_os_str().len() > TOOLBOX_UNIX_PATH_FALLBACK_THRESHOLD {
            PathBuf::from(format!("/tmp/substrate-agent-toolbox-u{uid}"))
                .join(&namespace[..16])
                .join(format!("{}.sock", &endpoint[..32]))
        } else {
            preferred
        };
        format!("unix://{}", path.display())
    } else {
        expected_toolbox_endpoint_template(&fixture.substrate_home)
    };

    let output = toolbox_lane_capture_cli(&fixture, "agent toolbox status --json", || {
        fixture.run(&["agent", "toolbox", "status", "--json"])
    });
    assert!(
        output.status.success(),
        "toolbox status should succeed when the surface is enabled but no session is active: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/toolbox_enabled").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        json.pointer("/toolbox_version").and_then(Value::as_u64),
        Some(1)
    );
    assert_eq!(
        json.pointer("/transport").and_then(Value::as_str),
        Some("uds")
    );
    assert_eq!(
        json.pointer("/eligibility/state").and_then(Value::as_str),
        Some("dependency_unavailable")
    );
    assert!(
        json.pointer("/active_orchestration_session_id")
            .is_some_and(Value::is_null),
        "status must publish a null active session id when no orchestrator session is active: {json}"
    );
    assert!(
        json.pointer("/endpoint").is_none() || json["endpoint"].is_null(),
        "status must omit a concrete endpoint when no session exists: {json}"
    );
    assert_eq!(
        json.pointer("/endpoint_template").and_then(Value::as_str),
        Some(expected_template.as_str()),
        "UDS status must expose the deterministic endpoint template: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/agent_id")
            .and_then(Value::as_str),
        Some("claude_code-host")
    );
    assert_eq!(
        json.pointer("/orchestrator/backend_id")
            .and_then(Value::as_str),
        Some("cli:claude_code-host")
    );
    assert_eq!(
        json.pointer("/orchestrator/role").and_then(Value::as_str),
        Some("orchestrator")
    );
    assert_eq!(
        json.pointer("/orchestrator/execution/scope")
            .and_then(Value::as_str),
        Some("host")
    );
    assert!(
        json.get("active_world_binding").is_none(),
        "toolbox status must omit active_world_binding when no active session is live: {json}"
    );
}

#[test]
fn agent_toolbox_status_json_publishes_non_codex_live_tool_posture_without_overclaiming_parity() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");

    let output = fixture.run(&["agent", "toolbox", "status", "--json"]);
    assert!(
        output.status.success(),
        "toolbox status should stay readable for a selected claude_code orchestrator: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/orchestrator/backend_id")
            .and_then(Value::as_str),
        Some("cli:claude_code-host"),
        "toolbox status must keep the exact selected backend visible: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/live_tool_support/runtime_family")
            .and_then(Value::as_str),
        Some("claude_code")
    );
    assert_eq!(
        json.pointer("/orchestrator/live_tool_support/validation_state")
            .and_then(Value::as_str),
        Some("smoke_validated"),
        "toolbox status must publish the validated selected-host claude_code posture once Slice 54 parity is landed: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/live_tool_support/support_state")
            .and_then(Value::as_str),
        Some("selected_runtime_supported"),
        "toolbox status must report selected-host claude_code parity without widening the claim beyond that scope: {json}"
    );
    assert!(
        json.pointer("/orchestrator/live_tool_support/reason")
            .and_then(Value::as_str)
            .is_some_and(|reason| reason.contains("selected-runtime host-tool parity gate is open")),
        "toolbox status must explain the validated selected-host claude_code posture truthfully: {json}"
    );
}

#[test]
fn agent_toolbox_env_requires_an_active_orchestrator_session() {
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_toolbox_contracts("uds");

    let output = toolbox_lane_capture_cli(&fixture, "agent toolbox env --json", || {
        fixture.run(&["agent", "toolbox", "env", "--json"])
    });
    assert_eq!(
        output.status.code(),
        Some(3),
        "toolbox env must fail with dependency-unavailable when no orchestrator session is active: {output:?}"
    );
    assert!(
        output.stdout.is_empty(),
        "failed toolbox env commands must not emit stdout: {output:?}"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(if cfg!(target_os = "linux") {
            "no live host-scoped HSA orchestrator participant found"
        } else {
            "no live host-scoped orchestrator participant found"
        }),
        "stderr must explain the missing active session: {stderr}"
    );
}

#[test]
fn agent_toolbox_env_trace_history_does_not_authorize_active_session() {
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_toolbox_contracts("uds");
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-06T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-host",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-host",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "data": { "message": "orchestrator session is live" }
        }),
        json!({
            "ts": "2026-04-06T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f99",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:claude_code",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "data": { "message": "newer orchestrator session is live" }
        }),
    ]);

    let output = toolbox_lane_capture_cli(&fixture, "agent toolbox env --json", || {
        fixture.run(&["agent", "toolbox", "env", "--json"])
    });
    assert_eq!(
        output.status.code(),
        Some(3),
        "trace history must not authorize an active toolbox session: {output:?}"
    );
    assert!(
        output.stdout.is_empty(),
        "failed toolbox env commands must not emit stdout: {output:?}"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(if cfg!(target_os = "linux") {
            "no live host-scoped HSA orchestrator participant found"
        } else {
            "no live host-scoped orchestrator participant found"
        }),
        "trace-only active history must fail closed at the authoritative live manifest boundary: {stderr}"
    );
}

// These selected Host cases require a live owner; legacy fixture records are diagnostic only.
#[cfg(target_os = "linux")]
struct ToolboxLaneFixture {
    fixture: Option<AgentSuccessorFixture>,
    preserve: bool,
}

#[cfg(target_os = "linux")]
impl std::ops::Deref for ToolboxLaneFixture {
    type Target = AgentSuccessorFixture;

    fn deref(&self) -> &Self::Target {
        self.fixture.as_ref().expect("owned selected Host fixture")
    }
}

#[cfg(target_os = "linux")]
impl Drop for ToolboxLaneFixture {
    fn drop(&mut self) {
        if self.preserve || std::thread::panicking() {
            if let Some(fixture) = self.fixture.take() {
                let AgentSuccessorFixture { _temp, .. } = fixture;
                eprintln!("TOOLBOX_LANE_FIXTURE_PRESERVED {:?}", _temp.keep());
            }
        }
    }
}

#[cfg(target_os = "linux")]
struct ToolboxLaneLiveHost {
    child: Option<std::process::Child>,
    reaped: Option<std::process::ExitStatus>,
    cleanup_started: bool,
    release: PathBuf,
    stdout: PathBuf,
    stderr: PathBuf,
    session: String,
    authority: Value,
    root_bytes: Vec<u8>,
    root_store: String,
    root_revision: u64,
    endpoint: String,
    global_policy: Vec<u8>,
    workspace_policy: Vec<u8>,
}

#[cfg(target_os = "linux")]
impl std::fmt::Debug for ToolboxLaneLiveHost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ToolboxLaneLiveHost")
            .field("child", &self.child)
            .field("reaped", &self.reaped)
            .field("session", &self.session)
            .field("root_store", &self.root_store)
            .field("root_revision", &self.root_revision)
            .finish_non_exhaustive()
    }
}

#[cfg(target_os = "linux")]
impl ToolboxLaneLiveHost {
    fn toolbox_lane_cleanup(&mut self) -> Result<std::process::ExitStatus, String> {
        if let Some(status) = self.reaped {
            return Ok(status);
        }
        if self.cleanup_started {
            return Err("owned Start cleanup already attempted; reconcile the same job".into());
        }
        self.cleanup_started = true;
        fs::write(&self.release, "release")
            .map_err(|error| format!("release selected fake CLI: {error}"))?;
        let child = self.child.as_mut().ok_or("owned Start handle missing")?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.reaped = Some(status);
                    return Ok(status);
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Ok(None) => break,
                Err(error) => return Err(format!("poll owned Start failed: {error}")),
            }
        }
        // The still-owned Child has not been reaped; no external PID is consulted.
        if let Err(error) = child.kill() {
            return match child.try_wait() {
                Ok(Some(status)) => { self.reaped = Some(status); Err(format!("owned Start exceeded its grace period; termination returned {error}; reaped={status}")) }
                outcome => Err(format!("owned Start termination failed after its grace period: {error}; reap={outcome:?}")),
            };
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.reaped = Some(status);
                    return Err(format!("owned Start exceeded its grace period and was reaped after termination: {status}"));
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(25))
                }
                outcome => {
                    return Err(format!(
                    "owned Start unreaped after termination: {outcome:?}; reconcile the same job"
                ))
                }
            }
        }
    }

    fn toolbox_lane_finish(&mut self) {
        let status = self
            .toolbox_lane_cleanup()
            .unwrap_or_else(|error| panic!("{error}"));
        let stdout = fs::read(&self.stdout).expect("read Start stdout");
        let stderr = fs::read(&self.stderr).expect("read Start stderr");
        assert!(
            status.success(),
            "selected Start failed: status={status} stdout={} stderr={}",
            String::from_utf8_lossy(&stdout),
            String::from_utf8_lossy(&stderr)
        );
    }
}

#[cfg(target_os = "linux")]
impl Drop for ToolboxLaneLiveHost {
    fn drop(&mut self) {
        if let Err(error) = self.toolbox_lane_cleanup() {
            eprintln!("TOOLBOX_LANE_OWNED_START_CLEANUP_FAILED {error}; preserve fixture and reconcile the same job");
        }
    }
}

// Independently bind the observable endpoint to the current HSA episode identity.
#[cfg(target_os = "linux")]
fn toolbox_lane_expected_episode_endpoint(
    home: &Path,
    store: &str,
    session: &str,
    participant: &str,
) -> (String, String) {
    use sha2::{Digest, Sha256};
    fn toolbox_lane_identity_digest(domain: &str, parts: &[&[u8]]) -> String {
        let mut digest = Sha256::new();
        digest.update(domain.as_bytes());
        for part in parts {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part);
        }
        format!("{:x}", digest.finalize())
    }
    let episode = format!(
        "hee_{}",
        &toolbox_lane_identity_digest(
            "substrate.host-execution-episode.identity.v1",
            &[
                store.as_bytes(),
                session.as_bytes(),
                participant.as_bytes(),
                b"runtime-toolbox",
                participant.as_bytes()
            ],
        )[..32]
    );
    let uid = unsafe { libc::geteuid() };
    let uid_bytes = uid.to_be_bytes();
    let home_bytes = home.as_os_str().as_encoded_bytes();
    let namespace = toolbox_lane_identity_digest(
        "substrate.host-execution-episode.store-path.v1",
        &[home_bytes, &uid_bytes, store.as_bytes()],
    );
    let identity = toolbox_lane_identity_digest(
        "substrate.host-execution-episode.toolbox-path.v1",
        &[
            home_bytes,
            &uid_bytes,
            store.as_bytes(),
            session.as_bytes(),
            participant.as_bytes(),
            episode.as_bytes(),
        ],
    );
    let suffix = PathBuf::from(format!("u{uid}"))
        .join(&namespace[..16])
        .join(format!("{}.sock", &identity[..32]));
    let preferred = home.join("run/agent-toolbox").join(&suffix);
    let path = if preferred.as_os_str().len() > TOOLBOX_UNIX_PATH_FALLBACK_THRESHOLD {
        PathBuf::from(format!("/tmp/substrate-agent-toolbox-u{uid}"))
            .join(&namespace[..16])
            .join(format!("{}.sock", &identity[..32]))
    } else {
        preferred
    };
    (episode, format!("unix://{}", path.display()))
}

#[cfg(target_os = "linux")]
fn toolbox_lane_fake_image(path: &Path) -> (u64, u64, String) {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .expect("open selected fake CLI without following a link");
    let metadata = file.metadata().expect("inspect selected fake CLI");
    assert!(metadata.is_file());
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .expect("read selected fake CLI");
    (
        metadata.dev(),
        metadata.ino(),
        format!("{:x}", Sha256::digest(&bytes)),
    )
}

#[cfg(target_os = "linux")]
fn toolbox_lane_selected_host(fixture: &AgentSuccessorFixture) -> ToolboxLaneLiveHost {
    toolbox_lane_selected_parent(fixture, None)
}

// Reuse the owned native Start and cleanup guard for a requested World parent.
#[cfg(target_os = "linux")]
fn toolbox_lane_selected_parent(
    fixture: &AgentSuccessorFixture,
    world_socket: Option<&Path>,
) -> ToolboxLaneLiveHost {
    use std::os::unix::fs::FileTypeExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let world = world_socket.is_some();
    let dir = fixture.home.join(if world {
        "toolbox-lane-selected-world"
    } else {
        "toolbox-lane-selected-host"
    });
    fs::create_dir(&dir).expect("create selected host fixture");
    let fake = dir.join(if world {
        "fake-codex.sh"
    } else {
        "fake-claude.sh"
    });
    let fake_body = if world {
        r##"#!/bin/sh
set -eu
dir=${0%/*}
count=0
if [ -f "$dir/count" ]; then count=$(cat "$dir/count"); fi
count=$((count + 1))
printf '%s' "$count" > "$dir/count"
printf '%s\n' "$@" > "$dir/args"
cat > "$dir/stdin"
endpoint=${SUBSTRATE_AGENT_TOOLBOX_ENDPOINT-}
bound=0
case "$endpoint" in unix://*) [ -S "${endpoint#unix://}" ] && bound=1 ;; esac
printf '%s\n%s\n' "$endpoint" "$bound" > "$dir/endpoint"
printf '%s\n' '{"type":"thread.started","thread_id":"thread-test"}' '{"type":"turn.started","thread_id":"thread-test","turn_id":"turn-1"}'
: > "$dir/ready"
n=0
while [ ! -f "$dir/release" ] && [ "$n" -lt 300 ]; do sleep 0.1; n=$((n + 1)); done
[ -f "$dir/release" ] || exit 92
printf '%s\n' '{"type":"item.completed","thread_id":"thread-test","turn_id":"turn-1","item_id":"msg-1","status":"completed","item_type":"agent_message","content":{"text":"startup prompt success"}}' '{"type":"turn.completed","thread_id":"thread-test","turn_id":"turn-1"}'
"##
    } else {
        r##"#!/bin/sh
set -eu
dir=${0%/*}
endpoint=${SUBSTRATE_AGENT_TOOLBOX_ENDPOINT-}
bound=0
case "$endpoint" in unix://*) [ -S "${endpoint#unix://}" ] && bound=1 ;; esac
printf '%s\n%s\n' "$endpoint" "$bound" > "$dir/endpoint"
: > "$dir/ready"
n=0
while [ ! -f "$dir/release" ] && [ "$n" -lt 300 ]; do sleep 0.1; n=$((n + 1)); done
[ -f "$dir/release" ] || exit 92
printf '%s\n' '{"type":"system","subtype":"init","session_id":"thread-test"}' '{"type":"assistant","session_id":"thread-test","message":{"content":[{"type":"text","text":"startup prompt success"}]}}' '{"type":"user","session_id":"thread-test","message":{"content":[{"type":"text","text":"ack"}]}}' '{"type":"result","subtype":"success","session_id":"thread-test","is_error":false}'
"##
    };
    fs::write(&fake, fake_body).expect("write finite selected fake CLI");
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755))
        .expect("make fake CLI executable");
    if world {
        fixture.write_global_config_patch("agents:\n  enabled: true\n  hub:\n    orchestrator_agent_id: codex-host\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n");
        let host = cli_agent_file_v3_with_session_contract(
            "codex",
            "host",
            true,
            false,
            true,
            "codex",
            SessionContractOptions {
                binary: fake.to_str().unwrap(),
                ..SessionContractOptions::default()
            },
        );
        let guest = cli_agent_file_v3("codex", "world", true, false, true);
        let mut agent: serde_yaml::Value = serde_yaml::from_str(&host).unwrap();
        let guest: serde_yaml::Value = serde_yaml::from_str(&guest).unwrap();
        agent["config"]["placements"]["world"] = guest["config"]["placements"]["world"].clone();
        fixture.write_agent_file("codex.yaml", &serde_yaml::to_string(&agent).unwrap());
    } else {
        fixture.write_global_config_patch("agents:\n  enabled: true\n  hub:\n    orchestrator_agent_id: claude_code-host\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n");
        fixture.write_agent_file(
            "claude_code-host.yaml",
            &cli_agent_file_v3_with_session_contract(
                "claude_code",
                "host",
                true,
                true,
                true,
                "claude_code",
                SessionContractOptions {
                    binary: fake.to_str().expect("UTF-8 fixture path"),
                    ..SessionContractOptions::default()
                },
            ),
        );
    }
    let template = "id: test-policy\nname: Test Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\n";
    let mut workspace: serde_yaml::Value =
        serde_yaml::from_str(template).expect("parse workspace policy");
    let mut global: serde_yaml::Value = if world {
        serde_yaml::from_str(&format!("{template}agents:\n  allowed_backends: [cli:codex-host, cli:codex-world]\n  host_credentials:\n    read:\n      allowed_backends: [cli:codex-host, cli:codex-world]\nllm:\n  allowed_backends: [cli:codex-host, cli:codex-world]\n  constraints:\n    routers: [substrate_gateway]\n    providers: [openai]\n    protocols: [openai.responses]\n    auth_authorities: [codex_subscription]\n  secrets:\n    env_allowed: [SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN, SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID]\n")).unwrap()
    } else {
        let global: serde_yaml::Value = serde_yaml::from_str(&format!("{template}agents:\n  allowed_backends: [cli:claude_code-host]\n  host_credentials:\n    read:\n      allowed_backends: [cli:claude_code-host]\nllm:\n  allowed_backends: [cli:claude_code-host]\n  constraints:\n    routers: [substrate_gateway]\n    providers: [anthropic]\n    protocols: [anthropic.messages]\n    auth_authorities: [anthropic_api_key]\n  secrets:\n    env_allowed: [ANTHROPIC_API_KEY]\n")).expect("parse global policy");
        global
    };
    for policy in [&mut workspace, &mut global] {
        assert_eq!(
            policy["world_fs"]["fail_closed"]["routing"].as_bool(),
            Some(true)
        );
        policy["world_fs"]["fail_closed"]["routing"] = serde_yaml::Value::Bool(false);
    }
    fixture.write_global_policy_patch(
        &serde_yaml::to_string(&global).expect("serialize global policy"),
    );
    fs::write(
        fixture.workspace_root.join(".substrate-profile"),
        serde_yaml::to_string(&workspace).expect("serialize workspace policy"),
    )
    .expect("write workspace policy");
    let global_policy =
        fs::read(fixture.substrate_home.join("policy.yaml")).expect("capture global policy");
    let workspace_policy = fs::read(fixture.workspace_root.join(".substrate-profile"))
        .expect("capture workspace policy");
    let stdout = dir.join("start.stdout");
    let stderr = dir.join("start.stderr");
    let fake_before = toolbox_lane_fake_image(&fake);
    eprintln!("TOOLBOX_LANE_FAKE_BEFORE path={fake:?} image={fake_before:?}");
    let start_args: &[&str] = if world {
        &[
            "agent",
            "start",
            "--backend",
            "cli:codex-world",
            "--scope",
            "world",
            "--prompt",
            "toolbox-lane",
            "--json",
        ]
    } else {
        &[
            "agent",
            "start",
            "--backend",
            "cli:claude_code-host",
            "--prompt",
            "toolbox-lane",
            "--json",
        ]
    };
    let label = start_args.join(" ");
    let mut live = toolbox_lane_capture_cli(fixture, &label, || {
        let child = Command::new(common::binary_path())
            .arg("--install-prefix")
            .arg(&fixture.substrate_home)
            .env("HOME", &fixture.home)
            .env("USERPROFILE", &fixture.home)
            .env("SUBSTRATE_HOME", &fixture.substrate_home)
            .env(
                "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
                &fixture.world_deps_bin,
            )
            .env(
                "SUBSTRATE_MANAGER_MANIFEST",
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/manager_hooks.yaml"),
            )
            .env("SHIM_TRACE_LOG", fixture.substrate_home.join("trace.jsonl"))
            .env_remove("SHIM_ORIGINAL_PATH")
            .env_remove("SUBSTRATE_WORLD")
            .env_remove("SUBSTRATE_WORLD_ENABLED")
            .env_remove("SUBSTRATE_WORLD_ID")
            .env("SUBSTRATE_OVERRIDE_WORLD", "disabled")
            .current_dir(&fixture.workspace_root)
            .envs(world_socket.map(|socket| ("SUBSTRATE_WORLD_SOCKET", socket)))
            .args(start_args)
            .stdin(Stdio::null())
            .stdout(Stdio::from(
                fs::File::create(&stdout).expect("create Start stdout"),
            ))
            .stderr(Stdio::from(
                fs::File::create(&stderr).expect("create Start stderr"),
            ))
            .spawn()
            .expect("spawn owned selected Start");
        ToolboxLaneLiveHost {
            child: Some(child),
            reaped: None,
            cleanup_started: false,
            release: dir.join("release"),
            stdout: stdout.clone(),
            stderr: stderr.clone(),
            session: String::new(),
            authority: Value::Null,
            root_bytes: Vec::new(),
            root_store: String::new(),
            root_revision: 0,
            endpoint: String::new(),
            global_policy,
            workspace_policy,
        }
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    while !dir.join("ready").exists() {
        if let Some(status) = live
            .child
            .as_mut()
            .expect("owned Start child")
            .try_wait()
            .expect("poll selected Start")
        {
            live.reaped = Some(status);
            panic!(
                "selected Start exited before fake CLI readiness: {status}; stderr={}",
                fs::read_to_string(&live.stderr).unwrap_or_default()
            );
        }
        assert!(
            Instant::now() < deadline,
            "selected fake CLI did not become ready"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    let fake_after = toolbox_lane_fake_image(&fake);
    eprintln!("TOOLBOX_LANE_FAKE_AFTER path={fake:?} image={fake_after:?}");
    assert_eq!(
        fake_before, fake_after,
        "selected fake CLI image changed during Start"
    );
    let root_bytes = fs::read(
        fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    )
    .expect("read HSA root at live barrier");
    let root: Value = serde_json::from_slice(&root_bytes).expect("parse the captured HSA root");
    assert_eq!(root["schema_version"].as_u64(), Some(3));
    let sessions = root["session_namespace_map"]
        .as_object()
        .expect("HSA sessions");
    assert_eq!(sessions.len(), 1);
    let (session, record) = sessions.iter().next().expect("selected HSA session");
    assert_eq!(record["kind"].as_str(), Some("Authority"));
    let authority = record["value"].clone();
    assert_eq!(
        authority
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ActiveAttached")
    );
    let participant = authority["active_authoritative_participant_id"]
        .as_str()
        .expect("current HSA participant");
    assert_eq!(
        authority["orchestration_session_id"].as_str(),
        Some(session.as_str())
    );
    let store = root["authority_store_id"].as_str().expect("HSA store id");
    let (episode, expected_endpoint) = toolbox_lane_expected_episode_endpoint(
        &fixture.substrate_home,
        store,
        session,
        participant,
    );
    let endpoint_file =
        fs::read_to_string(dir.join("endpoint")).expect("read selected fake endpoint");
    let mut values = endpoint_file.lines();
    let endpoint = values.next().expect("selected endpoint").to_owned();
    assert_eq!(
        endpoint, expected_endpoint,
        "selected endpoint must bind the exact HSA session, participant and episode {episode}"
    );
    assert_eq!(
        values.next(),
        Some("1"),
        "selected fake must observe a bound socket"
    );
    assert!(values.next().is_none());
    let socket = Path::new(
        endpoint
            .strip_prefix("unix://")
            .expect("Unix toolbox endpoint"),
    );
    assert!(fs::symlink_metadata(socket)
        .expect("inspect live toolbox socket")
        .file_type()
        .is_socket());
    live.session = session.clone();
    live.authority = authority;
    live.root_store = store.to_owned();
    live.root_revision = root["root_revision"].as_u64().expect("HSA root revision");
    live.root_bytes = root_bytes;
    live.endpoint = endpoint;
    live
}

#[cfg(target_os = "linux")]
fn toolbox_lane_assert_current_authority(
    fixture: &AgentSuccessorFixture,
    live: &ToolboxLaneLiveHost,
) {
    use sha2::{Digest, Sha256};
    let current = fs::read(
        fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    )
    .expect("read current HSA root");
    let expected_digest = format!("{:x}", Sha256::digest(&live.root_bytes));
    let observed_digest = format!("{:x}", Sha256::digest(&current));
    eprintln!(
        "TOOLBOX_LANE_ROOT store={} revision={} session={} expected_sha256={} observed_sha256={}",
        live.root_store, live.root_revision, live.session, expected_digest, observed_digest
    );
    assert!(current == live.root_bytes, "complete HSA root changed across toolbox read: store={} revision={} expected_sha256={} observed_sha256={}", live.root_store, live.root_revision, expected_digest, observed_digest);
    let root: Value = serde_json::from_slice(&current).expect("parse current HSA root");
    assert!(
        root["session_namespace_map"][live.session.as_str()]["value"] == live.authority,
        "toolbox reads must retain exact selected HSA authority"
    );
    assert_eq!(
        fs::read(fixture.substrate_home.join("policy.yaml")).expect("read global policy"),
        live.global_policy
    );
    assert_eq!(
        fs::read(fixture.workspace_root.join(".substrate-profile")).expect("read workspace policy"),
        live.workspace_policy
    );
}

#[cfg(target_os = "linux")]
#[test]
fn agent_toolbox_env_prefers_live_manifest_over_trace_fallback() {
    use std::io::Write;

    let mut fixture = ToolboxLaneFixture {
        fixture: Some(AgentSuccessorFixture::new()),
        preserve: true,
    };
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    let mut live = toolbox_lane_selected_host(&fixture);
    let trace_session = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab";
    assert_ne!(live.session, trace_session);
    let mut trace = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(fixture.substrate_home.join("trace.jsonl"))
        .expect("open trace fixture");
    writeln!(trace, "{}", json!({
        "ts": "2099-04-06T00:00:03Z", "event_type": "agent_event",
        "session_id": "ses_agent_hub", "component": "agent-hub", "kind": "status",
        "agent_id": "claude_code-host", "orchestration_session_id": trace_session,
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fac", "backend_id": "cli:claude_code-host",
        "client": "claude_code", "router": "agent_hub", "protocol": "substrate.agent.session",
        "role": "orchestrator", "data": { "message": "trace fallback should lose to live manifest" }
    })).expect("append conflicting trace history");
    toolbox_lane_assert_current_authority(&fixture, &live);
    let status = toolbox_lane_capture_cli(&fixture, "agent toolbox status --json", || {
        fixture.run(&["agent", "toolbox", "status", "--json"])
    });
    toolbox_lane_assert_current_authority(&fixture, &live);
    assert!(status.status.success(), "live toolbox status: {status:?}");
    let status_json = parse_json_output(&status);
    assert_eq!(
        status_json
            .pointer("/eligibility/state")
            .and_then(Value::as_str),
        Some("allowed")
    );
    assert_eq!(
        status_json
            .pointer("/active_orchestration_session_id")
            .and_then(Value::as_str),
        Some(live.session.as_str())
    );
    assert_eq!(
        status_json.pointer("/endpoint").and_then(Value::as_str),
        Some(live.endpoint.as_str())
    );
    toolbox_lane_assert_current_authority(&fixture, &live);
    let output = toolbox_lane_capture_cli(&fixture, "agent toolbox env --json", || {
        fixture.run(&["agent", "toolbox", "env", "--json"])
    });
    toolbox_lane_assert_current_authority(&fixture, &live);
    assert!(
        output.status.success(),
        "toolbox env should prefer the live manifest: {output:?}"
    );
    let json = parse_json_output(&output);
    assert_eq!(json.pointer("/SUBSTRATE_AGENT_TOOLBOX_ENDPOINT").and_then(Value::as_str), Some(live.endpoint.as_str()), "toolbox env must use the authoritative live manifest and ignore trace history for active-session authorization: {json}");
    toolbox_lane_assert_current_authority(&fixture, &live);
    live.toolbox_lane_finish();
    fixture.preserve = false;
}

#[cfg(not(target_os = "linux"))]
#[test]
fn agent_toolbox_env_prefers_live_manifest_over_trace_fallback() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        "ash_live_toolbox",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        Some("ash_live_toolbox"),
        "2026-04-06T00:00:02Z",
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-06T00:00:03Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code-host",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fac",
        "backend_id": "cli:claude_code-host",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "data": { "message": "trace fallback should lose to live manifest" }
    })]);

    let output = fixture.run(&["agent", "toolbox", "env", "--json"]);
    assert!(
        output.status.success(),
        "toolbox env should prefer the live manifest: {output:?}"
    );

    let json = parse_json_output(&output);
    let expected = expected_toolbox_endpoint(
        &fixture.substrate_home,
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
    );
    assert_eq!(
        json.pointer("/SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
            .and_then(Value::as_str),
        Some(expected.as_str()),
        "toolbox env must use the authoritative live manifest and ignore trace history for active-session authorization: {json}"
    );
}

#[test]
fn agent_status_degrades_but_toolbox_fails_closed_when_live_orchestrator_child_has_no_parent_session(
) {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fac",
        "ash_missing_parent",
        "2026-04-06T00:00:02Z",
    );

    let status = fixture.run(&["agent", "status", "--json"]);
    let json = assert_status_succeeds_with_expected_warnings(
        &status,
        &["missing authoritative parent session metadata"],
    );
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "status should keep the visible participant: {json}"
    );
    assert_eq!(
        find_session_by_agent(sessions, "claude_code-host")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_missing_parent")
    );

    assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
        &fixture,
        &["live host-scoped orchestrator participant exists for agent claude_code-host without an active parent session"],
    );
}

#[test]
fn agent_status_stays_readable_but_toolbox_fails_closed_when_live_orchestrator_parent_is_inactive()
{
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fad",
        "ash_inactive_parent",
        "2026-04-06T00:00:02Z",
    );
    write_inactive_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fad",
        Some("ash_inactive_parent"),
        "2026-04-06T00:00:02Z",
    );

    let status = fixture.run(&["agent", "status", "--json"]);
    let json = parse_json_output(&status);
    assert!(
        status.status.success(),
        "status should stay readable when only an inactive parent session remains: {status:?}"
    );
    assert_eq!(
        json["warnings"].as_array().map(Vec::len),
        Some(0),
        "inactive parent records should not invent a degraded warning on agent status: {json}"
    );
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "status should keep the visible participant: {json}"
    );
    assert_eq!(
        find_session_by_agent(sessions, "claude_code-host")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_inactive_parent")
    );

    assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
        &fixture,
        &["live host-scoped orchestrator participant exists for agent claude_code-host without an active parent session"],
    );
}

#[test]
fn agent_status_degrades_but_toolbox_fails_closed_when_active_parent_omits_active_session_handle_id(
) {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fae",
        "ash_missing_active_handle",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fae",
        None,
        "2026-04-06T00:00:02Z",
    );

    let status = fixture.run(&["agent", "status", "--json"]);
    let json = assert_status_succeeds_with_expected_warnings(
        &status,
        &["is missing authoritative orchestrator participant linkage"],
    );
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "status should keep the visible participant: {json}"
    );
    assert_eq!(
        find_session_by_agent(sessions, "claude_code-host")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_missing_active_handle")
    );

    assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
        &fixture,
        &[
            "active orchestration session 0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fae is missing active_session_handle_id",
        ],
    );
}

#[test]
fn agent_status_degrades_but_toolbox_fails_closed_when_active_parent_points_to_different_live_handle(
) {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faf",
        "ash_live_handle",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faf",
        Some("ash_other_handle"),
        "2026-04-06T00:00:02Z",
    );

    let status = fixture.run(&["agent", "status", "--json"]);
    let json = assert_status_succeeds_with_expected_warnings(
        &status,
        &["authoritative participant ash_other_handle is missing from the session snapshot"],
    );
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "status should keep the visible participant: {json}"
    );
    assert_eq!(
        find_session_by_agent(sessions, "claude_code-host")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_live_handle")
    );

    assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
        &fixture,
        &[
            "active orchestration session 0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faf references missing participant ash_other_handle",
        ],
    );
}

#[test]
fn agent_status_degrades_but_toolbox_fails_closed_when_active_parent_selects_inactive_participant()
{
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_invalidated_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0",
        "ash_inactive_selected",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0",
        Some("ash_inactive_selected"),
        "2026-04-06T00:00:02Z",
    );

    let status = fixture.run(&["agent", "status", "--json"]);
    let json = assert_status_succeeds_with_expected_warnings(
        &status,
        &["active_attached session requires attached host participant truth"],
    );
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert!(
        sessions.is_empty(),
        "status should omit incomplete orchestrator rows while surfacing the degraded warning: {json}"
    );

    assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
        &fixture,
        &[ "active orchestration session 0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0 references inactive participant ash_inactive_selected" ],
    );
}

#[test]
fn agent_status_keeps_multiple_active_parent_candidates_visible_but_toolbox_fails_closed() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0",
        "ash_parent_one",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0",
        Some("ash_parent_one"),
        "2026-04-06T00:00:02Z",
    );
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb1",
        "ash_parent_two",
        "2026-04-06T00:00:03Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb1",
        Some("ash_parent_two"),
        "2026-04-06T00:00:03Z",
    );

    let status = fixture.run(&["agent", "status", "--json"]);
    assert!(
        status.status.success(),
        "status should stay readable when multiple active parent candidates exist: {status:?}"
    );
    let json = parse_json_output(&status);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let claude_rows: Vec<&Value> = sessions
        .iter()
        .filter(|session| {
            session.pointer("/agent_id").and_then(Value::as_str) == Some("claude_code-host")
        })
        .collect();
    assert_eq!(
        claude_rows.len(),
        2,
        "status should keep both active parent candidates visible on the read surface: {json}"
    );
    assert_eq!(
        find_session_by_participant(sessions, "ash_parent_one")
            .pointer("/orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0")
    );
    assert_eq!(
        find_session_by_participant(sessions, "ash_parent_two")
            .pointer("/orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb1")
    );

    assert_toolbox_parent_resolution_fail_closed_across_operator_surfaces(
        &fixture,
        &["multiple active orchestration session candidates found for agent claude_code"],
    );
}

#[test]
fn agent_toolbox_env_invalidated_manifest_and_trace_still_fail_closed() {
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_invalidated_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        "ash_invalidated_toolbox",
        "2026-04-06T00:00:02Z",
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-06T00:00:03Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code-host",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fac",
        "backend_id": "cli:claude_code-host",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "data": { "message": "historical trace must not resurrect an invalidated session" }
    })]);

    let output = toolbox_lane_capture_cli(&fixture, "agent toolbox env --json", || {
        fixture.run(&["agent", "toolbox", "env", "--json"])
    });
    assert_eq!(
        output.status.code(),
        Some(3),
        "invalidated manifests must not be resurrected by trace fallback: {output:?}"
    );
    assert!(
        output.stdout.is_empty(),
        "failed toolbox env commands must not emit stdout: {output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains(if cfg!(target_os = "linux") {
                "no live host-scoped HSA orchestrator participant found"
            } else {
                "no live host-scoped orchestrator participant found"
            }),
        "invalidated manifests must keep toolbox env behind the authoritative live-manifest contract"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn agent_toolbox_status_json_omits_active_world_binding_non_fatally_for_live_host_session() {
    let mut fixture = ToolboxLaneFixture {
        fixture: Some(AgentSuccessorFixture::new()),
        preserve: true,
    };
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    let mut live = toolbox_lane_selected_host(&fixture);
    assert!(
        live.authority
            .get("world_binding")
            .is_none_or(Value::is_null),
        "selected Host authority must have no World binding"
    );
    toolbox_lane_assert_current_authority(&fixture, &live);
    let output = toolbox_lane_capture_cli(&fixture, "agent toolbox status --json", || {
        fixture.run(&["agent", "toolbox", "status", "--json"])
    });
    toolbox_lane_assert_current_authority(&fixture, &live);
    assert!(output.status.success(), "toolbox status should remain readable when the live host session has no binding proof: {output:?}");
    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/eligibility/state").and_then(Value::as_str),
        Some("allowed")
    );
    assert_eq!(
        json.pointer("/active_orchestration_session_id")
            .and_then(Value::as_str),
        Some(live.session.as_str())
    );
    assert_eq!(
        json.pointer("/endpoint").and_then(Value::as_str),
        Some(live.endpoint.as_str())
    );
    assert!(json.get("active_world_binding").is_none(), "toolbox status must keep active_world_binding optional for live host sessions without projected binding state: {json}");
    toolbox_lane_assert_current_authority(&fixture, &live);
    live.toolbox_lane_finish();
    fixture.preserve = false;
}

#[cfg(not(target_os = "linux"))]
#[test]
fn agent_toolbox_status_json_omits_active_world_binding_non_fatally_for_live_host_session() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2",
        "ash_live_no_binding",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2",
        Some("ash_live_no_binding"),
        "2026-04-06T00:00:02Z",
    );

    let output = fixture.run(&["agent", "toolbox", "status", "--json"]);
    assert!(
        output.status.success(),
        "toolbox status should remain readable when the live host session has no binding proof: {output:?}"
    );

    let json = parse_json_output(&output);
    let expected = expected_toolbox_endpoint(
        &fixture.substrate_home,
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2",
    );
    assert_eq!(
        json.pointer("/eligibility/state").and_then(Value::as_str),
        Some("allowed")
    );
    assert_eq!(
        json.pointer("/active_orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2")
    );
    assert_eq!(
        json.pointer("/endpoint").and_then(Value::as_str),
        Some(expected.as_str())
    );
    assert!(
        json.get("active_world_binding").is_none(),
        "toolbox status must keep active_world_binding optional for live host sessions without projected binding state: {json}"
    );
}

#[test]
fn agent_toolbox_status_json_reports_active_world_binding_from_live_parent_session() {
    #[cfg(target_os = "linux")]
    {
        use repl_world_service::{ReplWorldAgentStub, StreamBehavior};
        use sha2::{Digest as _, Sha256};
        let mut fixture = ToolboxLaneFixture {
            fixture: Some(AgentSuccessorFixture::new()),
            preserve: true,
        };
        common::ensure_substrate_built();
        toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
            fixture.init_workspace()
        });
        let socket_home = common::temp_dir("toolbox-world-");
        let socket_path = socket_home.path().join("world.sock");
        let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
            &socket_path,
            StreamBehavior::Normal,
            vec![],
        );
        let service = server.records();
        let mut live = toolbox_lane_selected_parent(&fixture, Some(&socket_path));
        // Native readiness precedes the durable continuation registration.
        // Capture the immutable read preimage after that owner-produced barrier.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let (root_bytes, root) = loop {
            let bytes = fs::read(
                fixture
                    .substrate_home
                    .join("authority-v1/state-root-v1.json"),
            )
            .expect("read current startup root");
            let root: Value = serde_json::from_slice(&bytes).expect("parse current startup root");
            let transactions = root["start_transaction_map"]
                .as_object()
                .expect("current Start transactions");
            assert_eq!(transactions.len(), 1);
            let transaction = transactions.values().next().unwrap();
            assert_eq!(transaction["orchestration_session_id"], live.session);
            if transaction["state"]["kind"] == "ContinuationRegistered" {
                break (bytes, root);
            }
            assert!(
                std::time::Instant::now() < deadline,
                "native thread did not reach durable continuation registration: {root}"
            );
            assert!(
                live.child
                    .as_mut()
                    .expect("owned active Start")
                    .try_wait()
                    .unwrap()
                    .is_none(),
                "Start exited before continuation registration"
            );
            std::thread::sleep(std::time::Duration::from_millis(25));
        };
        let authority = root["session_namespace_map"][live.session.as_str()]["value"].clone();
        assert_eq!(root["authority_store_id"], live.root_store);
        assert_eq!(
            authority["active_authoritative_participant_id"],
            live.authority["active_authoritative_participant_id"]
        );
        assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
        assert_eq!(
            authority["internal_resume_handle_refs"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        println!(
            "TOOLBOX_CURRENT_WORLD_BARRIER {}",
            json!({"initial_authority":live.authority,"registered_root":root})
        );
        live.authority = authority;
        live.root_bytes = root_bytes;
        live.root_revision = root["root_revision"].as_u64().unwrap();
        let binding = json!({"world_id":"wld_stub_0001","world_generation":0});
        assert_eq!(live.authority["world_binding"], binding);
        toolbox_lane_assert_current_authority(&fixture, &live);
        let dir = fixture.home.join("toolbox-lane-selected-world");
        let args = fs::read(dir.join("args")).unwrap();
        let stdin = fs::read(dir.join("stdin")).unwrap();
        assert_eq!(fs::read_to_string(dir.join("count")).unwrap(), "1");
        let output = toolbox_lane_capture_cli(&fixture, "agent toolbox status --json", || {
            fixture.run(&["agent", "toolbox", "status", "--json"])
        });
        assert!(
            output.status.success(),
            "current World parent toolbox status: {output:?}"
        );
        let status = parse_json_output(&output);
        println!(
            "TOOLBOX_CURRENT_WORLD_STATUS {}",
            json!({"status":status,"authority":live.authority,
            "session":live.session,"endpoint":live.endpoint,"root_revision":live.root_revision})
        );
        assert_eq!(status["active_world_binding"], binding);
        assert_eq!(status["active_orchestration_session_id"], live.session);
        assert_eq!(status["endpoint"], live.endpoint);
        assert_eq!(status["eligibility"]["state"], "allowed");
        assert_eq!(status["orchestrator"]["backend_id"], "cli:codex-host");
        let observed_root: Value = serde_json::from_slice(
            &fs::read(
                fixture
                    .substrate_home
                    .join("authority-v1/state-root-v1.json"),
            )
            .unwrap(),
        )
        .unwrap();
        println!(
            "TOOLBOX_CURRENT_WORLD_ROOTS {}",
            json!({"before":root,"after":observed_root})
        );
        toolbox_lane_assert_current_authority(&fixture, &live);
        assert_eq!(fs::read(dir.join("args")).unwrap(), args);
        assert_eq!(fs::read(dir.join("stdin")).unwrap(), stdin);
        assert_eq!(fs::read_to_string(dir.join("count")).unwrap(), "1");
        let guard = service.lock().unwrap();
        assert_eq!(guard.persistent_start_sessions.len(), 1);
        let shared = guard.persistent_start_sessions[0]
            .shared_world
            .as_ref()
            .unwrap();
        assert_eq!(shared.orchestration_session_id, live.session);
        assert!(matches!(
            shared.action,
            transport_api_types::SharedWorldOwnerAction::AttachOrCreate
        ));
        assert!(
            guard.member_dispatch_requests.is_empty()
                && guard.member_turn_submit_requests.is_empty()
                && guard.execute_cancel_requests.is_empty()
                && guard.persistent_execs.is_empty()
        );
        drop(guard);
        println!(
            "TOOLBOX_CURRENT_WORLD_PROOF {}",
            json!({"status":status,"authority":live.authority,
            "root_sha256":format!("{:x}", Sha256::digest(&live.root_bytes)),"root_unchanged":true,
            "provider_input_count":1,"args_sha256":format!("{:x}", Sha256::digest(&args)),
            "stdin_sha256":format!("{:x}", Sha256::digest(&stdin)),"service_start_count":1,"member_effect_count":0})
        );
        live.toolbox_lane_finish();
        assert_eq!(fs::read_to_string(dir.join("count")).unwrap(), "1");
        let root: Value = serde_json::from_slice(
            &fs::read(
                fixture
                    .substrate_home
                    .join("authority-v1/state-root-v1.json"),
            )
            .expect("read settled HSA root"),
        )
        .expect("parse settled HSA root");
        assert_eq!(
            root["session_namespace_map"][live.session.as_str()]["value"]["lifecycle_posture"]
                ["kind"],
            "ParkedResumable"
        );
        assert_eq!(
            root["session_namespace_map"][live.session.as_str()]["value"]["world_binding"],
            binding
        );
        println!(
            "TOOLBOX_CURRENT_WORLD_CLEANUP {}",
            json!({"owned_child_reaped":live.reaped.is_some(),"session":live.session,"world_binding":binding})
        );
        fixture.preserve = false;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentSuccessorFixture::new();
        fixture.init_workspace();
        fixture.seed_inventory_for_toolbox_contracts("uds");
        write_live_runtime_manifest(
            &fixture,
            "claude_code",
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
            "ash_live_with_binding",
            "2026-04-06T00:00:02Z",
        );
        write_active_orchestration_session_with_world_binding(
            &fixture,
            "claude_code",
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
            Some("ash_live_with_binding"),
            "2026-04-06T00:00:02Z",
            "wld_active_0002",
            7,
        );

        let toolbox_output = fixture.run(&["agent", "toolbox", "status", "--json"]);
        assert!(
        toolbox_output.status.success(),
        "toolbox status should surface the optional active binding proof without changing transport semantics: {toolbox_output:?}"
    );

        let toolbox_json = parse_json_output(&toolbox_output);
        assert_eq!(
        toolbox_json
            .pointer("/active_world_binding/world_id")
            .and_then(Value::as_str),
        Some("wld_active_0002"),
        "toolbox status must publish the active world_id proof from the authoritative parent session: {toolbox_json}"
    );
        assert_eq!(
        toolbox_json
            .pointer("/active_world_binding/world_generation")
            .and_then(Value::as_u64),
        Some(7),
        "toolbox status must publish the active world_generation proof from the authoritative parent session: {toolbox_json}"
    );
    }
}

#[test]
fn agent_toolbox_surfaces_prefer_canonical_session_roots_over_flat_compatibility_files() {
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        "ash_canonical_toolbox",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        Some("ash_canonical_toolbox"),
        "2026-04-06T00:00:02Z",
    );
    write_flat_runtime_participant_compatibility(
        &fixture,
        "ash_canonical_toolbox",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f99",
        RuntimeParticipantOptions::host_orchestrator("invalidated", false, "2026-04-06T00:00:01Z"),
    );
    write_flat_orchestration_session_compatibility(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        Some("ash_flat_conflict"),
        "stopped",
        "2026-04-06T00:00:01Z",
        None,
    );

    let diagnostics_root = fixture.substrate_home.join("run/agent-hub");
    let diagnostics_before = toolbox_lane_snapshot_diagnostics(&diagnostics_root);
    assert!(!fixture.substrate_home.join("authority-v1").exists());

    assert!(!toolbox_lane_has_only_empty_guard_layout(&fixture));
    let agent_status = toolbox_lane_capture_cli(&fixture, "agent status --json", || {
        fixture.run(&["agent", "status", "--json"])
    });
    if cfg!(target_os = "linux") {
        assert!(!toolbox_lane_has_only_empty_guard_layout(&fixture));
    }
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "agent status must preserve diagnostic bytes"
    );
    assert!(
        agent_status.status.success(),
        "diagnostic status: {agent_status:?}"
    );
    let agent_json = parse_json_output(&agent_status);
    let sessions = agent_json["sessions"].as_array().expect("status sessions");
    let selected = find_session_by_participant(sessions, "ash_canonical_toolbox");
    assert_eq!(
        selected
            .pointer("/orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4"),
        "canonical participant must outrank the conflicting flat participant: {agent_json}"
    );

    if cfg!(target_os = "linux") {
        assert!(!toolbox_lane_has_only_empty_guard_layout(&fixture));
    }
    let status_output = toolbox_lane_capture_cli(&fixture, "agent toolbox status --json", || {
        fixture.run(&["agent", "toolbox", "status", "--json"])
    });
    let guard_after_status = toolbox_lane_has_only_empty_guard_layout(&fixture);
    eprintln!("TOOLBOX_LANE_GUARD after toolbox status present={guard_after_status}");
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "toolbox status must preserve diagnostic bytes"
    );
    assert!(
        status_output.status.success(),
        "toolbox status must prefer the canonical session-root record over conflicting flat compatibility files: {status_output:?}"
    );
    let status_json = parse_json_output(&status_output);
    assert_eq!(
        status_json
            .pointer("/active_orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4")
    );

    if cfg!(target_os = "linux") {
        assert_eq!(
            toolbox_lane_has_only_empty_guard_layout(&fixture),
            guard_after_status
        );
    }
    let env_output = toolbox_lane_capture_cli(&fixture, "agent toolbox env --json", || {
        fixture.run(&["agent", "toolbox", "env", "--json"])
    });
    let guard_after_env = toolbox_lane_has_only_empty_guard_layout(&fixture);
    eprintln!("TOOLBOX_LANE_GUARD after toolbox env present={guard_after_env}");
    if cfg!(target_os = "linux") {
        assert_eq!(guard_after_env, guard_after_status);
    }
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "toolbox env must preserve diagnostic bytes"
    );
    if cfg!(target_os = "linux") {
        assert_eq!(
            status_json
                .pointer("/eligibility/state")
                .and_then(Value::as_str),
            Some("dependency_unavailable")
        );
        assert!(status_json.get("endpoint").is_none_or(Value::is_null));
        assert_eq!(
            env_output.status.code(),
            Some(3),
            "legacy diagnostics must not authorize toolbox env: {env_output:?}"
        );
        assert!(env_output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&env_output.stderr)
            .contains("legacy session projection has no exact current HSA toolbox authority"));
    } else {
        assert!(
            env_output.status.success(),
            "toolbox env must resolve the canonical legacy session: {env_output:?}"
        );
        let env_json = parse_json_output(&env_output);
        let expected_endpoint = expected_toolbox_endpoint(
            &fixture.substrate_home,
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        );
        assert_eq!(
            env_json
                .pointer("/SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
                .and_then(Value::as_str),
            Some(expected_endpoint.as_str())
        );
    }
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "diagnostic reads must preserve every legacy artifact byte"
    );
    if !cfg!(target_os = "linux") {
        assert!(!guard_after_env);
    }
}

#[test]
fn agent_toolbox_surfaces_fall_back_to_flat_participant_when_canonical_root_is_incomplete() {
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
        Some("ash_flat_fallback"),
        "2026-04-06T00:00:02Z",
    );
    write_flat_runtime_participant_compatibility(
        &fixture,
        "ash_flat_fallback",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
        RuntimeParticipantOptions::host_orchestrator("running", true, "2026-04-06T00:00:02Z"),
    );

    let diagnostics_root = fixture.substrate_home.join("run/agent-hub");
    let diagnostics_before = toolbox_lane_snapshot_diagnostics(&diagnostics_root);
    assert!(!fixture.substrate_home.join("authority-v1").exists());
    assert!(!toolbox_lane_has_only_empty_guard_layout(&fixture));
    let agent_status = toolbox_lane_capture_cli(&fixture, "agent status --json", || {
        fixture.run(&["agent", "status", "--json"])
    });
    if cfg!(target_os = "linux") {
        assert!(!toolbox_lane_has_only_empty_guard_layout(&fixture));
    }
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "agent status must preserve diagnostic bytes"
    );
    assert!(
        agent_status.status.success(),
        "diagnostic status: {agent_status:?}"
    );
    let agent_json = parse_json_output(&agent_status);
    let sessions = agent_json["sessions"].as_array().expect("status sessions");
    let selected = find_session_by_participant(sessions, "ash_flat_fallback");
    assert_eq!(
        selected
            .pointer("/orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5"),
        "the parent-only canonical root must use its flat participant: {agent_json}"
    );

    if cfg!(target_os = "linux") {
        assert!(!toolbox_lane_has_only_empty_guard_layout(&fixture));
    }
    let status_output = toolbox_lane_capture_cli(&fixture, "agent toolbox status --json", || {
        fixture.run(&["agent", "toolbox", "status", "--json"])
    });
    let guard_after_status = toolbox_lane_has_only_empty_guard_layout(&fixture);
    eprintln!("TOOLBOX_LANE_GUARD after toolbox status present={guard_after_status}");
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "toolbox status must preserve diagnostic bytes"
    );
    assert!(
        status_output.status.success(),
        "toolbox status must keep the flat compatibility participant fallback when the canonical session root is parent-only: {status_output:?}"
    );
    let status_json = parse_json_output(&status_output);
    assert_eq!(
        status_json
            .pointer("/active_orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5")
    );

    if cfg!(target_os = "linux") {
        assert_eq!(
            toolbox_lane_has_only_empty_guard_layout(&fixture),
            guard_after_status
        );
    }
    let env_output = toolbox_lane_capture_cli(&fixture, "agent toolbox env --json", || {
        fixture.run(&["agent", "toolbox", "env", "--json"])
    });
    let guard_after_env = toolbox_lane_has_only_empty_guard_layout(&fixture);
    eprintln!("TOOLBOX_LANE_GUARD after toolbox env present={guard_after_env}");
    if cfg!(target_os = "linux") {
        assert_eq!(guard_after_env, guard_after_status);
    }
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "toolbox env must preserve diagnostic bytes"
    );
    if cfg!(target_os = "linux") {
        assert_eq!(
            status_json
                .pointer("/eligibility/state")
                .and_then(Value::as_str),
            Some("dependency_unavailable")
        );
        assert!(status_json.get("endpoint").is_none_or(Value::is_null));
        assert_eq!(
            env_output.status.code(),
            Some(3),
            "flat fallback must not authorize toolbox env: {env_output:?}"
        );
        assert!(env_output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&env_output.stderr)
            .contains("legacy session projection has no exact current HSA toolbox authority"));
    } else {
        assert!(
            env_output.status.success(),
            "toolbox env must resolve the flat legacy fallback: {env_output:?}"
        );
        let env_json = parse_json_output(&env_output);
        let expected_endpoint = expected_toolbox_endpoint(
            &fixture.substrate_home,
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
        );
        assert_eq!(
            env_json
                .pointer("/SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
                .and_then(Value::as_str),
            Some(expected_endpoint.as_str())
        );
    }
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "diagnostic reads must preserve every legacy artifact byte"
    );
    if !cfg!(target_os = "linux") {
        assert!(!guard_after_env);
    }
}

// Linux exercises this assertion during the native retained turn in
// test_public_configured_world_current_effects_and_exact_retry.
#[cfg(not(target_os = "linux"))]
#[test]
fn agent_toolbox_surfaces_stay_orchestrator_anchored_when_live_member_exists() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb7",
        "ash_toolbox_parent_live",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session_with_world_binding(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb7",
        Some("ash_toolbox_parent_live"),
        "2026-04-06T00:00:02Z",
        "wld_parent_binding_0007",
        12,
    );
    write_runtime_participant(
        &fixture,
        "ash_toolbox_member_live",
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb7",
        RuntimeParticipantOptions::world_member(
            "running",
            true,
            "2026-04-06T00:00:03Z",
            "wld_member_runtime_9999",
            2,
            "ash_toolbox_parent_live",
        ),
    );

    let status_output = fixture.run(&["agent", "toolbox", "status", "--json"]);
    assert!(
        status_output.status.success(),
        "toolbox status must stay readable when a live world member exists beside the orchestrator: {status_output:?}"
    );
    let status_json = parse_json_output(&status_output);
    assert_eq!(
        status_json
            .pointer("/active_orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb7")
    );
    assert_eq!(
        status_json
            .pointer("/orchestrator/agent_id")
            .and_then(Value::as_str),
        Some("claude_code-host"),
        "toolbox status must stay anchored to the selected host orchestrator even when a member is live: {status_json}"
    );
    assert_eq!(
        status_json
            .pointer("/orchestrator/execution/scope")
            .and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        status_json
            .pointer("/active_world_binding/world_id")
            .and_then(Value::as_str),
        Some("wld_parent_binding_0007"),
        "toolbox status must derive active world binding from the parent orchestration session, not the member runtime row: {status_json}"
    );
    assert_eq!(
        status_json
            .pointer("/active_world_binding/world_generation")
            .and_then(Value::as_u64),
        Some(12)
    );

    let env_output = fixture.run(&["agent", "toolbox", "env", "--json"]);
    assert!(
        env_output.status.success(),
        "toolbox env must remain anchored to the orchestrator session when a live member exists: {env_output:?}"
    );
    let env_json = parse_json_output(&env_output);
    let expected_endpoint = expected_toolbox_endpoint(
        &fixture.substrate_home,
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb7",
    );
    assert_eq!(
        env_json
            .pointer("/SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
            .and_then(Value::as_str),
        Some(expected_endpoint.as_str()),
        "toolbox env must keep using the orchestrator-scoped endpoint contract even when the member runtime is live: {env_json}"
    );
    let env_body = serde_json::to_string(&env_json).expect("serialize toolbox env json");
    assert!(
        !env_body.contains("ash_toolbox_member_live")
            && !env_body.contains("wld_member_runtime_9999"),
        "toolbox env must not pivot to member-scoped participant or world identity fields: {env_json}"
    );
}

// Linux exercises the current HSA and public selector through the isolated
// agent_turn_world_member_fails_closed_when_authoritative_parent_binding_is_missing.
#[cfg(not(target_os = "linux"))]
#[test]
fn agent_turn_world_member_fails_closed_when_authoritative_parent_binding_is_missing() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fca",
        "ash_turn_parent_missing",
        "2026-04-07T00:00:01Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fca",
        Some("ash_turn_parent_missing"),
        "2026-04-07T00:00:01Z",
    );
    write_runtime_participant(
        &fixture,
        "ash_turn_member_missing",
        "codex-world",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fca",
        RuntimeParticipantOptions::world_member(
            "running",
            true,
            "2026-04-07T00:00:02Z",
            "wld_member_missing_0001",
            7,
            "ash_turn_parent_missing",
        ),
    );

    let output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fca",
        "--backend",
        "cli:codex-world",
        "--prompt",
        "next",
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "turn must fail closed before dispatch when the authoritative parent world binding is absent: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("stale_linkage"),
        "missing authoritative parent world binding must fail with stale_linkage rather than silently reviving the member runtime: {stderr}"
    );
    assert!(
        stderr.contains("no longer has an authoritative retained turn target"),
        "missing authoritative parent world binding must explain why the retained world member is unusable: {stderr}"
    );
}

// Linux exercises the exact R0-backed World binding with the normal service
// in agent_turn_world_member_fails_closed_when_authoritative_parent_binding_mismatches_member.
#[cfg(not(target_os = "linux"))]
#[test]
fn agent_turn_world_member_fails_closed_when_authoritative_parent_binding_mismatches_member() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fcb",
        "ash_turn_parent_mismatch",
        "2026-04-07T00:00:01Z",
    );
    write_active_orchestration_session_with_world_binding(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fcb",
        Some("ash_turn_parent_mismatch"),
        "2026-04-07T00:00:01Z",
        "wld_parent_binding_0001",
        7,
    );
    write_runtime_participant(
        &fixture,
        "ash_turn_member_mismatch",
        "codex-world",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fcb",
        RuntimeParticipantOptions::world_member(
            "running",
            true,
            "2026-04-07T00:00:02Z",
            "wld_member_binding_9999",
            7,
            "ash_turn_parent_mismatch",
        ),
    );

    let output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fcb",
        "--backend",
        "cli:codex-world",
        "--prompt",
        "next",
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "turn must fail closed before dispatch when the member world binding no longer matches the authoritative parent session: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("stale_linkage"),
        "mismatched authoritative world binding must fail with stale_linkage: {stderr}"
    );
    assert!(
        stderr.contains("no longer has an authoritative retained turn target"),
        "mismatched authoritative world binding must explain why the retained world member cannot be reused: {stderr}"
    );
}

#[test]
fn agent_status_selected_host_row_stays_unchanged_when_parent_session_has_world_binding() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("uds");
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
        "ash_live_with_binding",
        "2026-04-06T00:00:02Z",
    );
    write_active_orchestration_session_with_world_binding(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
        Some("ash_live_with_binding"),
        "2026-04-06T00:00:02Z",
        "wld_active_0002",
        7,
    );

    let status_output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        status_output.status.success(),
        "selected host status rows must remain readable when the parent session has world binding state: {status_output:?}"
    );

    let status_json = parse_json_output(&status_output);
    let sessions = status_json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let orchestrator = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        orchestrator.pointer("/execution/scope").and_then(Value::as_str),
        Some("host"),
        "selected orchestrator rows must stay host-scoped even when the parent session carries world binding state: {status_json}"
    );
    assert!(
        orchestrator.get("world_id").is_none(),
        "selected host status rows must keep omitting world_id: {status_json}"
    );
    assert!(
        orchestrator.get("world_generation").is_none(),
        "selected host status rows must keep omitting world_generation: {status_json}"
    );
}

#[test]
fn agent_toolbox_status_json_reports_tcp_as_unsupported_pre_runtime() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_toolbox_contracts("tcp");

    let output = fixture.run(&["agent", "toolbox", "status", "--json"]);
    assert!(
        output.status.success(),
        "toolbox status should stay readable when tcp transport is selected: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/transport").and_then(Value::as_str),
        Some("tcp")
    );
    assert_eq!(
        json.pointer("/eligibility/state").and_then(Value::as_str),
        Some("unsupported")
    );
    let reason = json
        .pointer("/eligibility/reason")
        .and_then(Value::as_str)
        .expect("unsupported tcp posture must publish a reason");
    assert!(
        reason.contains("deterministic pre-runtime loopback port contract"),
        "unsupported tcp status must explain the pre-runtime port-allocation gap: {json}"
    );
}

#[test]
fn agent_status_preserves_member_roles_and_filters_them_by_contract_label() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-host",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-host",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "data": { "message": "orchestrator session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "member session is live" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "unfiltered agent status should succeed for member-role fixtures: {output:?}"
    );

    let json = parse_json_output(&output);
    assert!(
        json.pointer("/role_filter")
            .is_some_and(serde_json::Value::is_null),
        "unfiltered status must publish a null role_filter: {json}"
    );
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        2,
        "unfiltered status should keep both orchestrator and member sessions: {json}"
    );

    let orchestrator = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        orchestrator.pointer("/role").and_then(Value::as_str),
        Some("orchestrator"),
        "orchestrator session must preserve the orchestrator role label: {json}"
    );

    let member = find_session_by_agent(sessions, "codex-world");
    assert_eq!(
        member.pointer("/role").and_then(Value::as_str),
        Some("member"),
        "member session must preserve the member role label: {json}"
    );
    assert_eq!(
        member.pointer("/world_id").and_then(Value::as_str),
        Some("wld_active_0002"),
        "world-scoped member status rows must keep world_id: {json}"
    );
    assert_eq!(
        member.pointer("/world_generation").and_then(Value::as_u64),
        Some(7),
        "world-scoped member status rows must keep world_generation: {json}"
    );

    let member_output = fixture.run(&["agent", "status", "--role", "member", "--json"]);
    assert!(
        member_output.status.success(),
        "member-filtered agent status should succeed: {member_output:?}"
    );
    let member_json = parse_json_output(&member_output);
    assert_eq!(
        member_json.pointer("/role_filter").and_then(Value::as_str),
        Some("member"),
        "member-filtered status must report role_filter=member: {member_json}"
    );
    let member_sessions = member_json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        member_sessions.len(),
        1,
        "--role member should return exactly one member session: {member_json}"
    );
    let member_only = find_session_by_agent(member_sessions, "codex-world");
    assert_eq!(
        member_only.pointer("/role").and_then(Value::as_str),
        Some("member")
    );
    assert_eq!(
        member_only.pointer("/world_id").and_then(Value::as_str),
        Some("wld_active_0002")
    );
    assert_eq!(
        member_only
            .pointer("/world_generation")
            .and_then(Value::as_u64),
        Some(7)
    );

    let orchestrator_output = fixture.run(&["agent", "status", "--role", "orchestrator", "--json"]);
    assert!(
        orchestrator_output.status.success(),
        "orchestrator-filtered agent status should succeed: {orchestrator_output:?}"
    );
    let orchestrator_json = parse_json_output(&orchestrator_output);
    assert_eq!(
        orchestrator_json
            .pointer("/role_filter")
            .and_then(Value::as_str),
        Some("orchestrator"),
        "orchestrator-filtered status must report role_filter=orchestrator: {orchestrator_json}"
    );
    let orchestrator_sessions = orchestrator_json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        orchestrator_sessions.len(),
        1,
        "--role orchestrator should return exactly one orchestrator session: {orchestrator_json}"
    );
    let orchestrator_only = find_session_by_agent(orchestrator_sessions, "claude_code-host");
    assert_eq!(
        orchestrator_only.pointer("/role").and_then(Value::as_str),
        Some("orchestrator")
    );
}

#[test]
fn agent_status_prefers_live_manifest_over_trace_fallback_for_selected_orchestrator() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        "ash_live_status",
        "2026-04-05T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        Some("ash_live_status"),
        "2026-04-05T00:00:02Z",
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:03Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fac",
        "backend_id": "cli:claude_code",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "data": { "message": "trace fallback should lose to live manifest" }
    })]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should prefer the live manifest: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let orchestrator = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        orchestrator
            .pointer("/orchestration_session_id")
            .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa"),
        "status must prefer live manifest state over trace fallback for the selected orchestrator: {json}"
    );
}

#[test]
fn agent_status_json_surfaces_durable_session_fields_for_live_runtime_rows() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb9",
        "ash_live_runtime_fields",
        "2026-04-05T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb9",
        Some("ash_live_runtime_fields"),
        "2026-04-05T00:00:02Z",
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should surface live runtime durable session fields: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let live_row = find_session_by_participant(sessions, "ash_live_runtime_fields");
    assert_eq!(
        live_row.pointer("/source_kind").and_then(Value::as_str),
        Some("live_runtime")
    );
    assert_eq!(
        live_row.pointer("/posture").and_then(Value::as_str),
        Some("active_attached")
    );
    assert_eq!(
        live_row
            .pointer("/attached_participant_id")
            .and_then(Value::as_str),
        Some("ash_live_runtime_fields")
    );
    assert_eq!(
        live_row
            .pointer("/pending_inbox_count")
            .and_then(Value::as_u64),
        Some(0)
    );
}

#[test]
fn agent_status_json_surfaces_parked_resumable_fields_from_parent_session_truth() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_runtime_participant(
        &fixture,
        "ash_parked_detached",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fba",
        RuntimeParticipantOptions::host_orchestrator("running", false, "2026-04-05T00:00:02Z"),
    );
    write_orchestration_session_with_manifest_options(
        &fixture,
        OrchestrationSessionManifestSpec {
            agent_id: "claude_code",
            orchestration_session_id: "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fba",
            active_session_handle_id: Some("ash_parked_detached"),
            state: "active",
            ts: "2026-04-05T00:00:02Z",
            world_binding: None,
        },
        OrchestrationSessionManifestOptions {
            posture: Some("parked_resumable"),
            attached_participant_id: Some(None),
            pending_inbox_count: Some(0),
            last_parked_at: Some(Some("2026-04-05T00:00:02Z")),
            last_attention_at: Some(None),
            parked_reason: Some(Some("owner detached cleanly")),
            host_attach_contract: Some(Some("external-session-1")),
        },
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should keep detached parked sessions visible: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let parked = find_session_by_participant(sessions, "ash_parked_detached");
    assert_eq!(
        parked.pointer("/source_kind").and_then(Value::as_str),
        Some("live_runtime")
    );
    assert_eq!(
        parked.pointer("/posture").and_then(Value::as_str),
        Some("parked_resumable")
    );
    assert!(
        parked
            .pointer("/attached_participant_id")
            .is_some_and(Value::is_null),
        "parked detached rows must preserve null attached_participant_id from parent truth: {parked}"
    );
    assert_eq!(
        parked
            .pointer("/pending_inbox_count")
            .and_then(Value::as_u64),
        Some(0)
    );
}

#[test]
fn agent_status_json_surfaces_born_unattached_fields_for_legacy_world_started_session_truth() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_runtime_participant(
        &fixture,
        "ash_world_birth_member",
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbc",
        RuntimeParticipantOptions::world_member(
            "stopped",
            false,
            "2026-04-05T00:00:04Z",
            "world-born-1",
            7,
            "ash_deferred_world_birth",
        ),
    );
    write_orchestration_session_with_manifest_options(
        &fixture,
        OrchestrationSessionManifestSpec {
            agent_id: "claude_code",
            orchestration_session_id: "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbc",
            active_session_handle_id: None,
            state: "active",
            ts: "2026-04-05T00:00:04Z",
            world_binding: Some(("world-born-1", 7)),
        },
        OrchestrationSessionManifestOptions {
            posture: Some("born_unattached"),
            attached_participant_id: Some(None),
            pending_inbox_count: Some(0),
            last_parked_at: Some(Some("2026-04-05T00:00:04Z")),
            last_attention_at: Some(None),
            parked_reason: Some(Some("legacy deferred host attach")),
            host_attach_contract: None,
        },
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should surface legacy born-unattached sessions without treating them as the default public happy path: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let born_unattached = find_session_by_agent_and_orchestration_session(
        sessions,
        "codex-world",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbc",
    );
    assert_eq!(
        born_unattached
            .pointer("/source_kind")
            .and_then(Value::as_str),
        Some("live_runtime")
    );
    assert_eq!(
        born_unattached
            .pointer("/execution/scope")
            .and_then(Value::as_str),
        Some("world")
    );
    assert_eq!(
        born_unattached.pointer("/role").and_then(Value::as_str),
        Some("member")
    );
    assert_eq!(
        born_unattached.pointer("/posture").and_then(Value::as_str),
        Some("born_unattached")
    );
    assert!(
        born_unattached.get("participant_id").is_none(),
        "legacy born-unattached status rows must not imply a live authoritative participant: {born_unattached}"
    );
    assert!(
        born_unattached
            .pointer("/attached_participant_id")
            .is_some_and(Value::is_null),
        "born-unattached rows must preserve null attached_participant_id from session truth: {born_unattached}"
    );
    assert_eq!(
        born_unattached.pointer("/world_id").and_then(Value::as_str),
        Some("world-born-1")
    );
    assert_eq!(
        born_unattached
            .pointer("/world_generation")
            .and_then(Value::as_u64),
        Some(7)
    );
}

#[test]
fn agent_status_json_surfaces_awaiting_attention_fields_from_parent_session_truth() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_runtime_participant(
        &fixture,
        "ash_attention_detached",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbb",
        RuntimeParticipantOptions::host_orchestrator("running", false, "2026-04-05T00:00:03Z"),
    );
    write_orchestration_session_with_manifest_options(
        &fixture,
        OrchestrationSessionManifestSpec {
            agent_id: "claude_code",
            orchestration_session_id: "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbb",
            active_session_handle_id: Some("ash_attention_detached"),
            state: "active",
            ts: "2026-04-05T00:00:03Z",
            world_binding: None,
        },
        OrchestrationSessionManifestOptions {
            posture: Some("awaiting_attention"),
            attached_participant_id: Some(None),
            pending_inbox_count: Some(2),
            last_parked_at: Some(None),
            last_attention_at: Some(Some("2026-04-05T00:00:03Z")),
            parked_reason: Some(None),
            host_attach_contract: Some(Some("external-session-1")),
        },
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should keep detached awaiting-attention sessions visible: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let attention = find_session_by_participant(sessions, "ash_attention_detached");
    assert_eq!(
        attention.pointer("/source_kind").and_then(Value::as_str),
        Some("live_runtime")
    );
    assert_eq!(
        attention.pointer("/posture").and_then(Value::as_str),
        Some("awaiting_attention")
    );
    assert!(
        attention
            .pointer("/attached_participant_id")
            .is_some_and(Value::is_null),
        "awaiting-attention rows must preserve null attached_participant_id from parent truth: {attention}"
    );
    assert_eq!(
        attention
            .pointer("/pending_inbox_count")
            .and_then(Value::as_u64),
        Some(2)
    );
}

#[test]
#[serial_test::serial]
fn agent_status_json_derives_awaiting_attention_from_obligation_projection() {
    let authority_env = AuthorityEnvGuard::preserve();
    let fixture = AgentSuccessorFixture::new();
    common::ensure_substrate_built();
    toolbox_lane_capture_cli(&fixture, "workspace init --force", || {
        fixture.init_workspace()
    });
    fixture.seed_inventory_for_list_and_status_contracts();
    write_runtime_participant(
        &fixture,
        "ash_attention_projected",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbd",
        RuntimeParticipantOptions::host_orchestrator("running", false, "2026-04-05T00:00:05Z"),
    );
    write_orchestration_session_with_manifest_options(
        &fixture,
        OrchestrationSessionManifestSpec {
            agent_id: "claude_code",
            orchestration_session_id: "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbd",
            active_session_handle_id: Some("ash_attention_projected"),
            state: "active",
            ts: "2026-04-05T00:00:05Z",
            world_binding: None,
        },
        OrchestrationSessionManifestOptions {
            posture: Some("parked_resumable"),
            attached_participant_id: Some(None),
            pending_inbox_count: Some(0),
            last_parked_at: Some(Some("2026-04-05T00:00:05Z")),
            last_attention_at: Some(None),
            parked_reason: Some(Some("owner detached cleanly")),
            host_attach_contract: Some(Some("external-session-1")),
        },
    );

    authority_env.install_home(&fixture.substrate_home);
    // A3 diagnostic input only: this is not HSA or a C1 materialization.
    assert!(!fixture.substrate_home.join("authority-v1").exists());
    let diagnostics_root = fixture.substrate_home.join("run/agent-hub");
    let obligation = diagnostics_root
        .join("sessions/0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbd/obligations/obl_attention.json");
    write_json_file(
        &obligation,
        &json!({
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbd",
            "obligation_id": "obl_attention",
            "kind": "runtime_alert",
            "attention_required": true,
            "state": "pending",
            "attach_state": "eligible",
            "created_at": "2026-04-05T00:00:06Z",
            "updated_at": "2026-04-05T00:00:06Z",
            "summary": "attention needed from obligation projection"
        }),
    );
    let diagnostics_before = toolbox_lane_snapshot_diagnostics(&diagnostics_root);
    let output = toolbox_lane_capture_cli(&fixture, "agent status --json", || {
        fixture.run(&["agent", "status", "--json"])
    });
    assert!(
        output.status.success(),
        "agent status should project detached attention from obligation truth: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let attention = find_session_by_participant(sessions, "ash_attention_projected");
    assert_eq!(
        attention.pointer("/posture").and_then(Value::as_str),
        Some("awaiting_attention")
    );
    assert_eq!(
        attention
            .pointer("/pending_inbox_count")
            .and_then(Value::as_u64),
        Some(1)
    );
    assert_eq!(
        toolbox_lane_snapshot_diagnostics(&diagnostics_root),
        diagnostics_before,
        "status must not mutate diagnostic inputs"
    );
    assert!(!fixture.substrate_home.join("authority-v1").exists());
}

#[test]
fn agent_status_json_trace_fallback_rows_emit_explicit_null_posture_fields() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:04Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code-host",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbc",
        "participant_id": "ash_trace_only",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fbd",
        "backend_id": "cli:claude_code-host",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "data": { "message": "trace fallback row should keep durable posture fields null" }
    })]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should keep trace-fallback rows readable: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let fallback = find_session_by_participant(sessions, "ash_trace_only");
    assert_eq!(
        fallback.pointer("/source_kind").and_then(Value::as_str),
        Some("trace_fallback")
    );
    assert!(
        fallback.pointer("/posture").is_some_and(Value::is_null),
        "trace fallback rows must publish posture as explicit null: {fallback}"
    );
    assert!(
        fallback
            .pointer("/attached_participant_id")
            .is_some_and(Value::is_null),
        "trace fallback rows must publish attached_participant_id as explicit null: {fallback}"
    );
    assert!(
        fallback
            .pointer("/pending_inbox_count")
            .is_some_and(Value::is_null),
        "trace fallback rows must publish pending_inbox_count as explicit null: {fallback}"
    );
}

#[test]
fn agent_status_human_output_includes_durable_session_fields_for_live_rows() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbe",
        "ash_text_live",
        "2026-04-05T00:00:05Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbe",
        Some("ash_text_live"),
        "2026-04-05T00:00:05Z",
    );

    let output = fixture.run(&["agent", "status"]);
    assert!(
        output.status.success(),
        "agent status text output should succeed for live runtime rows: {output:?}"
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let session_line = find_text_session_line(&stdout, "claude_code-host");
    assert_substrings_in_order(
        session_line,
        &[
            "orchestration_session_id=0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbe",
            "participant_id=ash_text_live",
            "agent_id=claude_code-host",
            "source_kind=live_runtime",
            "backend_id=cli:claude_code-host",
            "client=claude_code",
            "router=agent_hub",
            "protocol=substrate.agent.session",
            "execution.scope=host",
            "role=orchestrator",
            "posture=active_attached",
            "attached_participant_id=ash_text_live",
            "pending_inbox_count=0",
            "last_event_at=2026-04-05T00:00:05+00:00",
        ],
    );
}

#[test]
fn agent_status_human_output_marks_fallback_rows_unknown_for_durable_session_fields() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:06Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code-host",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbf",
        "participant_id": "ash_text_trace",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fc0",
        "backend_id": "cli:claude_code-host",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "data": { "message": "trace fallback row should keep text durable posture fields unknown" }
    })]);

    let output = fixture.run(&["agent", "status"]);
    assert!(
        output.status.success(),
        "agent status text output should succeed for trace fallback rows: {output:?}"
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let session_line = find_text_session_line(&stdout, "claude_code-host");
    assert_substrings_in_order(
        session_line,
        &[
            "orchestration_session_id=0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fbf",
            "participant_id=ash_text_trace",
            "agent_id=claude_code-host",
            "source_kind=trace_fallback",
            "backend_id=cli:claude_code-host",
            "client=claude_code",
            "router=agent_hub",
            "protocol=substrate.agent.session",
            "execution.scope=host",
            "role=orchestrator",
            "posture=<unknown>",
            "attached_participant_id=<unknown>",
            "pending_inbox_count=<unknown>",
            "last_event_at=2026-04-05T00:00:06+00:00",
        ],
    );
}

#[test]
fn agent_status_tombstone_suppression_beats_stale_trace_fallback_for_world_member() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_invalidated_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0",
        "ash_codex_old",
        "ash_orchestrator",
        "wld_old_0001",
        6,
        None,
        "2026-04-05T00:00:02Z",
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:03Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "codex",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb0",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fb1",
        "backend_id": "cli:codex",
        "client": "codex",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "member",
        "world_id": "wld_old_0001",
        "world_generation": 6,
        "data": { "message": "stale trace row must not beat the authoritative participant tombstone" }
    })]);

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "world status should succeed when tombstones suppress stale trace fallback: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert!(
        sessions.is_empty(),
        "authoritative participant tombstones must suppress stale trace fallback for the same (orchestration_session_id, agent_id, execution.scope) tuple: {json}"
    );
}

#[test]
fn agent_status_omits_invalidated_world_member_until_replacement_persists() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2",
        "ash_orchestrator_live",
        "2026-04-05T00:00:01Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2",
        Some("ash_orchestrator_live"),
        "2026-04-05T00:00:01Z",
    );
    write_invalidated_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb2",
        "ash_codex_missing_replacement",
        "ash_orchestrator_live",
        "wld_old_0002",
        6,
        None,
        "2026-04-05T00:00:02Z",
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should succeed when a replacement participant has not been persisted yet: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "missing replacements must leave omission rather than stale liveness on the selected status surface: {json}"
    );
    let orchestrator = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        orchestrator
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_orchestrator_live")
    );
    assert!(
        sessions.iter().all(|session| {
            session.pointer("/agent_id").and_then(Value::as_str) != Some("codex-world")
        }),
        "invalidated members must stay absent until a replacement participant is persisted: {json}"
    );
}

#[test]
fn agent_status_keeps_same_agent_concurrent_sessions_visible_across_orchestration_sessions() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        "ash_live_status_suppression",
        "2026-04-05T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        Some("ash_live_status_suppression"),
        "2026-04-05T00:00:02Z",
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:01Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code-host",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fac",
        "backend_id": "cli:claude_code-host",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "data": { "message": "distinct orchestration_session_id values must remain independently visible" }
    })]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should succeed when the same agent is visible in concurrent sessions: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let claude_rows: Vec<&Value> = sessions
        .iter()
        .filter(|session| {
            session.pointer("/agent_id").and_then(Value::as_str) == Some("claude_code-host")
        })
        .collect();
    assert_eq!(
        claude_rows.len(),
        2,
        "suppression identity must stay scoped to (orchestration_session_id, agent_id, execution.scope) so same-agent concurrent sessions remain independently visible: {json}"
    );
    assert_eq!(
        find_session_by_agent_and_orchestration_session(
            sessions,
            "claude_code-host",
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa",
        )
        .pointer("/orchestration_session_id")
        .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6faa")
    );
    assert_eq!(
        find_session_by_agent_and_orchestration_session(
            sessions,
            "claude_code-host",
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab",
        )
        .pointer("/orchestration_session_id")
        .and_then(Value::as_str),
        Some("0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fab")
    );
}

#[test]
fn agent_status_keeps_same_agent_concurrent_live_sessions_visible_from_session_records() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc1",
        "ash_orchestrator_session_one",
        "2026-04-05T00:00:02Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc1",
        Some("ash_orchestrator_session_one"),
        "2026-04-05T00:00:02Z",
    );
    write_runtime_participant(
        &fixture,
        "ash_codex_session_one",
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc1",
        RuntimeParticipantOptions::world_member(
            "running",
            true,
            "2026-04-05T00:00:02Z",
            "wld_live_member_0001",
            7,
            "ash_orchestrator_session_one",
        ),
    );
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc2",
        "ash_orchestrator_session_two",
        "2026-04-05T00:00:03Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc2",
        Some("ash_orchestrator_session_two"),
        "2026-04-05T00:00:03Z",
    );
    write_runtime_participant(
        &fixture,
        "ash_codex_session_two",
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc2",
        RuntimeParticipantOptions::world_member(
            "running",
            true,
            "2026-04-05T00:00:03Z",
            "wld_live_member_0002",
            8,
            "ash_orchestrator_session_two",
        ),
    );

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "agent status must keep same-agent concurrent live sessions visible when both rows come from store-owned session records: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let codex_rows: Vec<&Value> = sessions
        .iter()
        .filter(|session| {
            session.pointer("/agent_id").and_then(Value::as_str) == Some("codex-world")
        })
        .collect();
    assert_eq!(
        codex_rows.len(),
        2,
        "same-agent concurrent visibility must survive the session-record regrouping cutover when both parent sessions are selected candidates: {json}"
    );
    assert_eq!(
        find_session_by_agent_and_orchestration_session(
            sessions,
            "codex-world",
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc1",
        )
        .pointer("/participant_id")
        .and_then(Value::as_str),
        Some("ash_codex_session_one")
    );
    assert_eq!(
        find_session_by_agent_and_orchestration_session(
            sessions,
            "codex-world",
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fc2",
        )
        .pointer("/participant_id")
        .and_then(Value::as_str),
        Some("ash_codex_session_two")
    );
}

#[test]
fn agent_status_trace_only_participant_aware_fallback_keeps_same_agent_siblings_visible() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd1",
            "participant_id": "ash_trace_codex_one",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd2",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_trace_0001",
            "world_generation": 9,
            "data": { "message": "first trace-only sibling remains visible" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd1",
            "participant_id": "ash_trace_codex_two",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd3",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_trace_0001",
            "world_generation": 9,
            "data": { "message": "second trace-only sibling remains visible" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "world status should preserve participant-scoped trace siblings: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let codex_rows: Vec<&Value> = sessions
        .iter()
        .filter(|session| {
            session.pointer("/agent_id").and_then(Value::as_str) == Some("codex-world")
        })
        .collect();
    assert_eq!(
        codex_rows.len(),
        2,
        "participant-aware trace fallback must keep same-agent siblings in one orchestration session distinct: {json}"
    );
    assert_eq!(
        find_session_by_participant(sessions, "ash_trace_codex_one")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_trace_codex_one")
    );
    assert_eq!(
        find_session_by_participant(sessions, "ash_trace_codex_two")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_trace_codex_two")
    );
}

#[test]
fn agent_status_sibling_specific_suppression_keeps_other_trace_participants_visible() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_invalidated_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd4",
        "ash_trace_suppressed",
        "ash_orchestrator",
        "wld_trace_0002",
        10,
        None,
        "2026-04-05T00:00:02Z",
    );
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:03Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd4",
            "participant_id": "ash_trace_suppressed",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd5",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_trace_0002",
            "world_generation": 10,
            "data": { "message": "matching tombstoned participant must be suppressed" }
        }),
        json!({
            "ts": "2026-04-05T00:00:04Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd4",
            "participant_id": "ash_trace_survives",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd6",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_trace_0002",
            "world_generation": 10,
            "data": { "message": "sibling participant must remain visible" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "world status should keep non-suppressed sibling trace participants visible: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "participant-specific suppression must not collapse unrelated siblings: {json}"
    );
    assert_eq!(
        find_session_by_participant(sessions, "ash_trace_survives")
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_trace_survives")
    );
}

#[test]
fn agent_status_nested_parent_correlation_prefers_parent_participant_id_when_siblings_exist() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd7";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "participant_id": "ash_parent_one",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd8",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_nested_0001",
            "world_generation": 11,
            "data": { "message": "first pure-agent sibling is visible" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "participant_id": "ash_parent_two",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd9",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_nested_0001",
            "world_generation": 11,
            "data": { "message": "second pure-agent sibling is visible" }
        }),
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fda",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd8",
            "parent_participant_id": "ash_parent_one",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested record binds to the first sibling parent" }
        }),
        json!({
            "ts": "2026-04-05T00:00:03Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fdb",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fd9",
            "parent_participant_id": "ash_parent_two",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested record binds to the second sibling parent" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should correlate nested rows by parent_participant_id when sibling parents exist: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json["warnings"].as_array().map(Vec::len),
        Some(0),
        "participant-aware nested correlation should avoid coarse-match warnings: {json}"
    );
    let nested = json["nested_llm_records"]
        .as_array()
        .expect("nested_llm_records should be an array");
    assert_eq!(
        nested.len(),
        2,
        "placement-qualified sibling fixtures should preserve both nested correlations: {json}"
    );
    assert_eq!(
        nested[0]
            .pointer("/parent/participant_id")
            .and_then(Value::as_str),
        Some("ash_parent_one")
    );
    assert_eq!(
        nested[1]
            .pointer("/parent/participant_id")
            .and_then(Value::as_str),
        Some("ash_parent_two")
    );
}

#[test]
fn agent_status_persists_resumed_from_participant_id_for_replacement_members() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
        "ash_orchestrator_lineage",
        "2026-04-05T00:00:01Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
        Some("ash_orchestrator_lineage"),
        "2026-04-05T00:00:01Z",
    );
    write_invalidated_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
        "ash_codex_old_lineage",
        "ash_orchestrator_lineage",
        "wld_old_0003",
        6,
        None,
        "2026-04-05T00:00:02Z",
    );
    write_replacement_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb3",
        "ash_codex_new_lineage",
        "ash_orchestrator_lineage",
        "wld_new_0003",
        7,
        "ash_codex_old_lineage",
        "2026-04-05T00:00:03Z",
    );

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "world status should succeed for replacement lineage fixtures: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "replacement member should win world status selection: {json}"
    );
    let replacement = find_session_by_agent(sessions, "codex-world");
    assert_eq!(
        replacement
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_codex_new_lineage")
    );
    assert_eq!(
        replacement
            .pointer("/world_generation")
            .and_then(Value::as_u64),
        Some(7)
    );

    let persisted = serde_json::from_str::<Value>(
        &fs::read_to_string(participant_manifest_path(&fixture, "ash_codex_new_lineage"))
            .expect("replacement participant manifest should be readable"),
    )
    .expect("replacement participant manifest should be valid JSON");
    assert_eq!(
        persisted
            .pointer("/resumed_from_participant_id")
            .and_then(Value::as_str),
        Some("ash_codex_old_lineage"),
        "replacement participant persistence must keep resumed_from_participant_id as the lineage field name"
    );
    assert!(
        persisted.get("resumed_from_session_handle_id").is_none(),
        "replacement participant persistence must not revert to the legacy resumed_from_session_handle_id field name"
    );
}

#[test]
fn agent_status_alias_world_member_keeps_exact_backend_and_canonical_runtime_family() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: codex-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:codex-host
    - cli:codex-world
"#,
    );
    fixture.write_agent_file(
        "codex.yaml",
        &cli_agent_file_v3_host_and_world("codex", true, true),
    );
    write_live_runtime_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd1",
        "ash_orchestrator_alias_world",
        "2026-04-05T00:00:01Z",
    );
    write_active_orchestration_session(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd1",
        Some("ash_orchestrator_alias_world"),
        "2026-04-05T00:00:01Z",
    );
    write_replacement_world_member_manifest(
        &fixture,
        "codex-world",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fd1",
        "ash_codex_world_member",
        "ash_orchestrator_alias_world",
        "wld_alias_0001",
        4,
        "ash_codex_world_member_previous",
        "2026-04-05T00:00:03Z",
    );

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "world status should succeed for aliased exact backend fixtures: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let alias_member = find_session_by_agent(sessions, "codex-world");
    assert_eq!(
        alias_member.pointer("/agent_id").and_then(Value::as_str),
        Some("codex-world")
    );
    assert_eq!(
        alias_member.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-world"),
        "status must keep the exact aliased backend selector visible: {alias_member}"
    );

    let persisted = serde_json::from_str::<Value>(
        &fs::read_to_string(participant_manifest_path(
            &fixture,
            "ash_codex_world_member",
        ))
        .expect("aliased participant manifest should be readable"),
    )
    .expect("aliased participant manifest should be valid JSON");
    assert_eq!(
        persisted.pointer("/agent_id").and_then(Value::as_str),
        Some("codex-world")
    );
    assert_eq!(
        persisted.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        persisted
            .pointer("/internal/resolved_agent_kind")
            .and_then(Value::as_str),
        Some("codex"),
        "persisted alias manifests must keep canonical runtime-family truth separate from alias identity: {persisted}"
    );
}

#[test]
fn agent_status_surfaces_host_successor_lineage_for_active_orchestrator_sessions() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        Some("ash_orchestrator_new_lineage"),
        "2026-04-05T00:00:03Z",
    );
    write_invalidated_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        "ash_orchestrator_old_lineage",
        "2026-04-05T00:00:01Z",
    );
    write_runtime_participant(
        &fixture,
        "ash_orchestrator_new_lineage",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb4",
        RuntimeParticipantOptions::host_orchestrator("running", true, "2026-04-05T00:00:03Z")
            .with_resumed_from_participant_id(Some("ash_orchestrator_old_lineage")),
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should succeed for host successor lineage fixtures: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let successor = find_session_by_participant(sessions, "ash_orchestrator_new_lineage");
    assert_eq!(
        successor.pointer("/role").and_then(Value::as_str),
        Some("orchestrator")
    );
    assert_eq!(
        successor.pointer("/participant_id").and_then(Value::as_str),
        Some("ash_orchestrator_new_lineage"),
        "status must surface the live successor participant after public control successor flows"
    );

    let persisted = serde_json::from_str::<Value>(
        &fs::read_to_string(participant_manifest_path(
            &fixture,
            "ash_orchestrator_new_lineage",
        ))
        .expect("host successor manifest should be readable"),
    )
    .expect("host successor manifest should be valid JSON");
    assert_eq!(
        persisted
            .pointer("/resumed_from_participant_id")
            .and_then(Value::as_str),
        Some("ash_orchestrator_old_lineage")
    );
    assert!(
        persisted.get("resumed_from_session_handle_id").is_none(),
        "host successor persistence must keep participant lineage canonical"
    );
}

#[test]
fn host_successor_session_persists_durable_attach_continuity_contract() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_orchestration_session_with_manifest_options(
        &fixture,
        OrchestrationSessionManifestSpec {
            agent_id: "claude_code",
            orchestration_session_id: "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
            active_session_handle_id: Some("ash_orchestrator_new_attach_contract"),
            state: "active",
            ts: "2026-04-05T00:00:05Z",
            world_binding: None,
        },
        OrchestrationSessionManifestOptions {
            host_attach_contract: Some(Some("uaa-successor-continuity-1")),
            ..OrchestrationSessionManifestOptions::default()
        },
    );
    write_invalidated_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
        "ash_orchestrator_old_attach_contract",
        "2026-04-05T00:00:04Z",
    );
    write_runtime_participant(
        &fixture,
        "ash_orchestrator_new_attach_contract",
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
        RuntimeParticipantOptions::host_orchestrator("running", true, "2026-04-05T00:00:05Z")
            .with_resumed_from_participant_id(Some("ash_orchestrator_old_attach_contract")),
    );

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should succeed for successor attach-contract fixtures: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let successor = find_session_by_participant(sessions, "ash_orchestrator_new_attach_contract");
    assert_eq!(
        successor.pointer("/participant_id").and_then(Value::as_str),
        Some("ash_orchestrator_new_attach_contract")
    );
    assert_eq!(
        successor
            .pointer("/attached_participant_id")
            .and_then(Value::as_str),
        Some("ash_orchestrator_new_attach_contract"),
        "status must keep the live successor attached to the canonical participant id"
    );

    let persisted = serde_json::from_str::<Value>(
        &fs::read_to_string(canonical_orchestration_session_path(
            &fixture,
            "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb5",
        ))
        .expect("host successor session should be readable"),
    )
    .expect("host successor session should be valid JSON");
    assert_eq!(
        persisted
            .pointer("/host_attach_contract/continuity_uaa_session_id")
            .and_then(Value::as_str),
        Some("uaa-successor-continuity-1"),
        "successor sessions must retain the durable attach continuity selector"
    );
    assert_eq!(
        persisted
            .pointer("/host_attach_contract/backend_id")
            .and_then(Value::as_str),
        Some("cli:claude_code-host"),
        "successor sessions must keep the durable attach contract bound to the same backend"
    );
}

#[test]
fn agent_status_json_prefers_live_runtime_member_manifest_with_top_level_world_identity() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb6",
        "ash_orchestrator_runtime_member",
        "2026-04-05T00:00:01Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb6",
        Some("ash_orchestrator_runtime_member"),
        "2026-04-05T00:00:01Z",
    );
    write_runtime_participant(
        &fixture,
        "ash_codex_runtime_member",
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb6",
        RuntimeParticipantOptions::world_member(
            "running",
            true,
            "2026-04-05T00:00:02Z",
            "wld_runtime_member_0004",
            9,
            "ash_orchestrator_runtime_member",
        ),
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:03Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "codex",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb6",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fb7",
        "participant_id": "ash_trace_member_should_lose",
        "backend_id": "cli:codex",
        "client": "codex",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "member",
        "world_id": "wld_trace_member_should_lose",
        "world_generation": 3,
        "data": { "message": "trace fallback should not override the live runtime member manifest" }
    })]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status --json should surface the live runtime member from authoritative state: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    let member = find_session_by_agent(sessions, "codex-world");
    assert_eq!(
        member.pointer("/source_kind").and_then(Value::as_str),
        Some("live_runtime")
    );
    assert_eq!(
        member.pointer("/participant_id").and_then(Value::as_str),
        Some("ash_codex_runtime_member"),
        "the selected live member must come from runtime state rather than trace fallback: {json}"
    );
    assert_eq!(
        member.pointer("/execution/scope").and_then(Value::as_str),
        Some("world")
    );
    assert_eq!(
        member.pointer("/world_id").and_then(Value::as_str),
        Some("wld_runtime_member_0004"),
        "runtime-owned world members must publish world_id at the top level on agent status --json: {json}"
    );
    assert_eq!(
        member.pointer("/world_generation").and_then(Value::as_u64),
        Some(9),
        "runtime-owned world members must publish world_generation at the top level on agent status --json: {json}"
    );
    assert_eq!(
        member.pointer("/posture").and_then(Value::as_str),
        Some("active_attached")
    );
    assert_eq!(
        member
            .pointer("/attached_participant_id")
            .and_then(Value::as_str),
        Some("ash_orchestrator_runtime_member")
    );
    assert_ne!(
        member.pointer("/attached_participant_id").and_then(Value::as_str),
        member.pointer("/participant_id").and_then(Value::as_str),
        "member rows must source attached_participant_id from the parent session rather than the member participant id: {json}"
    );
    assert_eq!(
        member
            .pointer("/pending_inbox_count")
            .and_then(Value::as_u64),
        Some(0)
    );
}

#[test]
fn agent_status_keeps_stale_terminal_member_trace_rows_auditable_without_reviving_them() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    write_live_runtime_manifest(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb8",
        "ash_orchestrator_terminal_audit",
        "2026-04-05T00:00:01Z",
    );
    write_active_orchestration_session(
        &fixture,
        "claude_code",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb8",
        Some("ash_orchestrator_terminal_audit"),
        "2026-04-05T00:00:01Z",
    );
    write_invalidated_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb8",
        "ash_codex_terminal_old",
        "ash_orchestrator_terminal_audit",
        "wld_terminal_old_0008",
        5,
        None,
        "2026-04-05T00:00:02Z",
    );
    write_replacement_world_member_manifest(
        &fixture,
        "codex",
        "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb8",
        "ash_codex_terminal_new",
        "ash_orchestrator_terminal_audit",
        "wld_terminal_new_0008",
        6,
        "ash_codex_terminal_old",
        "2026-04-05T00:00:03Z",
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:04Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "task_end",
        "agent_id": "codex",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6fb8",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fb9",
        "participant_id": "ash_codex_terminal_old",
        "backend_id": "cli:codex",
        "client": "codex",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "member",
        "world_id": "wld_terminal_old_0008",
        "world_generation": 5,
        "data": { "message": "historical terminal row remains auditable but must not become live again" }
    })]);

    let output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        output.status.success(),
        "world status should suppress stale terminal trace rows once a replacement member is live: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "stale terminal trace rows must remain auditable without reviving an old live member: {json}"
    );
    let replacement = find_session_by_agent(sessions, "codex-world");
    assert_eq!(
        replacement
            .pointer("/participant_id")
            .and_then(Value::as_str),
        Some("ash_codex_terminal_new")
    );
    assert_eq!(
        replacement.pointer("/world_id").and_then(Value::as_str),
        Some("wld_terminal_new_0008")
    );
    assert_eq!(
        replacement
            .pointer("/world_generation")
            .and_then(Value::as_u64),
        Some(6)
    );
}

#[test]
fn agent_status_prefers_newest_pure_session_event_when_trace_lines_are_out_of_order() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    let run_id = "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14";
    let ts = "2026-04-05T00:00:02+00:00";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": run_id,
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "data": { "message": "newest member session event intentionally omits world fields" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_stale_0001",
            "world_generation": 6,
            "data": { "message": "older stale member session event arrives later in file order" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_malformed_world_identity_failure(
        &output,
        "codex-world",
        orchestration_session_id,
        run_id,
        ts,
    );
}

#[test]
fn agent_status_fails_when_newest_world_scoped_event_omits_top_level_world_id() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    let run_id = "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f16";
    let ts = "2026-04-05T00:00:03+00:00";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:03Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": run_id,
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_generation": 8,
            "data": { "message": "newest member session event omits top-level world_id" }
        }),
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "world_id": "wld_stale_0001",
            "world_generation": 7,
            "data": { "message": "older event remains fully formed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_malformed_world_identity_failure(
        &output,
        "codex-world",
        orchestration_session_id,
        run_id,
        ts,
    );
}

#[test]
fn agent_status_scope_host_ignores_filtered_out_malformed_world_rows() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:03Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f17",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "member",
            "data": { "message": "filtered-out world row is malformed" }
        }),
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-host",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f18",
            "backend_id": "cli:claude_code-host",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "data": { "message": "host-scoped orchestrator row remains valid" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--scope", "host", "--json"]);
    assert!(
        output.status.success(),
        "host scope should ignore malformed world-scoped rows that are filtered out: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "--scope host should only emit the host-scoped session row: {json}"
    );
    let session = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        session.pointer("/execution/scope").and_then(Value::as_str),
        Some("host")
    );
}

#[test]
fn agent_status_ignores_non_selected_trace_orchestrator_roles() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-host",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-host",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "data": { "message": "selected orchestrator session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "stale member row claims orchestrator" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should succeed when a non-selected agent claims orchestrator: {output:?}"
    );
    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");

    let orchestrator = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        orchestrator.pointer("/role").and_then(Value::as_str),
        Some("orchestrator"),
        "selected orchestrator must remain the only orchestrator session: {json}"
    );

    let codex = find_session_by_agent(sessions, "codex-world");
    assert!(
        codex
            .pointer("/role")
            .is_some_and(serde_json::Value::is_null),
        "non-selected stale orchestrator rows must collapse to null role: {json}"
    );

    let orchestrator_output = fixture.run(&["agent", "status", "--role", "orchestrator", "--json"]);
    assert!(
        orchestrator_output.status.success(),
        "orchestrator-filtered status should succeed: {orchestrator_output:?}"
    );
    let orchestrator_json = parse_json_output(&orchestrator_output);
    let orchestrator_sessions = orchestrator_json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        orchestrator_sessions.len(),
        1,
        "only the configured orchestrator should match --role orchestrator: {orchestrator_json}"
    );
    assert_eq!(
        find_session_by_agent(orchestrator_sessions, "claude_code-host")
            .pointer("/role")
            .and_then(Value::as_str),
        Some("orchestrator")
    );

    let member_output = fixture.run(&["agent", "status", "--role", "member", "--json"]);
    assert!(
        member_output.status.success(),
        "member-filtered status should succeed: {member_output:?}"
    );
    let member_json = parse_json_output(&member_output);
    assert_eq!(
        member_json.pointer("/role_filter").and_then(Value::as_str),
        Some("member"),
        "member-filtered status must echo the requested role filter: {member_json}"
    );
    assert_eq!(
        member_json["sessions"]
            .as_array()
            .expect("sessions should be an array")
            .len(),
        0,
        "stale non-selected orchestrator roles must not become filterable member rows: {member_json}"
    );
}

#[test]
fn agent_status_keeps_selected_orchestrator_host_scoped_when_trace_posture_says_in_world() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:claude_code-host
"#,
    );
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:00Z",
        "event_type": "agent_event",
        "session_id": "ses_agent_hub",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code-host",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
        "backend_id": "cli:claude_code-host",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "role": "orchestrator",
        "placement_posture": {
            "execution": "in_world"
        },
        "world_id": "wld_active_0002",
        "world_generation": 7,
        "data": { "message": "trace posture should not move the selected orchestrator into world scope" }
    })]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should succeed when the selected orchestrator trace posture says in_world: {output:?}"
    );
    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "placement-qualified host fixtures should remain visible even if trace posture claims in_world: {json}"
    );
    assert_eq!(
        sessions[0].pointer("/agent_id").and_then(Value::as_str),
        Some("claude_code-host")
    );
    assert_eq!(
        sessions[0]
            .pointer("/execution/scope")
            .and_then(Value::as_str),
        Some("host")
    );

    let world_output = fixture.run(&["agent", "status", "--scope", "world", "--json"]);
    assert!(
        world_output.status.success(),
        "world-filtered status should succeed: {world_output:?}"
    );
    let world_json = parse_json_output(&world_output);
    assert_eq!(
        world_json["sessions"]
            .as_array()
            .expect("sessions should be an array")
            .len(),
        0,
        "world-filtered status must keep the contradictory trace posture suppressed: {world_json}"
    );
}

#[test]
fn agent_status_unsupported_event_roles_fall_back_to_contract_roles() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_list_and_status_contracts();
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-host",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-host",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "unexpected",
            "data": { "message": "unsupported role should not leak" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "codex-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:codex-world",
            "client": "codex",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "unexpected",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "unsupported role should collapse to null" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should succeed when unsupported event roles are present: {output:?}"
    );
    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");

    let orchestrator = find_session_by_agent(sessions, "claude_code-host");
    assert_eq!(
        orchestrator.pointer("/role").and_then(Value::as_str),
        Some("orchestrator"),
        "unsupported explicit roles for the configured orchestrator must fall back to orchestrator: {json}"
    );

    let member = find_session_by_agent(sessions, "codex-world");
    assert!(
        member
            .pointer("/role")
            .is_some_and(serde_json::Value::is_null),
        "unsupported explicit roles for non-orchestrators must fall back to null: {json}"
    );

    let unexpected_output = fixture.run(&["agent", "status", "--role", "unexpected", "--json"]);
    assert!(
        unexpected_output.status.success(),
        "status should not reject unknown role filters even when no rows match: {unexpected_output:?}"
    );
    let unexpected_json = parse_json_output(&unexpected_output);
    assert_eq!(
        unexpected_json
            .pointer("/role_filter")
            .and_then(Value::as_str),
        Some("unexpected"),
        "status should echo the requested unexpected role filter: {unexpected_json}"
    );
    assert_eq!(
        unexpected_json["sessions"]
            .as_array()
            .expect("sessions should be an array")
            .len(),
        0,
        "unsupported event roles must not become filterable session roles: {unexpected_json}"
    );
}

#[test]
fn agent_doctor_json_locks_field_names_omissions_and_check_order() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_doctor_contract();

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert!(
        output.status.success(),
        "substrate agent doctor --json should succeed for a valid host-only successor fixture: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.get("healthy").and_then(Value::as_bool),
        Some(true),
        "doctor should report a healthy control plane for the host-only fixture: {json}"
    );
    assert_eq!(
        json.get("fail_closed").and_then(Value::as_bool),
        Some(false),
        "healthy doctor output must not mark fail_closed: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/agent_id")
            .and_then(Value::as_str),
        Some("claude_code-host")
    );
    assert_eq!(
        json.pointer("/orchestrator/backend_id")
            .and_then(Value::as_str),
        Some("cli:claude_code-host"),
        "doctor orchestrator summary must publish the derived backend_id: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/execution/scope")
            .and_then(Value::as_str),
        Some("host"),
        "doctor orchestrator summary must preserve execution.scope: {json}"
    );
    assert!(
        json.pointer("/orchestrator/provider").is_none(),
        "doctor orchestrator summary must omit provider: {json}"
    );
    assert!(
        json.pointer("/orchestrator/auth_authority").is_none(),
        "doctor orchestrator summary must omit auth_authority: {json}"
    );

    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    let observed: Vec<&str> = checks
        .iter()
        .map(|check| {
            check
                .pointer("/check")
                .and_then(Value::as_str)
                .expect("check id should be a string")
        })
        .collect();
    assert_eq!(
        observed,
        vec![
            "inventory_scan",
            "orchestrator_selection",
            "runtime_realizability",
            "participant_store",
            "member_selection",
            "policy_allowlist",
            "world_boundary",
        ],
        "doctor checks must stay in the contract-locked order: {json}"
    );

    let statuses: Vec<&str> = checks
        .iter()
        .map(|check| {
            check
                .pointer("/status")
                .and_then(Value::as_str)
                .expect("check status should be a string")
        })
        .collect();
    assert_eq!(
        statuses,
        vec![
            "pass",
            "pass",
            "pass",
            "pass",
            "not_applicable",
            "pass",
            "not_applicable",
        ],
        "host-only doctor fixture should report a not_applicable world boundary after the four required passes: {json}"
    );
}

#[test]
fn agent_doctor_json_accepts_host_only_version_3_orchestrator_inventory() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"agents:
  allowed_backends:
    - cli:claude_code-host
    - cli:helper
"#,
    );
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    fixture.write_agent_file(
        "helper.yaml",
        &cli_agent_file_v3("helper", "host", false, true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert!(
        output.status.success(),
        "agent doctor should accept a host-only version 3 orchestrator inventory: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/orchestrator/agent_id")
            .and_then(Value::as_str),
        Some("claude_code-host")
    );
    assert_eq!(
        json.pointer("/orchestrator/display_label")
            .and_then(Value::as_str),
        Some("claude_code (host)")
    );
    assert_eq!(
        json.pointer("/orchestrator/backend_id")
            .and_then(Value::as_str),
        Some("cli:claude_code-host"),
        "Packet 2 must surface the placement-qualified exact backend id for host-only version 3 orchestrator inventory: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/execution/scope")
            .and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(json.get("healthy").and_then(Value::as_bool), Some(true));
}

#[test]
fn agent_doctor_json_publishes_non_codex_live_tool_posture_without_overclaiming_parity() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_doctor_contract();

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert!(
        output.status.success(),
        "agent doctor should succeed for the selected claude_code host orchestrator fixture: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/orchestrator/backend_id")
            .and_then(Value::as_str),
        Some("cli:claude_code-host"),
        "doctor must keep the exact selected backend visible: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/live_tool_support/runtime_family")
            .and_then(Value::as_str),
        Some("claude_code")
    );
    assert_eq!(
        json.pointer("/orchestrator/live_tool_support/validation_state")
            .and_then(Value::as_str),
        Some("smoke_validated"),
        "doctor must publish the validated selected-host claude_code posture once Slice 54 parity is landed: {json}"
    );
    assert_eq!(
        json.pointer("/orchestrator/live_tool_support/support_state")
            .and_then(Value::as_str),
        Some("selected_runtime_supported"),
        "doctor must report selected-host claude_code parity without widening the claim beyond that scope: {json}"
    );
    assert!(
        json.pointer("/orchestrator/live_tool_support/reason")
            .and_then(Value::as_str)
            .is_some_and(
                |reason| reason.contains("selected-runtime host-tool parity gate is open")
            ),
        "doctor must explain the validated selected-host claude_code posture truthfully: {json}"
    );
}

#[test]
fn agent_doctor_fails_at_orchestrator_selection_when_protocol_is_missing() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3_with_session_contract(
            "claude_code",
            "host",
            true,
            true,
            true,
            "claude_code",
            SessionContractOptions {
                protocol: None,
                capability_override: None,
                ..SessionContractOptions::default()
            },
        ),
    );
    fixture.write_agent_file(
        "helper.yaml",
        &cli_agent_file_v3("helper", "host", false, true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_doctor_fails_at_orchestrator_selection(
        &output,
        "orchestrator agent 'claude_code-host' does not advertise protocol 'substrate.agent.session'",
    );
}

#[test]
fn agent_doctor_fails_at_orchestrator_selection_when_protocol_is_wrong() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3_with_session_contract(
            "claude_code",
            "host",
            true,
            true,
            true,
            "claude_code",
            SessionContractOptions {
                protocol: Some("openai.responses"),
                capability_override: None,
                ..SessionContractOptions::default()
            },
        ),
    );
    fixture.write_agent_file(
        "helper.yaml",
        &cli_agent_file_v3("helper", "host", false, true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_doctor_fails_at_orchestrator_selection(
        &output,
        "orchestrator agent 'claude_code-host' does not advertise protocol 'substrate.agent.session'",
    );
}

#[test]
fn agent_doctor_fails_at_orchestrator_selection_when_required_capability_is_false() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3_with_session_contract(
            "claude_code",
            "host",
            true,
            true,
            true,
            "claude_code",
            SessionContractOptions {
                protocol: Some(PURE_AGENT_PROTOCOL),
                capability_override: Some(CapabilityOverride::ForceFalse("event_stream")),
                ..SessionContractOptions::default()
            },
        ),
    );
    fixture.write_agent_file(
        "helper.yaml",
        &cli_agent_file_v3("helper", "host", false, true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_doctor_fails_at_orchestrator_selection(
        &output,
        "orchestrator agent 'claude_code-host' is missing required capability 'event_stream'",
    );
}

#[test]
fn agent_doctor_fails_at_orchestrator_selection_when_required_capability_is_omitted() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3_with_session_contract(
            "claude_code",
            "host",
            true,
            true,
            true,
            "claude_code",
            SessionContractOptions {
                protocol: Some(PURE_AGENT_PROTOCOL),
                capability_override: Some(CapabilityOverride::Omit("event_stream")),
                ..SessionContractOptions::default()
            },
        ),
    );
    fixture.write_agent_file(
        "helper.yaml",
        &cli_agent_file_v3("helper", "host", false, true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_doctor_fails_at_orchestrator_selection(
        &output,
        "orchestrator agent 'claude_code-host' is missing required capability 'event_stream'",
    );
}

#[test]
fn agent_doctor_fails_at_runtime_realizability_when_selected_binary_is_missing() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3_with_session_contract(
            "claude_code",
            "host",
            true,
            true,
            true,
            "claude_code",
            SessionContractOptions {
                binary: "definitely_missing_substrate_agent_binary",
                ..SessionContractOptions::default()
            },
        ),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(4),
        "doctor should classify missing orchestrator binaries as host-prereq failures: {output:?}"
    );

    let json = parse_json_output(&output);
    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    let observed: Vec<&str> = checks
        .iter()
        .map(|check| check.pointer("/check").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(
        observed,
        vec![
            "inventory_scan",
            "orchestrator_selection",
            "runtime_realizability",
        ],
        "doctor must stop at runtime_realizability before policy/world checks on binary resolution failures: {json}"
    );
    assert!(
        checks[2]
            .pointer("/reason")
            .and_then(Value::as_str)
            .is_some_and(|reason| reason.contains("did not resolve on the host")),
        "runtime_realizability must explain the missing binary: {json}"
    );
}

#[test]
fn agent_doctor_fails_at_runtime_realizability_when_selected_cli_mode_is_per_request() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_doctor_prereqs();
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3_with_session_contract(
            "claude_code",
            "host",
            true,
            true,
            true,
            "claude_code",
            SessionContractOptions {
                cli_mode: "per_request",
                ..SessionContractOptions::default()
            },
        ),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "doctor should classify unsupported cli.mode values as runtime contract failures: {output:?}"
    );

    let json = parse_json_output(&output);
    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    let observed: Vec<&str> = checks
        .iter()
        .map(|check| check.pointer("/check").and_then(Value::as_str).unwrap())
        .collect();
    assert_eq!(
        observed,
        vec![
            "inventory_scan",
            "orchestrator_selection",
            "runtime_realizability",
        ],
        "doctor must stop at runtime_realizability before policy/world checks on unsupported cli.mode values: {json}"
    );
    assert_eq!(
        checks[2].pointer("/reason").and_then(Value::as_str),
        Some(
            "selected runtime 'claude_code-host' is not runtime-realizable because cli.mode=per_request is unsupported; only cli.mode=persistent is supported for the first caller path"
        )
    );
}

#[test]
fn production_runtime_snapshot_writes_remain_centralized_in_state_store() {
    // Match the complete path-only helper so edits inside it put its markers back in scope.
    const AUTO_ATTACH_PATH_CALCULATION: &str = r#"
#[cfg(target_os = "linux")]
fn state_store_authority_home(store: &AgentRuntimeStateStore) -> Result<PathBuf> {
    let sessions_dir = store.sessions_dir();
    let home = sessions_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "owner_unreachable: auto-attach StateStore has no bound bootstrap-home ancestor"
            )
        })?;
    if sessions_dir != home.join("run").join("agent-hub").join("sessions") {
        anyhow::bail!(
            "owner_unreachable: auto-attach StateStore bootstrap-home binding is malformed"
        );
    }
    Ok(home.to_path_buf())
}
"#;
    const STORE_TESTS_DECLARATION: &str = r#"
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
#[path = "store_tests.rs"]
mod tests;
"#;

    let src_root = repo_root().join("crates/shell/src");
    let auto_attach = src_root.join("execution/agent_runtime/auto_attach.rs");
    let store_tests =
        src_root.join("execution/agent_runtime/host_session_authority/store_tests.rs");
    let store_declares_test_fixture =
        read_repo_file("crates/shell/src/execution/agent_runtime/host_session_authority/store.rs")
            .ends_with(STORE_TESTS_DECLARATION);
    let forbidden_markers = [
        "join(\"agent-hub\")",
        "join(\"handles\")",
        "join(\"participants\")",
        "join(\"leases\")",
        "handles_dir()",
        "participants_dir()",
        "sessions_dir()",
    ];

    let offenders = collect_rust_files(&src_root)
        .into_iter()
        .filter(|path| path.file_name().and_then(|name| name.to_str()) != Some("state_store.rs"))
        .filter(|path| !store_declares_test_fixture || *path != store_tests)
        .filter_map(|path| {
            let mut source = read_production_shell_source_without_inline_tests(&path);
            if path == auto_attach {
                source = source.replacen(AUTO_ATTACH_PATH_CALCULATION, "\n", 1);
            }
            let hits = forbidden_markers
                .iter()
                .copied()
                .filter(|marker| {
                    if path.file_name().and_then(|name| name.to_str()) == Some("control.rs") {
                        return *marker != "handles_dir()" && *marker != "join(\"handles\")";
                    }
                    true
                })
                .filter(|marker| source.contains(marker))
                .collect::<Vec<_>>();
            (!hits.is_empty()).then_some(format!("{} => {}", path.display(), hits.join(", ")))
        })
        .collect::<Vec<_>>();

    assert!(
        offenders.is_empty(),
        "Flat compatibility session, participant, and lease writes belong in state_store.rs. \
         Legacy handles are read-only compatibility input. Suspicious production path markers\n{}",
        offenders.join(" | ")
    );
}

#[test]
fn agent_doctor_fails_closed_on_world_member_allowlist_before_world_boundary() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"world:
  enabled: false
agents:
  enabled: true
  hub:
    orchestrator_agent_id: codex-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

agents:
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
"#,
    );
    fixture.write_agent_file(
        "codex.yaml",
        &cli_agent_file_v3_host_and_world("codex", true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(5),
        "doctor should fail on the member backend allowlist before world boundary checks: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(json.get("healthy").and_then(Value::as_bool), Some(false));
    assert_eq!(json.get("fail_closed").and_then(Value::as_bool), Some(true));

    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    let observed: Vec<&str> = checks
        .iter()
        .map(|check| {
            check
                .pointer("/check")
                .and_then(Value::as_str)
                .expect("check id should be a string")
        })
        .collect();
    assert_eq!(
        observed,
        vec![
            "inventory_scan",
            "orchestrator_selection",
            "runtime_realizability",
            "participant_store",
            "member_selection",
            "policy_allowlist",
        ],
        "fail-closed routing must stop at the member backend allowlist before world_boundary: {json}"
    );
    assert_eq!(
        checks[5].pointer("/reason").and_then(Value::as_str),
        Some(
            "required world-scoped member backend 'cli:codex-world' is not allowlisted by effective policy agents.allowed_backends"
        ),
        "member dispatch must be gated by the derived backend_id before world boundary handling: {json}"
    );
}

#[test]
fn agent_doctor_host_only_inventory_keeps_zero_world_member_candidates_not_applicable() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.seed_inventory_for_doctor_contract();

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert!(
        output.status.success(),
        "doctor should preserve host-only behavior when zero eligible world members exist: {output:?}"
    );

    let json = parse_json_output(&output);
    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    assert_eq!(
        checks[4].pointer("/check").and_then(Value::as_str),
        Some("member_selection")
    );
    assert_eq!(
        checks[4].pointer("/status").and_then(Value::as_str),
        Some("not_applicable"),
        "zero eligible world members must preserve a not_applicable member-selection posture: {json}"
    );
    assert_eq!(
        checks[6].pointer("/check").and_then(Value::as_str),
        Some("world_boundary")
    );
    assert_eq!(
        checks[6].pointer("/status").and_then(Value::as_str),
        Some("not_applicable"),
        "zero eligible world members must keep world-boundary checks dormant: {json}"
    );
}

#[test]
fn agent_doctor_exactly_one_world_member_candidate_continues_into_world_boundary_checks() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"world:
  enabled: false
agents:
  enabled: true
  hub:
    orchestrator_agent_id: codex-host
"#,
    );
    fixture.write_global_policy_patch(
        r#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

agents:
  allowed_backends:
    - "cli:codex-host"
    - "cli:codex-world"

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
    fixture.write_agent_file(
        "codex.yaml",
        &cli_agent_file_v3_host_and_world("codex", true, true),
    );

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(3),
        "exactly one eligible world member must continue through world-boundary validation: {output:?}"
    );

    let json = parse_json_output(&output);
    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    let observed: Vec<&str> = checks
        .iter()
        .map(|check| {
            check
                .pointer("/check")
                .and_then(Value::as_str)
                .expect("check id should be a string")
        })
        .collect();
    assert_eq!(
        observed,
        vec![
            "inventory_scan",
            "orchestrator_selection",
            "runtime_realizability",
            "participant_store",
            "member_selection",
            "policy_allowlist",
            "world_boundary",
        ],
        "a unique world member candidate must advance through member_selection and policy_allowlist before world_boundary: {json}"
    );
    assert_eq!(
        checks[4].pointer("/status").and_then(Value::as_str),
        Some("pass"),
        "exactly one eligible world member must satisfy member_selection: {json}"
    );
    assert_eq!(
        checks[5].pointer("/status").and_then(Value::as_str),
        Some("pass"),
        "the unique selected member must continue through policy_allowlist: {json}"
    );
    assert_eq!(
        checks[6].pointer("/status").and_then(Value::as_str),
        Some("fail")
    );
    assert_eq!(
        checks[6].pointer("/reason").and_then(Value::as_str),
        Some("world-scoped member posture requires world isolation but world is disabled"),
        "world-boundary failure must be reported only after unique member selection succeeds: {json}"
    );
}

#[test]
fn doctor_member_selection_contract_source_locks_ambiguous_fail_closed_path() {
    let dispatch_contract =
        read_repo_file("crates/shell/src/execution/agent_runtime/dispatch_contract.rs");
    assert!(
        dispatch_contract
            .contains("ambiguous world member selection: multiple eligible {} members found"),
        "dispatch_contract.rs must retain the shared ambiguous world-member fail-closed format"
    );
    assert!(
        dispatch_contract.contains("AgentExecutionScope::World => \"world-scoped\""),
        "dispatch_contract.rs must keep world member ambiguity locked to the world-scoped label"
    );

    let agents_cmd = read_repo_file("crates/shell/src/execution/agents_cmd.rs");
    let member_selection = agents_cmd
        .find("check: \"member_selection\"")
        .expect("agents_cmd.rs must report a doctor member_selection check");
    let policy_allowlist = agents_cmd
        .find("check: \"policy_allowlist\"")
        .expect("agents_cmd.rs must report a doctor policy_allowlist check");
    let world_boundary = agents_cmd
        .find("check: \"world_boundary\"")
        .expect("agents_cmd.rs must report a doctor world_boundary check");
    assert!(
        member_selection < policy_allowlist && policy_allowlist < world_boundary,
        "doctor must keep member_selection ahead of policy_allowlist and world_boundary in source order"
    );
    assert!(
        agents_cmd.contains("validate_member_selection(&effective_config, &inventory)"),
        "doctor must reuse the shared runtime member-selection helper rather than drifting to a separate truth source"
    );
}

#[test]
fn agent_doctor_does_not_treat_trace_records_as_control_plane_authorization() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: ""
"#,
    );
    fixture.write_global_policy_patch(
        r#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

agents:
  allowed_backends:
    - "cli:claude_code-host"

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
    fixture.write_trace_events(&[json!({
        "ts": "2026-04-05T00:00:00Z",
        "event_type": "agent_event",
        "session_id": "ses_trace_only",
        "component": "agent-hub",
        "kind": "status",
        "agent_id": "claude_code",
        "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
        "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
        "backend_id": "cli:claude_code",
        "client": "claude_code",
        "router": "agent_hub",
        "protocol": "substrate.agent.session",
        "data": { "message": "trace says the orchestrator is healthy" }
    })]);

    let output = fixture.run(&["agent", "doctor", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "trace-only observation must not authorize orchestrator selection: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(json.get("healthy").and_then(Value::as_bool), Some(false));
    let checks = json["checks"]
        .as_array()
        .expect("checks should be an array");
    assert_eq!(
        checks[1].pointer("/check").and_then(Value::as_str),
        Some("orchestrator_selection"),
        "doctor must still fail at orchestrator selection even when trace records look healthy: {json}"
    );
    assert_eq!(
        checks[1].pointer("/status").and_then(Value::as_str),
        Some("fail")
    );
    assert_eq!(
        checks[1].pointer("/reason").and_then(Value::as_str),
        Some("agents.hub.orchestrator_agent_id must select an orchestrator"),
        "event-plane or trace-plane records must not back-authorize control-plane actions: {json}"
    );
}

#[test]
fn agent_status_uses_top_level_tuple_fields_for_pure_and_nested_records() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-world
"#,
    );
    fixture.write_global_policy_patch(
        r#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

agents:
  allowed_backends:
    - "cli:claude_code-world"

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
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "world", true, true, true),
    );
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should stay readable with tuple-compatible trace records: {output:?}"
    );

    let json = parse_json_output(&output);
    let sessions = json["sessions"]
        .as_array()
        .expect("sessions should be an array");
    assert_eq!(
        sessions.len(),
        1,
        "pure-agent records must still project into the status session surface from top-level tuple fields: {json}"
    );
    let session = &sessions[0];
    assert_eq!(
        session.pointer("/client").and_then(Value::as_str),
        Some("claude_code-world")
    );
    assert_eq!(
        session.pointer("/router").and_then(Value::as_str),
        Some("agent_hub")
    );
    assert_eq!(
        session.pointer("/protocol").and_then(Value::as_str),
        Some("substrate.agent.session")
    );
    assert_eq!(
        session.pointer("/world_id").and_then(Value::as_str),
        Some("wld_active_0002"),
        "world-scoped pure-agent records must publish world_id at the top level: {json}"
    );
    assert_eq!(
        session.pointer("/world_generation").and_then(Value::as_u64),
        Some(7),
        "world_generation must stay top-level on world-scoped pure-agent records: {json}"
    );
    assert!(
        session.get("provider").is_none() && session.get("auth_authority").is_none(),
        "pure-agent status sessions must omit nested gateway tuple fields: {session}"
    );

    let nested = json["nested_llm_records"]
        .as_array()
        .expect("nested_llm_records should be an array");
    assert_eq!(
        nested.len(),
        1,
        "placement-qualified selected fixtures should surface the matching nested gateway row: {json}"
    );
    assert_eq!(
        nested[0]
            .pointer("/parent/agent_id")
            .and_then(Value::as_str),
        Some("claude_code-world")
    );
    assert_eq!(
        nested[0].pointer("/backend_id").and_then(Value::as_str),
        Some("cli:claude_code-world")
    );
}

#[test]
fn agent_status_preserves_same_tuple_nested_rows_and_sorts_them_by_run_id() {
    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    fixture.write_global_config_patch(
        r#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-world
"#,
    );
    fixture.write_global_policy_patch(
        r#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

agents:
  allowed_backends:
    - "cli:claude_code-world"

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
    fixture.write_agent_file(
        "claude_code.yaml",
        &cli_agent_file_v3("claude_code", "world", true, true, true),
    );
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "second nested gateway request completed" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "first nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "agent status should preserve multiple same-tuple nested rows in JSON mode: {output:?}"
    );

    let json = parse_json_output(&output);
    let nested = json["nested_llm_records"]
        .as_array()
        .expect("nested_llm_records should be an array");
    assert_eq!(
        nested.len(),
        2,
        "placement-qualified same-tuple fixtures should retain both nested gateway rows: {json}"
    );
    assert_eq!(
        nested[0].pointer("/run_id").and_then(Value::as_str),
        Some("0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14")
    );
    assert_eq!(
        nested[1].pointer("/run_id").and_then(Value::as_str),
        Some("0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15")
    );

    let text_output = fixture.run(&["agent", "status"]);
    assert!(
        text_output.status.success(),
        "agent status should stay readable in text mode when nested rows are suppressed: {text_output:?}"
    );
    let stdout = String::from_utf8_lossy(&text_output.stdout);
    let session_line = find_text_session_line(&stdout, "claude_code-world");
    assert_substrings_in_order(
        session_line,
        &[
            "agent_id=claude_code-world",
            "source_kind=trace_fallback",
            "backend_id=cli:claude_code-world",
            "client=claude_code-world",
            "router=agent_hub",
            "protocol=substrate.agent.session",
            "execution.scope=world",
            "role=orchestrator",
            "posture=<unknown>",
            "attached_participant_id=<unknown>",
            "pending_inbox_count=<unknown>",
            "world_id=wld_active_0002",
            "world_generation=7",
        ],
    );
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.contains("| agent_id=claude_code-world |"))
            .count(),
        1,
        "text mode should keep one rendered session row for the parent pure-agent tuple: {stdout}"
    );
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.contains("parent.agent_id=claude_code-world"))
            .count(),
        2,
        "text mode should retain both nested rows for the same tuple: {stdout}"
    );
    assert!(
        stdout.contains("nested_llm_records"),
        "text mode should surface nested_llm_records explicitly: {stdout}"
    );
    assert_substrings_in_order(
        &stdout,
        &[
            "nested_llm_records",
            "run_id=0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "run_id=0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
        ],
    );
}

#[test]
fn agent_status_ignores_stale_nested_rows_from_historical_parent_runs() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0001",
            "world_generation": 6,
            "data": { "message": "older pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "stale nested gateway request completed" }
        }),
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "newest pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:03Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f16",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "current nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        output.status.success(),
        "status should ignore stale nested rows tied to historical pure-agent runs: {output:?}"
    );

    let json = parse_json_output(&output);
    let nested = json["nested_llm_records"]
        .as_array()
        .expect("nested_llm_records should be an array");
    assert_eq!(
        nested.len(),
        1,
        "placement-qualified fixtures should retain the current nested row while dropping the stale one: {json}"
    );
    assert_eq!(
        nested[0].pointer("/run_id").and_then(Value::as_str),
        Some("0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f16")
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_omits_parent_run_id() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
        &[
            "malformed nested parent correlation on selected status surface",
            "parent_run_id=<missing>",
        ],
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_has_empty_parent_run_id() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
        &[
            "malformed nested parent correlation on selected status surface",
            "parent_run_id=<empty>",
        ],
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_has_unknown_parent_run_id() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    let bad_parent_run_id = "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6faa";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": bad_parent_run_id,
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
        &[
            "malformed nested parent correlation on selected status surface",
            bad_parent_run_id,
        ],
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_parent_participant_id_mismatches_run_sibling()
{
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    let mismatched_parent_run_id = "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "participant_id": "ash_parent_one",
            "run_id": mismatched_parent_run_id,
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "first pure-agent sibling is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "participant_id": "ash_parent_two",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "second pure-agent sibling is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:02Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
            "parent_run_id": mismatched_parent_run_id,
            "parent_participant_id": "ash_parent_two",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested row must fail instead of coarse-matching the wrong sibling" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f15",
        &[
            "malformed nested parent correlation on selected status surface",
            mismatched_parent_run_id,
        ],
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_omits_provider() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "auth_authority": "codex_subscription",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
        &[
            "malformed nested tuple on selected status surface",
            "missing_fields=provider",
        ],
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_omits_auth_authority() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "provider": "openai",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
        &[
            "malformed nested tuple on selected status surface",
            "missing_fields=auth_authority",
        ],
    );
}

#[test]
fn agent_status_fails_closed_when_selected_nested_row_omits_provider_and_auth_authority() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    let orchestration_session_id = "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12";
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": orchestration_session_id,
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "parent_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--json"]);
    assert_status_fails_closed_with_stderr(
        &output,
        "claude_code-world",
        orchestration_session_id,
        "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
        &[
            "malformed nested tuple on selected status surface",
            "missing_fields=provider,auth_authority",
        ],
    );
}

#[test]
fn agent_status_ignores_malformed_nested_rows_when_parent_surface_is_filtered_out() {
    let fixture = AgentSuccessorFixture::new();
    seed_nested_gateway_status_fixture(&fixture);
    fixture.write_trace_events(&[
        json!({
            "ts": "2026-04-05T00:00:00Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f13",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "agent_hub",
            "protocol": "substrate.agent.session",
            "role": "orchestrator",
            "world_id": "wld_active_0002",
            "world_generation": 7,
            "data": { "message": "pure-agent session is live" }
        }),
        json!({
            "ts": "2026-04-05T00:00:01Z",
            "event_type": "agent_event",
            "session_id": "ses_agent_hub",
            "component": "agent-hub",
            "kind": "status",
            "agent_id": "claude_code-world",
            "orchestration_session_id": "0195f8f1-7a34-7b7f-9c4d-9a7c2f5d6f12",
            "run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6f14",
            "backend_id": "cli:claude_code-world",
            "client": "claude_code",
            "router": "substrate_gateway",
            "protocol": "openai.responses",
            "data": { "summary": "nested gateway request completed" }
        }),
    ]);

    let output = fixture.run(&["agent", "status", "--role", "member", "--json"]);
    assert!(
        output.status.success(),
        "status should ignore malformed nested rows when the parent pure-agent row is filtered out: {output:?}"
    );

    let json = parse_json_output(&output);
    assert_eq!(
        json.pointer("/role_filter").and_then(Value::as_str),
        Some("member")
    );
    assert_eq!(
        json["sessions"]
            .as_array()
            .expect("sessions should be an array")
            .len(),
        0,
        "filtered-out parent rows should not remain in the selected output surface: {json}"
    );
    assert_eq!(
        json["nested_llm_records"]
            .as_array()
            .expect("nested_llm_records should be an array")
            .len(),
        0,
        "nested rows under filtered-out parents should be ignored rather than failing or emitting output: {json}"
    );
}

#[test]
fn nested_gateway_policy_does_not_inherit_agent_hub_success_by_implication() {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    let fixture = AgentSuccessorFixture::new();
    fixture.init_workspace();
    let mut config = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(fixture.substrate_home.join("config.yaml"))
        .expect("create private gateway config fixture");
    config
        .write_all(
            br#"agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
llm:
  enabled: true
  gateway:
    enabled: true
  routing:
    default_backend: cli:codex-host
"#,
        )
        .expect("write gateway config fixture");
    let mut policy = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(fixture.substrate_home.join("policy.yaml"))
        .expect("create private gateway policy fixture");
    policy
        .write_all(
            br#"id: "ahcsitc2-policy"
name: "ahcsitc2-policy"

world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true

llm:
  allowed_backends:
    - "api:openai"

agents:
  allowed_backends:
    - "cli:claude_code-host"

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
        )
        .expect("write gateway policy fixture");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(fixture.substrate_home.join("agents"))
        .expect("create private gateway agent directory");
    let write_agent = |name: &str, contents: String| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(fixture.substrate_home.join("agents").join(name))
            .expect("create private gateway agent fixture");
        file.write_all(contents.as_bytes())
            .expect("write gateway agent fixture");
    };
    write_agent(
        "claude_code.yaml",
        cli_agent_file_v3("claude_code", "host", true, true, true),
    );
    write_agent(
        "codex.yaml",
        cli_agent_file_v3("codex", "host", true, false, true),
    );

    let doctor = fixture.run(&["agent", "doctor", "--json"]);
    assert!(
        doctor.status.success(),
        "agent doctor must succeed for the host-scoped orchestrator fixture: {doctor:?}"
    );
    let doctor_json = parse_json_output(&doctor);
    assert_eq!(
        doctor_json.get("healthy").and_then(Value::as_bool),
        Some(true)
    );

    let missing_socket = fixture.workspace_root.join("missing-world.sock");
    let output = fixture
        .command()
        .current_dir(&fixture.workspace_root)
        .env_remove("SUBSTRATE_OVERRIDE_WORLD")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_SOCKET", &missing_socket)
        .args(["world", "gateway", "status"])
        .output()
        .expect("failed to run world gateway status");

    assert_eq!(
        output.status.code(),
        Some(5),
        "nested gateway approval must remain an independent policy surface after agent-hub success: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr
            .contains("cli:codex-host is not allowlisted by effective policy llm.allowed_backends"),
        "nested gateway denial must come from llm.allowed_backends, not implied success: {stderr}"
    );
    assert!(
        !stderr.contains("required gateway/world component unavailable"),
        "gateway allowlist denial must happen before socket/runtime checks: {stderr}"
    );
}
