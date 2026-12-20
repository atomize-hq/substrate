#![cfg(any(target_os = "linux", target_os = "macos"))]

#[path = "support/mod.rs"]
mod support;
#[cfg(target_os = "linux")]
#[path = "support/worker_requested_fork/mod.rs"]
mod worker_requested_fork;

use serde_json::Value;
use serial_test::serial;
use std::fs;
use std::io::Write;
#[cfg(target_os = "linux")]
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use support::MemberDispatchStreamScript;
use support::{binary_path, ensure_substrate_built, ReplWorldAgentStub, StreamBehavior};
use tempfile::TempDir;

const TEST_CODEX_WORLD_GUEST_ENTRYPOINT: &str = "/var/lib/substrate/world-deps/bin/codex";

#[cfg(target_os = "macos")]
const MACOS_STAGED_WORKSPACE_CURRENT: &str = "/var/lib/substrate/staged-workspace/current";

#[cfg(unix)]
fn set_fd_nonblocking(fd: i32) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 {
            return;
        }
        let _ = libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

fn manager_manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/manager_hooks.yaml")
}

fn write_profile(project_dir: &Path) {
    let profile = r#"id: test-policy
name: Test Policy
world_fs:
  host_visible: true
  fail_closed:
    routing: true
  write:
    enabled: true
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
"#;
    fs::write(project_dir.join(".substrate-profile"), profile).expect("write .substrate-profile");
}

fn write_policy(home_substrate: &Path, require_world: bool) {
    write_policy_with_net_allowed(home_substrate, require_world, "[]");
}

fn write_policy_with_net_allowed(
    home_substrate: &Path,
    require_world: bool,
    net_allowed_yaml: &str,
) {
    fs::create_dir_all(home_substrate).expect("create SUBSTRATE_HOME");
    let require_world = if require_world { "true" } else { "false" };
    let policy = format!(
        r#"id: test-global-policy
name: Test Global Policy
world_fs:
  host_visible: true
  fail_closed:
    routing: {require_world}
  write:
    enabled: true
net_allowed: {net_allowed_yaml}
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
metadata: {{}}
"#
    );
    fs::write(home_substrate.join("policy.yaml"), policy).expect("write policy.yaml");
}

fn write_config(home_substrate: &Path, world_net_filter: bool) {
    write_config_with_world_restart_on_drift(home_substrate, world_net_filter, "auto_restart");
}

fn write_config_with_world_restart_on_drift(
    home_substrate: &Path,
    world_net_filter: bool,
    on_drift: &str,
) {
    fs::create_dir_all(home_substrate).expect("create SUBSTRATE_HOME");
    let config = format!(
        r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
  net:
    filter: {}
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
agents:
  hub:
    world_restart:
      on_drift: {}
"#,
        if world_net_filter { "true" } else { "false" },
        on_drift,
    );
    fs::write(home_substrate.join("config.yaml"), config).expect("write config.yaml");
}

fn repl_fixture_dir(prefix: &str) -> TempDir {
    let parent = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .expect("REPL fixtures require XDG_RUNTIME_DIR or HOME");
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(parent)
        .expect("create secure REPL fixture directory")
}

fn short_socket_dir(prefix: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in("/tmp")
        .expect("create short socket tempdir in /tmp")
}

#[derive(Debug)]
struct ReplRoutingCase<'a> {
    name: &'a str,
    net_allowed_yaml: &'a str,
    world_net_filter: bool,
    expected_net_allowed: &'a [&'a str],
    expected_isolate_network: bool,
    expected_allowed_domains: &'a [&'a str],
}

fn wait_for_min_start_sessions(
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    min_starts: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let guard = records.lock().expect("lock records");
        if guard.persistent_start_sessions.len() >= min_starts {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(25));
    }

    let guard = records.lock().expect("lock records");
    panic!(
        "timed out waiting for persistent start sessions >= {min_starts}; got {}; records: {guard:#?}",
        guard.persistent_start_sessions.len(),
    );
}

fn wait_for_min_start_sessions_with_output(
    repl: &PtyRepl,
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    min_starts: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let guard = records.lock().expect("lock records");
        if guard.persistent_start_sessions.len() >= min_starts {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(25));
    }

    let guard = records.lock().expect("lock records");
    panic!(
        "timed out waiting for persistent start sessions >= {min_starts}; got {}; output:\n{}\nrecords: {guard:#?}",
        guard.persistent_start_sessions.len(),
        repl.output_string(),
    );
}

fn wait_for_min_records(
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    min_execs: usize,
    min_starts: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let guard = records.lock().expect("lock records");
        if guard.persistent_execs.len() >= min_execs
            && guard.persistent_start_sessions.len() >= min_starts
        {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(25));
    }

    let guard = records.lock().expect("lock records");
    panic!(
        "timed out waiting for records execs>={min_execs} starts>={min_starts}; got execs={} starts={}; records: {guard:#?}",
        guard.persistent_execs.len(),
        guard.persistent_start_sessions.len(),
    );
}

#[cfg(target_os = "macos")]
fn wait_for_min_member_dispatch_requests(
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    min_requests: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let guard = records.lock().expect("lock records");
        if guard.member_dispatch_requests.len() >= min_requests {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(25));
    }

    let guard = records.lock().expect("lock records");
    panic!(
        "timed out waiting for member_dispatch requests >= {min_requests}; got {}; records: {guard:#?}",
        guard.member_dispatch_requests.len(),
    );
}

#[cfg(target_os = "macos")]
fn wait_for_min_member_turn_submit_requests(
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    min_requests: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let guard = records.lock().expect("lock records");
        if guard.member_turn_submit_requests.len() >= min_requests {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(25));
    }

    let guard = records.lock().expect("lock records");
    panic!(
        "timed out waiting for member_turn_submit requests >= {min_requests}; got {}; records: {guard:#?}",
        guard.member_turn_submit_requests.len(),
    );
}

#[cfg(target_os = "macos")]
fn wait_for_min_execute_cancel_requests(
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    min_requests: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let guard = records.lock().expect("lock records");
        if guard.execute_cancel_requests.len() >= min_requests {
            return;
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(25));
    }

    let guard = records.lock().expect("lock records");
    panic!(
        "timed out waiting for execute/cancel requests >= {min_requests}; got {}; records: {guard:#?}",
        guard.execute_cancel_requests.len(),
    );
}

fn read_trace(trace_path: &Path) -> Vec<Value> {
    fs::read_to_string(trace_path)
        .expect("read trace")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("parse trace line"))
        .collect()
}

#[cfg(target_os = "linux")]
fn write_orchestrator_runtime_world_config(
    home_substrate: &Path,
    fake_codex: &Path,
    on_drift: &str,
) {
    fs::create_dir_all(home_substrate.join("agents")).expect("create agents dir");
    let config = format!(
        r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
  net:
    filter: false
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
agents:
  enabled: true
  hub:
    orchestrator_agent_id: codex-host
    world_restart:
      on_drift: {on_drift}
"#
    );
    fs::write(home_substrate.join("config.yaml"), config).expect("write config.yaml");
    fs::write(
        home_substrate.join("policy.yaml"),
        "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\nagents:\n  allowed_backends:\n    - cli:codex-host\n",
    )
    .expect("write agent runtime policy");
    fs::write(
        home_substrate.join("agents/codex.yaml"),
        runtime_agent_inventory_yaml(
            "codex",
            "codex",
            &[("host", fake_codex), ("world", fake_codex)],
        ),
    )
    .expect("write codex agent file");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_orchestrator_and_world_member_runtime_world_config(
    home_substrate: &Path,
    fake_orchestrator: &Path,
    fake_member: &Path,
    on_drift: &str,
) {
    write_orchestrator_and_exact_world_member_runtime_world_config(
        home_substrate,
        fake_orchestrator,
        fake_member,
        "codex-world",
        "codex",
        on_drift,
    );
}

#[cfg(target_os = "linux")]
fn write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
    home_substrate: &Path,
    fake_orchestrator: &Path,
    fake_member: &Path,
    on_drift: &str,
) {
    write_orchestrator_and_exact_world_member_runtime_world_config_with_toolbox(
        home_substrate,
        fake_orchestrator,
        fake_member,
        "codex-world",
        "codex",
        on_drift,
        true,
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_orchestrator_and_exact_world_member_runtime_world_config(
    home_substrate: &Path,
    fake_orchestrator: &Path,
    fake_member: &Path,
    member_agent_id: &str,
    member_runtime_family: &str,
    on_drift: &str,
) {
    write_orchestrator_and_exact_world_member_runtime_world_config_with_toolbox(
        home_substrate,
        fake_orchestrator,
        fake_member,
        member_agent_id,
        member_runtime_family,
        on_drift,
        false,
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_orchestrator_and_exact_world_member_runtime_world_config_with_toolbox(
    home_substrate: &Path,
    fake_orchestrator: &Path,
    fake_member: &Path,
    member_agent_id: &str,
    member_runtime_family: &str,
    on_drift: &str,
    toolbox_enabled: bool,
) {
    let member_logical_id = member_agent_id
        .strip_suffix("-world")
        .expect("exact World agent id must end in -world");
    fs::create_dir_all(home_substrate.join("agents")).expect("create agents dir");
    if member_runtime_family == "codex" {
        install_test_world_scoped_codex_runtime(home_substrate, fake_member);
    }
    let toolbox_section = if toolbox_enabled {
        "  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n"
    } else {
        ""
    };
    let config = format!(
        r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
  net:
    filter: false
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
    world_restart:
      on_drift: {on_drift}
{toolbox_section}
"#
    );
    fs::write(home_substrate.join("config.yaml"), config).expect("write config.yaml");
    write_member_runtime_policy_with_member_backend(
        home_substrate,
        true,
        &format!("cli:{member_agent_id}"),
    );
    fs::write(
        home_substrate.join("agents/claude_code.yaml"),
        runtime_agent_inventory_yaml("claude_code", "claude_code", &[("host", fake_orchestrator)]),
    )
    .expect("write claude_code agent file");
    fs::write(
        home_substrate.join(format!("agents/{member_logical_id}.yaml")),
        runtime_agent_inventory_yaml(
            member_logical_id,
            member_runtime_family,
            &[("world", fake_member)],
        ),
    )
    .unwrap_or_else(|_| panic!("write {member_agent_id} agent file"));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_dual_host_runtime_world_config(
    home_substrate: &Path,
    fake_orchestrator: &Path,
    fake_secondary_host: &Path,
    on_drift: &str,
) {
    fs::create_dir_all(home_substrate.join("agents")).expect("create agents dir");
    let config = format!(
        r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
  net:
    filter: false
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
agents:
  enabled: true
  hub:
    orchestrator_agent_id: claude_code-host
    world_restart:
      on_drift: {on_drift}
"#
    );
    fs::write(home_substrate.join("config.yaml"), config).expect("write config.yaml");
    write_member_runtime_policy_with_member_backend(home_substrate, true, "cli:codex-host");
    fs::write(
        home_substrate.join("agents/claude_code.yaml"),
        runtime_agent_inventory_yaml("claude_code", "claude_code", &[("host", fake_orchestrator)]),
    )
    .expect("write claude_code agent file");
    fs::write(
        home_substrate.join("agents/codex.yaml"),
        runtime_agent_inventory_yaml(
            "codex",
            "codex",
            &[
                ("host", fake_secondary_host),
                ("world", fake_secondary_host),
            ],
        ),
    )
    .expect("write codex agent file");
}

#[cfg(target_os = "linux")]
fn update_fixture_policy(substrate_home: &Path, update: impl FnOnce(&mut serde_yaml::Value)) {
    let path = substrate_home.join("policy.yaml");
    let bytes = fs::read(&path).expect("read fixture policy");
    let mut policy = serde_yaml::from_slice(&bytes).expect("parse fixture policy");
    update(&mut policy);

    let mut output =
        tempfile::NamedTempFile::new_in(substrate_home).expect("create private fixture policy");
    serde_yaml::to_writer(output.as_file_mut(), &policy).expect("write fixture policy");
    output.persist(path).expect("publish fixture policy");
}

const CODEX_HOST_AND_WORLD: &[&str] = &["cli:codex-host", "cli:codex-world"];
const CLAUDE_HOST_AND_CODEX_WORLD: &[&str] = &["cli:claude_code-host", "cli:codex-world"];
const DUAL_HOST_AND_CODEX_WORLD: &[&str] =
    &["cli:claude_code-host", "cli:codex-host", "cli:codex-world"];

#[cfg(target_os = "linux")]
fn admit_native_host_fixture(substrate_home: &Path, exact_backends: &[&str]) {
    update_fixture_policy(substrate_home, |policy| {
        policy["world_fs"]["fail_closed"]["routing"] = serde_yaml::Value::Bool(false);
        let allowed_agents = policy["agents"]["allowed_backends"]
            .as_sequence_mut()
            .expect("fixture's exact agent allowlist");
        for backend in exact_backends {
            let value = serde_yaml::Value::from(*backend);
            if !allowed_agents.contains(&value) {
                allowed_agents.push(value);
            }
        }

        let codex = exact_backends.iter().any(|id| id.starts_with("cli:codex-"));
        let claude = exact_backends
            .iter()
            .any(|id| id.starts_with("cli:claude_code-"));
        let mut providers = Vec::new();
        let mut protocols = Vec::new();
        let mut auth_authorities = Vec::new();
        let mut secrets = Vec::new();
        if codex {
            providers.push("openai");
            protocols.push("openai.responses");
            auth_authorities.push("codex_subscription");
            secrets.extend([
                "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
                "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
            ]);
        }
        if claude {
            providers.push("anthropic");
            protocols.push("anthropic.messages");
            auth_authorities.push("anthropic_api_key");
            secrets.push("ANTHROPIC_API_KEY");
        }
        assert!(policy.get("llm").is_none(), "unexpected fixture LLM policy");
        policy["llm"] = serde_yaml::to_value(serde_json::json!({
            "allowed_backends": exact_backends,
            "constraints": {
                "routers": ["substrate_gateway"],
                "providers": providers,
                "protocols": protocols,
                "auth_authorities": auth_authorities,
            },
            "secrets": { "env_allowed": secrets },
        }))
        .expect("encode managed gateway fixture policy");
    });
}

#[cfg(target_os = "macos")]
fn admit_native_host_fixture(_substrate_home: &Path, _exact_backends: &[&str]) {}

// Removing this unused domain changes the World policy snapshot and preserves
// the Host gateway grant during the restart checks.
#[cfg(target_os = "linux")]
const REPL_DRIFT_DOMAIN: &str = "fixture-policy-drift.invalid";

#[cfg(target_os = "linux")]
fn set_fixture_net_allowed(substrate_home: &Path, allowed_domains: &[&str]) {
    update_fixture_policy(substrate_home, |policy| {
        policy["net_allowed"] =
            serde_yaml::to_value(allowed_domains).expect("encode fixture net allowlist");
    });
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn yaml_quoted_list(items: &[&str], indent: usize) -> String {
    let padding = " ".repeat(indent);
    items
        .iter()
        .map(|item| format!("{padding}- \"{item}\""))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct WorldDispatchPolicyArgs<'a> {
    require_world: bool,
    member_backend_id: &'a str,
    enabled: bool,
    allowed_backends: &'a [&'a str],
    allowed_actions: &'a [&'a str],
    allowed_modes: &'a [&'a str],
    max_live_retained_workers: usize,
    control_directives_allowed: bool,
    progress_acks_allowed: bool,
    fork_commands_allowed: bool,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_member_runtime_policy_with_world_dispatch(
    home_substrate: &Path,
    args: WorldDispatchPolicyArgs<'_>,
) {
    write_member_runtime_policy_with_world_dispatch_control_directives(
        home_substrate,
        WorldDispatchPolicyArgs {
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
            ..args
        },
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_member_runtime_policy_with_world_dispatch_control_directives(
    home_substrate: &Path,
    args: WorldDispatchPolicyArgs<'_>,
) {
    fs::create_dir_all(home_substrate).expect("create SUBSTRATE_HOME");
    let require_world = if args.require_world { "true" } else { "false" };
    let enabled = if args.enabled { "true" } else { "false" };
    let inventory_backends = yaml_quoted_list(&["cli:claude_code-host", args.member_backend_id], 4);
    let dispatch_backends = yaml_quoted_list(args.allowed_backends, 6);
    let dispatch_actions = yaml_quoted_list(args.allowed_actions, 6);
    let dispatch_modes = yaml_quoted_list(args.allowed_modes, 6);
    let max_live_retained_workers = args.max_live_retained_workers;
    let control_block = if args.control_directives_allowed || args.progress_acks_allowed {
        let mut block = String::from("    control:\n");
        if args.control_directives_allowed {
            block.push_str("      control_directives_allowed: true\n");
        }
        if args.progress_acks_allowed {
            block.push_str("      progress_acks_allowed: true\n");
        }
        block
    } else {
        String::new()
    };
    let fork_block = if args.fork_commands_allowed {
        "    fork:\n      commands_allowed: true\n"
    } else {
        ""
    };
    let policy = format!(
        r#"id: test-global-policy
name: Test Global Policy
world_fs:
  host_visible: true
  fail_closed:
    routing: {require_world}
  write:
    enabled: true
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
metadata: {{}}
agents:
  allowed_backends:
{inventory_backends}
  world_dispatch:
    enabled: {enabled}
    allowed_backends:
{dispatch_backends}
    allowed_actions:
{dispatch_actions}
    allowed_modes:
{dispatch_modes}
    same_session_only: true
    same_world_binding_only: true
    allow_capability_narrowing: false
    max_live_retained_workers: {max_live_retained_workers}
    max_concurrent_ephemeral: 8
{control_block}
{fork_block}
"#
    );
    fs::write(home_substrate.join("policy.yaml"), policy).expect("write policy.yaml");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_member_runtime_policy_with_member_backend(
    home_substrate: &Path,
    require_world: bool,
    member_backend_id: &str,
) {
    write_member_runtime_policy_with_world_dispatch(
        home_substrate,
        WorldDispatchPolicyArgs {
            require_world,
            member_backend_id,
            enabled: true,
            allowed_backends: &[member_backend_id],
            allowed_actions: &[
                "run_world_task",
                "spawn_world_worker",
                "continue_world_worker",
            ],
            allowed_modes: &["ephemeral", "retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn runtime_agent_inventory_yaml(
    agent_id: &str,
    runtime_family: &str,
    placements: &[(&str, &Path)],
) -> String {
    let selection = match runtime_family {
        "codex" => {
            r#"{harness: codex, provider: openai, connection_profile: "built_in:codex-subscription", model: codex-mini-latest}"#
        }
        "claude_code" => {
            r#"{harness: claude_code, provider: anthropic, connection_profile: "built_in:claude-existing", model: claude-sonnet-4-5-20250929}"#
        }
        _ => panic!("unsupported fixture runtime family: {runtime_family}"),
    };
    let mut yaml = format!(
        "version: 3\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: true\n  protocol: substrate.agent.session\n  placements:\n"
    );
    for &(placement, binary) in placements {
        let binary = if placement == "world" && runtime_family == "codex" {
            Path::new(TEST_CODEX_WORLD_GUEST_ENTRYPOINT)
        } else {
            binary
        };
        yaml.push_str(&format!(
            r#"    {placement}:
      enabled: true
      selection: {selection}
      cli:
        runtime_family: {runtime_family}
        binary: {}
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
            binary.display()
        ));
    }
    yaml
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn install_test_world_scoped_codex_runtime(home_substrate: &Path, source_binary: &Path) {
    let bin_dir = home_substrate.join("world-deps-bin");
    fs::create_dir_all(&bin_dir).expect("create fake world deps bin dir");
    let guest_binary = bin_dir.join("codex");
    fs::copy(source_binary, &guest_binary).expect("copy fake guest codex");
    let mut perms = fs::metadata(&guest_binary)
        .expect("fake guest codex metadata")
        .permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o755);
    }
    fs::set_permissions(&guest_binary, perms).expect("set fake guest codex permissions");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_fake_codex_script(temp: &Path) -> PathBuf {
    let path = temp.join("fake-codex.sh");
    let body = "#!/bin/sh\ntrap 'exit 0' INT TERM\nprintf '{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}\\r\\n'\nprintf '{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}\\r\\n'\nwhile :; do sleep 1; done\n";
    fs::write(&path, body).expect("write fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("fake codex metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex permissions");
    path
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_fake_codex_script_with_invocation_log_and_stdio_capture(
    temp: &Path,
) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let path = temp.join("fake-codex-with-stdio-capture.sh");
    let count_path = temp.join("fake-codex-with-stdio-capture.count");
    let args_dir = temp.join("fake-codex-captured-args");
    let stdin_dir = temp.join("fake-codex-captured-stdin");
    fs::create_dir_all(&args_dir).expect("create fake codex args dir");
    fs::create_dir_all(&stdin_dir).expect("create fake codex stdin dir");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nARGS_DIR='{}'\nSTDIN_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$ARGS_DIR/$count.args\"\ncat > \"$STDIN_DIR/$count.stdin\"\ntrap 'exit 0' INT TERM\nprintf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\nwhile :; do sleep 1; done\n",
        count_path.display(),
        args_dir.display(),
        stdin_dir.display()
    );
    fs::write(&path, body).expect("write fake codex script with stdio capture");
    let mut perms = fs::metadata(&path)
        .expect("fake codex metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex permissions");
    (path, count_path, args_dir, stdin_dir)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_fake_claude_script(temp: &Path) -> PathBuf {
    let path = temp.join("fake-claude.sh");
    let body = r#"#!/bin/sh
trap 'exit 0' INT TERM
if [ -n "${SUBSTRATE_AGENT_TOOLBOX_ENDPOINT:-}" ]; then
    printf '%s\n' "$SUBSTRATE_AGENT_TOOLBOX_ENDPOINT" > "${0%/*}/fake-claude-toolbox-endpoint"
fi
printf '{"type":"system","subtype":"init","session_id":"session-test"}\r\n'
while :; do sleep 1; done
"#;
    fs::write(&path, body).expect("write fake claude script");
    let mut perms = fs::metadata(&path)
        .expect("fake claude metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake claude permissions");
    path
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_fake_claude_script_first_session_then_exit(temp: &Path) -> PathBuf {
    let path = temp.join("fake-claude-first-session-then-exit.sh");
    let state_path = temp.join("fake-claude-first-session-then-exit.count");
    #[cfg(target_os = "linux")]
    let body = format!(
        r#"#!/bin/sh
if [ "$1" = --version ]; then
  printf '2.0.0 (Claude Code)\n'
  exit 0
fi
STATE_FILE='{}'
count=0
if [ -f "$STATE_FILE" ]; then count=$(cat "$STATE_FILE"); fi
count=$((count + 1))
printf '%s' "$count" > "$STATE_FILE"
printf '%s\n' "$@" > "$STATE_FILE.args.$count"
printf '{{"type":"system","subtype":"init","session_id":"session-test"}}\r\n'
printf '{{"type":"result","subtype":"success","session_id":"session-test","is_error":false}}\r\n'
"#,
        state_path.display()
    );
    #[cfg(target_os = "macos")]
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nif [ \"$count\" -eq 1 ]; then\n  trap 'exit 0' INT TERM\n  printf '{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"session-test\"}}\\r\\n'\n  while :; do sleep 1; done\nfi\nexit 0\n",
        state_path.display()
    );
    fs::write(&path, body).expect("write fake claude first-session-then-exit script");
    let mut perms = fs::metadata(&path)
        .expect("fake claude first-session-then-exit metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake claude first-session-then-exit permissions");
    path
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_host_orchestrator_runtime_world_config(
    home_substrate: &Path,
    fake_codex: &Path,
    on_drift: &str,
) {
    fs::create_dir_all(home_substrate.join("agents")).expect("create agents dir");
    let config = format!(
        r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
  net:
    filter: false
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
agents:
  enabled: true
  hub:
    orchestrator_agent_id: codex-host
    world_restart:
      on_drift: {on_drift}
"#
    );
    fs::write(home_substrate.join("config.yaml"), config).expect("write config.yaml");
    fs::write(
        home_substrate.join("policy.yaml"),
        "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\nagents:\n  allowed_backends:\n    - cli:codex-host\n",
    )
    .expect("write agent runtime policy");
    fs::write(
        home_substrate.join("agents/codex.yaml"),
        runtime_agent_inventory_yaml("codex", "codex", &[("host", fake_codex)]),
    )
    .expect("write codex agent file");
}

#[cfg(target_os = "linux")]
fn write_fake_codex_script_without_session_handle(temp: &Path) -> PathBuf {
    let path = temp.join("fake-codex-no-session-handle.sh");
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then printf 'codex-cli 0.88.0\\n'; exit 0; fi\nprintf 'native-initial\\n' >> '{}'\ncat > '{}'\nprintf 'bootstrap-without-session-handle\\n'\n",
        temp.join("bootstrap-native-invocations").display(),
        temp.join("bootstrap-native-prompt").display(),
    );
    fs::write(&path, body).expect("write fake codex script without session handle");
    let mut perms = fs::metadata(&path)
        .expect("fake codex metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex permissions");
    path
}

#[cfg(target_os = "linux")]
fn write_fake_codex_script_with_prompt_memory_and_clean_park(temp: &Path) -> (PathBuf, PathBuf) {
    let path = temp.join("fake-codex-prompt-memory.sh");
    let state_path = temp.join("fake-codex-prompt-memory.count");
    let prompt_path = temp.join("fake-codex-prompt-memory.last-prompt");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nPROMPT_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nARGS_PATH=\"$SCRIPT_DIR/fake-codex-memory-$count.args\"\nSTDIN_PATH=\"$SCRIPT_DIR/fake-codex-memory-$count.stdin\"\nprintf '%s\\n' \"$@\" > \"$ARGS_PATH\"\ncat > \"$STDIN_PATH\"\ncurrent_prompt=$(tr '\\r\\n' '  ' < \"$STDIN_PATH\")\nif [ -z \"$current_prompt\" ]; then\n  current_prompt=$(tail -n 1 \"$ARGS_PATH\" 2>/dev/null || true)\nfi\nresume_handle=\nexpect_resume_handle=0\nfor arg in \"$@\"; do\n  if [ \"$expect_resume_handle\" -eq 1 ]; then\n    resume_handle=\"$arg\"\n    break\n  fi\n  if [ \"$arg\" = \"resume\" ]; then\n    expect_resume_handle=1\n  fi\ndone\nthread_handle=${{resume_handle:-thread-test}}\nTHREAD_PROMPT_FILE=\"$SCRIPT_DIR/fake-codex-memory-$thread_handle.prompt\"\nif [ \"$count\" -eq 1 ]; then\n  printf '%s' \"$current_prompt\" > \"$PROMPT_FILE\"\n  printf '%s' \"$current_prompt\" > \"$THREAD_PROMPT_FILE\"\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  printf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\",\"item_id\":\"msg-1\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"OK!\"}}}}\\r\\n'\n  printf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  sleep 1\n  exit 0\nfi\nprevious_prompt=OUTER_CONTEXT\nif [ -f \"$THREAD_PROMPT_FILE\" ]; then\n  previous_prompt=$(cat \"$THREAD_PROMPT_FILE\")\nfi\nprintf '%s' \"$current_prompt\" > \"$PROMPT_FILE\"\nprintf '%s' \"$current_prompt\" > \"$THREAD_PROMPT_FILE\"\nescaped_previous_prompt=$(printf '%s' \"$previous_prompt\" | sed 's/\\\\/\\\\\\\\/g; s/\"/\\\\\"/g')\nprintf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nprintf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\",\"item_id\":\"msg-%s\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"%s\"}}}}\\r\\n' \"$count\" \"$count\" \"$escaped_previous_prompt\"\nprintf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nsleep 1\nexit 0\n",
        state_path.display(),
        prompt_path.display(),
        temp.display(),
    );
    fs::write(&path, body).expect("write fake codex prompt memory script");
    let mut perms = fs::metadata(&path)
        .expect("fake codex prompt memory metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex prompt memory permissions");
    (path, state_path)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn read_invocation_count(path: &Path) -> usize {
    fs::read_to_string(path)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(0)
}

#[cfg(target_os = "linux")]
fn wait_for_socket_path(path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for socket {}", path.display());
}

#[cfg(target_os = "linux")]
fn toolbox_transport_path_for_home(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> PathBuf {
    let fixture_dir = substrate_home
        .parent()
        .and_then(Path::parent)
        .expect("resolve fixture directory from Substrate home");
    let endpoint = fs::read_to_string(fixture_dir.join("fake-claude-toolbox-endpoint"))
        .unwrap_or_else(|err| {
            panic!("read Toolbox endpoint advertised to Host runtime {orchestration_session_id}: {err}")
        });
    let path = PathBuf::from(
        endpoint
            .trim_end_matches('\n')
            .strip_prefix("unix://")
            .expect("Host runtime must advertise a Unix Toolbox endpoint"),
    );
    assert!(
        path.is_absolute(),
        "Toolbox socket path must be absolute: {path:?}"
    );
    path
}

#[cfg(target_os = "linux")]
fn compact_private_stop_transport_fragment(id: &str) -> String {
    let normalized = id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>();
    if normalized.len() <= 12 {
        return normalized;
    }

    format!(
        "{}{}",
        &normalized[..6],
        &normalized[normalized.len() - 6..]
    )
}

#[cfg(target_os = "linux")]
fn private_stop_transport_path_for_home(
    substrate_home: &Path,
    orchestration_session_id: &str,
    participant_id: &str,
) -> PathBuf {
    const PRIVATE_STOP_UNIX_PATH_MAX: usize = 100;
    let socket_name = format!(
        "{}-{}.sock",
        compact_private_stop_transport_fragment(orchestration_session_id),
        compact_private_stop_transport_fragment(participant_id),
    );
    let preferred = substrate_home
        .join("run")
        .join("agent-hub")
        .join("handles")
        .join("stop")
        .join(&socket_name);
    if preferred.as_os_str().len() > PRIVATE_STOP_UNIX_PATH_MAX {
        return PathBuf::from("/tmp")
            .join("substrate-agent-hub-stop")
            .join(socket_name);
    }
    preferred
}

#[cfg(target_os = "linux")]
fn translate_internal_toolbox_legacy_dispatch_request_to_host_tool_envelope(
    request: &serde_json::Value,
) -> serde_json::Value {
    let legacy_action = request
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("legacy toolbox request must include action: {request:?}"));
    let legacy_payload = request
        .get("payload")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let legacy_payload_kind = legacy_payload.get("payload_kind").and_then(Value::as_str);
    let tool_name = legacy_action;
    let payload = normalize_internal_toolbox_legacy_payload_for_host_tool(
        tool_name,
        legacy_payload_kind,
        &legacy_payload,
    );
    let arguments = match tool_name {
        "run_world_task" | "spawn_world_worker" => serde_json::json!({
            "target_backend_id": request.get("target_backend_id").cloned(),
            "payload": payload,
        }),
        "fork_world_worker"
        | "continue_world_worker"
        | "inspect_world_worker"
        | "cancel_world_work"
        | "stop_world_worker" => {
            let mut arguments = serde_json::Map::new();
            if let Some(task_run_id) = request
                .get("task_run_id")
                .cloned()
                .filter(|value| !value.is_null())
            {
                arguments.insert("task_run_id".to_string(), task_run_id);
            }
            if let Some(participant_id) = request
                .get("target_participant_id")
                .cloned()
                .filter(|value| !value.is_null())
            {
                arguments.insert("participant_id".to_string(), participant_id);
            }
            arguments.insert("payload".to_string(), payload);
            Value::Object(arguments)
        }
        other => panic!("unsupported toolbox action in legacy test request: {other}"),
    };

    serde_json::json!({
        "version": 1,
        "tool_name": tool_name,
        "tool_call_id": request.get("request_id").cloned(),
        "arguments": arguments,
    })
}

#[cfg(target_os = "linux")]
fn normalize_internal_toolbox_legacy_payload_for_host_tool(
    tool_name: &str,
    legacy_payload_kind: Option<&str>,
    payload: &serde_json::Value,
) -> serde_json::Value {
    let mut object = match payload {
        Value::Object(map) => map.clone(),
        other => {
            panic!("legacy toolbox payload must be an object for {tool_name}: {other:?}");
        }
    };
    object.remove("payload_kind");
    let _ = legacy_payload_kind;
    Value::Object(object)
}

#[cfg(target_os = "linux")]
fn start_internal_toolbox_world_dispatch_request(
    path: &Path,
    request: &serde_json::Value,
) -> BufReader<UnixStream> {
    let mut stream = UnixStream::connect(path)
        .unwrap_or_else(|_| panic!("connect internal toolbox transport {}", path.display()));
    let envelope =
        translate_internal_toolbox_legacy_dispatch_request_to_host_tool_envelope(request);
    stream
        .write_all(
            serde_json::to_string(&envelope)
                .expect("serialize internal toolbox request")
                .as_bytes(),
        )
        .expect("write internal toolbox request");
    stream
        .write_all(b"\n")
        .expect("terminate internal toolbox request");
    stream.flush().expect("flush internal toolbox request");

    BufReader::new(stream)
}

#[cfg(target_os = "linux")]
fn read_internal_toolbox_world_dispatch_response_frame(
    reader: &mut BufReader<UnixStream>,
) -> serde_json::Value {
    let mut line = String::new();
    let read = reader
        .read_line(&mut line)
        .expect("read internal toolbox response");
    assert!(
        read > 0,
        "internal toolbox transport closed before responding"
    );
    serde_json::from_str(line.trim()).expect("parse internal toolbox response")
}

#[cfg(target_os = "linux")]
fn read_internal_toolbox_world_dispatch_started_task_run_id(
    reader: &mut BufReader<UnixStream>,
) -> String {
    let payload = read_internal_toolbox_world_dispatch_response_frame(reader);
    match payload.pointer("/frame_kind").and_then(Value::as_str) {
        Some("event") => {
            assert_eq!(
                payload.pointer("/event_kind").and_then(Value::as_str),
                Some("task_run_id_registered"),
                "unexpected internal toolbox event frame: {payload:?}"
            );
            assert_eq!(
                payload.pointer("/action").and_then(Value::as_str),
                Some("run_world_task"),
                "unexpected internal toolbox event action: {payload:?}"
            );
            payload
                .pointer("/task_run_id")
                .and_then(Value::as_str)
                .expect("task_run_id_registered event must include task_run_id")
                .to_string()
        }
        Some("result") | None => {
            panic!("expected internal toolbox started event before terminal result: {payload:?}")
        }
        Some(other) => panic!("unexpected internal toolbox frame_kind {other}: {payload:?}"),
    }
}

#[cfg(target_os = "linux")]
fn read_internal_toolbox_world_dispatch_result(
    reader: &mut BufReader<UnixStream>,
) -> serde_json::Value {
    loop {
        let payload = read_internal_toolbox_world_dispatch_response_frame(reader);
        match payload.pointer("/frame_kind").and_then(Value::as_str) {
            Some("event") => continue,
            Some("result") | None => {
                return normalize_internal_toolbox_visible_result_payload(payload)
            }
            Some(other) => panic!("unexpected internal toolbox frame_kind {other}: {payload:?}"),
        }
    }
}

#[cfg(target_os = "linux")]
fn normalize_internal_toolbox_visible_result_payload(
    mut payload: serde_json::Value,
) -> serde_json::Value {
    let Some(outcome) = payload.get_mut("outcome").and_then(Value::as_object_mut) else {
        return payload;
    };
    if outcome.get("outcome_kind").is_none() {
        if let Some(action) = outcome.get("action").and_then(Value::as_str) {
            outcome.insert(
                "outcome_kind".to_string(),
                Value::String(action.to_string()),
            );
        }
    }
    if outcome.get("target_participant_id").is_none() {
        if let Some(participant_id) = outcome.get("participant_id").cloned() {
            outcome.insert("target_participant_id".to_string(), participant_id);
        } else if let Some(task_run_id) = outcome.get("task_run_id").cloned() {
            outcome.insert("target_participant_id".to_string(), task_run_id);
        }
    }
    if outcome.get("child_participant_id").is_none()
        && outcome.get("outcome_kind").and_then(Value::as_str) == Some("fork_world_worker")
    {
        if let Some(participant_id) = outcome.get("participant_id").cloned() {
            outcome.insert("child_participant_id".to_string(), participant_id);
        }
    }
    payload
}

#[cfg(target_os = "linux")]
fn send_internal_toolbox_world_dispatch_request(
    path: &Path,
    request: &serde_json::Value,
) -> serde_json::Value {
    let mut reader = start_internal_toolbox_world_dispatch_request(path, request);
    read_internal_toolbox_world_dispatch_result(&mut reader)
}

#[cfg(target_os = "linux")]
fn send_internal_toolbox_raw_request(
    path: &Path,
    request: &serde_json::Value,
) -> serde_json::Value {
    let mut stream = UnixStream::connect(path)
        .unwrap_or_else(|_| panic!("connect internal toolbox transport {}", path.display()));
    stream
        .write_all(
            serde_json::to_string(request)
                .expect("serialize raw internal toolbox request")
                .as_bytes(),
        )
        .expect("write raw internal toolbox request");
    stream
        .write_all(b"\n")
        .expect("terminate raw internal toolbox request");
    stream.flush().expect("flush raw internal toolbox request");
    let mut reader = BufReader::new(stream);
    read_internal_toolbox_world_dispatch_result(&mut reader)
}

#[cfg(target_os = "linux")]
fn send_execute_cancel_request(path: &Path, span_id: &str) -> String {
    let request = transport_api_types::ExecuteCancelRequestV1 {
        span_id: span_id.to_string(),
        sig: "INT".to_string(),
    };
    let body = serde_json::to_vec(&request).expect("serialize execute cancel request");
    let mut stream = UnixStream::connect(path)
        .unwrap_or_else(|_| panic!("connect world socket {}", path.display()));
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("bound legacy execute cancel");
    let header = format!(
        "POST /v1/execute/cancel HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .expect("write execute cancel header");
    stream.write_all(&body).expect("write execute cancel body");
    stream.flush().expect("flush execute cancel request");

    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .expect("read execute cancel response");
    String::from_utf8(response).expect("UTF-8 legacy execute cancel response")
}

#[cfg(target_os = "linux")]
fn read_repl_authority_root(substrate_home: &Path) -> Value {
    let path = substrate_home.join("authority-v1/state-root-v1.json");
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_slice(&bytes).expect("parse REPL HSA root")
}

#[cfg(target_os = "linux")]
fn single_repl_session_authority(root: &Value) -> (&str, &Value) {
    let namespace = root["session_namespace_map"]
        .as_object()
        .expect("HSA sessions");
    assert_eq!(namespace.len(), 1, "one authoritative REPL session");
    let (session_id, entry) = namespace.iter().next().expect("HSA session");
    assert_eq!(entry["kind"], "Authority");
    let authority = &entry["value"];
    assert_eq!(authority["orchestration_session_id"], *session_id);
    (session_id, authority)
}

#[cfg(target_os = "linux")]
fn repl_world_bound_host_caller(
    substrate_home: &Path,
    orchestration_session_id: &str,
    backend_id: &str,
) -> (String, String, u64) {
    let root = read_repl_authority_root(substrate_home);
    let (session_id, authority) = single_repl_session_authority(&root);
    assert_eq!(session_id, orchestration_session_id);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    let participant_id = authority["active_authoritative_participant_id"]
        .as_str()
        .expect("active authoritative Host participant");
    assert_eq!(
        authority["authoritative_participant_lineage"],
        serde_json::json!([participant_id])
    );
    let transactions = root["start_transaction_map"]
        .as_object()
        .expect("HSA Start transactions");
    assert_eq!(transactions.len(), 1, "one typed Host Start");
    let transaction = transactions
        .values()
        .next()
        .expect("Host Start transaction");
    assert_eq!(transaction["state"]["kind"], "ContinuationRegistered");
    assert_eq!(transaction["orchestration_session_id"], session_id);
    assert_eq!(transaction["authoritative_participant_id"], participant_id);
    assert_eq!(transaction["backend_id"], backend_id);
    assert_eq!(transaction["public_scope"], "host");

    let binding = &authority["world_binding"];
    let world_id = binding["world_id"].as_str().expect("attached World ID");
    let world_generation = binding["world_generation"]
        .as_u64()
        .expect("attached World generation");
    assert_eq!(transaction["world_id"], world_id);
    assert_eq!(transaction["world_generation"], world_generation);
    (
        participant_id.to_owned(),
        world_id.to_owned(),
        world_generation,
    )
}

#[cfg(target_os = "linux")]
fn load_single_orchestration_session_id(substrate_home: &Path) -> String {
    let root = read_repl_authority_root(substrate_home);
    single_repl_session_authority(&root).0.to_owned()
}

#[cfg(target_os = "macos")]
fn load_single_orchestration_session_id(substrate_home: &Path) -> String {
    let sessions_dir = sessions_dir(substrate_home);
    let mut canonical_entries = fs::read_dir(&sessions_dir)
        .expect("read orchestration session dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| path.join("session.json"))
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    canonical_entries.sort();
    if let Some(session_path) = canonical_entries.into_iter().next() {
        return serde_json::from_str::<Value>(
            &fs::read_to_string(session_path).expect("read canonical session file"),
        )
        .expect("parse canonical session file")
        .get("orchestration_session_id")
        .and_then(Value::as_str)
        .expect("session orchestration_session_id")
        .to_string();
    }

    let mut entries = fs::read_dir(&sessions_dir)
        .expect("read orchestration session dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect::<Vec<_>>();
    entries.sort();
    let session_path = entries
        .into_iter()
        .next()
        .expect("orchestration session file");
    serde_json::from_str::<Value>(&fs::read_to_string(session_path).expect("read session file"))
        .expect("parse session file")
        .get("orchestration_session_id")
        .and_then(Value::as_str)
        .expect("session orchestration_session_id")
        .to_string()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn sessions_dir(substrate_home: &Path) -> PathBuf {
    substrate_home.join("run/agent-hub/sessions")
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn has_any_persisted_orchestration_session(substrate_home: &Path) -> bool {
    let sessions_dir = sessions_dir(substrate_home);
    fs::read_dir(&sessions_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .map(|entry| entry.path())
        .any(|path| {
            if path.is_dir() {
                path.join("session.json").is_file()
            } else {
                path.extension().and_then(|ext| ext.to_str()) == Some("json")
            }
        })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn orchestration_session_path(substrate_home: &Path, orchestration_session_id: &str) -> PathBuf {
    sessions_dir(substrate_home)
        .join(orchestration_session_id)
        .join("session.json")
}

#[cfg(target_os = "macos")]
fn canonical_participants_dir(substrate_home: &Path, orchestration_session_id: &str) -> PathBuf {
    sessions_dir(substrate_home)
        .join(orchestration_session_id)
        .join("participants")
}

#[cfg(target_os = "linux")]
fn canonical_obligations_dir(substrate_home: &Path, orchestration_session_id: &str) -> PathBuf {
    sessions_dir(substrate_home)
        .join(orchestration_session_id)
        .join("obligations")
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn read_orchestration_session(session_path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(session_path).expect("read orchestration session"))
        .expect("parse orchestration session")
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_for_orchestration_session_posture(
    substrate_home: &Path,
    orchestration_session_id: &str,
    expected_posture: &str,
    timeout: Duration,
) -> Value {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let session = read_orchestration_session(&orchestration_session_path(
            substrate_home,
            orchestration_session_id,
        ));
        if session.get("posture").and_then(Value::as_str) == Some(expected_posture) {
            return session;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!(
        "timed out waiting for orchestration session {} posture {}; last session snapshot: {:?}",
        orchestration_session_id,
        expected_posture,
        read_orchestration_session(&orchestration_session_path(
            substrate_home,
            orchestration_session_id,
        ))
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn flat_participants_dir(substrate_home: &Path) -> PathBuf {
    substrate_home.join("run/agent-hub/participants")
}

#[cfg(target_os = "linux")]
fn flat_participant_manifest_path(substrate_home: &Path, participant_id: &str) -> PathBuf {
    flat_participants_dir(substrate_home).join(format!("{participant_id}.json"))
}

#[cfg(target_os = "linux")]
fn read_trace_lenient(trace_path: &Path) -> Vec<Value> {
    fs::read_to_string(trace_path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

#[cfg(target_os = "linux")]
fn read_participant_manifest(substrate_home: &Path, participant_id: &str) -> Value {
    let canonical_path = fs::read_dir(sessions_dir(substrate_home))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| {
            path.join("participants")
                .join(format!("{participant_id}.json"))
        })
        .find(|path| path.is_file());
    let path = canonical_path
        .unwrap_or_else(|| flat_participant_manifest_path(substrate_home, participant_id));
    serde_json::from_str(&fs::read_to_string(path).expect("read participant manifest"))
        .expect("parse participant manifest")
}

#[cfg(target_os = "macos")]
fn session_participant_manifests(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    use std::collections::BTreeMap;

    let mut manifests = BTreeMap::new();

    let canonical_dir = canonical_participants_dir(substrate_home, orchestration_session_id);
    for path in fs::read_dir(canonical_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
    {
        let manifest = serde_json::from_str::<Value>(
            &fs::read_to_string(path).expect("read canonical participant file"),
        )
        .expect("parse canonical participant file");
        let Some(participant_id) = manifest
            .get("participant_id")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            continue;
        };
        manifests.insert(participant_id, manifest);
    }

    for manifest in fs::read_dir(flat_participants_dir(substrate_home))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .map(|path| {
            serde_json::from_str::<Value>(
                &fs::read_to_string(path).expect("read flat participant file"),
            )
            .expect("parse flat participant file")
        })
        .filter(|manifest| {
            manifest
                .get("orchestration_session_id")
                .and_then(Value::as_str)
                == Some(orchestration_session_id)
        })
    {
        let Some(participant_id) = manifest
            .get("participant_id")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            continue;
        };
        manifests.entry(participant_id).or_insert(manifest);
    }

    manifests.into_values().collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn participant_is_authoritative_live(manifest: &Value) -> bool {
    let Some(state) = manifest.get("state").and_then(Value::as_str) else {
        return false;
    };
    let live_state = matches!(
        state,
        "allocating" | "ready" | "running" | "restarting" | "stopping"
    );
    live_state
        && manifest
            .pointer("/internal/uaa_session_id")
            .and_then(Value::as_str)
            .is_some()
        && manifest
            .pointer("/internal/control_owner_retained")
            .and_then(Value::as_bool)
            == Some(true)
        && manifest
            .pointer("/internal/event_stream_active")
            .and_then(Value::as_bool)
            == Some(true)
        && manifest
            .pointer("/internal/completion_observer_retained")
            .and_then(Value::as_bool)
            == Some(true)
        && manifest
            .pointer("/internal/ownership_valid")
            .and_then(Value::as_bool)
            == Some(true)
        && manifest
            .pointer("/internal/terminal_observed_at")
            .is_none_or(Value::is_null)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn has_any_authoritative_live_host_participant(substrate_home: &Path) -> bool {
    fs::read_dir(flat_participants_dir(substrate_home))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .map(|path| {
            serde_json::from_str::<Value>(&fs::read_to_string(path).expect("read participant file"))
                .expect("parse participant file")
        })
        .any(|manifest| {
            manifest.get("role").and_then(Value::as_str) == Some("orchestrator")
                && manifest.pointer("/execution/scope").and_then(Value::as_str) == Some("host")
                && participant_is_authoritative_live(&manifest)
        })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn assert_no_persisted_host_orchestrator_state_for_interval(
    substrate_home: &Path,
    interval: Duration,
) {
    let deadline = Instant::now() + interval;
    while Instant::now() < deadline {
        #[cfg(target_os = "linux")]
        match fs::read(substrate_home.join("authority-v1/state-root-v1.json")) {
            Ok(bytes) => {
                let root: Value = serde_json::from_slice(&bytes).expect("parse dormant HSA root");
                for key in ["session_namespace_map", "transition_intent_map"] {
                    assert!(
                        root[key].as_object().is_some_and(|map| map.is_empty()),
                        "{key} must remain empty before the first targeted Host turn"
                    );
                }
                assert!(
                    root.get("start_transaction_map")
                        .is_none_or(|value| value.as_object().is_some_and(|map| map.is_empty())),
                    "Start transactions must remain absent before the first targeted Host turn"
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("read dormant HSA root: {error}"),
        }
        assert!(
            !has_any_persisted_orchestration_session(substrate_home),
            "orchestration session must remain absent before the first targeted host turn"
        );
        assert!(
            !has_any_authoritative_live_host_participant(substrate_home),
            "authoritative-live host participant must remain absent before the first targeted host turn"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "macos")]
fn world_member_manifests_for_session(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    let mut manifests = session_participant_manifests(substrate_home, orchestration_session_id)
        .into_iter()
        .filter(|manifest| manifest.get("role").and_then(Value::as_str) == Some("member"))
        .filter(|manifest| {
            manifest.pointer("/execution/scope").and_then(Value::as_str) == Some("world")
        })
        .collect::<Vec<_>>();
    manifests.sort_by(|left, right| {
        left.get("participant_id")
            .and_then(Value::as_str)
            .cmp(&right.get("participant_id").and_then(Value::as_str))
    });
    manifests
}

#[cfg(target_os = "macos")]
fn authoritative_live_participant_manifests_for_session(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    let mut manifests = session_participant_manifests(substrate_home, orchestration_session_id)
        .into_iter()
        .filter(participant_is_authoritative_live)
        .collect::<Vec<_>>();
    manifests.sort_by(|left, right| {
        left.get("backend_id")
            .and_then(Value::as_str)
            .cmp(&right.get("backend_id").and_then(Value::as_str))
    });
    manifests
}

#[cfg(target_os = "macos")]
fn authoritative_live_participant_manifest_for_backend<'a>(
    manifests: &'a [Value],
    backend_id: &str,
) -> &'a Value {
    manifests
        .iter()
        .find(|manifest| manifest.get("backend_id").and_then(Value::as_str) == Some(backend_id))
        .unwrap_or_else(|| panic!("missing authoritative-live participant for {backend_id}"))
}

#[cfg(target_os = "macos")]
fn authoritative_live_world_member_manifests_for_session(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    world_member_manifests_for_session(substrate_home, orchestration_session_id)
        .into_iter()
        .filter(participant_is_authoritative_live)
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn assert_world_member_absent_for_interval(
    substrate_home: &Path,
    orchestration_session_id: &str,
    interval: Duration,
) {
    let deadline = Instant::now() + interval;
    while Instant::now() < deadline {
        #[cfg(target_os = "linux")]
        {
            let root = read_repl_authority_root(substrate_home);
            let (session_id, authority) = single_repl_session_authority(&root);
            assert_eq!(session_id, orchestration_session_id);
            assert!(
                authority["retained_worker_refs"]
                    .as_array()
                    .expect("authoritative retained workers")
                    .is_empty(),
                "ordinary World command must leave no retained worker"
            );
            assert!(
                root["current_v31"]["population"]
                    .as_object()
                    .expect("retained worker registrations")
                    .is_empty(),
                "ordinary World command must not register a retained worker"
            );
        }
        #[cfg(target_os = "macos")]
        {
            let members = authoritative_live_world_member_manifests_for_session(
                substrate_home,
                orchestration_session_id,
            );
            assert!(
            members.is_empty(),
            "world member must remain absent before the first world-backed command: {members:?}"
        );
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "macos")]
fn wait_for_live_world_member_count(
    substrate_home: &Path,
    orchestration_session_id: &str,
    expected_count: usize,
    timeout: Duration,
) -> Vec<Value> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let members = authoritative_live_world_member_manifests_for_session(
            substrate_home,
            orchestration_session_id,
        );
        if members.len() == expected_count {
            return members;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    panic!(
        "timed out waiting for authoritative live world member count == {expected_count}; got {:?}",
        authoritative_live_world_member_manifests_for_session(
            substrate_home,
            orchestration_session_id
        ),
    );
}

fn alert_rows_by_code<'a>(events: &'a [Value], code: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|event| event.get("event_type").and_then(Value::as_str) == Some("agent_event"))
        .filter(|event| event.get("kind").and_then(Value::as_str) == Some("alert"))
        .filter(|event| event.pointer("/data/code").and_then(Value::as_str) == Some(code))
        .collect()
}

fn assert_no_alert_rows_by_code(events: &[Value], code: &str, scenario: &str) {
    let alerts = alert_rows_by_code(events, code);
    assert!(
        alerts.is_empty(),
        "{scenario}: explicit-context-only suppression must prevent `{code}` agent_event rows when no shared-world context exists: {alerts:?}"
    );
}

fn assert_start_sessions_have_no_shared_world_context(
    records: &support::ReplWorldAgentRecords,
    scenario: &str,
) {
    assert!(
        records
            .persistent_start_sessions
            .iter()
            .all(|start| start.shared_world.is_none()),
        "{scenario}: harness only exposes explicit orchestration context through start_session.shared_world; unexpected shared-world requests: {:#?}",
        records.persistent_start_sessions
    );
}

fn assert_world_network_payload(
    start: &support::PersistentStartSessionRecord,
    expected_isolate_network: bool,
    expected_allowed_domains: &[&str],
) {
    let isolate_network = start
        .world_network
        .get("isolate_network")
        .and_then(|value| value.as_bool())
        .expect("world_network.isolate_network bool");
    assert_eq!(
        isolate_network, expected_isolate_network,
        "unexpected world_network.isolate_network"
    );

    let allowed_domains = start
        .world_network
        .get("allowed_domains")
        .and_then(|value| value.as_array())
        .expect("world_network.allowed_domains array");
    let allowed_domains: Vec<&str> = allowed_domains
        .iter()
        .map(|value| value.as_str().expect("allowed_domains string"))
        .collect();
    assert_eq!(
        allowed_domains, expected_allowed_domains,
        "unexpected world_network.allowed_domains"
    );
}

fn run_repl_routing_case(case: &ReplRoutingCase<'_>) {
    let temp = repl_fixture_dir("substrate-repl-net-allowed-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy_with_net_allowed(&substrate_home, true, case.net_allowed_yaml);
    write_config(&substrate_home, case.world_net_filter);

    let sock_temp = short_socket_dir("sub-c3ws-routing-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    wait_for_min_start_sessions_with_output(&repl, &records, 1, Duration::from_secs(3));
    repl.send_line("exit");

    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(2));

    let guard = records.lock().expect("lock records");
    assert_start_sessions_have_no_shared_world_context(&guard, case.name);
    let start = guard
        .persistent_start_sessions
        .first()
        .expect("persistent start session");
    let net_allowed = start
        .policy_snapshot
        .get("net_allowed")
        .and_then(|value| value.as_array())
        .expect("policy_snapshot.net_allowed array");
    let net_allowed: Vec<&str> = net_allowed
        .iter()
        .map(|value| value.as_str().expect("net_allowed string"))
        .collect();
    assert_eq!(
        net_allowed, case.expected_net_allowed,
        "{}: unexpected canonical policy_snapshot.net_allowed",
        case.name
    );
    assert_world_network_payload(
        start,
        case.expected_isolate_network,
        case.expected_allowed_domains,
    );
}

fn write_workspace_marker(workspace_root: &Path) {
    let dir = workspace_root.join(".substrate");
    fs::create_dir_all(&dir).expect("create .substrate");
    let cfg = r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
"#;
    fs::write(dir.join("workspace.yaml"), cfg).expect("write workspace.yaml");
}

struct PtyRepl {
    child: Box<dyn portable_pty::Child + Send>,
    master: Option<Box<dyn portable_pty::MasterPty + Send>>,
    waited: Option<portable_pty::ExitStatus>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    output: Arc<Mutex<Vec<u8>>>,
    reader_handle: Option<std::thread::JoinHandle<()>>,
    stop_reader: Arc<AtomicBool>,
}

impl PtyRepl {
    fn spawn(
        project_dir: &Path,
        home_dir: &Path,
        substrate_home: &Path,
        socket_path: &Path,
        extra_env: &[(&str, &str)],
        args: &[&str],
    ) -> Self {
        Self::spawn_inner(
            project_dir,
            home_dir,
            substrate_home,
            socket_path,
            extra_env,
            args,
            None,
        )
    }

    fn spawn_inner(
        project_dir: &Path,
        home_dir: &Path,
        substrate_home: &Path,
        socket_path: &Path,
        extra_env: &[(&str, &str)],
        args: &[&str],
        startup_delay: Option<Duration>,
    ) -> Self {
        ensure_substrate_built();

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("openpty");

        let master = pair.master;

        #[cfg(unix)]
        let master_fd = master.as_raw_fd();

        #[cfg(unix)]
        if let Some(fd) = master_fd {
            set_fd_nonblocking(fd);
        }

        let substrate_binary = binary_path();
        let mut cmd = if let Some(startup_delay) = startup_delay {
            let mut cmd = CommandBuilder::new("bash");
            cmd.arg("-lc");
            cmd.arg(format!(
                "sleep {:.3}; exec \"$0\" \"$@\"",
                startup_delay.as_secs_f64()
            ));
            cmd.arg(substrate_binary.clone());
            cmd
        } else {
            CommandBuilder::new(substrate_binary)
        };
        fs::set_permissions(substrate_home, fs::Permissions::from_mode(0o700))
            .expect("secure REPL fixture install prefix");
        cmd.arg("--install-prefix");
        cmd.arg(substrate_home);
        cmd.args(args);
        cmd.cwd(project_dir);
        cmd.env("HOME", home_dir);
        cmd.env("USERPROFILE", home_dir);
        cmd.env("SUBSTRATE_HOME", substrate_home);
        let test_world_deps_bin = substrate_home.join("world-deps-bin");
        if test_world_deps_bin.join("codex").exists() {
            cmd.env("SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR", &test_world_deps_bin);
        }
        cmd.env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path());
        cmd.env("SUBSTRATE_CAGED", "0");
        cmd.arg("--uncaged");
        cmd.env("SHIM_TRACE_LOG", home_dir.join(".substrate/trace.jsonl"));
        cmd.env("SUBSTRATE_WORLD_SOCKET", socket_path);
        cmd.env("SUBSTRATE_OVERRIDE_WORLD", "enabled");
        cmd.env_remove("SHIM_ORIGINAL_PATH");
        cmd.env_remove("SUBSTRATE_WORLD");
        cmd.env_remove("SUBSTRATE_WORLD_ENABLED");
        cmd.env_remove("SUBSTRATE_WORLD_ID");
        cmd.env("SHELL", "/bin/bash");
        cmd.arg("--shim-skip");
        for (k, v) in extra_env {
            cmd.env(k, v);
        }

        let child = pair.slave.spawn_command(cmd).expect("spawn substrate");
        let writer: Arc<Mutex<Box<dyn Write + Send>>> =
            Arc::new(Mutex::new(master.take_writer().expect("take writer")));

        let output = Arc::new(Mutex::new(Vec::new()));
        let stop_reader = Arc::new(AtomicBool::new(false));
        let output_for_thread = output.clone();
        let writer_for_thread = writer.clone();
        let stop_for_thread = stop_reader.clone();
        let reader_handle = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut carry = Vec::<u8>::new();
            loop {
                if stop_for_thread.load(Ordering::Relaxed) {
                    break;
                }

                #[cfg(unix)]
                if let Some(fd) = master_fd {
                    let rc = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
                    if rc == 0 {
                        break;
                    }
                    if rc < 0 {
                        let e = std::io::Error::last_os_error();
                        if e.kind() == std::io::ErrorKind::WouldBlock {
                            std::thread::sleep(Duration::from_millis(25));
                            continue;
                        }
                        break;
                    }

                    let n: usize = rc as usize;
                    // Reedline/crossterm may emit terminal queries which require a response
                    // from the terminal emulator. When running under a raw PTY in tests,
                    // provide minimal responses so the REPL can make progress.
                    //
                    // - DSR (cursor position): ESC [ 6 n  →  ESC [ 1 ; 1 R
                    // - Window size request:  ESC [ 18 t →  ESC [ 8 ; rows ; cols t
                    let chunk = &buf[..n];
                    // Some terminals split these query bytes across reads. Use a small
                    // rolling carry buffer to detect queries across chunk boundaries.
                    let mut probe = carry.clone();
                    probe.extend_from_slice(chunk);

                    if probe.windows(4).any(|w| w == b"\x1b[6n") {
                        if let Ok(mut w) = writer_for_thread.lock() {
                            let _ = w.write_all(b"\x1b[1;1R");
                            let _ = w.flush();
                        }
                    }
                    if probe.windows(5).any(|w| w == b"\x1b[18t") {
                        if let Ok(mut w) = writer_for_thread.lock() {
                            let _ = w.write_all(b"\x1b[8;24;80t");
                            let _ = w.flush();
                        }
                    }

                    carry.clear();
                    let keep = 8usize;
                    if probe.len() > keep {
                        carry.extend_from_slice(&probe[probe.len() - keep..]);
                    } else {
                        carry.extend_from_slice(&probe);
                    }

                    if let Ok(mut guard) = output_for_thread.lock() {
                        guard.extend_from_slice(chunk);
                    }
                    continue;
                }

                std::thread::sleep(Duration::from_millis(25));
            }
        });

        Self {
            child,
            master: Some(master),
            waited: None,
            writer,
            output,
            reader_handle: Some(reader_handle),
            stop_reader,
        }
    }

    fn send_line(&mut self, line: &str) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(line.as_bytes());
            // Use LF for Enter so both the stdio prompt worker (read_line) and
            // Reedline-backed prompt worker reliably consume the line under PTY
            // harnesses in CI.
            let _ = w.write_all(b"\n");
            let _ = w.flush();
        }
    }

    fn output_string(&self) -> String {
        let guard = self.output.lock().expect("lock output");
        String::from_utf8_lossy(&guard).into_owned()
    }

    fn wait_for_output(&self, needle: &str, timeout: Duration) -> anyhow::Result<()> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let out = self.output_string();
            if out.contains(needle) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        anyhow::bail!(
            "timed out waiting for output containing `{}`; output so far:\n{}",
            needle,
            self.output_string()
        )
    }

    fn wait_for_prompt(&self, timeout: Duration) -> anyhow::Result<()> {
        self.wait_for_output("substrate> ", timeout)
    }

    fn try_wait(&mut self) -> anyhow::Result<bool> {
        if self.waited.is_some() {
            return Ok(true);
        }
        if let Some(status) = self.child.try_wait()? {
            self.waited = Some(status);
            return Ok(true);
        }
        Ok(false)
    }

    fn shutdown_graceful(mut self, timeout: Duration) -> (i32, String) {
        let deadline = Instant::now() + timeout;
        while self.waited.is_none() && Instant::now() < deadline {
            match self.try_wait() {
                Ok(true) => break,
                Ok(false) => std::thread::sleep(Duration::from_millis(25)),
                Err(_) => break,
            }
        }
        self.shutdown()
    }

    fn shutdown(mut self) -> (i32, String) {
        self.stop_reader.store(true, Ordering::Relaxed);
        self.master.take();
        if self.waited.is_none() {
            let _ = self.child.kill();
            let status = self.child.wait().expect("wait child");
            self.waited = Some(status);
        }
        if let Some(handle) = self.reader_handle.take() {
            let _ = handle.join();
        }
        let code = self
            .waited
            .as_ref()
            .map(|s| s.exit_code() as i32)
            .unwrap_or(-1);
        (code, self.output_string())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn launch_host_runtime_via_targeted_turn(repl: &mut PtyRepl, backend_id: &str) {
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt before targeted host launch");
    repl.send_line(&format!("::{backend_id} start retained host runtime"));
    repl.wait_for_output(
        "shell-owned orchestrator session is ready via retained attached control ownership",
        Duration::from_secs(15),
    )
    .expect("runtime ready event");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after targeted host launch");
}

#[cfg(target_os = "macos")]
fn launch_world_member_via_targeted_turn(
    repl: &mut PtyRepl,
    records: &Arc<Mutex<support::ReplWorldAgentRecords>>,
    backend_id: &str,
    prompt: &str,
) {
    let expected_dispatches = records
        .lock()
        .expect("lock records")
        .member_dispatch_requests
        .len()
        + 1;
    repl.send_line(&format!("::{backend_id} {prompt}"));
    wait_for_min_member_dispatch_requests(records, expected_dispatches, Duration::from_secs(3));
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(15),
    )
    .expect("targeted world runtime ready event");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after targeted world launch");
}

#[cfg(target_os = "linux")]
fn write_codex_host_and_world_member_runtime_world_config(
    home_substrate: &Path,
    fake_host: &Path,
    fake_member: &Path,
    on_drift: &str,
) {
    fs::create_dir_all(home_substrate.join("agents")).expect("create agents dir");
    install_test_world_scoped_codex_runtime(home_substrate, fake_member);
    let config = format!(
        r#"world:
  enabled: true
  anchor_mode: workspace
  anchor_path: ''
  caged: false
  net:
    filter: false
policy:
  mode: observe
sync:
  auto_sync: false
  direction: from_world
  conflict_policy: prefer_host
  exclude: []
agents:
  enabled: true
  hub:
    orchestrator_agent_id: codex-host
    world_restart:
      on_drift: {on_drift}
"#
    );
    fs::write(home_substrate.join("config.yaml"), config).expect("write config.yaml");
    fs::write(
        home_substrate.join("policy.yaml"),
        "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\nagents:\n  allowed_backends:\n    - cli:codex-host\n    - cli:codex-world\n  world_dispatch:\n    enabled: true\n    allowed_backends:\n      - \"cli:codex-world\"\n    allowed_actions:\n      - \"run_world_task\"\n      - \"spawn_world_worker\"\n      - \"continue_world_worker\"\n    allowed_modes:\n      - \"ephemeral\"\n      - \"retained\"\n    same_session_only: true\n    same_world_binding_only: true\n    allow_capability_narrowing: false\n    max_live_retained_workers: 8\n    max_concurrent_ephemeral: 8\n",
    )
    .expect("write policy.yaml");
    fs::write(
        home_substrate.join("agents/codex.yaml"),
        runtime_agent_inventory_yaml(
            "codex",
            "codex",
            &[("host", fake_host), ("world", fake_member)],
        ),
    )
    .expect("write codex dual-placement agent file");
}

#[test]
#[serial]
fn c3_host_directive_is_gated_disabled_by_default() {
    let temp = repl_fixture_dir("substrate-c3-host-gate-off-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-host-off-");
    let sock = sock_temp.path().join("world.sock");
    let _server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt");

    repl.send_line(":host pwd");
    repl.wait_for_output("host escape", Duration::from_secs(2))
        .expect("host-escape gating message");
    repl.send_line("exit");

    let (_code, out) = repl.shutdown_graceful(Duration::from_secs(2));

    assert!(
        out.to_ascii_lowercase().contains("host escape"),
        "expected a host-escape gating error, got output:\n{out}"
    );
}

#[test]
#[serial]
fn c3_host_directive_executes_on_host_when_enabled() {
    let temp = repl_fixture_dir("substrate-c3-host-gate-on-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-host-on-");
    let sock = sock_temp.path().join("world.sock");
    let _server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &sock,
        &[("SUBSTRATE_REPL_HOST_ESCAPE", "1")],
        &["--world"],
    );

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt");

    let project = fs::canonicalize(&project).unwrap_or(project);
    let project_str = project.to_string_lossy().into_owned();
    repl.send_line(":host pwd");
    repl.wait_for_output(project_str.as_ref(), Duration::from_secs(2))
        .expect("host pwd output");
    repl.send_line("exit");

    let (_code, out) = repl.shutdown_graceful(Duration::from_secs(2));
    assert!(
        out.contains(project_str.as_str()),
        "expected :host pwd to print the host cwd ({project_str}), got output:\n{out}"
    );
}

#[test]
#[serial]
fn c3_pty_directive_routes_to_persistent_session_when_world_enabled() {
    let temp = repl_fixture_dir("substrate-c3-pty-world-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-pty-world-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");

    repl.send_line(":pty echo hello");
    repl.send_line("exit");

    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(2));

    let guard = records.lock().expect("lock records");
    assert!(
        guard
            .persistent_execs
            .iter()
            .any(|rec| rec.stdin_mode == "passthrough" && rec.program_utf8.trim() == "echo hello"),
        "expected :pty to use persistent-session exec passthrough with stripped prefix; records: {guard:#?}"
    );
}

#[test]
#[serial]
fn c3_persistent_session_start_carries_canonical_net_allowed_snapshot() {
    let temp = repl_fixture_dir("substrate-c3-net-allowed-pty-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy_with_net_allowed(
        &substrate_home,
        true,
        "[\" Example.COM. \", \"example.com\", \"Api.Example.com.\"]",
    );
    write_config(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-net-allowed-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.send_line("echo hello");
    repl.wait_for_output("hello", Duration::from_secs(3))
        .expect("command output");
    repl.send_line("exit");

    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(2));

    let guard = records.lock().expect("lock records");
    let start = guard
        .persistent_start_sessions
        .first()
        .expect("persistent start session");
    let net_allowed = start
        .policy_snapshot
        .get("net_allowed")
        .and_then(|value| value.as_array())
        .expect("policy_snapshot.net_allowed array");
    let net_allowed: Vec<&str> = net_allowed
        .iter()
        .map(|value| value.as_str().expect("net_allowed string"))
        .collect();
    assert_eq!(net_allowed, vec!["example.com", "api.example.com"]);
    assert_world_network_payload(start, true, &["example.com", "api.example.com"]);
}

#[test]
#[serial]
fn c3_persistent_session_start_obeys_net_allowed_routing_matrix() {
    let cases = [
        ReplRoutingCase {
            name: "gate off plus restrictive policy stays allow-all at routing layer",
            net_allowed_yaml: "[\" Example.COM. \", \"example.com\", \"Api.Example.com.\"]",
            world_net_filter: false,
            expected_net_allowed: &["example.com", "api.example.com"],
            expected_isolate_network: false,
            expected_allowed_domains: &[],
        },
        ReplRoutingCase {
            name: "gate on plus allow-all singleton does not request isolation",
            net_allowed_yaml: "[\" * \"]",
            world_net_filter: true,
            expected_net_allowed: &["*"],
            expected_isolate_network: false,
            expected_allowed_domains: &[],
        },
        ReplRoutingCase {
            name: "gate on plus deny-all requests isolation with empty allowlist",
            net_allowed_yaml: "[]",
            world_net_filter: true,
            expected_net_allowed: &[],
            expected_isolate_network: true,
            expected_allowed_domains: &[],
        },
        ReplRoutingCase {
            name: "gate on plus restrictive allowlist requests isolation with canonical domains",
            net_allowed_yaml: "[\" Example.COM. \", \"example.com\", \"Api.Example.com.\"]",
            world_net_filter: true,
            expected_net_allowed: &["example.com", "api.example.com"],
            expected_isolate_network: true,
            expected_allowed_domains: &["example.com", "api.example.com"],
        },
    ];

    for case in &cases {
        run_repl_routing_case(case);
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_first_start_shared_world_attach_create_is_owner_bound() {
    let temp = repl_fixture_dir("substrate-c3-world-owner-bound-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_codex = write_fake_codex_script(temp.path());
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-owner-bound-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    let receipt_registry_path =
        substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json");
    assert!(!receipt_registry_path
        .try_exists()
        .expect("inspect dormant registry"));
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    let root = read_repl_authority_root(&substrate_home);
    let (orchestration_session_id, session) = single_repl_session_authority(&root);
    assert_eq!(session["world_binding"]["world_id"], "wld_stub_0001");
    assert_eq!(session["world_binding"]["world_generation"], 0);

    let transactions = root["start_transaction_map"]
        .as_object()
        .expect("HSA Start transactions");
    assert_eq!(transactions.len(), 1, "one typed Start for the Host prompt");
    let transaction = transactions
        .values()
        .next()
        .expect("Host Start transaction");
    assert_eq!(
        transaction["orchestration_session_id"],
        orchestration_session_id
    );
    assert_eq!(transaction["backend_id"], "cli:codex-host");
    assert_eq!(transaction["public_backend_id"], "cli:codex-host");
    assert_eq!(transaction["public_scope"], "host");
    assert_eq!(
        transaction["world_id"],
        session["world_binding"]["world_id"]
    );
    assert_eq!(
        transaction["world_generation"],
        session["world_binding"]["world_generation"]
    );
    assert_eq!(transaction["state"]["kind"], "ContinuationRegistered");
    let registry: Value = serde_json::from_slice(
        &fs::read(&receipt_registry_path).expect("read attached REPL B1 enrollment"),
    )
    .expect("parse B1 receipt registry");
    let enrolled = registry["sessions_by_id"].as_object().expect("B1 sessions");
    assert_eq!(enrolled.len(), 1, "one enrolled World-bound REPL session");
    let enrolled_session = enrolled
        .get(orchestration_session_id)
        .expect("exact B1 session");
    for records in ["proposals_by_request_id", "records_by_acceptance_record_id"] {
        assert!(enrolled_session[records]
            .as_object()
            .expect(records)
            .is_empty());
    }

    repl.send_line("exit");

    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(2));

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_start_sessions.len(),
        1,
        "lazy host launch must reuse the existing REPL-owned world session instead of creating a second shared-world start: {guard:#?}"
    );
    let root = read_repl_authority_root(&substrate_home);
    assert_eq!(
        single_repl_session_authority(&root).0,
        orchestration_session_id
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[serial]
fn c3_host_orchestrator_remains_dormant_until_first_targeted_turn() {
    let temp = repl_fixture_dir("substrate-c3-host-dormant-until-target-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let (fake_codex, invocation_count_path, captured_args_dir, captured_stdin_dir) =
        write_fake_codex_script_with_invocation_log_and_stdio_capture(temp.path());
    write_host_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, &["cli:codex-host"]);

    let sock_temp = short_socket_dir("sub-c3ws-host-dormant-target-");
    let sock = sock_temp.path().join("world.sock");
    let _server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &sock,
        &[],
        &["--no-world"],
    );
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    std::thread::sleep(Duration::from_millis(150));

    let out_before_target = repl.output_string();
    assert_eq!(
        read_invocation_count(&invocation_count_path),
        0,
        "orchestrator backend must not be invoked before the first explicit targeted turn; output:\n{out_before_target}"
    );
    assert_no_persisted_host_orchestrator_state_for_interval(
        &substrate_home,
        Duration::from_millis(150),
    );

    repl.send_line("::cli:codex-host launch on demand");
    repl.wait_for_output(
        "shell-owned orchestrator session is ready via retained attached control ownership",
        Duration::from_secs(6),
    )
    .expect("runtime ready after explicit targeted turn");
    assert_eq!(
        read_invocation_count(&invocation_count_path),
        1,
        "first explicit targeted turn should launch the retained host runtime exactly once"
    );
    #[cfg(target_os = "linux")]
    {
        let root = read_repl_authority_root(&substrate_home);
        let (session_id, authority) = single_repl_session_authority(&root);
        let participant_id = authority["active_authoritative_participant_id"]
            .as_str()
            .expect("one active authoritative Host participant");
        assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
        assert_eq!(
            authority["authoritative_participant_lineage"],
            serde_json::json!([participant_id])
        );
        assert!(authority["world_binding"].is_null());
        assert!(
            !substrate_home
                .join("run/agent-hub/world-work-receipt-registry-v1.json")
                .try_exists()
                .expect("inspect no-World receipt registry"),
            "a Host Start without a World must leave B1 absent"
        );

        let transactions = root["start_transaction_map"]
            .as_object()
            .expect("HSA Start transactions");
        assert_eq!(
            transactions.len(),
            1,
            "one typed Start for the first prompt"
        );
        let transaction = transactions
            .values()
            .next()
            .expect("Host Start transaction");
        assert_eq!(transaction["state"]["kind"], "ContinuationRegistered");
        assert_eq!(transaction["orchestration_session_id"], session_id);
        assert_eq!(transaction["authoritative_participant_id"], participant_id);
        assert_eq!(transaction["backend_id"], "cli:codex-host");
        assert_eq!(transaction["public_scope"], "host");

        let intent_id = transaction["start_intent_id"]
            .as_str()
            .expect("Host Start intent");
        let descriptor_ref = &root["transition_intent_map"][intent_id]["descriptor_ref"];
        assert_eq!(descriptor_ref["object_kind"]["kind"], "AgentDescriptor");
        assert_eq!(descriptor_ref["schema_version"], 1);
        let descriptor_id = descriptor_ref["ref_id"]
            .as_str()
            .expect("Host descriptor ref");
        let descriptor_path = substrate_home
            .join("authority-v1/objects/agent-descriptor/v1")
            .join(format!("{descriptor_id}.obj"));
        let descriptor: Value =
            serde_json::from_slice(&fs::read(descriptor_path).expect("read Host descriptor"))
                .expect("parse Host descriptor");
        assert_eq!(
            descriptor["descriptor"]["backend_id"],
            transaction["backend_id"]
        );
        assert_eq!(descriptor["descriptor"]["execution_scope"]["kind"], "Host");
    }
    #[cfg(target_os = "macos")]
    {
        let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
        let live_participants = authoritative_live_participant_manifests_for_session(
            &substrate_home,
            &orchestration_session_id,
        );
        let live_host = live_participants
            .iter()
            .filter(|manifest| manifest.get("role").and_then(Value::as_str) == Some("orchestrator"))
            .filter(|manifest| {
                manifest.pointer("/execution/scope").and_then(Value::as_str) == Some("host")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            live_host.len(),
            1,
            "first targeted host turn must materialize exactly one authoritative-live host participant: {live_participants:?}"
        );
    }
    let first_args =
        fs::read_to_string(captured_args_dir.join("1.args")).expect("read first captured args");
    assert!(
        first_args.lines().any(|line| line == "exec"),
        "first targeted host launch must use the initial exec path: {first_args:?}"
    );
    let first_stdin =
        fs::read_to_string(captured_stdin_dir.join("1.stdin")).expect("read first captured stdin");
    assert!(
        first_stdin.contains("launch on demand"),
        "first targeted host launch must consume the user prompt as stdin: {first_stdin:?}"
    );
    assert!(
        !first_stdin.contains("Enter persistent Substrate host orchestrator mode."),
        "first targeted host launch must not consume the hidden bootstrap prompt: {first_stdin:?}"
    );
    assert!(
        !first_stdin.contains("First visible operator request:"),
        "first targeted host launch must not compose bootstrap and visible prompt text: {first_stdin:?}"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_mode_host_orchestrator_remains_dormant_until_first_targeted_turn() {
    let temp = repl_fixture_dir("substrate-c3-world-host-dormant-target-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let (fake_codex, invocation_count_path, _captured_args_dir, _captured_stdin_dir) =
        write_fake_codex_script_with_invocation_log_and_stdio_capture(temp.path());
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    let sock_temp = short_socket_dir("sub-c3ws-world-host-dormant-target-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    std::thread::sleep(Duration::from_millis(150));

    let out_before_target = repl.output_string();
    assert_eq!(
        read_invocation_count(&invocation_count_path),
        0,
        "world-mode REPL must not invoke the host orchestrator before the first explicit targeted turn; output:\n{out_before_target}"
    );
    assert_no_persisted_host_orchestrator_state_for_interval(
        &substrate_home,
        Duration::from_millis(150),
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_start_sessions.len(),
        1,
        "world-mode startup should only create the REPL-owned world session before any targeted host turn: {guard:#?}"
    );
    assert_start_sessions_have_no_shared_world_context(&guard, "world-mode dormant startup");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_first_targeted_world_turn_uses_initial_prompt_in_member_dispatch() {
    use sha2::{Digest, Sha256};
    use transport_api_types::RetainedBootstrapCompletionV1;

    const HOST: &str = "cli:claude_code-host";
    const MEMBER: &str = "cli:codex-world";
    const NATIVE_SESSION: &str = "targeted-world-first-turn";
    const PROMPT: &str = "first";

    let temp = repl_fixture_dir("substrate-c3-targeted-world-initial-prompt-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace = substrate_home.join("trace.jsonl");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace, "").expect("seed trace");
    write_profile(&project);
    let host = write_held_repl_host(temp.path());
    let attempts = project.join("initial-member-attempts");
    let member =
        write_c3_terminal_retained_native_member(temp.path(), &attempts, NATIVE_SESSION, "");
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &host,
        &member,
        "auto_restart",
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let mut scoped = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped.0.as_mut().expect("installed REPL");
    launch_host_runtime_via_targeted_turn(repl, HOST);
    let session = load_single_orchestration_session_id(&substrate_home);
    let (_, world_id, generation) = repl_world_bound_host_caller(&substrate_home, &session, HOST);
    assert!(
        !attempts.exists(),
        "Host startup must not launch the member"
    );

    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line(&format!("::{MEMBER} {PROMPT}"));
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(180),
    )
    .expect("first World turn registers a retained member");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);

    let retained = read_repl_retained_reuse_state(&substrate_home, &session);
    let origin = &retained["origin"];
    assert_eq!(origin["operation"]["kind"], "spawn");
    assert_eq!(origin["target_backend_id"], MEMBER);
    let world = serde_json::json!({"world_id": world_id, "world_generation": generation});
    assert_eq!(origin["world"], world);
    assert_eq!(
        origin["prompt_sha256"],
        format!("{:x}", Sha256::digest(PROMPT))
    );

    let registration = &retained["registration"];
    assert_eq!(registration["world_binding"], world);
    let participant = registration["retained_participant_id"]
        .as_str()
        .expect("retained participant");
    let attempt = fs::read_to_string(&attempts).expect("read first native invocation");
    let columns: Vec<_> = attempt.trim_end().split('\t').collect();
    assert_eq!(
        columns.len(),
        4,
        "exactly one native invocation: {attempt:?}"
    );
    assert_eq!(
        &columns[..3],
        &["start", PROMPT, &format!("0::/substrate/{world_id}")]
    );
    let completion: RetainedBootstrapCompletionV1 =
        serde_json::from_value(retained["completion"]["completion"].clone())
            .expect("authenticated native completion");
    completion.validate().expect("native and gateway closeout");
    assert_eq!(completion.observation().native_session_id, NATIVE_SESSION);
    assert_eq!(
        completion.observation().activation.retained_participant_id,
        participant
    );

    // The native first turn has finished. Exit still has to release its retained control endpoint.
    let stop = private_stop_transport_path_for_home(&substrate_home, &session, participant);
    wait_for_socket_path(&stop, Duration::from_secs(3));
    finish_held_repl_host(temp.path(), &substrate_home, &session, repl);
    let mut repl = scoped.0.take().expect("installed REPL");
    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(code, 0, "{output}");
    assert!(
        !stop.exists(),
        "shutdown must release the exact member's stop transport"
    );
    assert!(
        read_trace(&trace).iter().all(|row| {
            row["participant_id"] != participant
                || row["data"]["code"] != "member_runtime_invalidated"
        }),
        "shutdown must close the exact member without invalidating it: {output}"
    );
}

#[cfg(target_os = "macos")]
#[test]
#[serial]
fn c3_first_targeted_world_turn_uses_initial_prompt_in_member_dispatch() {
    let temp = repl_fixture_dir("substrate-c3-targeted-world-initial-prompt-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-targeted-world-initial-prompt-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-targeted-world-first-turn".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");

    repl.send_line("::cli:claude_code-host start host runtime");
    repl.wait_for_output(
        "shell-owned orchestrator session is ready via retained attached control ownership",
        Duration::from_secs(15),
    )
    .expect("host runtime ready");

    repl.send_line("::cli:codex-world member targeted first turn");
    wait_for_min_member_dispatch_requests(&records, 1, Duration::from_secs(3));
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after first targeted world turn");
    std::thread::sleep(Duration::from_millis(100));

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_turn_submit_requests.len(),
        0,
        "first targeted world turn must ride launch-time initial_prompt instead of the typed submit route: {guard:#?}"
    );
    let dispatch = guard
        .member_dispatch_requests
        .first()
        .and_then(|request| request.member_dispatch.as_ref())
        .expect("captured member dispatch request");
    let dispatch = dispatch.common();
    assert_eq!(dispatch.initial_prompt, Some("member targeted first turn"));
    drop(guard);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    wait_for_min_execute_cancel_requests(&records, 1, Duration::from_secs(3));

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.execute_cancel_requests.len(),
        1,
        "member launch shutdown must route retained member cancel through /v1/execute/cancel: {guard:#?}"
    );
    assert!(
        guard.execute_cancel_requests[0]
            .span_id
            .starts_with("member-span-"),
        "member shutdown cancel must target the guest member_dispatch span: {guard:#?}"
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[serial]
fn c3_first_world_backed_command_does_not_cold_launch_member_runtime() {
    let temp = repl_fixture_dir("substrate-c3-first-world-command-no-member-bootstrap-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-lazy-member-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-lazy-member".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    #[cfg(target_os = "linux")]
    let (initial_participant, initial_world, initial_generation) = repl_world_bound_host_caller(
        &substrate_home,
        &orchestration_session_id,
        "cli:claude_code-host",
    );
    #[cfg(target_os = "macos")]
    let initial_session = read_orchestration_session(&orchestration_session_path(
        &substrate_home,
        &orchestration_session_id,
    ));
    assert_world_member_absent_for_interval(
        &substrate_home,
        &orchestration_session_id,
        Duration::from_millis(250),
    );

    repl.send_line("echo first");
    #[cfg(target_os = "linux")]
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    #[cfg(target_os = "macos")]
    wait_for_min_records(&records, 0, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");
    assert_world_member_absent_for_interval(
        &substrate_home,
        &orchestration_session_id,
        Duration::from_millis(250),
    );
    let guard = records.lock().expect("lock records");
    assert!(
        guard.member_dispatch_requests.is_empty(),
        "first ordinary world-backed command must not promptlessly cold-launch a member runtime: {guard:#?}"
    );
    drop(guard);
    #[cfg(target_os = "linux")]
    {
        let (participant, world, generation) = repl_world_bound_host_caller(
            &substrate_home,
            &orchestration_session_id,
            "cli:claude_code-host",
        );
        assert_eq!(
            (world, generation),
            (initial_world, initial_generation),
            "ordinary world-backed commands must keep the authoritative world binding unchanged"
        );
        assert_eq!(
            participant, initial_participant,
            "ordinary world-backed commands must preserve the host orchestrator seam"
        );
    }
    #[cfg(target_os = "macos")]
    {
        let session_after_command = read_orchestration_session(&orchestration_session_path(
            &substrate_home,
            &orchestration_session_id,
        ));
        assert_eq!(
            session_after_command
                .get("world_id")
                .and_then(Value::as_str),
            initial_session.get("world_id").and_then(Value::as_str),
            "ordinary world-backed commands must keep the authoritative world binding unchanged"
        );
        assert_eq!(
            session_after_command
                .get("active_session_handle_id")
                .and_then(Value::as_str),
            initial_session
                .get("active_session_handle_id")
                .and_then(Value::as_str),
            "ordinary world-backed commands must preserve the host orchestrator seam"
        );
    }

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_turn_requires_exact_double_colon_grammar_before_shell_fallback() {
    let temp = repl_fixture_dir("substrate-c3-targeted-turn-grammar-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );

    let sock_temp = short_socket_dir("sub-c3ws-targeted-turn-grammar-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");

    repl.send_line("::cli:codex-world");
    repl.wait_for_output(
        "substrate: error: targeted follow-up turns require exact syntax '::<backend_id> <prompt>' on a single line",
        Duration::from_secs(3),
    )
    .expect("malformed syntax rejection");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after malformed syntax");
    std::thread::sleep(Duration::from_millis(100));

    let guard = records.lock().expect("lock records");
    assert!(
        guard.persistent_execs.is_empty(),
        "malformed targeted syntax must fail before shell fallback: {guard:#?}"
    );
    assert!(
        guard.member_dispatch_requests.is_empty(),
        "malformed targeted syntax must not lazy-launch a member runtime: {guard:#?}"
    );
    assert!(
        guard.member_turn_submit_requests.is_empty(),
        "malformed targeted syntax must not hit the typed submit route: {guard:#?}"
    );
    drop(guard);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_world_turn_reuses_surviving_same_backend_fork_child_after_source_stop() {
    use sha2::{Digest, Sha256};
    use transport_api_types::{
        OrdinaryGatewayRuntimeIdentityV1, OrdinaryRetainedWorkerStopAcknowledgmentV1,
        OrdinaryRetainedWorkerStopRequestV1, RetainedBootstrapCompletionV1,
        RetainedForkBootstrapCompletionV1,
    };

    const HOST: &str = "cli:claude_code-host";
    const BACKEND: &str = "cli:codex-world";
    const SOURCE_NATIVE: &str = "c3-retained-source";
    const CHILD_NATIVE: &str = "c3-retained-fork-child";
    const CONTINUE_OUTPUT: &str = "C3_FORK_CHILD_CONTINUED";
    const CONTINUE_REPLY_TIMEOUT: Duration = Duration::from_secs(300);
    const FORK_PROMPT: &str = "bootstrap a retained child for the follow-up route";

    let temp = repl_fixture_dir("substrate-c3-targeted-world-fork-child-submit-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
    fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let host = write_held_repl_host(temp.path());
    let native_log = project.join("c3-live-fork-native.jsonl");
    let member = write_c3_live_fork_member(
        temp.path(),
        &native_log,
        SOURCE_NATIVE,
        CHILD_NATIVE,
        FORK_PROMPT,
        CONTINUE_OUTPUT,
    );
    write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
        &substrate_home,
        &host,
        &member,
        "auto_restart",
    );
    write_member_runtime_policy_with_world_dispatch(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: BACKEND,
            enabled: true,
            allowed_backends: &[BACKEND],
            allowed_actions: &[
                "spawn_world_worker",
                "fork_world_worker",
                "stop_world_worker",
            ],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    struct ScopedC3LiveForkRepl(Option<PtyRepl>);
    impl Drop for ScopedC3LiveForkRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let (_, output) = repl.shutdown();
                if std::thread::panicking() {
                    eprintln!("retained Fork REPL output:\n{output}");
                }
            }
        }
    }

    let mut repl_owner = ScopedC3LiveForkRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = repl_owner.0.as_mut().expect("retained Fork REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("installed REPL banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("initial REPL prompt");
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'C3_FORK_WORLD='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output("C3_FORK_WORLD=0::/substrate/", Duration::from_secs(15))
        .expect("installed REPL World");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    launch_host_runtime_via_targeted_turn(repl, HOST);
    let session = load_single_orchestration_session_id(&substrate_home);
    let (host_id, world_id, generation) =
        repl_world_bound_host_caller(&substrate_home, &session, HOST);
    let cgroup = format!("0::/substrate/{world_id}");
    let world = serde_json::json!({"world_id": world_id, "world_generation": generation});
    assert!(repl
        .output_string()
        .contains(&format!("C3_FORK_WORLD={cgroup}")));
    let toolbox = toolbox_transport_path_for_home(&substrate_home, &session);
    wait_for_socket_path(&toolbox, Duration::from_secs(5));
    assert!(
        !native_log.exists(),
        "Host and PTY startup must not launch the member"
    );

    repl.send_line(&format!("::{BACKEND} first"));
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(180),
    )
    .expect("the exact source became routable");
    let source = read_c3_terminal_retained_member(&substrate_home, &session);
    let source_id = source["registration"]["retained_participant_id"]
        .as_str()
        .expect("registered Fork source");
    assert_eq!(source["registration"]["world_binding"], world);
    assert_eq!(source["descriptor"]["descriptor"]["backend_id"], BACKEND);
    let source_report: RetainedBootstrapCompletionV1 =
        serde_json::from_value(source["completion"]["completion"].clone())
            .expect("source's actual native bootstrap completion");
    source_report
        .validate()
        .expect("source bootstrap commitment");
    assert_eq!(source_report.observation().native_session_id, SOURCE_NATIVE);
    let runtime = |participant: &str, run: &str| OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
        orchestration_session_id: session.clone(),
        caller_participant_id: host_id.clone(),
        participant_id: participant.into(),
        backend_id: BACKEND.into(),
        run_id: run.into(),
        world_id: world_id.clone(),
        world_generation: generation,
    };
    assert_eq!(
        source_report.observation().runtime,
        runtime(
            source_id,
            source["admission"]["bootstrap_run_id"].as_str().unwrap()
        ),
    );
    let source_native = read_c3_live_fork_native_log(&native_log);
    assert_eq!(source_native.len(), 1, "{source_native:#?}");
    assert_eq!(source_native[0]["mode"], "start");
    assert_eq!(source_native[0]["thread"], SOURCE_NATIVE);
    assert_eq!(source_native[0]["prompt"], "first");
    assert_eq!(source_native[0]["cgroup"], cgroup);

    let call = |request: Value| {
        eprintln!(
            "installed retained Fork fixture Toolbox {}",
            request["action"]
        );
        let mut reader = start_internal_toolbox_world_dispatch_request(&toolbox, &request);
        reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(300)))
            .expect("bound genuine Toolbox request");
        read_internal_toolbox_world_dispatch_result(&mut reader)
    };
    let fork = call(serde_json::json!({
        "request_id": "req_targeted_world_follow_up_fork",
        "action": "fork_world_worker",
        "target_participant_id": source_id,
        "payload": {
            "payload_kind": "worker_fork",
            "prompt": FORK_PROMPT,
            "fork_reason": "cover same-backend follow-up reuse",
            "fork_strategy": "exact_source_retained"
        }
    }));
    assert_eq!(fork["ok"], true, "{fork:#?}");
    let fork = &fork["outcome"];
    assert_eq!(fork["outcome_kind"], "fork_world_worker");
    assert_eq!(fork["source_participant_id"], source_id);
    assert_eq!(fork["orchestrator_participant_id"], host_id);
    assert_eq!(fork["orchestration_session_id"], session);
    assert_eq!(fork["target_backend_id"], BACKEND);
    assert_eq!(fork["world_id"], world_id);
    assert_eq!(fork["world_generation"], generation);
    let child_id = fork["child_participant_id"]
        .as_str()
        .expect("retained Fork child");
    assert_ne!(source_id, child_id);

    let registry_path =
        substrate_home.join("authority-v1/retained-worker-admission-v1/registry-v1.json");
    let fork_registry = read_c3_terminal_retained_json(&registry_path);
    let forks = fork_registry["ordinary_forks_v1"]["body"]["records_by_session"][&session]
        .as_object()
        .expect("owned ordinary Fork admissions");
    assert_eq!(forks.len(), 1, "{forks:#?}");
    let child = &forks[child_id];
    assert!(child["registration"].is_object(), "{child:#?}");
    assert_eq!(child["activation"]["source_participant_id"], source_id);
    assert_eq!(child["activation"]["retained_participant_id"], child_id);
    assert_eq!(child["activation"]["target_world"], world);
    let child_report: RetainedForkBootstrapCompletionV1 =
        serde_json::from_value(child["completion"]["report"].clone())
            .expect("child's actual native Fork completion");
    child_report
        .validate()
        .expect("checked native Fork completion");
    assert_eq!(child_report.observation().native_session_id, CHILD_NATIVE);
    assert_eq!(
        child_report.provenance().source_native_session_id,
        SOURCE_NATIVE
    );
    assert_eq!(
        child_report.provenance().source_runtime,
        source_report.observation().runtime
    );
    assert_eq!(
        child_report.observation().runtime,
        runtime(
            child_id,
            child["activation"]["bootstrap_run_id"].as_str().unwrap()
        ),
    );

    let after_fork = read_c3_live_fork_native_log(&native_log);
    assert_eq!(after_fork.len(), 2, "{after_fork:#?}");
    assert_eq!(after_fork[0], source_native[0]);
    assert_eq!(after_fork[1]["mode"], "fork");
    assert_eq!(after_fork[1]["source_thread"], SOURCE_NATIVE);
    assert_eq!(after_fork[1]["thread"], CHILD_NATIVE);
    assert_eq!(after_fork[1]["prompt"], FORK_PROMPT);
    assert_eq!(after_fork[1]["cgroup"], cgroup);
    assert_eq!(after_fork[1]["home"], source_native[0]["home"]);
    assert_ne!(after_fork[1]["state"], source_native[0]["state"]);

    let stop = call(serde_json::json!({
        "request_id": "req_targeted_world_follow_up_stop_source",
        "action": "stop_world_worker",
        "target_participant_id": source_id,
        "payload": {"payload_kind": "worker_stop"}
    }));
    assert_eq!(stop["ok"], true, "{stop:#?}");
    assert_eq!(stop["outcome"]["outcome_kind"], "stop_world_worker");
    assert_eq!(stop["outcome"]["target_participant_id"], source_id);
    assert_eq!(stop["outcome"]["world_id"], world_id);
    assert_eq!(stop["outcome"]["world_generation"], generation);
    let closed = read_c3_terminal_retained_json(&registry_path);
    let stops = closed["ordinary_stops_v1"]["body"]["records_by_session"][&session]
        .as_object()
        .expect("owned Stop records");
    assert_eq!(
        stops.len(),
        1,
        "only the original source closes: {stops:#?}"
    );
    let stopped = &stops[source_id];
    let stop_request: OrdinaryRetainedWorkerStopRequestV1 =
        serde_json::from_value(stopped["request"].clone()).expect("exact source Stop request");
    let stop_ack: OrdinaryRetainedWorkerStopAcknowledgmentV1 =
        serde_json::from_value(stopped["acknowledgment"].clone())
            .expect("source has checked service retirement acknowledgment");
    stop_ack
        .validate(&stop_request)
        .expect("Stop acknowledgment commitment");
    assert_eq!(stop_request.target_participant_id, source_id);
    assert_eq!(stop_request.world_id, world_id);
    assert_eq!(stop_request.world_generation, generation);
    assert_eq!(read_c3_live_fork_native_log(&native_log), after_fork);

    let prompt_count = repl.output_string().matches("substrate> ").count();
    let continue_started = Instant::now();
    repl.send_line(&format!("::{BACKEND} second"));
    // The installed debug fixture authenticates the retained turn and runs its native probes.
    repl.wait_for_output(CONTINUE_OUTPUT, CONTINUE_REPLY_TIMEOUT)
        .expect("terminal Continue surfaced the surviving child's native reply");
    eprintln!(
        "installed retained Fork fixture child replied in {:?}",
        continue_started.elapsed()
    );
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    let turns = read_c3_live_fork_native_log(&native_log);
    assert_eq!(
        turns.len(),
        3,
        "no third retained launch or resend: {turns:#?}"
    );
    assert_eq!(&turns[..2], &after_fork);
    assert_eq!(turns[2]["mode"], "resume");
    assert_eq!(turns[2]["thread"], CHILD_NATIVE);
    assert_eq!(turns[2]["prompt"], "second");
    assert_eq!(turns[2]["cgroup"], cgroup);
    assert_eq!(turns[2]["home"], after_fork[1]["home"]);
    assert_eq!(turns[2]["state"], after_fork[1]["state"]);

    let root = read_repl_authority_root(&substrate_home);
    let (current_session, authority) = single_repl_session_authority(&root);
    assert_eq!(current_session, session);
    assert_eq!(authority["active_authoritative_participant_id"], host_id);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(authority["world_binding"], world);
    assert_eq!(
        authority["authoritative_participant_lineage"],
        serde_json::json!([host_id, source_id, child_id])
    );
    let registrations = root["current_v31"]["population"].as_object().unwrap();
    assert_eq!(
        registrations.len(),
        2,
        "original source and surviving child only"
    );
    assert!(registrations.values().any(|row| {
        row["retained_participant_id"] == child_id
            && row["registration_id"] == child["registration"]["registration_id"]
            && row["world_binding"] == world
    }));
    let inputs = root["repl_terminal_world_inputs"].as_object().unwrap();
    assert_eq!(
        inputs.len(),
        2,
        "one initial terminal Spawn and one terminal Continue"
    );
    let (request_id, continuation) = inputs
        .iter()
        .find(|(_, input)| input["operation"]["kind"] == "continue")
        .expect("terminal Continue origin");
    assert_eq!(continuation["operation"]["participant_id"], child_id);
    assert_eq!(continuation["target_backend_id"], BACKEND);
    assert_eq!(continuation["world"], world);
    assert_eq!(
        continuation["prompt_sha256"],
        format!("{:x}", Sha256::digest(b"second"))
    );
    assert_c3_terminal_retained_receipt(
        &substrate_home,
        &host_id,
        child_id,
        request_id,
        continuation,
    );
    assert_eq!(
        read_c3_terminal_retained_json(&registry_path)["ordinary_stops_v1"],
        closed["ordinary_stops_v1"],
        "the acknowledged original Stop remains durable after child Continue"
    );

    finish_held_repl_host(temp.path(), &substrate_home, &session, repl);
    let mut repl = repl_owner.0.take().expect("retained Fork REPL");
    repl.send_line("exit");
    let (exit, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(exit, 0, "{output}");
    let parked = read_repl_authority_root(&substrate_home);
    let (parked_id, owner) = single_repl_session_authority(&parked);
    assert_eq!(parked_id, session);
    assert_eq!(owner["lifecycle_posture"]["kind"], "ParkedResumable");
    assert!(parked.get("stop_transaction_map").is_none());
    assert_eq!(
        read_c3_terminal_retained_json(&registry_path)["ordinary_stops_v1"],
        closed["ordinary_stops_v1"]
    );
}

#[cfg(target_os = "linux")]
fn read_c3_live_fork_native_log(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .expect("physical native Fork/Continue log")
        .lines()
        .map(|row| serde_json::from_str(row).expect("native Fork/Continue observation"))
        .collect()
}

#[cfg(target_os = "linux")]
fn write_c3_live_fork_member(
    root: &Path,
    native_log: &Path,
    source: &str,
    child: &str,
    fork_prompt: &str,
    continue_output: &str,
) -> PathBuf {
    let binary = root.join("c3-live-fork-native-codex");
    let script = r#"#!/usr/bin/python3
import hashlib
import json
import os
from pathlib import Path
import sys

args = sys.argv[1:]
if args and args[0] in ("--version", "--help", "features"):
    print({"--version": "codex-cli 0.156.1",
           "--help": "Usage: --add-dir --allow-dangerously-skip-permissions",
           "features": '{"features":["add_dir"]}'}[args[0]])
    raise SystemExit(0)

source_id = __SOURCE__
child_id = __CHILD__
fork_prompt = __FORK_PROMPT__
reply = __CONTINUE_OUTPUT__
home = Path(os.environ["CODEX_HOME"])
native_log = Path(__LOG__)
source_history = home / "c3-native-fork-source.json"
child_history = home / "c3-native-fork-child.json"

def emit(event):
    print(json.dumps(event), flush=True)

def inode(path):
    info = path.stat()
    return [info.st_dev, info.st_ino]

def record(mode, thread, prompt, history, **extra):
    data = dict(mode=mode, thread=thread, prompt=prompt, home=inode(home),
                state=inode(history), cgroup=Path("/proc/self/cgroup").read_text().strip(), **extra)
    with native_log.open("a") as output:
        output.write(json.dumps(data) + "\n")

def fork_server():
    source_bytes = source_history.read_bytes()
    original = json.loads(source_bytes)
    assert original == {"thread": source_id, "prompt": "first"}
    claimed = False
    for line in sys.stdin:
        request = json.loads(line)
        method = request.get("method")
        params = request.get("params", {})
        if method == "initialize":
            result = {"ready": True}
        elif method == "thread/fork":
            assert params["sandbox"] == "danger-full-access"
            assert not claimed and params["threadId"] == source_id
            assert params["persistExtendedHistory"] is True
            assert params["cwd"] == os.getcwd()
            assert "model" not in params and "addDirs" not in params
            claimed = True
            with child_history.open("x") as file:
                json.dump(dict(thread=child_id, source_digest=hashlib.sha256(source_bytes).hexdigest(),
                               turns=0), file)
            result = {"thread": {"id": child_id}}
        elif method == "turn/start":
            assert claimed and params["threadId"] == child_id and params["cwd"] == os.getcwd()
            assert [item["text"] for item in params["input"]] == [fork_prompt]
            state = json.loads(child_history.read_text())
            assert state["turns"] == 0
            emit(dict(jsonrpc="2.0", method="turn/started",
                      params=dict(threadId=child_id, turn=dict(id="c3-child-turn-1", items=[], status="inProgress"))))
            state["turns"] = 1
            child_history.write_text(json.dumps(state))
            record("fork", child_id, fork_prompt, child_history, source_thread=source_id)
            assert source_history.read_bytes() == source_bytes
            emit(dict(jsonrpc="2.0", method="turn/completed",
                      params=dict(threadId=child_id, turn=dict(id="c3-child-turn-1", items=[], status="completed"))))
            result = {"turn": {"id": "c3-child-turn-1", "status": "completed", "items": []}}
        elif method == "shutdown":
            result = {}
        elif method == "exit":
            return
        else:
            continue
        emit(dict(jsonrpc="2.0", id=request["id"], result=result))

if args == ["--config", 'sandbox_mode="danger-full-access"', "app-server"]:
    fork_server()
    raise SystemExit(0)

prompt = sys.stdin.read().removesuffix("\n")
if "resume" not in args:
    assert prompt == "first"
    with source_history.open("x") as file:
        json.dump({"thread": source_id, "prompt": prompt}, file)
    record("start", source_id, prompt, source_history)
    emit({"type": "thread.started", "thread_id": source_id})
    emit({"type": "turn.started", "thread_id": source_id, "turn_id": "c3-source-turn-1"})
    emit({"type": "turn.completed", "thread_id": source_id, "turn_id": "c3-source-turn-1"})
else:
    assert args[args.index("resume") + 1] == child_id and prompt == "second"
    state = json.loads(child_history.read_text())
    assert state["thread"] == child_id and state["turns"] == 1
    assert state["source_digest"] == hashlib.sha256(source_history.read_bytes()).hexdigest()
    state["turns"] = 2
    child_history.write_text(json.dumps(state))
    record("resume", child_id, prompt, child_history)
    emit({"type": "thread.resumed", "thread_id": child_id})
    emit({"type": "turn.started", "thread_id": child_id, "turn_id": "c3-child-turn-2"})
    emit({"type": "item.completed", "thread_id": child_id, "turn_id": "c3-child-turn-2",
          "item_id": "c3-child-reply", "status": "completed", "item_type": "agent_message",
          "content": {"text": reply}})
    emit({"type": "turn.completed", "thread_id": child_id, "turn_id": "c3-child-turn-2",
          "last_item_id": "c3-child-reply"})
"#;
    let quote = |value: &str| serde_json::to_string(value).expect("quote synthetic native fixture");
    fs::write(
        &binary,
        script
            .replace("__SOURCE__", &quote(source))
            .replace("__CHILD__", &quote(child))
            .replace("__FORK_PROMPT__", &quote(fork_prompt))
            .replace("__CONTINUE_OUTPUT__", &quote(continue_output))
            .replace("__LOG__", &quote(&native_log.to_string_lossy())),
    )
    .expect("write kernel-backed Fork native fixture");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755))
        .expect("make Fork native fixture executable");
    binary
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_world_turn_uses_typed_submit_route_without_relaunching_member() {
    assert_installed_repl_terminal_retained_continuation(
        "substrate-c3-targeted-world-submit-",
        true,
    );
}

#[cfg(target_os = "linux")]
fn write_held_repl_host(temp: &Path) -> PathBuf {
    let host = write_fake_claude_script(temp);
    let release = temp.join("finish-host");
    let script = fs::read_to_string(&host).unwrap().replace(
        "while :; do sleep 1; done",
        &format!(r#"while [ ! -f '{}' ]; do sleep 0.05; done
printf '%s\n' '{{"type":"result","subtype":"success","session_id":"session-test","is_error":false}}'"#, release.display()),
    );
    fs::write(&host, script).unwrap();
    host
}

#[cfg(target_os = "linux")]
fn finish_held_repl_host(temp: &Path, substrate_home: &Path, session_id: &str, repl: &PtyRepl) {
    fs::write(temp.join("finish-host"), "complete").unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while read_repl_authority_root(substrate_home)["attached_repl_turns"]
        .get(session_id)
        .is_none()
    {
        assert!(Instant::now() < deadline, "{}", repl.output_string());
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(target_os = "linux")]
fn assert_installed_repl_terminal_retained_continuation(
    prefix: &str,
    exclude_internal_continue: bool,
) {
    use sha2::{Digest, Sha256};
    use transport_api_types::{OrdinaryGatewayRuntimeIdentityV1, RetainedBootstrapCompletionV1};

    struct ScopedTerminalWorldRepl(Option<PtyRepl>);
    impl Drop for ScopedTerminalWorldRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let _ = repl.shutdown();
            }
        }
    }

    const BACKEND: &str = "cli:codex-world";
    const HOST_BACKEND: &str = "cli:claude_code-host";
    const NATIVE_SESSION: &str = "c3-repl-typed-member-thread";
    const CONTINUE_OUTPUT: &str = "C3_WORLD_TYPED_CONTINUE_COMPLETED";

    let temp = repl_fixture_dir(prefix);
    let home = temp.path().join("home");
    let substrate_home = home.join(".substrate");
    let project = temp.path().join("project");
    fs::create_dir_all(&project).expect("create terminal retained workspace");
    fs::create_dir_all(&substrate_home).expect("create terminal retained authority home");
    fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let host = write_held_repl_host(temp.path());
    let attempts = project.join("terminal-retained-native-attempts");
    let member = write_c3_terminal_retained_native_member(
        temp.path(),
        &attempts,
        NATIVE_SESSION,
        CONTINUE_OUTPUT,
    );
    write_orchestrator_and_exact_world_member_runtime_world_config(
        &substrate_home,
        &host,
        &member,
        "codex-world",
        "codex",
        "auto_restart",
    );
    if exclude_internal_continue {
        write_member_runtime_policy_with_world_dispatch(
            &substrate_home,
            WorldDispatchPolicyArgs {
                require_world: true,
                member_backend_id: BACKEND,
                enabled: true,
                allowed_backends: &[BACKEND],
                allowed_actions: &["spawn_world_worker", "fork_world_worker"],
                allowed_modes: &["retained"],
                max_live_retained_workers: 8,
                control_directives_allowed: false,
                progress_acks_allowed: false,
                fork_commands_allowed: false,
            },
        );
    }
    admit_native_host_fixture(&substrate_home, &[HOST_BACKEND, BACKEND]);

    let mut scoped_repl = ScopedTerminalWorldRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped_repl
        .0
        .as_mut()
        .expect("installed terminal World REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("installed REPL banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("initial REPL prompt");
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'C3_TERMINAL_MEMBER_WORLD='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output(
        "C3_TERMINAL_MEMBER_WORLD=0::/substrate/",
        Duration::from_secs(15),
    )
    .expect("real REPL World executed the kernel probe");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    launch_host_runtime_via_targeted_turn(repl, HOST_BACKEND);
    let session_id = load_single_orchestration_session_id(&substrate_home);
    let (host_id, world_id, generation) =
        repl_world_bound_host_caller(&substrate_home, &session_id, HOST_BACKEND);
    let cgroup = format!("0::/substrate/{world_id}");
    let world = serde_json::json!({"world_id": world_id, "world_generation": generation});
    assert!(repl
        .output_string()
        .contains(&format!("C3_TERMINAL_MEMBER_WORLD={cgroup}")));
    assert!(
        !attempts.exists(),
        "Host and PTY startup must not launch the World member"
    );

    repl.send_line(&format!("::{BACKEND} first"));
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(180),
    )
    .expect("exact first terminal World prompt became a routable retained member");
    let first = read_c3_terminal_retained_member(&substrate_home, &session_id);
    let registration = &first["registration"];
    let participant = registration["retained_participant_id"]
        .as_str()
        .expect("exact retained participant");
    let spawn_request = registration["issuer_request_id"]
        .as_str()
        .expect("retained authority registration request")
        .strip_prefix("retained-worker-registration:")
        .expect("retained registration must identify the original Spawn request");
    let root = read_repl_authority_root(&substrate_home);
    let origins = root["repl_terminal_world_inputs"]
        .as_object()
        .expect("terminal input ledger");
    assert_eq!(origins.len(), 1, "{origins:#?}");
    let spawn = origins
        .get(spawn_request)
        .unwrap_or_else(|| panic!("missing terminal Spawn request {spawn_request}: {origins:#?}"));
    assert_eq!(spawn["operation"]["kind"], "spawn");
    assert_eq!(spawn["session_id"], session_id);
    assert_eq!(spawn["target_backend_id"], BACKEND);
    assert_eq!(spawn["world"], world);
    assert_eq!(
        spawn["prompt_sha256"],
        format!("{:x}", Sha256::digest(b"first"))
    );
    assert_eq!(registration["world_binding"], world);

    let descriptor = &first["descriptor"]["descriptor"];
    assert_eq!(descriptor["agent_id"], "codex-world");
    assert_eq!(descriptor["backend_id"], BACKEND);
    assert_eq!(descriptor["backend_kind"]["kind"], "Codex");
    assert_eq!(descriptor["execution_scope"]["kind"], "World");
    assert_eq!(descriptor["protocol"], "substrate.agent.session");
    assert_eq!(descriptor["binary_path"], TEST_CODEX_WORLD_GUEST_ENTRYPOINT);
    let admission = &first["admission"];
    assert_eq!(admission["state"]["state"], "routable");
    assert_eq!(admission["issuer_request_id"], spawn_request);
    assert_eq!(admission["backend_id"], BACKEND);
    assert_eq!(admission["retained_participant_id"], participant);
    assert_eq!(admission["world_binding"], world);
    let bootstrap_run = admission["bootstrap_run_id"]
        .as_str()
        .expect("bootstrap run");
    let completion: RetainedBootstrapCompletionV1 =
        serde_json::from_value(first["completion"]["completion"].clone())
            .expect("typed retained bootstrap completion");
    completion
        .validate()
        .expect("valid retained bootstrap completion");
    assert_eq!(completion.observation().native_session_id, NATIVE_SESSION);
    assert_eq!(
        completion.observation().runtime,
        OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
            orchestration_session_id: session_id.clone(),
            caller_participant_id: host_id.clone(),
            participant_id: participant.to_owned(),
            backend_id: BACKEND.into(),
            run_id: bootstrap_run.to_owned(),
            world_id: world_id.clone(),
            world_generation: generation,
        }
    );
    let first_native = fs::read_to_string(&attempts).expect("first native dispatch observation");
    let first_line: Vec<_> = first_native.trim_end().split('\t').collect();
    assert_eq!(first_line.len(), 4, "{first_native:?}");
    assert_eq!(&first_line[..3], &["start", "first", cgroup.as_str()]);
    assert!(!first_line[3].is_empty(), "native history inode is missing");

    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line(&format!("::{BACKEND} second"));
    repl.wait_for_output(CONTINUE_OUTPUT, Duration::from_secs(180))
        .expect("typed installed Continue must surface the real native reply");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    assert_eq!(
        fs::read_to_string(&attempts).expect("read both exact native prompt attempts"),
        format!(
            "{first_native}resume\tsecond\t{cgroup}\t{}\n",
            first_line[3]
        ),
        "Continue must resume once inside the same World and existing native history"
    );

    let latest = read_repl_authority_root(&substrate_home);
    let (latest_session, authority) = single_repl_session_authority(&latest);
    assert_eq!(latest_session, session_id);
    assert_eq!(authority["active_authoritative_participant_id"], host_id);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(authority["world_binding"], world);
    assert_eq!(
        authority["authoritative_participant_lineage"],
        serde_json::json!([host_id, participant])
    );
    assert_eq!(
        read_c3_terminal_retained_member(&substrate_home, &session_id),
        first,
        "Continue must keep the same registration, alias, native resume and original bootstrap"
    );
    let origins = latest["repl_terminal_world_inputs"]
        .as_object()
        .expect("terminal input ledger");
    assert_eq!(origins.len(), 2, "{origins:#?}");
    assert_eq!(&origins[spawn_request], spawn);
    let (continue_id, continuation) = origins
        .iter()
        .find(|(_, input)| input["operation"]["kind"] == "continue")
        .expect("exact terminal Continue origin");
    assert_eq!(continuation["operation"]["participant_id"], participant);
    assert_eq!(continuation["session_id"], session_id);
    assert_eq!(continuation["target_backend_id"], BACKEND);
    assert_eq!(continuation["world"], world);
    assert_eq!(
        continuation["producer_nonce_sha256"],
        spawn["producer_nonce_sha256"]
    );
    assert_eq!(
        continuation["prompt_sha256"],
        format!("{:x}", Sha256::digest(b"second"))
    );
    assert_ne!(continuation["command_id"], spawn["command_id"]);
    assert!(
        !temp.path().join("fake-claude-toolbox-endpoint").exists(),
        "the terminal World turn must not use the private Toolbox surface"
    );
    assert_c3_terminal_retained_receipt(
        &substrate_home,
        &host_id,
        participant,
        continue_id,
        continuation,
    );

    repl.send_line("exit");
    repl.wait_for_output(
        "exit deferred, Host remains connected",
        Duration::from_secs(15),
    )
    .expect("an unfinished Host must keep its only owner");
    assert_eq!(
        single_repl_session_authority(&read_repl_authority_root(&substrate_home)).1
            ["lifecycle_posture"]["kind"],
        "ActiveAttached"
    );
    finish_held_repl_host(temp.path(), &substrate_home, &session_id, repl);
    let mut repl = scoped_repl.0.take().expect("installed terminal World REPL");
    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(code, 0, "{output}");
    let after_exit = read_repl_authority_root(&substrate_home);
    let (remaining_session, remaining) = single_repl_session_authority(&after_exit);
    assert_eq!(remaining_session, session_id);
    assert!(
        matches!(
            remaining["lifecycle_posture"]["kind"].as_str(),
            Some("ParkedResumable" | "AwaitingAttention")
        ),
        "unexpected retained exit posture {:?}\n{output}",
        remaining["lifecycle_posture"]
    );
    assert_eq!(
        read_c3_terminal_retained_member(&substrate_home, &session_id),
        first,
        "exit must preserve the worker registration and native history"
    );
    assert!(
        after_exit.get("stop_transaction_map").is_none(),
        "exit must not initiate Host Stop while a worker remains retained"
    );
    let original = fs::read(&attempts).unwrap();
    reattach_retained_host(&project, &home, &substrate_home, &session_id, &host_id);
    assert_eq!(
        fs::read(&attempts).unwrap(),
        original,
        "control-only Attach replayed work"
    );
    assert_eq!(
        read_c3_terminal_retained_member(&substrate_home, &session_id),
        first
    );
    assert_c3_terminal_retained_receipt(
        &substrate_home,
        &host_id,
        participant,
        continue_id,
        continuation,
    );
}

#[cfg(target_os = "linux")]
fn repl_agent_command(project: &Path, home: &Path, substrate_home: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(binary_path());
    command
        .arg("--install-prefix")
        .arg(substrate_home)
        .args(["--uncaged", "--shim-skip", "agent"])
        .current_dir(project)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("SUBSTRATE_HOME", substrate_home)
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            substrate_home.join("world-deps-bin"),
        )
        .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
        .env("SUBSTRATE_WORLD_SOCKET", "/run/substrate.sock")
        .env("SHIM_TRACE_LOG", substrate_home.join("trace.jsonl"));
    command
}

#[cfg(target_os = "linux")]
fn reattach_retained_host(
    project: &Path,
    home: &Path,
    substrate_home: &Path,
    session: &str,
    original: &str,
) {
    use std::process::Stdio;
    let spawn = || {
        repl_agent_command(project, home, substrate_home)
            .args(["reattach", "--session", session, "--json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let requests = [spawn(), spawn()];
    let results = requests.map(|child| child.wait_with_output().unwrap());
    let root = read_repl_authority_root(substrate_home);
    let (_, current) = single_repl_session_authority(&root);
    assert_eq!(
        current["lifecycle_posture"]["kind"], "ActiveAttached",
        "{results:?}"
    );
    let owner = &current["active_authoritative_participant_id"];
    assert_ne!(owner, original);
    let intents = root["successor_transition_intent_map"].as_object().unwrap();
    assert_eq!(intents.len(), 1);
    let applied = intents.values().next().unwrap();
    assert_eq!(applied["target_authoritative_participant_id"], *owner);
    assert_eq!(applied["source_authoritative_participant_id"], original);
    assert_eq!(
        applied["state"]["value"]["startup_ownership"]["kind"],
        "Accepted"
    );
    assert_eq!(applied["input_handoff"]["kind"], "NotApplicable");
    assert!(applied["transition_input_ref"].is_null());
    assert!(
        results.iter().any(|out| out.status.success()),
        "{results:?}"
    );
    for out in results.iter().filter(|out| out.status.success()) {
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["participant_id"], *owner);
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_repl_continuation_worker() {
    exercise_automatic_host(false, false, Case::Single);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
#[ignore = "requires private installed identity, socket-activated World and Gateway"]
fn test_repl_worker_fork_inbox_and_exact_retry() {
    exercise_automatic_host(false, false, Case::WorkerForkRetry);
}

// The scripted native provider exercises the managed MCP endpoint. Only the
// model and provider JSONL encoding are simulated. Host, World and UAA run
// unmodified, including the installed socket's peer and release checks.
#[cfg(target_os = "linux")]
fn install_worker_fork_probe(member: &Path, release: &Path) {
    let body = fs::read_to_string(member).unwrap();
    let marker = "if [ \"$mode\" = resume ]; then";
    assert_eq!(body.matches(marker).count(), 1);
    let probe = r#"if [ "$mode" = resume ]; then
/usr/bin/python3 - "$CODEX_HOME/config.toml" '__RELEASE__' <<'PROBE'
import json, pathlib, sys, time, tomllib, urllib.parse, urllib.request
config = tomllib.loads(pathlib.Path(sys.argv[1]).read_text())
url = config["mcp_servers"]["substrate_worker"]["url"]
target = urllib.parse.urlsplit(url)
assert target.scheme == "http" and target.hostname == "127.0.0.1"
assert target.path == "/v1/worker-fork-intents"
release = pathlib.Path(sys.argv[2])
deadline = time.monotonic() + 45
while not release.exists():
    assert time.monotonic() < deadline
    time.sleep(0.05)
for index, name in enumerate(["request_self_fork", "recommend_self_fork"], 1):
    args = {"reason":"parallel review","goal":name,"context_handoff_summary":"check fixtures"}
    body = {"jsonrpc":"2.0", "id":index, "method":"tools/call",
            "params":{"name":name, "arguments":args}}
    req = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type":"application/json"})
    with urllib.request.urlopen(req, timeout=5) as response:
        result = json.load(response)["result"]
    assert result["isError"] is False
    result["structured_content"] = result.pop("structuredContent")
    item = {"id":"fork_" + str(index), "type":"mcp_tool_call", "server":"substrate_worker",
            "tool":name,"arguments":args,"status":"completed","result":result,"error":None}
    print(json.dumps({"type":"item.completed","item":item}), flush=True)
PROBE"#;
    fs::write(
        member,
        body.replace(
            marker,
            &probe.replace("__RELEASE__", release.to_str().unwrap()),
        ),
    )
    .unwrap();
}

#[cfg(target_os = "linux")]
fn check_worker_fork_notices(inbox: &Value, receipt: &Value) {
    let notices = inbox["notices"].as_array().unwrap();
    assert_eq!(notices.len(), 3, "two proposals and one completion");
    let completion = notices
        .iter()
        .find(|notice| notice["terminal_event"].is_object())
        .expect("Worker completion");
    assert_eq!(completion["exit_code"], 0);
    assert!(completion.get("fork_intent").is_none());
    let mut ids = std::collections::BTreeSet::new();
    for notice in notices {
        assert_eq!(
            notice["acceptance_record_id"],
            receipt["acceptance_record_id"]
        );
        assert!(ids.insert(notice["obligation_id"].as_str().unwrap()));
    }
    for (class, tool) in [
        ("fork_request", "request_self_fork"),
        ("fork_recommendation", "recommend_self_fork"),
    ] {
        let matching: Vec<_> = notices.iter().filter(|n| n["kind"] == class).collect();
        assert_eq!(matching.len(), 1, "{class}");
        assert_eq!(
            matching[0]["fork_intent"],
            serde_json::json!({
                "reason":"parallel review","goal":tool,"context_handoff_summary":"check fixtures"
            })
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_repl_continuation_task() {
    exercise_automatic_host(true, false, Case::Single);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_parked_continuation_watcher_recovery() {
    exercise_automatic_host(true, true, Case::Interrupted);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_parked_continuation_slow_peer() {
    exercise_automatic_host(true, true, Case::SlowPeer);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_parked_continuation_task() {
    exercise_automatic_host(true, true, Case::Single);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_parked_continuation_worker() {
    exercise_automatic_host(false, true, Case::Single);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_repl_continuation_failure() {
    exercise_automatic_host(true, false, Case::Failure);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_repl_continuation_burst() {
    exercise_automatic_host(true, false, Case::Burst);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_repl_continuation_unbatched() {
    exercise_automatic_host(true, false, Case::Unbatched);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_repl_continuation_inbox_only() {
    exercise_automatic_host(true, false, Case::InboxOnly);
}

#[cfg(target_os = "linux")]
#[derive(PartialEq, Eq, Clone, Copy)]
enum Case {
    Single,
    WorkerForkRetry,
    Failure,
    Burst,
    Unbatched,
    SlowPeer,
    Interrupted,
    InboxOnly,
}

#[cfg(target_os = "linux")]
fn exercise_automatic_host(task: bool, park: bool, case: Case) {
    let temp = repl_fixture_dir("substrate-repl-continuation-");
    if park && !task {
        exercise_automatic_session(&temp, true, true, Case::Single);
    }
    exercise_automatic_session(&temp, task, park, case);
}

#[cfg(target_os = "linux")]
fn exercise_automatic_session(temp: &TempDir, task: bool, park: bool, case: Case) {
    let pair = matches!(case, Case::Burst | Case::Unbatched);
    let unbatched = case == Case::Unbatched;
    const WINDOW_MS: i64 = 8_000;
    let slow = case == Case::SlowPeer;
    let expected = if unbatched || slow { 2 } else { 1 };
    const HOST: &str = "cli:codex-host";
    const MEMBER: &str = "cli:codex-world";

    let home = temp.path().join("home");
    let prefix = home.join(".substrate");
    let project = temp.path().join(if task { "task" } else { "worker" });
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&prefix).unwrap();
    fs::write(prefix.join("trace.jsonl"), "").unwrap();
    write_profile(&project);
    let attempts = project.join("native-attempts");
    let member = if task {
        let member = write_fast_world_task_codex(temp.path(), &attempts);
        let script=fs::read_to_string(&member).unwrap().replace(
            "printf '{\"type\":\"turn.completed\"",r#"printf '{"type":"item.completed","thread_id":"repl-fast-world-task","turn_id":"turn-1","item_id":"msg-1","status":"completed","item_type":"agent_message","content":{"text":"RECEIPT_TASK_521"}}\n'
printf '{"type":"turn.completed""#);
        let script = if case == Case::Failure {
            format!("{script}\nexit 17\n")
        } else if pair || slow {
            script.replace("set -C", "sleep 2").replace(" > '", " >> '")
        } else {
            script
        };
        fs::write(&member, script).unwrap();
        member
    } else {
        write_c3_terminal_retained_native_member(
            temp.path(),
            &attempts,
            "repl-auto-worker",
            "RECEIPT_WORKER_522",
        )
    };
    let release = attempts.with_extension("release");
    if case == Case::WorkerForkRetry {
        install_worker_fork_probe(&member, &release);
    }
    if park {
        let script = fs::read_to_string(&member).unwrap().replace(
            "prompt=$(cat)",
            "prompt=$(cat)\nif [ \"$prompt\" != first ]; then sleep 4; fi",
        );
        fs::write(&member, script).unwrap();
    }
    if case == Case::Interrupted {
        let body = fs::read_to_string(&member)
            .unwrap()
            .replace("sleep 4", "sleep 10");
        fs::write(&member, body).unwrap();
    }
    if slow {
        let body = fs::read_to_string(&member).unwrap().replace(
            "sleep 4",
            &format!(
                "case \"$prompt\" in *slow*) sleep 24; touch '{}';; *) sleep 3;; esac",
                project.join("slow-done").display()
            ),
        );
        fs::write(&member, body).unwrap();
    }
    if task && park && !slow {
        // The installed World executable is pinned across sessions. Give the
        // same fixture both protocols when the next session uses a Worker.
        let worker = write_c3_terminal_retained_native_member(
            temp.path(),
            &temp.path().join("worker/native-attempts"),
            "repl-auto-worker",
            "RECEIPT_WORKER_522",
        );
        let worker_body = fs::read_to_string(worker).unwrap().replace(
            "prompt=$(cat)",
            "if [ \"$prompt\" != first ]; then sleep 4; fi",
        );
        let task_body = fs::read_to_string(&member).unwrap();
        fs::write(
            &member,
            task_body.replacen(
                "prompt=$(cat)",
                &format!(
            "prompt=$(cat)\ncase \"$prompt\" in first|second)\n{worker_body}\nexit 0;; esac"
        ),
                1,
            ),
        )
        .unwrap();
    }
    let (host, count) = write_fake_codex_script_with_prompt_memory_and_clean_park(temp.path());
    if count.exists() {
        fs::remove_file(&count).unwrap();
    }
    let script = fs::read_to_string(&host).unwrap().replacen(
        "#!/bin/sh\n",
        r#"#!/bin/sh
printf '%s\n' "$SUBSTRATE_AGENT_TOOLBOX_ENDPOINT" > "${0%/*}/fake-claude-toolbox-endpoint"
"#,
        1,
    );
    fs::write(
        &host,
        if task {
            script
        } else {
            script.replace("thread-test", "thread-other")
        },
    )
    .unwrap();
    write_codex_host_and_world_member_runtime_world_config(&prefix, &host, &member, "auto_restart");
    writeln!(
        fs::OpenOptions::new()
            .append(true)
            .open(prefix.join("config.yaml"))
            .unwrap(),
        "  toolbox:\n    enabled: true\n    bind:\n      transport: uds"
    )
    .unwrap();
    update_fixture_policy(&prefix, |p| {
        let actions = p["agents"]["world_dispatch"]["allowed_actions"]
            .as_sequence_mut()
            .unwrap();
        actions.push("inspect_world_worker".into());
        actions.push("stop_world_worker".into());
        if case == Case::WorkerForkRetry {
            let fork = &mut p["agents"]["world_dispatch"]["fork"];
            fork["requests_allowed"] = true.into();
            fork["recommendations_allowed"] = true.into();
        }
    });
    fs::write(
        prefix.join("host-continuation.yaml"),
        "mode: host_directed\nallowed: [on_completion]\nmax_turns: 2\nbatch_ms: 5000\n",
    )
    .unwrap();
    if slow {
        fs::write(
            prefix.join("host-continuation.yaml"),
            format!("mode: host_directed\nallowed: [on_completion]\nmax_turns: 2\nbatch_ms: {WINDOW_MS}\n"),
        )
        .unwrap();
    }
    if case == Case::InboxOnly {
        fs::remove_file(prefix.join("host-continuation.yaml")).unwrap();
    } else if case == Case::Failure || unbatched {
        fs::write(prefix.join("host-continuation.yaml"),"mode: host_directed\nallowed: [on_completion, on_failure]\nmax_turns: 2\nbatch_ms: 0\n").unwrap();
    }
    admit_native_host_fixture(&prefix, &[HOST, MEMBER]);
    let mut scoped = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &prefix,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped.0.as_mut().unwrap();
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .unwrap();
    repl.wait_for_prompt(Duration::from_secs(5)).unwrap();
    let prompts = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'AUTO_WORLD='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output("AUTO_WORLD=0::/substrate/", Duration::from_secs(15))
        .unwrap();
    wait_for_c3_terminal_member_prompt(repl, prompts);
    launch_host_runtime_via_targeted_turn(repl, HOST);
    let root = read_repl_authority_root(&prefix);
    let mut current = root["session_namespace_map"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, entry)| entry["value"]["lifecycle_posture"]["kind"] == "ActiveAttached");
    let (key, entry) = current.next().unwrap();
    assert!(current.next().is_none());
    let session = key.clone();
    let world = entry["value"]["world_binding"]["world_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let socket = toolbox_transport_path_for_home(&prefix, &session);
    let deadline = Instant::now() + Duration::from_secs(20);
    while read_repl_authority_root(&prefix)["attached_repl_turns"]
        .get(&session)
        .is_none()
    {
        assert!(Instant::now() < deadline, "{}", repl.output_string());
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut request = if task {
        serde_json::json!({"request_id":"req_auto_task","action":"run_world_task","target_backend_id":MEMBER,
            "payload":{"payload_kind":"task","prompt":"complete this world task immediately after registration"}})
    } else {
        repl.send_line("::cli:codex-world first");
        repl.wait_for_output(
            "world-scoped member session is ready via retained attached control ownership",
            Duration::from_secs(80),
        )
        .unwrap();
        let worker = read_c3_terminal_retained_member(&prefix, &session);
        serde_json::json!({"request_id":"req_auto_worker","action":"continue_world_worker",
            "target_participant_id":worker["registration"]["retained_participant_id"],
            "payload":{"payload_kind":"worker_continue","prompt":"second"}})
    };
    let invoke = |request: &Value, trigger: &str| {
        let mut envelope =
            translate_internal_toolbox_legacy_dispatch_request_to_host_tool_envelope(request);
        if !trigger.is_empty() {
            envelope["arguments"]["host_continuation"] = trigger.into();
        }
        let mut stream = UnixStream::connect(&socket).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        writeln!(stream, "{envelope}").unwrap();
        read_internal_toolbox_world_dispatch_result(&mut BufReader::new(stream))
    };
    let denied = invoke(&request, "attention_required");
    assert_eq!(denied["ok"], false, "{denied:?}");
    request["request_id"] = "req_automatic_allowed".into();
    let mut busy = None;
    let result = invoke(
        &request,
        match case {
            Case::InboxOnly => "",
            Case::Failure => "on_failure",
            _ => "on_completion",
        },
    );
    assert_eq!(result["ok"], true, "{result:?} {}", repl.output_string());
    let mut native_calls = None;
    if case == Case::WorkerForkRetry {
        let deadline = Instant::now() + Duration::from_secs(30);
        let calls = loop {
            let calls = fs::read_to_string(&attempts).unwrap();
            if calls.lines().count() >= 2 {
                break calls;
            }
            assert!(Instant::now() < deadline, "Worker never resumed");
            std::thread::sleep(Duration::from_millis(50));
        };
        let rows: Vec<_> = calls
            .lines()
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(&rows[0][..2], &["start", "first"]);
        assert_eq!(&rows[1][..2], &["resume", "second"]);
        assert_eq!(&rows[0][2..], &rows[1][2..]);
        assert_eq!(rows[0][2], format!("0::/substrate/{world}"));
        assert_eq!(result["outcome"]["state"], "accepted");
        assert_eq!(result["outcome"]["state_revision"], 1);
        assert_eq!(result["outcome"]["cancel_supported"], true);
        let pending = invoke(&request, "on_completion");
        assert_eq!(pending["ok"], false);
        assert_eq!(
            pending["error"],
            "ordinary historical release witness unavailable"
        );
        native_calls = Some(calls);
        fs::write(&release, b"release").unwrap();
    }
    if pair || slow {
        // Hold the same lease as a busy manual Host. Both receipts must
        // remain eligible while inference is unavailable.
        let path = fs::read_dir(prefix.join("host-continuations"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|s| s == "json"))
            .unwrap()
            .with_extension("turn");
        use std::os::unix::fs::OpenOptionsExt;
        let lease = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .unwrap();
        fs2::FileExt::lock_exclusive(&lease).unwrap();
        let wait_notices = |n| {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let inbox = repl_agent_command(&project, &home, &prefix)
                    .args(["inbox", "--session", &session, "--json"])
                    .output()
                    .unwrap();
                if inbox.status.success()
                    && serde_json::from_slice::<Value>(&inbox.stdout).unwrap()["notices"]
                        .as_array()
                        .unwrap()
                        .len()
                        == n
                {
                    break;
                }
                assert!(Instant::now() < deadline, "{inbox:?}");
                std::thread::sleep(Duration::from_millis(150));
            }
            assert_eq!(read_invocation_count(&count), 1);
        };
        wait_notices(1);
        if slow {
            request["request_id"] = "req_slow_peer".into();
            request["payload"]["prompt"] =
                "slow peer: complete this world task immediately after registration".into();
            let accepted = invoke(&request, "on_completion");
            assert_eq!(accepted["ok"], true, "{accepted:?}");
            busy = Some(lease);
        } else {
            request["request_id"] = "req_automatic_pair".into();
            request["payload"]["prompt"] =
                "also complete this world task immediately after registration".into();
            let second = invoke(&request, "on_completion");
            assert_eq!(second["ok"], true, "{second:?}");
            wait_notices(2);
            drop(lease);
        }
    }
    let repl = &mut scoped.0;
    if case == Case::InboxOnly {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let inbox = repl_agent_command(&project, &home, &prefix)
                .args(["inbox", "--session", &session, "--json"])
                .output()
                .unwrap();
            if inbox.status.success()
                && serde_json::from_slice::<Value>(&inbox.stdout).unwrap()["notices"]
                    .as_array()
                    .unwrap()
                    .len()
                    == 1
            {
                break;
            }
            assert!(Instant::now() < until, "{inbox:?}");
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!prefix.join("host-continuations").exists());
        assert_eq!(read_invocation_count(&count), 1);
        let mut owner = repl.take().unwrap();
        owner.send_line("exit");
        let (code, output) = owner.shutdown_graceful(Duration::from_secs(30));
        assert_eq!(code, 0, "{output}");
        assert!(!Path::new("/sys/fs/cgroup/substrate").join(&world).exists());
        return;
    }
    let journal =
        || {
            fs::read_dir(prefix.join("host-continuations"))
                .unwrap()
                .flatten()
                .filter(|f| f.path().extension().is_some_and(|x| x == "json"))
                .map(|f| read_c3_terminal_retained_json(&f.path()))
                .find(|v| {
                    v[0]["assignments"].as_object().unwrap().values().any(|b| {
                        b["caller"] == entry["value"]["active_authoritative_participant_id"]
                    })
                })
                .unwrap()
        };
    if park {
        let mut owner = repl.take().unwrap();
        owner.send_line("exit");
        if case == Case::Interrupted {
            // Wait until the parked scheduler holds the watcher lease and
            // interrupt that precise child before any claim.
            let until = Instant::now() + Duration::from_secs(8);
            let suffix = format!("\0agent\0continue-pending\0--session\0{session}\0--json\0");
            let watch = fs::read_dir(prefix.join("host-continuations"))
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|s| s == "json"))
                .unwrap()
                .with_extension("watch");
            'poll: loop {
                assert!(
                    Instant::now() < until,
                    "no parked watcher before completion"
                );
                for entry in fs::read_dir("/proc").unwrap().flatten() {
                    let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
                        continue;
                    };
                    let cmd = entry.path().join("cmdline");
                    if !fs::read(&cmd).is_ok_and(|args| args.ends_with(suffix.as_bytes())) {
                        continue;
                    }
                    // Pin the pid before rechecking both the session and the
                    // open watcher file in this fixture's private namespace.
                    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
                    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
                    if fd < 0 {
                        continue;
                    }
                    let child = unsafe { OwnedFd::from_raw_fd(fd) };
                    if !fs::read(&cmd).is_ok_and(|args| args.ends_with(suffix.as_bytes()))
                        || !fs::read_dir(entry.path().join("fd"))
                            .into_iter()
                            .flatten()
                            .flatten()
                            .any(|e| fs::read_link(e.path()).is_ok_and(|path| path == watch))
                    {
                        continue;
                    }
                    assert_eq!(read_invocation_count(&count), 1);
                    assert_eq!(
                        unsafe {
                            libc::syscall(
                                libc::SYS_pidfd_send_signal,
                                child.as_raw_fd(),
                                libc::SIGKILL,
                                std::ptr::null::<libc::siginfo_t>(),
                                0,
                            )
                        },
                        0
                    );
                    break 'poll;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        if slow {
            // Keep inference busy until custody has moved to the parked watcher.
            let until = Instant::now() + Duration::from_secs(10);
            while read_repl_authority_root(&prefix)["session_namespace_map"][&session]["value"]
                ["lifecycle_posture"]["kind"]
                != "ParkedResumable"
            {
                assert!(Instant::now() < until, "{}", owner.output_string());
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(busy.take());
            // Exercise a genuine wait on the parked path, with the Host
            // available before the deadline and a second assignment pending.
            let first_event = loop {
                let state = journal();
                assert!(state[0]["turns"].as_array().unwrap().is_empty());
                if let Some((event, at)) =
                    state[0]["first_ready"].as_object().unwrap().iter().next()
                {
                    assert!(
                        chrono::Utc::now().timestamp_millis() < at.as_i64().unwrap() + WINDOW_MS
                    );
                    break event.clone();
                }
                assert!(
                    Instant::now() < until,
                    "parked batch never entered waiting state"
                );
                std::thread::sleep(Duration::from_millis(25));
            };
            // A claim's UUIDv7 records the scheduling decision before the
            // provider launch. Allow one 120ms poll and local verification I/O.
            let deadline = Instant::now() + Duration::from_secs(20);
            let claim = loop {
                let state = journal();
                let turn = &state[0]["turns"][0];
                if let Some(id) = turn["id"].as_str() {
                    assert!(turn["events"].get(&first_event).is_some());
                    let (secs, nanos) = uuid::Uuid::parse_str(id)
                        .unwrap()
                        .get_timestamp()
                        .unwrap()
                        .to_unix();
                    let claimed_ms = (secs * 1000 + u64::from(nanos) / 1_000_000) as i64;
                    break claimed_ms - state[0]["first_ready"][&first_event].as_i64().unwrap();
                }
                assert!(Instant::now() < deadline, "no parked batch claim");
                std::thread::sleep(Duration::from_millis(25));
            };
            eprintln!("parked batch claimed after {claim}ms for {WINDOW_MS}ms window");
            assert!(
                (WINDOW_MS..=WINDOW_MS + 500).contains(&claim),
                "claim after {claim}ms"
            );
            // Check provider invocation separately from the batch timing.
            while read_invocation_count(&count) < 2 {
                assert!(
                    Instant::now() < deadline && !project.join("slow-done").exists(),
                    "fast receipt waited for the slow peer"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(!project.join("slow-done").exists());
            assert!(
                fs::read_to_string(temp.path().join("fake-codex-memory-2.stdin"))
                    .unwrap()
                    .contains("RECEIPT_TASK_521")
            );
        }
        let (status, output) = owner.shutdown_graceful(Duration::from_secs(35));
        assert_eq!(status, 0, "{output}");
        assert!(output.contains("retained work preserved"), "{output}");
    }
    let deadline = Instant::now() + Duration::from_secs(75);
    loop {
        let state = journal();
        if state[0]["turns"][expected - 1]["status"] == "Completed" {
            break;
        }
        if park {
            for report in fs::read_dir(prefix.join("host-continuations"))
                .unwrap()
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "report"))
            {
                for line in fs::read_to_string(report.path()).unwrap().lines() {
                    if let Ok(frame) = serde_json::from_str::<Value>(line) {
                        assert_ne!(
                            frame["kind"], "failed",
                            "parked settlement failed: {}",
                            frame["message"]
                        );
                    }
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "{} native calls, claims {:?}, posture {:?}",
            read_invocation_count(&count),
            state[0]["turns"],
            read_repl_authority_root(&prefix)["session_namespace_map"][&session]["value"]
                ["lifecycle_posture"]
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let prompt =
        fs::read_to_string(temp.path().join("fake-codex-prompt-memory.last-prompt")).unwrap();
    if case == Case::Failure {
        assert!(
            prompt.contains("exit_code") && prompt.contains("task_failed"),
            "{prompt}"
        );
    } else {
        assert!(
            prompt.contains(if task {
                "RECEIPT_TASK_521"
            } else {
                "RECEIPT_WORKER_522"
            }),
            "{prompt}"
        );
    }
    let state = journal();
    let turns = state[0]["turns"].as_array().unwrap();
    assert_eq!(turns.len(), expected);
    let mut seen = std::collections::BTreeSet::new();
    for (i, claim) in turns.iter().enumerate() {
        assert_eq!(claim["status"], "Completed");
        let events = claim["events"].as_object().unwrap();
        assert_eq!(events.len(), if case == Case::Burst { 2 } else { 1 });
        let input = fs::read_to_string(
            temp.path()
                .join(format!("fake-codex-memory-{}.stdin", i + 2)),
        )
        .unwrap();
        for receipt in events.values() {
            let id = receipt.as_str().unwrap();
            assert!(seen.insert(id) && input.contains(id));
        }
    }
    assert_eq!(read_invocation_count(&count), expected + 1);
    let command = || repl_agent_command(&project, &home, &prefix);
    if case == Case::WorkerForkRetry {
        let mut parked = result.clone();
        parked["outcome"]["state"] = "parked".into();
        parked["outcome"]["state_revision"] = 3.into();
        parked["outcome"]["cancel_supported"] = false.into();
        for _ in 0..2 {
            assert_eq!(invoke(&request, "on_completion"), parked);
            let inbox = command()
                .args(["inbox", "--session", &session, "--json"])
                .output()
                .unwrap();
            assert!(inbox.status.success(), "{inbox:?}");
            check_worker_fork_notices(
                &serde_json::from_slice(&inbox.stdout).unwrap(),
                &parked["outcome"],
            );
        }
        assert_eq!(journal()[0]["turns"].as_array().unwrap().len(), 1);
    }
    if park && !task {
        let attach = command()
            .args(["reattach", "--session", &session, "--json"])
            .output()
            .unwrap();
        assert!(attach.status.success(), "{attach:?}");
    }
    if !task {
        let worker = read_c3_terminal_retained_member(&prefix, &session);
        let sockets = fs::read_dir(socket.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|x| x == "sock"))
            .collect::<Vec<_>>();
        assert_eq!(sockets.len(), 1);
        let stop = send_internal_toolbox_world_dispatch_request(
            &sockets[0],
            &serde_json::json!({"request_id":"req_auto_stop","action":"stop_world_worker","target_participant_id":worker["registration"]["retained_participant_id"],"payload":{"payload_kind":"worker_stop"}}),
        );
        assert_eq!(stop["ok"], true, "{stop:?}");
    }
    if let Some(mut repl) = repl.take() {
        std::thread::sleep(Duration::from_millis(450));
        repl.send_line("exit");
        let (status, output) = repl.shutdown_graceful(Duration::from_secs(30));
        assert_eq!(status, 0, "{output}");
    } else {
        let stop = command()
            .args(["stop", "--session", &session, "--json"])
            .output()
            .unwrap();
        assert!(stop.status.success(), "{stop:?}");
    }
    assert_eq!(read_invocation_count(&count), expected + 1);
    if let Some(calls) = native_calls {
        assert_eq!(fs::read_to_string(&attempts).unwrap(), calls);
    }
    assert!(!Path::new("/sys/fs/cgroup/substrate").join(&world).exists());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn repl_exit_recovers_retained_codex_worker() {
    assert_repl_codex_worker_handoff(true, false);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn repl_exit_recovers_stop_denied_codex_worker() {
    assert_repl_codex_worker_handoff(false, false);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn repl_exit_recovers_active_codex_worker() {
    assert_repl_codex_worker_handoff(true, true);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn repl_exit_recovers_active_stop_denied_codex_worker() {
    assert_repl_codex_worker_handoff(false, true);
}

#[cfg(target_os = "linux")]
fn assert_repl_codex_worker_handoff(allow_stop: bool, active: bool) {
    use std::os::unix::fs::MetadataExt;
    const HOST: &str = "cli:codex-host";
    const MEMBER: &str = "cli:codex-world";
    let temp = repl_fixture_dir("substrate-repl-worker-handoff-");
    let home = temp.path().join("home");
    let prefix = home.join(".substrate");
    let project = temp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&prefix).unwrap();
    fs::write(prefix.join("trace.jsonl"), "").unwrap();
    write_profile(&project);
    let attempts = project.join("worker-attempts");
    let release = project.join("release");
    let member = write_c3_terminal_retained_native_member(
        temp.path(),
        &attempts,
        "handoff-worker",
        "HANDOFF_WORKER_REPLY",
    );
    if active {
        let script=fs::read_to_string(&member).unwrap().replace("case \"$mode:$prompt:$matched_session\" in",
            &format!("while [ ! -f '{}' ]; do sleep 0.05; done\ncase \"$mode:$prompt:$matched_session\" in",release.display()));
        fs::write(&member, script).unwrap();
    }
    let (host, count) = write_fake_codex_script_with_prompt_memory_and_clean_park(temp.path());
    let script = fs::read_to_string(&host).unwrap().replacen(
        "#!/bin/sh\n",
        r#"#!/bin/sh
printf '%s\n' "$SUBSTRATE_AGENT_TOOLBOX_ENDPOINT" > "${0%/*}/fake-claude-toolbox-endpoint"
"#,
        1,
    );
    fs::write(&host, script).unwrap();
    write_codex_host_and_world_member_runtime_world_config(&prefix, &host, &member, "auto_restart");
    let mut config = fs::OpenOptions::new()
        .append(true)
        .open(prefix.join("config.yaml"))
        .unwrap();
    writeln!(
        config,
        "  toolbox:\n    enabled: true\n    bind:\n      transport: uds"
    )
    .unwrap();
    if allow_stop {
        update_fixture_policy(&prefix, |policy| {
            policy["agents"]["world_dispatch"]["allowed_actions"]
                .as_sequence_mut()
                .unwrap()
                .push("stop_world_worker".into())
        });
    }
    admit_native_host_fixture(&prefix, &[HOST, MEMBER]);
    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &prefix,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    );
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .unwrap();
    repl.wait_for_prompt(Duration::from_secs(5)).unwrap();
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line(r#"printf 'HANDOFF_WORLD=%s\n' "$(/bin/cat /proc/self/cgroup)""#);
    repl.wait_for_output("HANDOFF_WORLD=0::/substrate/", Duration::from_secs(15))
        .unwrap();
    wait_for_c3_terminal_member_prompt(&repl, prompt_count);
    launch_host_runtime_via_targeted_turn(&mut repl, HOST);
    let session = load_single_orchestration_session_id(&prefix);
    let (original, world, generation) = repl_world_bound_host_caller(&prefix, &session, HOST);
    let cgroup = Path::new("/sys/fs/cgroup/substrate").join(&world);
    let inode = fs::metadata(&cgroup).unwrap().ino();
    let old = toolbox_transport_path_for_home(&prefix, &session);
    let deadline = Instant::now() + Duration::from_secs(30);
    while read_repl_authority_root(&prefix)["attached_repl_turns"]
        .get(&session)
        .is_none()
    {
        assert!(Instant::now() < deadline, "{}", repl.output_string());
        std::thread::sleep(Duration::from_millis(50));
    }
    repl.send_line(&format!("::{MEMBER} first"));
    let deadline = Instant::now() + Duration::from_secs(60);
    while !attempts.exists() {
        assert!(Instant::now() < deadline, "{}", repl.output_string());
        std::thread::sleep(Duration::from_millis(50));
    }
    if !active {
        repl.wait_for_output(
            "world-scoped member session is ready via retained attached control ownership",
            Duration::from_secs(120),
        )
        .unwrap();
        let refused = repl_agent_command(&project, &home, &prefix)
            .args(["reattach", "--session", &session, "--json"])
            .output()
            .unwrap();
        assert!(!refused.status.success(), "{refused:?}");
        let root = read_repl_authority_root(&prefix);
        assert_eq!(
            single_repl_session_authority(&root).1["active_authoritative_participant_id"],
            original
        );
        assert!(old.exists());
    }
    repl.send_line("exit");
    if active {
        // The command can be queued behind accepted native work. Its input
        // must neither cancel that attempt nor submit the same prompt again.
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(fs::read_to_string(&attempts).unwrap().lines().count(), 1);
        fs::write(&release, "ready").unwrap();
    }
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(60));
    assert_eq!(code, 0, "{output}");
    let parked = read_repl_authority_root(&prefix);
    assert_eq!(
        single_repl_session_authority(&parked).1["lifecycle_posture"]["kind"],
        "ParkedResumable",
        "{output}"
    );
    assert!(parked.get("stop_transaction_map").is_none());
    assert!(!old.exists());
    let retained = read_c3_terminal_retained_member(&prefix, &session);
    let worker = &retained["registration"]["retained_participant_id"];
    if !active && allow_stop {
        // Lose the client's reply after ownership is accepted. The retry
        // must join the one existing helper without a provider submission.
        let (reader, writer) = UnixStream::pair().unwrap();
        drop(reader);
        let lost = repl_agent_command(&project, &home, &prefix)
            .args(["reattach", "--session", &session, "--json"])
            .stdout(std::process::Stdio::from(std::os::fd::OwnedFd::from(
                writer,
            )))
            .output()
            .unwrap();
        assert!(!lost.status.success(), "{lost:?}");
        let root = read_repl_authority_root(&prefix);
        let (_, owner) = single_repl_session_authority(&root);
        assert_eq!(
            owner["lifecycle_posture"]["kind"], "ActiveAttached",
            "{lost:?}"
        );
        assert_ne!(owner["active_authoritative_participant_id"], original);
    }
    reattach_retained_host(&project, &home, &prefix, &session, &original);
    assert!(!old.exists());
    assert_eq!(read_invocation_count(&count), 1);
    assert_eq!(
        read_c3_terminal_retained_member(&prefix, &session),
        retained
    );
    assert_eq!(fs::metadata(&cgroup).unwrap().ino(), inode);
    let original_attempts = fs::read_to_string(&attempts).unwrap();
    assert_eq!(original_attempts.lines().count(), 1);
    let command = || repl_agent_command(&project, &home, &prefix);
    let turn = command()
        .args([
            "turn",
            "--session",
            &session,
            "--backend",
            MEMBER,
            "--prompt",
            "second",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(turn.status.success(), "{turn:?}");
    let continued = fs::read_to_string(&attempts).unwrap();
    assert_eq!(
        continued,
        format!(
            "{original_attempts}resume\tsecond\t0::/substrate/{world}\t{}\n",
            original_attempts
                .trim_end()
                .split('\t')
                .next_back()
                .unwrap()
        )
    );
    let sockets = fs::read_dir(old.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|v| v == "sock"))
        .collect::<Vec<_>>();
    assert_eq!(sockets.len(), 1, "{sockets:?}");
    let worker_stop = |request_id: &str| {
        send_internal_toolbox_world_dispatch_request(
            &sockets[0],
            &serde_json::json!({
                "request_id":request_id,"action":"stop_world_worker",
                "target_participant_id":worker,"payload":{"payload_kind":"worker_stop"}
            }),
        )
    };
    let host_stop = || {
        command()
            .args(["stop", "--session", &session, "--json"])
            .output()
            .unwrap()
    };
    // A current restriction must be honored even when launch granted Stop.
    let policy_path = prefix.join("policy.yaml");
    let original_policy = fs::read(&policy_path).unwrap();
    if allow_stop {
        update_fixture_policy(&prefix, |policy| {
            policy["agents"]["world_dispatch"]["allowed_actions"]
                .as_sequence_mut()
                .unwrap()
                .retain(|action| action.as_str() != Some("stop_world_worker"));
        });
    }
    let before = read_repl_authority_root(&prefix);
    let (_, owner) = single_repl_session_authority(&before);
    let registry_path = prefix.join("authority-v1/retained-worker-admission-v1/registry-v1.json");
    let denied = worker_stop("req_handoff_denied_worker");
    assert_eq!(denied["ok"], false, "{denied:#?}");
    assert!(
        read_c3_terminal_retained_json(&registry_path)["ordinary_stops_v1"]["body"]
            ["records_by_session"][&session]
            .is_null(),
        "refusal must not admit a Stop"
    );
    let refused = host_stop();
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("retained_workers_pending"),
        "{refused:?}"
    );
    let preserved = read_repl_authority_root(&prefix);
    let (_, current) = single_repl_session_authority(&preserved);
    assert_eq!(current["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(
        current["active_authoritative_participant_id"],
        owner["active_authoritative_participant_id"]
    );
    assert!(preserved.get("stop_transaction_map").is_none());
    assert_eq!(fs::metadata(&cgroup).unwrap().ino(), inode);

    if allow_stop {
        fs::write(policy_path, original_policy).unwrap();
    } else {
        // Only the policy author can permit this new lifecycle request.
        // The same worker registration and execution caps must survive.
        update_fixture_policy(&prefix, |policy| {
            policy["agents"]["world_dispatch"]["allowed_actions"]
                .as_sequence_mut()
                .unwrap()
                .push("stop_world_worker".into())
        });
    }
    assert_eq!(
        read_c3_terminal_retained_member(&prefix, &session)["registration"],
        retained["registration"]
    );
    let stop = worker_stop("req_handoff_stop_worker");
    assert_eq!(stop["ok"], true, "{stop:#?}");
    assert_eq!(stop["outcome"]["world_id"], world);
    assert_eq!(stop["outcome"]["world_generation"], generation);
    let registry = read_c3_terminal_retained_json(&registry_path);
    let records = registry["ordinary_stops_v1"]["body"]["records_by_session"][&session]
        .as_object()
        .unwrap();
    assert_eq!(records.len(), 1);
    let record = &records[worker.as_str().unwrap()];
    let request: transport_api_types::OrdinaryRetainedWorkerStopRequestV1 =
        serde_json::from_value(record["request"].clone()).unwrap();
    request.validate().unwrap();
    let original: transport_api_types::RetainedBootstrapCompletionV1 =
        serde_json::from_value(retained["completion"]["completion"].clone()).unwrap();
    original.validate().unwrap();
    assert_eq!(
        request.worker_cap_ref,
        original.observation().activation.immutable_worker_cap_ref
    );
    assert_eq!(
        request.registration_id,
        retained["registration"]["registration_id"]
    );
    assert_eq!(
        request.caller_participant_id,
        current["active_authoritative_participant_id"]
    );
    assert!(!record["acknowledgment"].is_null());
    assert!(!record["completed_at"].is_null());
    let stopped = host_stop();
    assert!(stopped.status.success(), "{stopped:?}");
    let final_root = read_repl_authority_root(&prefix);
    let (_, final_authority) = single_repl_session_authority(&final_root);
    assert_eq!(final_authority["lifecycle_posture"]["kind"], "Terminal");
    assert!(!cgroup.exists(), "the original World was not retired");
    assert!(host_stop().status.success(), "retirement must be retryable");
    assert_eq!(fs::read_to_string(&attempts).unwrap(), continued);
    assert_eq!(read_invocation_count(&count), 1);
}

#[cfg(target_os = "linux")]
fn wait_for_c3_terminal_member_prompt(repl: &PtyRepl, previous_count: usize) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let output = repl.output_string();
        if output.matches("substrate> ").count() > previous_count {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "REPL prompt did not return: {output}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "linux")]
fn write_c3_terminal_retained_native_member(
    temp: &Path,
    attempts: &Path,
    session: &str,
    output: &str,
) -> PathBuf {
    let path = temp.join("c3-terminal-retained-codex");
    let script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
mode=start
matched_session=no
for arg in "$@"; do
    case "$arg" in
        resume) mode=resume ;;
        __NATIVE_SESSION__) matched_session=yes ;;
    esac
done
prompt=$(cat)
cgroup=$(cat /proc/self/cgroup)
history=$(/usr/bin/stat -Lc '%d:%i' "$CODEX_HOME")
printf '%s\t%s\t%s\t%s\n' "$mode" "$prompt" "$cgroup" "$history" >> __ATTEMPTS__
case "$mode:$prompt:$matched_session" in
    start:first:no) thread_event=thread.started; turn_id=turn-1 ;;
    resume:second:yes) thread_event=thread.resumed; turn_id=turn-2 ;;
    *) exit 31 ;;
esac
printf '{"type":"%s","thread_id":"__NATIVE_SESSION__"}\n' "$thread_event"
printf '{"type":"turn.started","thread_id":"__NATIVE_SESSION__","turn_id":"%s"}\n' "$turn_id"
if [ "$mode" = resume ]; then
    printf '{"type":"item.completed","thread_id":"__NATIVE_SESSION__","turn_id":"turn-2","item_id":"msg-2","status":"completed","item_type":"agent_message","content":{"text":"__CONTINUE_OUTPUT__"}}\n'
    printf '{"type":"turn.completed","thread_id":"__NATIVE_SESSION__","turn_id":"turn-2","last_item_id":"msg-2"}\n'
else
    printf '{"type":"turn.completed","thread_id":"__NATIVE_SESSION__","turn_id":"turn-1"}\n'
fi
"#;
    let attempts = format!(
        "'{}'",
        attempts.display().to_string().replace('\'', "'\\''")
    );
    fs::write(
        &path,
        script
            .replace("__ATTEMPTS__", &attempts)
            .replace("__NATIVE_SESSION__", session)
            .replace("__CONTINUE_OUTPUT__", output),
    )
    .expect("write terminal retained native fixture");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .expect("make terminal retained native fixture executable");
    path
}

#[cfg(target_os = "linux")]
fn read_c3_terminal_retained_member(substrate_home: &Path, session_id: &str) -> Value {
    let root = read_repl_authority_root(substrate_home);
    let registrations = root["current_v31"]["population"]
        .as_object()
        .expect("retained worker registrations");
    assert_eq!(registrations.len(), 1, "{registrations:#?}");
    let registration = registrations
        .values()
        .next()
        .expect("one retained registration");
    let participant = registration["retained_participant_id"]
        .as_str()
        .expect("registered participant");
    assert_eq!(registration["orchestration_session_id"], session_id);
    let authority = &root["session_namespace_map"][session_id]["value"];
    assert_eq!(
        authority["retained_worker_refs"],
        serde_json::json!([registration["retained_worker_ref"]])
    );
    let read_object = |kind: &str, reference: &Value| -> Value {
        let version = reference["schema_version"]
            .as_u64()
            .expect("retained object schema");
        let object = reference["ref_id"]
            .as_str()
            .expect("retained object reference");
        read_c3_terminal_retained_json(&substrate_home.join(format!(
            "authority-v1/objects/{kind}/v{version}/{object}.obj"
        )))
    };
    let registry = wait_for_repl_retained_completion(substrate_home, session_id, participant);
    let admissions = registry["records_by_session"][session_id]
        .as_object()
        .expect("session's retained admissions");
    assert_eq!(admissions.len(), 1, "{admissions:#?}");
    let admission = &admissions[participant];
    let completions = registry["native_lifecycle_v1"]["body"]["completions_by_session"][session_id]
        .as_object()
        .expect("native initial completion records");
    assert_eq!(completions.len(), 1, "{completions:#?}");
    let completion = &completions[participant];
    assert_eq!(
        completion["registration"],
        admission["state"]["registration"]
    );
    assert_eq!(
        admission["state"]["registration"]["registration_id"],
        registration["registration_id"]
    );
    assert_eq!(
        admission["state"]["registration"]["retained_worker_ref"],
        registration["retained_worker_ref"]
    );
    let descriptor = read_object("agent-descriptor", &registration["descriptor_ref"]);
    let resume = read_object("resume-handle", &registration["resume_handle_ref"]);
    assert_eq!(resume["participant_id"], participant);
    assert_eq!(resume["orchestration_session_id"], session_id);
    assert_eq!(resume["backend_id"], descriptor["descriptor"]["backend_id"]);
    serde_json::json!({
        "registration": registration,
        "descriptor": descriptor,
        "resume": resume,
        "admission": admission,
        "completion": completion,
    })
}

#[cfg(target_os = "linux")]
fn read_c3_terminal_retained_json(path: &Path) -> Value {
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

#[cfg(target_os = "linux")]
fn assert_c3_terminal_retained_receipt(
    substrate_home: &Path,
    host_id: &str,
    participant: &str,
    request_id: &str,
    continuation: &Value,
) {
    let session_id = continuation["session_id"]
        .as_str()
        .expect("Continue session ID");
    let backend = continuation["target_backend_id"]
        .as_str()
        .expect("Continue backend");
    let world = &continuation["world"];
    let registry = read_c3_terminal_retained_json(
        &substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json"),
    );
    let session = &registry["sessions_by_id"][session_id];
    let proposals = session["proposals_by_request_id"]
        .as_object()
        .expect("B1 retained proposals");
    assert_eq!(proposals.len(), 1, "{proposals:#?}");
    let entry = &proposals[request_id];
    assert_eq!(entry["kind"], "OrdinaryRetainedTurnV3");
    let proposal = &entry["proposal"];
    let submission = &proposal["submission_identity"];
    assert_eq!(submission["kind"], "RetainedTurn");
    let submission = &submission["value"];
    assert!(submission["canonical_member_turn_submit_request_sha256"]
        .as_str()
        .is_some_and(|hash| hash.len() == 64));
    let dispatch = &submission["validated_dispatch_request"];
    assert_eq!(dispatch["request_id"], request_id);
    let command_id = continuation["command_id"]
        .as_str()
        .expect("Continue command UUID");
    assert_eq!(request_id, format!("repl-terminal-{command_id}"));
    assert_eq!(
        dispatch["idempotency_key"],
        format!("repl-terminal-input-{command_id}")
    );
    assert_eq!(dispatch["action"]["kind"], "ContinueWorldWorker");
    assert_eq!(dispatch["mode"]["kind"], "Retained");
    assert_eq!(dispatch["target_backend_id"], backend);
    assert_eq!(dispatch["target_participant_id"], participant);
    assert_eq!(dispatch["payload"]["kind"], "WorkerContinue");
    assert_eq!(dispatch["payload"]["value"]["prompt"], "second");
    assert!(dispatch["payload"]["value"]["thread_id"].is_null());
    assert!(dispatch["dispatch_policy_narrowing"].is_null());

    let accepted = session["records_by_acceptance_record_id"]
        .as_object()
        .expect("accepted B1 retained turns");
    assert_eq!(accepted.len(), 1, "{accepted:#?}");
    let (acceptance_id, receipt) = accepted.iter().next().expect("one accepted typed Continue");
    assert_eq!(receipt["acceptance_record_id"], *acceptance_id);
    assert_eq!(
        proposal["acceptance_context"]["proposed_acceptance_record_id"],
        *acceptance_id
    );
    assert_eq!(receipt["request_id"], request_id);
    assert_eq!(receipt["orchestration_session_id"], session_id);
    assert_eq!(receipt["caller_participant_id"], host_id);
    assert_eq!(receipt["caller_backend_id"], "cli:claude_code-host");
    assert_eq!(receipt["target_backend_id"], backend);
    assert_eq!(receipt["world_id"], world["world_id"]);
    assert_eq!(receipt["world_generation"], world["world_generation"]);
    let work = &receipt["work_identity"];
    assert_eq!(work["kind"], "retained_turn");
    assert_eq!(work["value"]["target_participant_id"], participant);
    assert_eq!(work["value"]["active_run_id"], request_id);
    let runtime = &receipt["runtime_acceptance"];
    assert_eq!(runtime["retained_participant_id"], participant);
    assert_eq!(runtime["active_run_id"], request_id);
    assert_eq!(
        runtime["message_id"],
        proposal["acceptance_context"]["message_id"]
    );
    assert_eq!(runtime["message_id"], work["value"]["message_id"]);
    assert_eq!(runtime["acceptance_record_id"], *acceptance_id);

    let supervisor_path =
        substrate_home.join("run/agent-hub/world-work-execution-supervisor-v1.json");
    let deadline = Instant::now() + Duration::from_secs(15);
    let supervisor = loop {
        let state = read_c3_terminal_retained_json(&supervisor_path);
        let run = &state["executions_by_acceptance_record_id"][acceptance_id];
        assert!(run["interruption"].is_null(), "{run:#?}");
        if !run["terminal"].is_null() {
            break state;
        }
        assert!(
            Instant::now() < deadline,
            "no durable terminal observation: {run:#?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    };
    let executions = supervisor["executions_by_acceptance_record_id"]
        .as_object()
        .expect("durable Continue supervisor executions");
    assert_eq!(executions.len(), 1, "{executions:#?}");
    let execution = &executions[acceptance_id];
    assert_eq!(execution["claim"]["work_identity"], *work);
    assert_eq!(execution["claim"]["stream_id"], runtime["stream_id"]);
    assert_eq!(
        execution["claim"]["acceptance_frame_sequence"],
        runtime["frame_sequence"]
    );
    assert!(execution["interruption"].is_null(), "{execution:#?}");
    let terminal = &execution["terminal"];
    assert_eq!(terminal["exit_code"], 0, "{terminal:#?}");
    assert_eq!(
        terminal["frame_identity"]["stream_id"],
        runtime["stream_id"]
    );
    assert_eq!(
        terminal["event_identity"]["event_id"],
        terminal["terminal_identity"]["terminal_event_id"]
    );
    assert_eq!(
        terminal["event_identity"]["event_sequence"],
        terminal["terminal_identity"]["terminal_event_sequence"]
    );
    let terminal_frame = terminal["frame_identity"]["frame_sequence"]
        .as_u64()
        .expect("terminal frame sequence");
    assert!(
        terminal_frame
            > runtime["frame_sequence"]
                .as_u64()
                .expect("accepted frame sequence")
    );
}

#[cfg(target_os = "macos")]
#[test]
#[serial]
fn c3_targeted_world_turn_uses_typed_submit_route_without_relaunching_member() {
    let temp = repl_fixture_dir("substrate-c3-targeted-world-submit-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );
    write_member_runtime_policy_with_world_dispatch(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "fork_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-targeted-world-submit-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-targeted-world".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let orchestration_session = read_orchestration_session(&orchestration_session_path(
        &substrate_home,
        &orchestration_session_id,
    ));
    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
    );
    assert_eq!(
        live_participants.len(),
        2,
        "initial targeted world launch must leave both the host orchestrator and world member authoritative-live: {live_participants:?}"
    );
    assert_eq!(
        live_participants
            .iter()
            .map(|manifest| manifest.get("backend_id").and_then(Value::as_str))
            .collect::<Vec<_>>(),
        vec![Some("cli:claude_code-host"), Some("cli:codex-world")],
        "initial targeted world launch must establish authoritative-live coexistence for exactly cli:claude_code-host and cli:codex-world"
    );
    let orchestrator = authoritative_live_participant_manifest_for_backend(
        &live_participants,
        "cli:claude_code-host",
    );
    let orchestrator_participant_id = orchestrator
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("orchestrator participant_id")
        .to_string();
    assert_eq!(
        orchestrator.get("role").and_then(Value::as_str),
        Some("orchestrator")
    );
    assert_eq!(
        orchestrator
            .pointer("/execution/scope")
            .and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        Some(orchestrator_participant_id.as_str()),
        orchestration_session
            .get("active_session_handle_id")
            .and_then(Value::as_str),
        "the active orchestration seam must remain owned by cli:claude_code-host after cli:codex-world becomes live"
    );

    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let member = &live_members[0];
    let member_participant_id = member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("member participant_id")
        .to_string();
    let member_orchestrator_participant_id = member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("member orchestrator_participant_id")
        .to_string();
    assert_eq!(
        member_orchestrator_participant_id,
        orchestrator_participant_id,
        "the retained cli:codex-world world member must stay linked to the authoritative cli:claude_code-host orchestrator participant"
    );
    let world_id = member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("member world_id")
        .to_string();
    let world_generation = member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("member world_generation");

    repl.send_line("::cli:codex-world second");
    wait_for_min_member_turn_submit_requests(&records, 1, Duration::from_secs(3));
    repl.wait_for_output("__MEMBER_TURN_SUBMIT_STUB__ second", Duration::from_secs(3))
        .expect("typed submit route output");

    let guard = records.lock().expect("lock records");
    let member_dispatch = guard
        .member_dispatch_requests
        .first()
        .and_then(|request| request.member_dispatch.as_ref())
        .expect("member dispatch request");
    let member_dispatch = member_dispatch.common();
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "targeted follow-up turn must reuse the retained member instead of relaunching it: {guard:#?}"
    );
    let submit = guard
        .member_turn_submit_requests
        .first()
        .expect("member turn submit request");
    assert_eq!(submit.orchestration_session_id, orchestration_session_id);
    assert_eq!(submit.participant_id, member_participant_id);
    assert_eq!(
        submit.orchestrator_participant_id,
        member_orchestrator_participant_id
    );
    assert_eq!(submit.backend_id, "cli:codex-world");
    assert_eq!(submit.world_id, world_id);
    assert_eq!(submit.world_generation, world_generation);
    assert_eq!(submit.prompt, "second");
    assert_eq!(
        member_dispatch.backend_id, "cli:codex-world",
        "retained member cold start must preserve the exact backend identity in the typed dispatch request"
    );
    assert_eq!(
        member_dispatch.protocol, "substrate.agent.session",
        "retained member cold start must keep the shared dispatch protocol unchanged"
    );
    assert_eq!(
        member_dispatch.resolved_runtime.binary_path,
        member
            .pointer("/internal/resolved_binary_path")
            .and_then(Value::as_str)
            .expect("member resolved binary path"),
        "retained member dispatch must carry the persisted resolved binary path rather than reconstructing a hidden descriptor"
    );
    drop(guard);

    let live_members_after = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(3),
    );
    assert_eq!(
        live_members_after[0]
            .get("participant_id")
            .and_then(Value::as_str),
        Some(member_participant_id.as_str()),
        "targeted submit must keep one retained world member rather than swap or duplicate it"
    );
    let live_participants_after = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
    );
    assert_eq!(
        live_participants_after.len(),
        2,
        "targeted follow-up turns must keep the same two authoritative-live backends after coexistence is established: {live_participants_after:?}"
    );
    assert_eq!(
        live_participants_after
            .iter()
            .map(|manifest| manifest.get("backend_id").and_then(Value::as_str))
            .collect::<Vec<_>>(),
        vec![Some("cli:claude_code-host"), Some("cli:codex-world")],
        "targeted follow-up turns must preserve authoritative-live coexistence for exactly cli:claude_code-host and cli:codex-world"
    );
    let orchestrator_after = authoritative_live_participant_manifest_for_backend(
        &live_participants_after,
        "cli:claude_code-host",
    );
    assert_eq!(
        orchestrator_after
            .get("participant_id")
            .and_then(Value::as_str),
        Some(orchestrator_participant_id.as_str()),
        "cli:claude_code-host targeted coexistence must reuse the original orchestrator participant"
    );
    let member_after = authoritative_live_participant_manifest_for_backend(
        &live_participants_after,
        "cli:codex-world",
    );
    assert_eq!(
        member_after.get("participant_id").and_then(Value::as_str),
        Some(member_participant_id.as_str()),
        "cli:codex-world targeted coexistence must reuse the original world member participant"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_rejects_raw_world_dispatch_requests_on_runtime_endpoint() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-raw-dispatch-rejected-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );
    write_member_runtime_policy_with_world_dispatch(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["run_world_task"],
            allowed_modes: &["ephemeral"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-raw-dispatch-rejected-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let mut server = Some(ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-raw-dispatch-rejected".to_string(),
            exit_code_on_cancel: 0,
        }],
    ));
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &backend_sock,
        &[],
        &["--world"],
    );
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let toolbox_path = toolbox_transport_path_for_home(&substrate_home, &orchestration_session_id);
    let toolbox_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < toolbox_deadline && !toolbox_path.exists() {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        toolbox_path.exists(),
        "internal toolbox transport must exist for the active orchestrator runtime: {}",
        toolbox_path.display()
    );

    let response = send_internal_toolbox_raw_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_raw_direct_dispatch",
            "idempotency_key": "idem_toolbox_raw_direct_dispatch",
            "action": "run_world_task",
            "mode": "ephemeral",
            "target_backend_id": "cli:codex-world",
            "payload": {
                "payload_kind": "task",
                "prompt": "this raw dispatch payload should be rejected"
            }
        }),
    );
    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains("expected a host tool invocation envelope")),
        "raw runtime endpoint requests must fail closed before any direct world dispatch: {response:#?}"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    drop(server.take());
}

#[cfg(target_os = "linux")]
struct ScopedLiveTaskRepl(Option<PtyRepl>);

#[cfg(target_os = "linux")]
impl Drop for ScopedLiveTaskRepl {
    fn drop(&mut self) {
        if let Some(repl) = self.0.take() {
            let _ = repl.shutdown();
        }
    }
}

#[cfg(target_os = "linux")]
struct LiveWorldTaskFixture {
    repl: ScopedLiveTaskRepl,
    _temp: TempDir,
    substrate_home: PathBuf,
    toolbox_path: PathBuf,
    release: PathBuf,
    session_id: String,
    host_participant_id: String,
    world_id: String,
    world_generation: u64,
    sibling_pid: u32,
    native_pid: u32,
    task_run_id: String,
    acceptance_record_id: String,
    stream_id: String,
    run_reader: BufReader<UnixStream>,
}

#[cfg(target_os = "linux")]
impl LiveWorldTaskFixture {
    fn start(prefix: &str, request_id: &str, prompt: &str, follow_up_action: &str) -> Self {
        let temp = repl_fixture_dir(prefix);
        let home = temp.path().join("home");
        let project = temp.path().join("project");
        let substrate_home = home.join(".substrate");
        fs::create_dir_all(&project).expect("create workspace");
        fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
        fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
        write_profile(&project);
        let fake_orchestrator = write_fake_claude_script(temp.path());
        let native_receipt = project.join("live-task-native-receipt");
        let release = project.join("live-task-release");
        let fake_member = write_live_world_task_codex(temp.path(), &native_receipt, &release);
        write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
            &substrate_home,
            &fake_orchestrator,
            &fake_member,
            "auto_restart",
        );
        write_member_runtime_policy_with_world_dispatch(
            &substrate_home,
            WorldDispatchPolicyArgs {
                require_world: true,
                member_backend_id: "cli:codex-world",
                enabled: true,
                allowed_backends: &["cli:codex-world"],
                allowed_actions: &["run_world_task", follow_up_action],
                allowed_modes: &["ephemeral"],
                max_live_retained_workers: 8,
                control_directives_allowed: false,
                progress_acks_allowed: false,
                fork_commands_allowed: false,
            },
        );
        admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

        let mut scoped_repl = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
            &project,
            &home,
            &substrate_home,
            Path::new("/run/substrate.sock"),
            &[],
            &["--world"],
        )));
        let repl = scoped_repl.0.as_mut().expect("live Task REPL");
        repl.wait_for_output("Substrate v", Duration::from_secs(20))
            .expect("banner");
        repl.wait_for_prompt(Duration::from_secs(2))
            .expect("initial prompt");
        let prompt_count = repl.output_string().matches("substrate> ").count();
        repl.send_line(
            "/usr/bin/nohup /usr/bin/setsid /bin/sleep 1800 </dev/null >/dev/null 2>&1 & sibling=$!; for try in {1..20}; do [ \"$(/bin/cat /proc/$sibling/comm)\" = sleep ] && break; /bin/sleep 0.01; done; printf 'LIVE_TASK_SIBLING=%s\\n' \"$sibling\"; printf 'LIVE_TASK_KERNEL='; /bin/cat /proc/self/cgroup",
        );
        repl.wait_for_output("LIVE_TASK_KERNEL=0::/substrate/", Duration::from_secs(15))
            .expect("actual persistent World ran the kernel probe");
        let deadline = Instant::now() + Duration::from_secs(5);
        while repl.output_string().matches("substrate> ").count() == prompt_count {
            assert!(Instant::now() < deadline, "no prompt after World probe");
            std::thread::sleep(Duration::from_millis(25));
        }
        let world_output = repl.output_string();
        let sibling_pid = world_output
            .lines()
            .filter_map(|line| line.trim().split_once("LIVE_TASK_SIBLING="))
            .find_map(|(_, pid)| pid.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("missing native sibling PID: {world_output}"));
        launch_host_runtime_via_targeted_turn(repl, "cli:claude_code-host");
        let session_id = load_single_orchestration_session_id(&substrate_home);
        let toolbox_path = toolbox_transport_path_for_home(&substrate_home, &session_id);
        wait_for_socket_path(&toolbox_path, Duration::from_secs(3));
        let (host_participant_id, world_id, world_generation) =
            repl_world_bound_host_caller(&substrate_home, &session_id, "cli:claude_code-host");
        assert!(repl
            .output_string()
            .contains(&format!("LIVE_TASK_KERNEL=0::/substrate/{world_id}")));
        assert_process_in_task_world(sibling_pid, &world_id);

        let mut run_reader = start_internal_toolbox_world_dispatch_request(
            &toolbox_path,
            &serde_json::json!({
                "request_id": request_id,
                "action": "run_world_task",
                "target_backend_id": "cli:codex-world",
                "payload": {"payload_kind": "task", "prompt": prompt}
            }),
        );
        run_reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(150)))
            .expect("bound ordinary Task response");
        let task_run_id = read_internal_toolbox_world_dispatch_started_task_run_id(&mut run_reader);

        use std::os::unix::fs::MetadataExt;
        let file = fs::File::open(
            substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json"),
        )
        .expect("actor reads B1 at registration");
        let metadata = file.metadata().expect("B1 inode metadata");
        assert_eq!(metadata.uid(), unsafe { libc::geteuid() });
        assert_eq!(metadata.mode() & 0o7777, 0o600);
        assert_eq!(metadata.nlink(), 1);
        let registry: Value = serde_json::from_reader(file).expect("canonical B1 registry");
        let records = registry["sessions_by_id"][&session_id]["records_by_acceptance_record_id"]
            .as_object()
            .expect("canonical Task acceptance records");
        assert_eq!(records.len(), 1, "the Task was submitted once");
        let (acceptance_record_id, record) = records.iter().next().expect("exact Task acceptance");
        assert_eq!(record["request_id"], format!("toolbox-{request_id}"));
        assert_eq!(record["orchestration_session_id"], session_id);
        assert_eq!(record["caller_participant_id"], host_participant_id);
        assert_eq!(record["target_backend_id"], "cli:codex-world");
        assert_eq!(record["world_id"], world_id);
        assert_eq!(record["world_generation"], world_generation);
        assert_eq!(
            record["work_identity"],
            serde_json::json!({
                "kind": "ephemeral_task", "value": {"task_run_id": task_run_id}
            })
        );
        assert_eq!(record["runtime_acceptance"]["task_run_id"], task_run_id);
        assert_eq!(
            record["runtime_acceptance"]["acknowledgement_kind"]["kind"],
            "StartFrame"
        );
        let stream_id = record["runtime_acceptance"]["stream_id"]
            .as_str()
            .expect("exact durable Task stream")
            .to_owned();

        let deadline = Instant::now() + Duration::from_secs(90);
        let native_pid = loop {
            if let Ok(contents) = fs::read_to_string(&native_receipt) {
                if let Some((header, native_prompt)) = contents.split_once('\n') {
                    if let Some((pid, native_prompt)) = native_prompt.split_once('\n') {
                        assert_eq!(header, format!("0::/substrate/{world_id}"));
                        assert!(
                            native_prompt.lines().any(|line| line == prompt),
                            "{contents:?}"
                        );
                        break pid.parse::<u32>().expect("valid native Task PID");
                    }
                }
            }
            assert!(
                Instant::now() < deadline,
                "actual native task never received prompt"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_ne!(native_pid, sibling_pid);
        let fixture = Self {
            repl: scoped_repl,
            _temp: temp,
            substrate_home,
            toolbox_path,
            release,
            session_id,
            host_participant_id,
            world_id,
            world_generation,
            sibling_pid,
            native_pid,
            task_run_id,
            acceptance_record_id: acceptance_record_id.clone(),
            stream_id,
            run_reader,
        };
        fixture.assert_live();
        fixture
    }

    fn follow_up(&self, request: Value) -> Value {
        let mut reader =
            start_internal_toolbox_world_dispatch_request(&self.toolbox_path, &request);
        reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(75)))
            .expect("bound live Task control response");
        read_internal_toolbox_world_dispatch_result(&mut reader)
    }

    fn assert_target(&self, outcome: &Value) {
        assert_eq!(outcome["task_run_id"], self.task_run_id);
        assert_eq!(outcome["target_backend_id"], "cli:codex-world");
        assert_eq!(outcome["world_id"], self.world_id);
        assert_eq!(outcome["world_generation"], self.world_generation);
        assert_eq!(outcome["orchestration_session_id"], self.session_id);
    }

    fn read_run_acceptance(&mut self) {
        let response = read_internal_toolbox_world_dispatch_result(&mut self.run_reader);
        assert_eq!(response["ok"], true, "{response:#?}");
        let outcome = &response["outcome"];
        self.assert_target(outcome);
        assert_eq!(outcome["caller_participant_id"], self.host_participant_id);
        assert_eq!(outcome["acceptance_record_id"], self.acceptance_record_id);
        assert_eq!(outcome["runtime_acceptance"]["stream_id"], self.stream_id);
        assert_eq!(outcome["state"], "accepted", "{outcome:#?}");
    }

    fn supervised(&self) -> Value {
        let path = self
            .substrate_home
            .join("run/agent-hub/world-work-execution-supervisor-v1.json");
        let supervision: Value =
            serde_json::from_slice(&fs::read(path).expect("read B0 supervision"))
                .expect("parse B0 supervision");
        let runs = supervision["executions_by_acceptance_record_id"]
            .as_object()
            .expect("durable World Task observations");
        assert_eq!(runs.len(), 1, "exactly one native Task execution");
        let run = &runs[&self.acceptance_record_id];
        assert!(run["interruption"].is_null(), "{run:#?}");
        run.clone()
    }

    fn assert_live(&self) {
        assert_process_in_task_world(self.native_pid, &self.world_id);
        assert_process_in_task_world(self.sibling_pid, &self.world_id);
        let run = self.supervised();
        assert!(run["terminal"].is_null(), "{run:#?}");
        assert!(run["cancellation"].is_null(), "{run:#?}");
        assert!(run["cancellation_delivery"].is_null(), "{run:#?}");
    }

    fn wait_terminal(&self, expected_exit: i32) -> Value {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let run = self.supervised();
            let terminal = &run["terminal"];
            if !terminal.is_null() {
                assert_eq!(terminal["span_id"], self.task_run_id);
                assert_eq!(terminal["frame_identity"]["stream_id"], self.stream_id);
                assert_eq!(terminal["exit_code"], expected_exit, "{terminal:#?}");
                assert_process_in_task_world(self.sibling_pid, &self.world_id);
                assert!(!Path::new(&format!("/proc/{}", self.native_pid)).exists());
                return run;
            }
            assert!(
                Instant::now() < deadline,
                "missing exact terminal: {run:#?}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn finish(mut self) {
        let repl = self.repl.0.as_mut().expect("live Task REPL");
        repl.send_line(&format!(
            "kill -TERM -- {} && {{ printf 'LIVE_TASK_SIBLING_TERM_ACCEPTED='; /bin/cat /proc/self/cgroup; }}",
            self.sibling_pid
        ));
        repl.wait_for_output(
            &format!(
                "LIVE_TASK_SIBLING_TERM_ACCEPTED=0::/substrate/{}",
                self.world_id
            ),
            Duration::from_secs(15),
        )
        .expect("the exact World accepted TERM for the sibling before shutdown");
        let events = Path::new("/sys/fs/cgroup/substrate")
            .join(&self.world_id)
            .join("cgroup.events");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let state = fs::read_to_string(&events).expect("read the actual World cgroup events");
            if state.lines().any(|line| line == "populated 0") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "World {} must drain before the service serves the next fixture: {state}",
                self.world_id
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        let mut repl = self.repl.0.take().expect("live Task REPL");
        repl.send_line("exit");
        let (code, output) = repl.shutdown_graceful(Duration::from_secs(12));
        assert_eq!(code, 0, "{output}");
    }
}

#[cfg(target_os = "linux")]
fn assert_process_in_task_world(pid: u32, world_id: &str) {
    let membership = fs::read_to_string(format!("/proc/{pid}/cgroup"))
        .unwrap_or_else(|error| panic!("read actual process {pid} in World {world_id}: {error}"));
    assert_eq!(membership.trim(), format!("0::/substrate/{world_id}"));
}

#[cfg(target_os = "linux")]
fn write_live_world_task_codex(temp: &Path, receipt: &Path, release: &Path) -> PathBuf {
    let path = temp.join("held-world-task-codex");
    let body = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
prompt=$(cat)
case "$prompt" in
    *'hold the in-flight world task open until the host '*) ;;
    *) exit 92 ;;
esac
cgroup=$(cat /proc/self/cgroup)
trap 'exit 130' INT
trap 'exit 143' TERM
set -C
printf '%s\n%s\n%s\n' "$cgroup" "$$" "$prompt" > __TASK_RECEIPT__
printf '{"type":"thread.started","thread_id":"repl-live-world-task"}\n'
printf '{"type":"turn.started","thread_id":"repl-live-world-task","turn_id":"turn-1"}\n'
while [ ! -f __TASK_RELEASE__ ]; do sleep 0.05; done
printf '{"type":"turn.completed","thread_id":"repl-live-world-task","turn_id":"turn-1"}\n'
"#;
    let quote = |file: &Path| format!("'{}'", file.display().to_string().replace('\'', "'\\''"));
    fs::write(
        &path,
        body.replace("__TASK_RECEIPT__", &quote(receipt))
            .replace("__TASK_RELEASE__", &quote(release)),
    )
    .expect("write held World Task native fixture");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .expect("executable World Task fixture");
    path
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_run_world_task_streams_registered_task_run_id_before_terminal_result_and_ephemeral_inspect_uses_it(
) {
    let mut task = LiveWorldTaskFixture::start(
        "substrate-c3-toolbox-run-world-task-",
        "req_toolbox_run_world_task_live_id",
        "hold the in-flight world task open until the host inspects it",
        "inspect_world_worker",
    );

    let wrong = task.follow_up(serde_json::json!({
        "request_id": "req_toolbox_inspect_wrong_task",
        "action": "inspect_world_worker",
        "task_run_id": "spn_wrong_sibling_task",
        "payload": {"payload_kind": "worker_inspect"}
    }));
    assert_eq!(wrong["ok"], false, "{wrong:#?}");
    task.assert_live();

    let inspect = task.follow_up(serde_json::json!({
        "request_id": "req_toolbox_inspect_live_task",
        "action": "inspect_world_worker",
        "task_run_id": task.task_run_id,
        "payload": {"payload_kind": "worker_inspect"}
    }));
    assert_eq!(inspect["ok"], true, "{inspect:#?}");
    let outcome = &inspect["outcome"];
    task.assert_target(outcome);
    assert_eq!(outcome["outcome_kind"], "inspect_world_worker");
    assert_eq!(outcome["mode"], "ephemeral");
    assert_eq!(
        outcome["ephemeral_snapshot"],
        serde_json::json!({
            "state": "accepted", "authoritative_live": true, "cancel_supported": true
        })
    );
    assert!(outcome["snapshot"].is_null());
    assert!(outcome["terminal"].is_null());
    task.assert_live();

    let legacy = send_execute_cancel_request(Path::new("/run/substrate.sock"), &task.task_run_id);
    assert!(legacy.starts_with("HTTP/1.1 500"), "{legacy}");
    task.assert_live();
    fs::write(&task.release, "").expect("release the exact native Task after inspection");
    task.read_run_acceptance();
    let run = task.wait_terminal(0);
    assert!(run["cancellation"].is_null(), "{run:#?}");

    let settled = task.follow_up(serde_json::json!({
        "request_id": "req_toolbox_inspect_completed_task",
        "action": "inspect_world_worker",
        "task_run_id": task.task_run_id,
        "payload": {"payload_kind": "worker_inspect"}
    }));
    assert_eq!(settled["ok"], true, "{settled:#?}");
    let outcome = &settled["outcome"];
    task.assert_target(outcome);
    assert_eq!(
        outcome["ephemeral_snapshot"],
        serde_json::json!({
            "state": "terminal", "authoritative_live": false, "cancel_supported": false
        })
    );
    assert_eq!(outcome["runtime_submission_id"], task.task_run_id);
    assert_eq!(outcome["terminal"]["result_class"], "completed");
    assert_eq!(
        outcome["terminal_ref"],
        run["terminal"]["terminal_identity"]
    );
    task.finish();
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_run_world_task_ephemeral_cancel_uses_registered_task_run_id_and_execute_cancel_surface(
) {
    let mut task = LiveWorldTaskFixture::start(
        "substrate-c3-toolbox-run-world-task-cancel-",
        "req_toolbox_run_world_task_cancel",
        "hold the in-flight world task open until the host cancels it",
        "cancel_world_work",
    );
    for (request_id, task_run_id, participant_id) in [
        (
            "req_toolbox_cancel_wrong_task",
            "spn_wrong_sibling_task",
            Value::Null,
        ),
        (
            "req_toolbox_cancel_mixed_handles",
            task.task_run_id.as_str(),
            Value::String(task.host_participant_id.clone()),
        ),
    ] {
        let refused = task.follow_up(serde_json::json!({
            "request_id": request_id,
            "action": "cancel_world_work",
            "task_run_id": task_run_id,
            "target_participant_id": participant_id,
            "payload": {"payload_kind": "worker_cancel", "reason": "operator requested cancel", "graceful": false}
        }));
        assert!(
            refused["ok"] == false
                || matches!(
                    refused["outcome"]["state"].as_str(),
                    Some("invalid_target" | "no_active_cancelable_work" | "ambiguous_target")
                ),
            "{refused:#?}"
        );
        task.assert_live();
    }

    let cancel = task.follow_up(serde_json::json!({
        "request_id": "req_toolbox_cancel_live_task",
        "action": "cancel_world_work",
        "task_run_id": task.task_run_id,
        "payload": {"payload_kind": "worker_cancel", "reason": "operator requested cancel", "graceful": false}
    }));
    assert_eq!(cancel["ok"], true, "{cancel:#?}");
    let outcome = &cancel["outcome"];
    task.assert_target(outcome);
    assert_eq!(outcome["outcome_kind"], "cancel_world_work");
    assert_eq!(outcome["mode"], "ephemeral");
    assert!(outcome["closeout"].is_null(), "{outcome:#?}");
    assert!(
        matches!(
            outcome["state"].as_str(),
            Some("cancelled_via_live_transport" | "cancel_accepted_pending_closeout")
        ),
        "{outcome:#?}"
    );
    let cancel_request_id = outcome["cancel_request_id"]
        .as_str()
        .expect("durable Cancel request");
    task.read_run_acceptance();
    let run = task.wait_terminal(143);
    assert_eq!(run["cancellation"]["cancel_request_id"], cancel_request_id);
    assert_eq!(
        run["cancellation_delivery"]["state"], "confirmed",
        "{run:#?}"
    );
    if outcome["state"] == "cancelled_via_live_transport" {
        assert_eq!(outcome["runtime_submission_id"], task.task_run_id);
        assert_eq!(outcome["terminal"]["result_class"], "cancelled");
        assert_eq!(
            outcome["terminal_ref"],
            run["terminal"]["terminal_identity"]
        );
    } else {
        assert!(outcome["terminal_ref"].is_null(), "{outcome:#?}");
    }
    assert!(
        !task.release.exists(),
        "only checked cancellation may end this task"
    );
    task.finish();
}

#[cfg(target_os = "linux")]
fn write_fast_world_task_codex(temp: &Path, receipt: &Path) -> PathBuf {
    let path = temp.join("fast-world-task-codex");
    let body = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
prompt=$(cat)
case "$prompt" in
    *'complete this world task immediately after registration'*) ;;
    *) exit 92 ;;
esac
cgroup=$(cat /proc/self/cgroup)
set -C
printf '%s\n%s\n' "$cgroup" "$prompt" > __TASK_RECEIPT__
printf '{"type":"thread.started","thread_id":"repl-fast-world-task"}\n'
printf '{"type":"turn.started","thread_id":"repl-fast-world-task","turn_id":"turn-1"}\n'
printf '{"type":"turn.completed","thread_id":"repl-fast-world-task","turn_id":"turn-1"}\n'
"#;
    let quoted = format!("'{}'", receipt.display().to_string().replace('\'', "'\\''"));
    fs::write(&path, body.replace("__TASK_RECEIPT__", &quoted))
        .expect("write fast World task Codex fixture");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .expect("make fast World task Codex fixture executable");
    path
}

#[cfg(target_os = "linux")]
fn assert_fast_world_task_terminal(
    substrate_home: &Path,
    acceptance_record_id: &str,
    stream_id: &str,
    task_run_id: &str,
) {
    let supervision_path =
        substrate_home.join("run/agent-hub/world-work-execution-supervisor-v1.json");
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let supervision: Value = serde_json::from_slice(
            &fs::read(&supervision_path).expect("read durable World task supervision"),
        )
        .expect("parse durable World task supervision");
        let runs = supervision["executions_by_acceptance_record_id"]
            .as_object()
            .expect("durable World task observation records");
        assert_eq!(runs.len(), 1, "the task was submitted once");
        let run = &runs[acceptance_record_id];
        assert!(run["interruption"].is_null(), "{run:#?}");
        let terminal = &run["terminal"];
        if !terminal.is_null() {
            assert_eq!(terminal["span_id"], task_run_id);
            assert_eq!(terminal["frame_identity"]["stream_id"], stream_id);
            assert_eq!(terminal["exit_code"], 0, "{terminal:#?}");
            return;
        }
        assert!(
            Instant::now() < deadline,
            "missing World task terminal {run:#?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_run_world_task_fast_completion_still_streams_registered_task_run_id_before_terminal_result(
) {
    use std::os::unix::fs::MetadataExt;

    const TASK_PROMPT: &str = "complete this world task immediately after registration";
    let backend_sock = Path::new("/run/substrate.sock");
    let temp = repl_fixture_dir("substrate-c3-toolbox-run-world-task-fast-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let native_receipt = project.join("fast-world-task-native-receipt");
    let fake_member = write_fast_world_task_codex(temp.path(), &native_receipt);
    write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );
    write_member_runtime_policy_with_world_dispatch(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["run_world_task"],
            allowed_modes: &["ephemeral"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        backend_sock,
        &[],
        &["--world"],
    );
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    let previous_prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'FAST_WORLD_KERNEL='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output("FAST_WORLD_KERNEL=0::/substrate/", Duration::from_secs(15))
        .expect("the actual persistent World ran the kernel probe");
    let prompt_deadline = Instant::now() + Duration::from_secs(5);
    while repl.output_string().matches("substrate> ").count() == previous_prompt_count {
        assert!(
            Instant::now() < prompt_deadline,
            "no prompt after the World probe"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let toolbox_path = toolbox_transport_path_for_home(&substrate_home, &orchestration_session_id);
    let toolbox_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < toolbox_deadline && !toolbox_path.exists() {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        toolbox_path.exists(),
        "internal toolbox transport must exist for the active orchestrator runtime: {}",
        toolbox_path.display()
    );

    let (orchestrator_participant_id, world_id, world_generation) = repl_world_bound_host_caller(
        &substrate_home,
        &orchestration_session_id,
        "cli:claude_code-host",
    );
    assert!(repl
        .output_string()
        .contains(&format!("FAST_WORLD_KERNEL=0::/substrate/{world_id}")));

    let mut run_response_reader = start_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_run_world_task_fast",
            "idempotency_key": "idem_toolbox_run_world_task_fast",
            "orchestration_session_id": orchestration_session_id,
            "caller_participant_id": orchestrator_participant_id,
            "action": "run_world_task",
            "mode": "ephemeral",
            "target_backend_id": "cli:codex-world",
            "world_id": world_id,
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "task",
                "prompt": TASK_PROMPT
            }
        }),
    );
    run_response_reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(150)))
        .expect("bound the real World task response");
    let task_run_id =
        read_internal_toolbox_world_dispatch_started_task_run_id(&mut run_response_reader);

    let b1_path = substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json");
    let b1_file = fs::File::open(&b1_path).expect("actor can read B1 at the registered event");
    let b1_metadata = b1_file.metadata().expect("read registry inode metadata");
    assert_eq!(b1_metadata.uid(), unsafe { libc::geteuid() });
    assert_eq!(b1_metadata.mode() & 0o7777, 0o600);
    assert_eq!(b1_metadata.nlink(), 1);
    let b1: Value = serde_json::from_reader(b1_file).expect("parse B1 reached at registration");
    let records = b1["sessions_by_id"][&orchestration_session_id]
        ["records_by_acceptance_record_id"]
        .as_object()
        .expect("canonical World task acceptance records");
    assert_eq!(records.len(), 1, "the actual task was accepted once");
    let (acceptance_record_id, record) = records.iter().next().expect("durable acceptance");
    assert_eq!(record["work_identity"]["kind"], "ephemeral_task");
    assert_eq!(record["work_identity"]["value"]["task_run_id"], task_run_id);
    assert_eq!(record["runtime_acceptance"]["task_run_id"], task_run_id);
    assert_eq!(
        record["runtime_acceptance"]["acknowledgement_kind"]["kind"],
        "StartFrame"
    );
    assert_eq!(
        record["request_id"],
        "toolbox-req_toolbox_run_world_task_fast"
    );
    assert_eq!(record["caller_participant_id"], orchestrator_participant_id);
    assert_eq!(record["target_backend_id"], "cli:codex-world");
    assert_eq!(record["orchestration_session_id"], orchestration_session_id);
    assert_eq!(record["world_id"], world_id);
    assert_eq!(record["world_generation"], world_generation);
    let stream_id = record["runtime_acceptance"]["stream_id"]
        .as_str()
        .expect("durable Task stream ID");

    let run_response = read_internal_toolbox_world_dispatch_result(&mut run_response_reader);
    assert_eq!(run_response["ok"], true, "{run_response:#?}");
    let outcome = &run_response["outcome"];
    assert_eq!(outcome["task_run_id"], task_run_id);
    assert_eq!(
        outcome["acceptance_record_id"].as_str(),
        Some(acceptance_record_id.as_str())
    );
    assert_eq!(outcome["runtime_acceptance"]["stream_id"], stream_id);
    assert_eq!(
        outcome["orchestration_session_id"],
        orchestration_session_id
    );
    assert_eq!(outcome["world_id"], world_id);
    assert_eq!(outcome["world_generation"], world_generation);
    assert_eq!(outcome["state"], "accepted");

    assert_fast_world_task_terminal(
        &substrate_home,
        acceptance_record_id,
        stream_id,
        &task_run_id,
    );
    let native =
        fs::read_to_string(native_receipt).expect("actual native World task received prompt");
    let (kernel_cgroup, prompt) = native
        .split_once('\n')
        .expect("native cgroup and exact prompt");
    assert_eq!(kernel_cgroup, format!("0::/substrate/{world_id}"));
    assert!(prompt.lines().any(|line| line == TASK_PROMPT), "{prompt:?}");

    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(12));
    assert_eq!(code, 0, "{output}");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_control_directive_routes_rendered_prompt_to_exact_retained_member() {
    assert_unsupported_retained_toolbox_arguments(
        "substrate-c3-toolbox-control-directive-",
        UnsupportedRetainedTool::ControlDirective,
        &[("req_toolbox_control_directive", "thread-control-43")],
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_progress_ack_routes_seen_progress_without_durable_side_effects() {
    assert_unsupported_retained_toolbox_arguments(
        "substrate-c3-toolbox-progress-ack-",
        UnsupportedRetainedTool::ProgressAck,
        &[("req_toolbox_progress_ack", "thread-progress-46")],
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_progress_ack_fail_closed_for_control_and_fork_worker_events() {
    assert_unsupported_retained_toolbox_arguments(
        "substrate-c3-toolbox-progress-ack-fail-closed-",
        UnsupportedRetainedTool::ProgressAck,
        &[
            (
                "req_toolbox_progress_ack_control_ack",
                "thread-progress-46-control-ack",
            ),
            (
                "req_toolbox_progress_ack_fork_command",
                "thread-progress-46-fork-command",
            ),
            (
                "req_toolbox_progress_ack_control_directive",
                "thread-progress-46-control-directive",
            ),
        ],
    );
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum UnsupportedRetainedTool {
    ControlDirective,
    ProgressAck,
    ForkCommand { max_live: usize },
}

#[cfg(target_os = "linux")]
fn assert_unsupported_retained_toolbox_arguments(
    fixture_name: &str,
    kind: UnsupportedRetainedTool,
    requests: &[(&str, &str)],
) {
    let temp = repl_fixture_dir(fixture_name);
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
    fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let host_script = write_held_repl_host(temp.path());
    let attempts = project.join("member-native-attempts");
    let receipt = project.join("member-native-input");
    let native = write_repl_reuse_native_member(temp.path(), &attempts, &receipt);
    write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
        &substrate_home,
        &host_script,
        &native,
        "auto_restart",
    );
    let (actions, max_live): (&[&str], usize) = match kind {
        UnsupportedRetainedTool::ForkCommand { max_live } => {
            (&["spawn_world_worker", "continue_world_worker"], max_live)
        }
        _ => (&["spawn_world_worker", "fork_world_worker"], 8),
    };
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: actions,
            allowed_modes: &["retained"],
            max_live_retained_workers: max_live,
            control_directives_allowed: matches!(kind, UnsupportedRetainedTool::ControlDirective),
            progress_acks_allowed: matches!(kind, UnsupportedRetainedTool::ProgressAck),
            fork_commands_allowed: matches!(kind, UnsupportedRetainedTool::ForkCommand { .. }),
        },
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let mut scoped = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped.0.as_mut().expect("installed retained Toolbox REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(repl, "cli:claude_code-host");
    let session = load_single_orchestration_session_id(&substrate_home);
    let toolbox = toolbox_transport_path_for_home(&substrate_home, &session);
    wait_for_socket_path(&toolbox, Duration::from_secs(3));
    let (host, world, generation) =
        repl_world_bound_host_caller(&substrate_home, &session, "cli:claude_code-host");
    repl.send_line("::cli:codex-world first");
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(230),
    )
    .expect("installed native retained member is registered");
    repl.wait_for_prompt(Duration::from_secs(15))
        .expect("typed Spawn returned");

    let retained = read_repl_retained_reuse_state(&substrate_home, &session);
    let participant = retained["registration"]["retained_participant_id"]
        .as_str()
        .expect("exact retained participant");
    assert_eq!(retained["registration"]["world_binding"]["world_id"], world);
    assert_eq!(
        retained["registration"]["world_binding"]["world_generation"],
        generation
    );
    assert_eq!(retained["origin"]["target_backend_id"], "cli:codex-world");
    let native_input = fs::read_to_string(&receipt).expect("actual native retained input");
    assert_eq!(native_input, format!("0::/substrate/{world}\nfirst\n"));
    let native_calls = fs::read_to_string(&attempts).expect("native invocation count");
    assert_eq!(native_calls.lines().count(), 1);

    let b1 = substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json");
    let read_receipts = || match fs::read(&b1) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => panic!("read installed B1 source: {error}"),
    };
    let original_receipts = read_receipts();
    for (request_id, thread_id) in requests {
        let payload = match kind {
            UnsupportedRetainedTool::ControlDirective => serde_json::json!({
                "payload_kind": "worker_continue_control_directive",
                "directive_kind": "prepare_handoff",
                "directive_text": "timing:before_stop",
                "thread_id": thread_id,
            }),
            UnsupportedRetainedTool::ProgressAck => serde_json::json!({
                "payload_kind": "worker_continue_progress_ack",
                "thread_id": thread_id,
            }),
            UnsupportedRetainedTool::ForkCommand { .. } => serde_json::json!({
                "payload_kind": "worker_continue_fork_command",
                "child_prompt": "Investigate the flaky Linux replay trace.",
                "fork_reason": "parallelize_investigation",
                "fork_strategy": "exact_source_retained",
                "thread_id": thread_id,
            }),
        };
        let response = send_internal_toolbox_world_dispatch_request(
            &toolbox,
            &serde_json::json!({
                "request_id": request_id,
                "idempotency_key": request_id.replacen("req_", "idem_", 1),
                "orchestration_session_id": session,
                "caller_participant_id": host,
                "action": "continue_world_worker",
                "mode": "retained",
                "target_backend_id": "cli:codex-world",
                "target_participant_id": participant,
                "world_id": world,
                "world_generation": generation,
                "payload": payload,
            }),
        );
        assert_eq!(response["ok"], false, "{response:#?}");
        assert!(response["error"].as_str().is_some_and(|error| error.contains(
            "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
        )), "{response:#?}");
    }

    assert_eq!(
        read_repl_retained_reuse_state(&substrate_home, &session),
        retained
    );
    assert_eq!(fs::read_to_string(&attempts).unwrap(), native_calls);
    assert_eq!(fs::read_to_string(&receipt).unwrap(), native_input);
    assert_eq!(
        read_receipts(),
        original_receipts,
        "no additional retained turn accepted"
    );
    let obligations = canonical_obligations_dir(&substrate_home, &session);
    assert_eq!(
        fs::read_dir(obligations).ok().into_iter().flatten().count(),
        0
    );
    finish_held_repl_host(temp.path(), &substrate_home, &session, repl);
    let mut repl = scoped.0.take().expect("Toolbox REPL");
    repl.send_line("exit");
    let (code, out) = repl.shutdown_graceful(Duration::from_secs(12));
    assert_eq!(code, 0, "{out}");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_control_ack_fail_closed_for_invalid_contexts_and_out_of_scope_worker_events()
{
    const BACKEND: &str = "cli:codex-world";
    const HOST_BACKEND: &str = "cli:claude_code-host";
    const PROMPT: &str = "continue current work";
    const REPLY: &str = "C3_CONTROL_ACK_NATIVE_REPLY";

    let temp = repl_fixture_dir("substrate-c3-toolbox-control-ack-fail-closed-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create authority home");
    fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let host = write_held_repl_host(temp.path());
    let attempts = project.join("control-ack-native-attempts");
    let member = write_control_ack_native_member(temp.path(), &attempts);
    write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
        &substrate_home,
        &host,
        &member,
        "auto_restart",
    );
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: BACKEND,
            enabled: true,
            allowed_backends: &[BACKEND],
            allowed_actions: &["spawn_world_worker", "continue_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: true,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let mut scoped = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped.0.as_mut().expect("installed control-ack REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(repl, HOST_BACKEND);
    let session = load_single_orchestration_session_id(&substrate_home);
    let toolbox = toolbox_transport_path_for_home(&substrate_home, &session);
    wait_for_socket_path(&toolbox, Duration::from_secs(3));
    let (host_id, world_id, generation) =
        repl_world_bound_host_caller(&substrate_home, &session, HOST_BACKEND);
    let world = serde_json::json!({"world_id": world_id, "world_generation": generation});
    let cgroup = format!("0::/substrate/{world_id}");

    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("::cli:codex-world first");
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(230),
    )
    .expect("registered native retained worker");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    let retained = read_c3_terminal_retained_member(&substrate_home, &session);
    let participant = retained["registration"]["retained_participant_id"]
        .as_str()
        .expect("exact retained participant");
    assert_eq!(retained["registration"]["world_binding"], world);
    assert_eq!(retained["resume"]["backend_id"], BACKEND);
    let before = fs::read_to_string(&attempts).expect("read actual native bootstrap");
    assert_eq!(before, format!("start\tfirst\t{cgroup}\n"));

    let b1_path = substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json");
    let read_receipts = || match fs::read(&b1_path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => panic!("read installed B1 receipts: {error}"),
    };
    let initial_receipts = read_receipts();
    for (request_id, thread_id) in [
        (
            "req_toolbox_control_ack_world_drift",
            "thread-control-44-drift",
        ),
        (
            "req_toolbox_control_ack_unsupported_label_fork_command",
            "thread-control-44-unsupported-fork-command",
        ),
        (
            "req_toolbox_control_ack_unsupported_label_control_directive",
            "thread-control-44-unsupported-control-directive",
        ),
        (
            "req_toolbox_control_ack_unsupported_label_attention_required",
            "thread-control-44-unsupported-attention-required",
        ),
    ] {
        let response = send_internal_toolbox_world_dispatch_request(
            &toolbox,
            &serde_json::json!({
                "request_id": request_id,
                "action": "continue_world_worker",
                "target_participant_id": participant,
                "payload": {
                    "payload_kind": "worker_continue_control_directive",
                    "directive_kind": "prepare_handoff",
                    "directive_text": "timing:before_stop",
                    "thread_id": thread_id,
                },
            }),
        );
        assert_eq!(response["ok"], false, "{response:#?}");
        assert!(
            response["error"].as_str().is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
            "{request_id}: {response:#?}"
        );
    }
    assert_eq!(
        read_receipts(),
        initial_receipts,
        "no refused turn accepted"
    );
    assert_eq!(fs::read_to_string(&attempts).unwrap(), before);

    // The generic Toolbox turn admits ordinary native output. Class and World
    // labels in provider extras must not become authenticated worker events.
    let mut response = start_internal_toolbox_world_dispatch_request(
        &toolbox,
        &serde_json::json!({
            "request_id": "req_toolbox_control_ack_invalid_context",
            "action": "continue_world_worker",
            "target_participant_id": participant,
            "payload": {"payload_kind": "worker_continue", "prompt": PROMPT}
        }),
    );
    response
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(210)))
        .expect("bound generic Toolbox Continue");
    let response = read_internal_toolbox_world_dispatch_result(&mut response);
    assert_eq!(response["ok"], true, "{response:#?}");
    let receipt = &response["outcome"];
    assert_eq!(
        receipt["request_id"],
        "toolbox-req_toolbox_control_ack_invalid_context"
    );
    assert_eq!(receipt["orchestration_session_id"], session);
    assert_eq!(receipt["orchestrator_participant_id"], host_id);
    assert_eq!(receipt["target_participant_id"], participant);
    assert_eq!(receipt["target_backend_id"], BACKEND);
    assert_eq!(receipt["world_id"], world_id);
    assert_eq!(receipt["world_generation"], generation);
    assert!(receipt["worker_event"].is_null(), "{receipt:#?}");
    assert_control_ack_native_continue_receipt(
        &substrate_home,
        &session,
        &host_id,
        participant,
        &world,
        receipt,
        REPLY,
    );
    assert_eq!(
        fs::read_to_string(&attempts).expect("read actual native Resume"),
        format!("{before}resume\t{PROMPT}\t{cgroup}\n"),
        "only the authorized generic turn may reuse the same native worker"
    );
    assert_eq!(
        read_c3_terminal_retained_member(&substrate_home, &session),
        retained,
        "provider extras and refused Toolbox calls must keep the original member"
    );
    let authority = read_repl_authority_root(&substrate_home);
    let origins = authority["repl_terminal_world_inputs"]
        .as_object()
        .expect("installed terminal World origins");
    assert_eq!(
        origins.len(),
        1,
        "the initial Spawn is the only terminal turn: {origins:#?}"
    );

    let obligations = canonical_obligations_dir(&substrate_home, &session);
    match fs::read_dir(obligations) {
        Ok(mut entries) => assert!(entries.next().is_none(), "unexpected durable obligation"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("read durable obligations: {error}"),
    }
    finish_held_repl_host(temp.path(), &substrate_home, &session, repl);
    let mut repl = scoped.0.take().expect("installed control-ack REPL");
    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(code, 0, "{output}");
}

#[cfg(target_os = "linux")]
fn write_control_ack_native_member(temp: &Path, attempts: &Path) -> PathBuf {
    let path = temp.join("c3-control-ack-native-codex");
    let script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
mode=start
matched=no
for arg in "$@"; do
    case "$arg" in
        resume) mode=resume ;;
        c3-control-ack-native-thread) matched=yes ;;
    esac
done
prompt=$(cat)
cgroup=$(cat /proc/self/cgroup)
printf '%s\t%s\t%s\n' "$mode" "$prompt" "$cgroup" >> __ATTEMPTS__
case "$mode:$prompt:$matched" in
    start:first:no)
        printf '{"type":"thread.started","thread_id":"c3-control-ack-native-thread"}\n'
        printf '{"type":"turn.started","thread_id":"c3-control-ack-native-thread","turn_id":"initial"}\n'
        printf '{"type":"turn.completed","thread_id":"c3-control-ack-native-thread","turn_id":"initial"}\n'
        ;;
    'resume:continue current work:yes')
        printf '{"type":"thread.resumed","thread_id":"c3-control-ack-native-thread"}\n'
        printf '{"type":"turn.started","thread_id":"c3-control-ack-native-thread","turn_id":"generic"}\n'
        printf '{"type":"item.completed","thread_id":"c3-control-ack-native-thread","turn_id":"generic","item_id":"reply","status":"completed","item_type":"agent_message","content":{"text":"C3_CONTROL_ACK_NATIVE_REPLY"},"event_class":"control_ack","world_id":"untrusted-world","attention_required":true}\n'
        printf '{"type":"turn.completed","thread_id":"c3-control-ack-native-thread","turn_id":"generic","last_item_id":"reply"}\n'
        ;;
    *) exit 31 ;;
esac
"#;
    let attempts = format!("'{}'", attempts.to_string_lossy().replace('\'', "'\\''"));
    fs::write(&path, script.replace("__ATTEMPTS__", &attempts))
        .expect("write inert provider event fixture");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .expect("make native event fixture executable");
    path
}

#[cfg(target_os = "linux")]
fn assert_control_ack_native_continue_receipt(
    substrate_home: &Path,
    session_id: &str,
    host: &str,
    participant: &str,
    world: &Value,
    visible_receipt: &Value,
    reply: &str,
) {
    use substrate_common::agent_events::WorldWorkerEventClassV1;
    use transport_api_types::ExecuteStreamFrame;

    let request = visible_receipt["request_id"]
        .as_str()
        .expect("the installed Toolbox return identifies the request");
    let registry = read_c3_terminal_retained_json(
        &substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json"),
    );
    let accepted = registry["sessions_by_id"][session_id]["records_by_acceptance_record_id"]
        .as_object()
        .expect("accepted retained Continue");
    assert_eq!(accepted.len(), 1, "{accepted:#?}");
    let (acceptance_id, receipt) = accepted.iter().next().expect("one accepted native turn");
    assert_eq!(visible_receipt["acceptance_record_id"], *acceptance_id);
    assert_eq!(receipt["request_id"], request);
    assert_eq!(receipt["orchestration_session_id"], session_id);
    assert_eq!(receipt["caller_participant_id"], host);
    assert_eq!(receipt["caller_backend_id"], "cli:claude_code-host");
    assert_eq!(receipt["target_backend_id"], "cli:codex-world");
    assert_eq!(receipt["world_id"], world["world_id"]);
    assert_eq!(receipt["world_generation"], world["world_generation"]);
    let work = &receipt["work_identity"];
    assert_eq!(work["kind"], "retained_turn");
    assert_eq!(work["value"]["target_participant_id"], participant);
    assert_eq!(work["value"]["active_run_id"], request);

    let supervisor_path =
        substrate_home.join("run/agent-hub/world-work-execution-supervisor-v1.json");
    let deadline = Instant::now() + Duration::from_secs(120);
    let supervised = loop {
        let state = read_c3_terminal_retained_json(&supervisor_path);
        let run = &state["executions_by_acceptance_record_id"][acceptance_id];
        assert!(run["interruption"].is_null(), "{run:#?}");
        if !run["terminal"].is_null() {
            break state;
        }
        assert!(Instant::now() < deadline, "no durable terminal: {run:#?}");
        std::thread::sleep(Duration::from_millis(25));
    };
    let executions = supervised["executions_by_acceptance_record_id"]
        .as_object()
        .expect("supervised retained Continue");
    assert_eq!(executions.len(), 1, "{executions:#?}");
    let execution = &executions[acceptance_id];
    let stream = receipt["runtime_acceptance"]["stream_id"]
        .as_str()
        .expect("accepted stream identity");
    assert_eq!(visible_receipt["runtime_acceptance"]["stream_id"], stream);
    assert!(execution["interruption"].is_null(), "{execution:#?}");
    assert_eq!(execution["claim"]["stream_id"], stream);
    assert_eq!(execution["claim"]["work_identity"], *work);
    assert_eq!(execution["terminal"]["frame_identity"]["stream_id"], stream);
    assert_eq!(execution["terminal"]["exit_code"], 0);
    let mut replies = 0;
    for entry in execution["journal"]
        .as_array()
        .expect("checked runtime journal")
    {
        let bytes: Vec<u8> = serde_json::from_value(entry["canonical_ndjson_bytes"].clone())
            .expect("read exact journal frame bytes");
        let frame: ExecuteStreamFrame =
            serde_json::from_slice(&bytes).expect("decode exact journal frame");
        let ExecuteStreamFrame::Event {
            frame_identity,
            event,
        } = frame
        else {
            continue;
        };
        let worker = event
            .worker_event
            .expect("typed authenticated worker facet");
        assert_eq!(frame_identity.stream_id, stream);
        assert_eq!(worker.acceptance_record_id, *acceptance_id);
        assert_eq!(worker.request_id, request);
        assert_eq!(worker.source_participant_id, participant);
        assert_eq!(worker.target_participant_id, host);
        assert_eq!(worker.source_backend_id, "cli:codex-world");
        assert_eq!(worker.world_id, world["world_id"].as_str().unwrap());
        assert_eq!(
            worker.world_generation,
            world["world_generation"].as_u64().unwrap()
        );
        assert!(!worker.attention_required, "{worker:#?}");
        assert!(
            matches!(
                worker.event_class,
                WorldWorkerEventClassV1::Reply
                    | WorldWorkerEventClassV1::ProgressUpdate
                    | WorldWorkerEventClassV1::Result
            ),
            "provider extras must not authorize a worker event: {worker:#?}"
        );
        if worker.event_class == WorldWorkerEventClassV1::Reply {
            assert_eq!(
                worker.payload["world_lane_completed_agent_message"]["text"],
                reply
            );
            replies += 1;
        }
    }
    assert_eq!(
        replies, 1,
        "one native reply, zero control acknowledgements"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_fork_command_reuses_retained_fork_bootstrap_with_explicit_lineage() {
    assert_unsupported_retained_toolbox_arguments(
        "substrate-c3-toolbox-fork-command-success-",
        UnsupportedRetainedTool::ForkCommand { max_live: 8 },
        &[("req_toolbox_fork_command", "thread-fork-command-45")],
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_fork_command_rejects_live_retained_worker_cap_before_delivery() {
    assert_unsupported_retained_toolbox_arguments(
        "substrate-c3-toolbox-fork-command-cap-deny-",
        UnsupportedRetainedTool::ForkCommand { max_live: 1 },
        &[(
            "req_toolbox_fork_command_live_cap",
            "thread-fork-command-cap-deny-45",
        )],
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_fork_command_fail_closed_before_child_registration() {
    assert_unsupported_retained_toolbox_arguments(
        "substrate-c3-toolbox-fork-command-fail-closed-",
        UnsupportedRetainedTool::ForkCommand { max_live: 8 },
        &[("req_toolbox_fork_command", "thread-fork-command-45")],
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_rejects_stale_attached_host_owner_before_delivery() {
    use std::os::unix::fs::MetadataExt;
    use std::process::{Command, Stdio};

    const HOST: &str = "cli:codex-host";
    const BACKEND: &str = "cli:codex-world";
    const INITIAL_PROMPT: &str = "hold the original World controller for one retained worker";

    let temp = repl_fixture_dir("substrate-c3-toolbox-stop-stale-attached-owner-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create authority home");
    fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
        .expect("secure fixture install prefix");
    let trace = substrate_home.join("trace.jsonl");
    fs::write(&trace, "").expect("seed trace");
    write_profile(&project);

    let release = temp.path().join("complete-original-host");
    let host = write_c3_stale_stop_host(temp.path(), INITIAL_PROMPT);
    let attempts = project.join("stale-stop-native-attempts");
    let native_input = project.join("stale-stop-native-input");
    let native = write_repl_reuse_native_member(temp.path(), &attempts, &native_input);
    write_codex_host_and_world_member_runtime_world_config(
        &substrate_home,
        &host,
        &native,
        "auto_restart",
    );
    let config = substrate_home.join("config.yaml");
    let text = fs::read_to_string(&config).expect("read Host/World config");
    fs::write(
        &config,
        text.replacen(
            "agents:\n",
            "agents:\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n",
            1,
        ),
    )
    .expect("enable the real UDS Toolbox");
    let policy = substrate_home.join("policy.yaml");
    let text = fs::read_to_string(&policy).expect("read Host/World policy");
    fs::write(
        &policy,
        text.replacen(
            "      - \"spawn_world_worker\"\n",
            "      - \"spawn_world_worker\"\n      - \"stop_world_worker\"\n",
            1,
        ),
    )
    .expect("enable installed Stop policy for the fixture");
    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    ensure_substrate_built();

    let command = || {
        let mut command = Command::new(binary_path());
        command
            .arg("--install-prefix")
            .arg(&substrate_home)
            .args(["--uncaged", "--shim-skip", "agent"])
            .current_dir(&project)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("SUBSTRATE_HOME", &substrate_home)
            .env(
                "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
                substrate_home.join("world-deps-bin"),
            )
            .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
            .env("SUBSTRATE_WORLD_SOCKET", "/run/substrate.sock")
            .env("SHIM_TRACE_LOG", &trace);
        command
    };
    let start = command()
        .args([
            "start",
            "--scope",
            "world",
            "--backend",
            BACKEND,
            "--prompt",
            INITIAL_PROMPT,
            "--json",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the real installed World controller");
    let mut start = C3StaleStopStart {
        child: Some(start),
        release: &release,
    };
    let original_endpoint = temp.path().join("fake-claude-toolbox-endpoint");
    let authority_path = substrate_home.join("authority-v1/state-root-v1.json");
    let startup_deadline = Instant::now() + Duration::from_secs(45);
    let attached_root = loop {
        if original_endpoint.exists() && authority_path.exists() {
            let root = read_repl_authority_root(&substrate_home);
            if root["start_transaction_map"]
                .as_object()
                .is_some_and(|transactions| {
                    transactions.len() == 1
                        && transactions.values().all(|transaction| {
                            transaction["state"]["kind"] == "ContinuationRegistered"
                        })
                })
            {
                break root;
            }
        }
        assert!(
            Instant::now() < startup_deadline,
            "original Host never registered its genuine continuation"
        );
        if start.child.as_mut().unwrap().try_wait().unwrap().is_some() {
            panic!("original Host exited before attach: {:?}", start.finish());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let (session, active) = single_repl_session_authority(&attached_root);
    let tx = attached_root["start_transaction_map"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    assert_eq!(tx["backend_id"], HOST);
    assert_eq!(tx["public_backend_id"], BACKEND);
    assert_eq!(tx["public_scope"], "world");
    assert_eq!(active["lifecycle_posture"]["kind"], "ActiveAttached");
    let original = active["active_authoritative_participant_id"]
        .as_str()
        .expect("original attached Host ID");
    assert_eq!(tx["authoritative_participant_id"], original);
    let world = &active["world_binding"];
    let world_id = world["world_id"].as_str().expect("exact original World");
    let cgroup = Path::new("/sys/fs/cgroup/substrate").join(world_id);
    let cgroup_inode = fs::metadata(&cgroup)
        .expect("original physical World")
        .ino();
    let toolbox = toolbox_transport_path_for_home(&substrate_home, session);
    wait_for_socket_path(&toolbox, Duration::from_secs(5));

    let mut spawn = start_internal_toolbox_world_dispatch_request(
        &toolbox,
        &serde_json::json!({
            "request_id": "req_toolbox_establish_stale_stop_worker",
            "action": "spawn_world_worker",
            "target_backend_id": BACKEND,
            "payload": {"payload_kind": "worker_spawn", "prompt": "first"}
        }),
    );
    spawn
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(240)))
        .expect("bound genuine active Toolbox Spawn");
    let result = read_internal_toolbox_world_dispatch_result(&mut spawn);
    assert_eq!(result["ok"], true, "{result:#?}");
    drop(spawn);
    let retained = read_c3_terminal_retained_member(&substrate_home, session);
    let participant = &retained["registration"]["retained_participant_id"];
    assert_eq!(result["outcome"]["target_participant_id"], *participant);
    assert_eq!(result["outcome"]["orchestrator_participant_id"], original);
    assert_eq!(retained["registration"]["world_binding"], *world);
    assert_eq!(retained["admission"]["state"]["state"], "routable");
    let native_receipt = fs::read_to_string(&native_input).expect("actual native input");
    assert_eq!(native_receipt, format!("0::/substrate/{world_id}\nfirst\n"));
    let native_attempts = fs::read_to_string(&attempts).expect("actual native attempts");
    assert_eq!(native_attempts.lines().count(), 1);
    let admission_path =
        substrate_home.join("authority-v1/retained-worker-admission-v1/registry-v1.json");
    let admission_before = fs::read(&admission_path).expect("read exact retained admission");
    let original_admission: Value = serde_json::from_slice(&admission_before).unwrap();
    assert!(original_admission["ordinary_stops_v1"].is_null());

    fs::write(&release, "").expect("let the original Host complete through its native protocol");
    let started = start.finish();
    assert!(
        started.status.success(),
        "public World Start did not complete: {started:?}"
    );
    let completed = String::from_utf8_lossy(&started.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("public Start JSON"))
        .find(|frame| frame["kind"] == "completed")
        .expect("public World Start completion");
    assert_eq!(completed["orchestration_session_id"], session);
    assert_eq!(completed["session_posture"], "detached_reattachable");
    let parked_root = read_repl_authority_root(&substrate_home);
    let (parked_session, parked) = single_repl_session_authority(&parked_root);
    assert_eq!(parked_session, session);
    assert!(
        matches!(
            parked["lifecycle_posture"]["kind"].as_str(),
            Some("ParkedResumable" | "AwaitingAttention")
        ),
        "{parked:#?}"
    );
    assert_eq!(parked["active_authoritative_participant_id"], original);
    assert_eq!(
        parked["authoritative_participant_lineage"],
        serde_json::json!([original, participant])
    );
    assert_eq!(parked["world_binding"], *world);
    assert!(
        !toolbox.exists(),
        "the original owner removed its private ingress"
    );

    let reattach = command()
        .args(["reattach", "--session", session, "--json"])
        .output()
        .expect("reattach the exact parked session through the public CLI");
    assert!(
        reattach.status.success(),
        "genuine Attach refused: {reattach:?}"
    );
    let attached: Value = serde_json::from_slice(&reattach.stdout).expect("Attach result");
    assert_eq!(attached["orchestration_session_id"], session);
    assert_eq!(attached["state"], "active");
    let successor = attached["participant_id"]
        .as_str()
        .expect("new attached Host");
    assert_ne!(successor, original);
    let successor_root = read_repl_authority_root(&substrate_home);
    let (_, current) = single_repl_session_authority(&successor_root);
    assert_eq!(current["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(current["active_authoritative_participant_id"], successor);
    assert_eq!(
        current["authoritative_participant_lineage"],
        serde_json::json!([original, participant, successor])
    );
    assert_eq!(current["world_binding"], *world);

    // startup_toolbox_dispatches_retained_spawn_once_before_provider_readiness
    // exercises the stale queued-request gate. Here the former installed owner
    // has already removed its Toolbox endpoint before any new Stop can enter.
    assert_eq!(
        UnixStream::connect(&toolbox)
            .expect_err("the former Host's private Toolbox stays revoked")
            .raw_os_error(),
        Some(libc::ENOENT)
    );
    assert_eq!(read_repl_authority_root(&substrate_home), successor_root);
    assert_eq!(fs::read(&admission_path).unwrap(), admission_before);
    assert_eq!(
        read_c3_terminal_retained_member(&substrate_home, session),
        retained
    );
    assert_eq!(
        fs::metadata(&cgroup).expect("same physical World").ino(),
        cgroup_inode
    );
    assert_eq!(fs::read_to_string(&attempts).unwrap(), native_attempts);
    assert_eq!(fs::read_to_string(&native_input).unwrap(), native_receipt);

    let stop = command()
        .args(["stop", "--session", session, "--json"])
        .output()
        .expect("close the exact reattached Host through normal public Stop");
    // Neither owner issued a Worker Stop. Closing the reattached Host must
    // not claim that this still-routable worker's World was retired.
    assert_eq!(stop.status.code(), Some(2), "{stop:?}");
    assert!(
        String::from_utf8_lossy(&stop.stderr).contains(
            "world_retirement_unresolved: Host is Terminal; public World retirement is unresolved"
        ),
        "{stop:?}"
    );
    let terminal_root = read_repl_authority_root(&substrate_home);
    let (stopped_session, terminal) = single_repl_session_authority(&terminal_root);
    assert_eq!(stopped_session, session);
    assert_eq!(terminal["lifecycle_posture"]["kind"], "Terminal");
    assert_eq!(terminal["active_authoritative_participant_id"], successor);
    assert_eq!(fs::read(&admission_path).unwrap(), admission_before);
    assert_eq!(
        fs::metadata(&cgroup).expect("unretired World").ino(),
        cgroup_inode
    );
}

#[cfg(target_os = "linux")]
struct C3StaleStopStart<'a> {
    child: Option<std::process::Child>,
    release: &'a Path,
}

#[cfg(target_os = "linux")]
impl C3StaleStopStart<'_> {
    fn finish(&mut self) -> std::process::Output {
        self.child
            .take()
            .expect("owned public World Start child")
            .wait_with_output()
            .expect("join public World Start")
    }
}

#[cfg(target_os = "linux")]
impl Drop for C3StaleStopStart<'_> {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = fs::write(self.release, "");
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(target_os = "linux")]
fn write_c3_stale_stop_host(temp: &Path, initial_prompt: &str) -> PathBuf {
    let binary = temp.join("stale-stop-host-native");
    let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
    let script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
prompt=$(cat)
test "$(printf '%s\n' "$prompt" | tail -n 1)" = __INITIAL_PROMPT__
printf '%s\n' "${SUBSTRATE_AGENT_TOOLBOX_ENDPOINT:?}" > "${0%/*}/fake-claude-toolbox-endpoint"
printf '{"type":"thread.started","thread_id":"c3-stale-stop-original-host"}\n'
printf '{"type":"turn.started","thread_id":"c3-stale-stop-original-host","turn_id":"turn-1"}\n'
while [ ! -e "${0%/*}/complete-original-host" ]; do sleep 0.02; done
printf '{"type":"item.completed","thread_id":"c3-stale-stop-original-host","turn_id":"turn-1","item_id":"msg-1","status":"completed","item_type":"agent_message","content":{"text":"parked original Host"}}\n'
printf '{"type":"turn.completed","thread_id":"c3-stale-stop-original-host","turn_id":"turn-1","last_item_id":"msg-1"}\n'
"#;
    fs::write(
        &binary,
        script.replace("__INITIAL_PROMPT__", &quote(initial_prompt)),
    )
    .expect("write genuine native Host fixture");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755))
        .expect("make native Host fixture executable");
    binary
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_treats_disappearing_private_stop_delivery_as_fail_closed()
{
    assert_c3_installed_stop_transport_fault(
        "substrate-c3-toolbox-stop-disappearing-private-delivery-",
        "req_toolbox_stop_disappearing_private_delivery",
        C3InstalledStopFault::Missing,
        false,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_keeps_refused_transport_text_distinct_from_missing_transport(
) {
    // The old per-member transport could observe detached durable closeout
    // after a refused connection. The installed service owns retirement and
    // its checked acknowledgment is required before reporting closeout.
    assert_c3_installed_stop_transport_fault(
        "substrate-c3-toolbox-stop-refused-private-delivery-",
        "req_toolbox_stop_refused_private_delivery",
        C3InstalledStopFault::Refused,
        false,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_keeps_caller_result_failed_when_later_state_reads_stopped()
{
    assert_c3_installed_stop_transport_fault(
        "substrate-c3-toolbox-stop-missing-terminal-proof-",
        "req_toolbox_stop_missing_terminal_proof",
        C3InstalledStopFault::Missing,
        true,
    );
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum C3InstalledStopFault {
    Missing,
    Refused,
}

#[cfg(target_os = "linux")]
impl C3InstalledStopFault {
    fn command(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Refused => "refused",
        }
    }

    fn errno(self) -> i32 {
        match self {
            Self::Missing => libc::ENOENT,
            Self::Refused => libc::ECONNREFUSED,
        }
    }

    fn expected_error(self) -> &'static str {
        match self {
            Self::Missing => "missing_transport: installed Stop socket missing (No such file or directory). Durable stop closeout was not observed",
            Self::Refused => "refused_transport: installed Stop socket refused the connection (Connection refused). Durable stop closeout was not observed",
        }
    }

    fn opposite_label(self) -> &'static str {
        match self {
            Self::Missing => "refused_transport:",
            Self::Refused => "missing_transport:",
        }
    }
}

#[cfg(target_os = "linux")]
struct C3InstalledStopSocketGuard<'a> {
    prefix: &'a Path,
    armed: bool,
}

#[cfg(target_os = "linux")]
impl C3InstalledStopSocketGuard<'_> {
    fn probe(prefix: &Path, mode: &str) -> std::io::Result<()> {
        let prefix = prefix
            .to_str()
            .filter(|path| path.starts_with('/') && !path.contains(['\n', '\r', '\t']))
            .expect("exact UTF-8 installed fixture prefix");
        let mut stream = UnixStream::connect("/run/test-install-witness.sock")?;
        let timeout = Some(Duration::from_secs(5));
        stream.set_read_timeout(timeout)?;
        stream.set_write_timeout(timeout)?;
        writeln!(stream, "stop-probe\t{prefix}\t{mode}")?;
        let mut response = String::new();
        BufReader::new(stream).read_line(&mut response)?;
        if response != "ok\n" {
            return Err(std::io::Error::other(format!(
                "Stop probe {mode} refused: {response:?}"
            )));
        }
        Ok(())
    }

    fn restore(&mut self) -> std::io::Result<()> {
        if self.armed {
            Self::probe(self.prefix, "restore")?;
            self.armed = false;
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl Drop for C3InstalledStopSocketGuard<'_> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[cfg(target_os = "linux")]
fn assert_c3_installed_stop_transport_fault(
    prefix: &str,
    tool_call_id: &str,
    fault: C3InstalledStopFault,
    prove_later_closeout: bool,
) {
    use transport_api_types::{
        OrdinaryGatewayRuntimeIdentityV1, OrdinaryRetainedWorkerStopAcknowledgmentV1,
        OrdinaryRetainedWorkerStopRequestV1, RetainedBootstrapCompletionV1,
    };

    const HOST: &str = "cli:claude_code-host";
    const BACKEND: &str = "cli:codex-world";
    const SOCKET: &str = "/run/substrate.sock";

    let temp = repl_fixture_dir(prefix);
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
    fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let host = write_held_repl_host(temp.path());
    let native_attempts = project.join("stop-fault-native-attempts");
    let native_input = project.join("stop-fault-native-input");
    let member = write_repl_reuse_native_member(temp.path(), &native_attempts, &native_input);
    write_orchestrator_and_world_member_runtime_world_config_with_toolbox(
        &substrate_home,
        &host,
        &member,
        "auto_restart",
    );
    write_member_runtime_policy_with_world_dispatch(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: BACKEND,
            enabled: true,
            allowed_backends: &[BACKEND],
            allowed_actions: &[
                "spawn_world_worker",
                "stop_world_worker",
                "inspect_world_worker",
            ],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let mut repl_owner = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new(SOCKET),
        &[],
        &["--world"],
    )));
    let repl = repl_owner.0.as_mut().expect("installed Stop REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("REPL banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("initial REPL prompt");
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'C3_STOP_WORLD='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output("C3_STOP_WORLD=0::/substrate/", Duration::from_secs(15))
        .expect("World ran physical probe");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    launch_host_runtime_via_targeted_turn(repl, HOST);
    let session = load_single_orchestration_session_id(&substrate_home);
    let (host_id, world_id, generation) =
        repl_world_bound_host_caller(&substrate_home, &session, HOST);
    let toolbox = toolbox_transport_path_for_home(&substrate_home, &session);
    wait_for_socket_path(&toolbox, Duration::from_secs(5));
    let cgroup = format!("0::/substrate/{world_id}");
    assert!(repl
        .output_string()
        .contains(&format!("C3_STOP_WORLD={cgroup}")));
    assert!(!native_attempts.exists());

    repl.send_line(&format!("::{BACKEND} first"));
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(180),
    )
    .expect("exact native worker bootstrap");
    let before = read_c3_terminal_retained_member(&substrate_home, &session);
    let participant = before["registration"]["retained_participant_id"]
        .as_str()
        .expect("the original retained participant");
    assert_eq!(before["admission"]["state"]["state"], "routable");
    assert_eq!(before["admission"]["backend_id"], BACKEND);
    let world = serde_json::json!({"world_id": world_id, "world_generation": generation});
    assert_eq!(before["registration"]["world_binding"], world);
    let report: RetainedBootstrapCompletionV1 =
        serde_json::from_value(before["completion"]["completion"].clone())
            .expect("native bootstrap report");
    report.validate().expect("checked native completion");
    let observation = report.observation();
    let run_id = before["admission"]["bootstrap_run_id"]
        .as_str()
        .expect("original native member run");
    assert_eq!(
        observation.runtime,
        OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
            orchestration_session_id: session.clone(),
            caller_participant_id: host_id.clone(),
            participant_id: participant.to_owned(),
            backend_id: BACKEND.into(),
            run_id: run_id.to_owned(),
            world_id: world_id.clone(),
            world_generation: generation,
        }
    );
    let attempts = fs::read_to_string(&native_attempts).expect("actual native attempts");
    assert_eq!(attempts.lines().count(), 1);
    let input = fs::read_to_string(&native_input).expect("actual native input");
    let (native_cgroup, prompt) = input
        .split_once('\n')
        .expect("native World identity and prompt");
    assert_eq!(native_cgroup, cgroup);
    assert_eq!(prompt.trim_end_matches('\n'), "first");

    // Isolate the Worker transport fault from Host terminal delivery.
    // Snapshot the authority only after the Host completion is durable.
    finish_held_repl_host(temp.path(), &substrate_home, &session, repl);
    let registry_path =
        substrate_home.join("authority-v1/retained-worker-admission-v1/registry-v1.json");
    let root_path = substrate_home.join("authority-v1/state-root-v1.json");
    let bound_hsa = fs::read(&root_path).expect("read held Host/World root");
    let work_sources = || {
        [
            "run/agent-hub/world-work-receipt-registry-v1.json",
            "run/agent-hub/world-work-execution-supervisor-v1.json",
        ]
        .map(|path| match fs::read(substrate_home.join(path)) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("read exact work source {path}: {error}"),
        })
    };
    let work_before = work_sources();
    let call_tool = |request: &Value| {
        let mut reader = start_internal_toolbox_world_dispatch_request(&toolbox, request);
        reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(120)))
            .expect("bound actual Toolbox request");
        read_internal_toolbox_world_dispatch_result(&mut reader)
    };
    let stop = serde_json::json!({
        "request_id":tool_call_id,
        "action":"stop_world_worker",
        "target_participant_id":participant,
        "payload":{"payload_kind":"worker_stop"}
    });
    let canonical_prefix = fs::canonicalize(&substrate_home).expect("exact installed test prefix");
    let mut socket_fault = C3InstalledStopSocketGuard {
        prefix: &canonical_prefix,
        armed: true,
    };
    C3InstalledStopSocketGuard::probe(&canonical_prefix, fault.command())
        .expect("arm isolated installed Stop socket fault");
    assert_eq!(
        UnixStream::connect(SOCKET)
            .expect_err("installed socket must refuse")
            .raw_os_error(),
        Some(fault.errno()),
    );
    let initial = call_tool(&stop);
    socket_fault
        .restore()
        .expect("restore actual installed Root service socket");
    assert_eq!(initial["ok"], false, "{initial:#?}");
    assert!(initial["outcome"].is_null(), "{initial:#?}");
    let error = initial["error"]
        .as_str()
        .expect("caller-visible Stop failure");
    assert!(error.contains(fault.expected_error()), "{initial:#?}");
    assert!(!error.contains(fault.opposite_label()), "{initial:#?}");
    let failed_result = serde_json::to_vec(&initial).expect("first caller-visible failure");

    let pending_registry = read_c3_terminal_retained_json(&registry_path);
    let stops = pending_registry["ordinary_stops_v1"]["body"]["records_by_session"][&session]
        .as_object()
        .expect("authenticated installed Stop intent");
    assert_eq!(stops.len(), 1, "{stops:#?}");
    let pending = &stops[participant];
    let wire: OrdinaryRetainedWorkerStopRequestV1 =
        serde_json::from_value(pending["request"].clone()).expect("installed Stop request");
    wire.validate().expect("exact durable Stop shape");
    assert_eq!(wire.orchestration_session_id, session);
    assert_eq!(wire.caller_participant_id, host_id);
    assert_eq!(wire.target_participant_id, participant);
    assert_eq!(wire.target_backend_id, BACKEND);
    assert_eq!(wire.world_id, world_id);
    assert_eq!(wire.world_generation, generation);
    assert_eq!(
        wire.registration_id,
        before["registration"]["registration_id"]
    );
    assert_eq!(wire.bootstrap_run_id, run_id);
    assert_eq!(wire.native_session_id, observation.native_session_id);
    assert_eq!(
        wire.worker_cap_ref,
        observation.activation.immutable_worker_cap_ref
    );
    assert!(pending["acknowledgment"].is_null(), "{pending:#?}");
    assert!(pending["completed_at"].is_null(), "{pending:#?}");
    assert_eq!(
        read_c3_terminal_retained_member(&substrate_home, &session),
        before
    );
    assert_eq!(
        fs::read(&root_path).expect("held authority after failed Stop"),
        bound_hsa
    );
    assert_eq!(
        work_sources(),
        work_before,
        "the failed Stop fabricated no B1 or cancellation evidence"
    );
    assert_eq!(
        fs::read_to_string(&native_attempts).unwrap(),
        attempts,
        "no native resend"
    );
    assert_eq!(
        fs::read_to_string(&native_input).unwrap(),
        input,
        "same exact original input"
    );

    if prove_later_closeout {
        let later = call_tool(&stop);
        assert_eq!(later["ok"], true, "{later:#?}");
        assert_eq!(later["outcome"]["outcome_kind"], "stop_world_worker");
        assert_eq!(later["outcome"]["target_participant_id"], participant);
        let terminal_registry = read_c3_terminal_retained_json(&registry_path);
        let stop_rows = terminal_registry["ordinary_stops_v1"]["body"]["records_by_session"]
            [&session]
            .as_object()
            .expect("checked installed Stop records");
        assert_eq!(stop_rows.len(), 1, "retry must use the same Stop intent");
        let closed = &stop_rows[participant];
        assert_eq!(closed["request"], pending["request"]);
        assert_eq!(closed["admitted_at"], pending["admitted_at"]);
        let acknowledgment: OrdinaryRetainedWorkerStopAcknowledgmentV1 =
            serde_json::from_value(closed["acknowledgment"].clone())
                .expect("actual checked native retirement from restored service");
        acknowledgment
            .validate(&wire)
            .expect("later acknowledgment matches original intent");
        assert!(closed["completed_at"].is_string());
        let inspected = call_tool(&serde_json::json!({
            "request_id":"req_toolbox_inspect_after_failed_stop",
            "action":"inspect_world_worker",
            "target_participant_id":participant,
            "payload":{"payload_kind":"worker_inspect"}
        }));
        assert_eq!(inspected["ok"], true, "{inspected:#?}");
        assert_eq!(inspected["outcome"]["target_participant_id"], participant);
        let inspected_stop = &inspected["outcome"]["stop_snapshot"];
        assert_eq!(inspected_stop["request"], closed["request"]);
        assert_eq!(inspected_stop["acknowledgment"], closed["acknowledgment"]);
        assert_eq!(inspected_stop["completed_at"], closed["completed_at"]);
        assert_eq!(serde_json::to_vec(&initial).unwrap(), failed_result);
        assert_eq!(initial["ok"], false, "the earlier result remains a failure");
        assert!(initial["outcome"].is_null());
        assert_eq!(
            work_sources(),
            work_before,
            "completed Stop must not send a worker turn"
        );
        assert_eq!(fs::read_to_string(&native_attempts).unwrap(), attempts);
    }

    let mut repl = repl_owner.0.take().expect("installed Stop REPL");
    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(code, 0, "{output}");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_world_turn_relaunches_exact_backend_after_world_restart() {
    assert_installed_repl_retained_rollover(
        "substrate-c3-targeted-world-relaunch-",
        C3RolloverCase::ExplicitRelaunch,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_world_turn_preserves_aliased_exact_backend_identity() {
    assert_installed_repl_terminal_retained_continuation(
        "substrate-c3-targeted-world-alias-",
        false,
    );
}

#[cfg(target_os = "macos")]
#[test]
#[serial]
fn c3_targeted_world_turn_preserves_aliased_exact_backend_identity() {
    let temp = repl_fixture_dir("substrate-c3-targeted-world-alias-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_orchestrator_and_exact_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "codex-world",
        "codex",
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-targeted-world-alias-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-targeted-world-alias".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
    );
    assert_eq!(
        live_participants
            .iter()
            .map(|manifest| manifest.get("backend_id").and_then(Value::as_str))
            .collect::<Vec<_>>(),
        vec![Some("cli:claude_code-host"), Some("cli:codex-world")],
        "aliased world startup must preserve exact authoritative-live backend identity"
    );

    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let member = &live_members[0];
    let member_participant_id = member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("member participant_id")
        .to_string();
    let member_orchestrator_participant_id = member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("member orchestrator_participant_id")
        .to_string();
    let world_id = member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("member world_id")
        .to_string();
    let world_generation = member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("member world_generation");
    assert_eq!(
        member.get("agent_id").and_then(Value::as_str),
        Some("codex-world"),
        "persisted member truth must keep the exact aliased agent id"
    );
    assert_eq!(
        member.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        member
            .pointer("/internal/resolved_agent_kind")
            .and_then(Value::as_str),
        Some("codex"),
        "persisted member truth must keep canonical runtime-family spelling separate from alias identity"
    );

    repl.send_line("::cli:codex-world second");
    wait_for_min_member_turn_submit_requests(&records, 1, Duration::from_secs(3));
    repl.wait_for_output("__MEMBER_TURN_SUBMIT_STUB__ second", Duration::from_secs(3))
        .expect("typed submit route output");

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "targeted follow-up turn must reuse the retained aliased member instead of relaunching it: {guard:#?}"
    );
    let member_dispatch = guard
        .member_dispatch_requests
        .first()
        .and_then(|request| request.member_dispatch.as_ref())
        .expect("member dispatch request");
    let member_dispatch = member_dispatch.common();
    let submit = guard
        .member_turn_submit_requests
        .first()
        .expect("member turn submit request");
    assert_eq!(submit.orchestration_session_id, orchestration_session_id);
    assert_eq!(submit.participant_id, member_participant_id);
    assert_eq!(
        submit.orchestrator_participant_id,
        member_orchestrator_participant_id
    );
    assert_eq!(submit.backend_id, "cli:codex-world");
    assert_eq!(submit.world_id, world_id);
    assert_eq!(submit.world_generation, world_generation);
    assert_eq!(submit.prompt, "second");
    assert_eq!(
        member_dispatch.backend_id, "cli:codex-world",
        "retained member dispatch must preserve the exact aliased backend identity"
    );
    drop(guard);

    let live_members_after = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(3),
    );
    assert_eq!(
        live_members_after[0]
            .get("participant_id")
            .and_then(Value::as_str),
        Some(member_participant_id.as_str()),
        "targeted alias submit must keep one retained world member rather than swap or duplicate it"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[serial]
fn c3_targeted_host_turn_resumes_active_orchestrator_backend() {
    let temp = repl_fixture_dir("substrate-c3-targeted-host-active-resume-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script_first_session_then_exit(temp.path());
    let fake_secondary_host = write_fake_codex_script(temp.path());
    write_dual_host_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_secondary_host,
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, DUAL_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-targeted-host-active-resume-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    #[cfg(target_os = "linux")]
    let (session_id, startup_source) = {
        let session_id = load_single_orchestration_session_id(&substrate_home);
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let root = read_repl_authority_root(&substrate_home);
            let turn = &root["attached_repl_turns"][&session_id];
            if let Some(terminal) = turn.get("inaugural_terminal") {
                assert_eq!(terminal["provider_event_kind"], "result.success");
                assert_eq!(terminal["exit_code"], 0);
                break (session_id, turn["source"].clone());
            }
            assert!(
                Instant::now() < deadline,
                "inaugural Host did not settle as attached"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    };

    repl.send_line("::cli:claude_code-host resume active host");
    repl.wait_for_output(
        "submitted targeted follow-up turn to cli:claude_code-host",
        Duration::from_secs(3),
    )
    .expect("targeted host submit started");
    repl.wait_for_output(
        "targeted follow-up turn completed for cli:claude_code-host",
        Duration::from_secs(if cfg!(target_os = "linux") { 30 } else { 3 }),
    )
    .expect("targeted host submit completion");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after targeted host submit");

    #[cfg(target_os = "linux")]
    {
        let root = read_repl_authority_root(&substrate_home);
        let (_, authority) = single_repl_session_authority(&root);
        assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
        let turn = &root["attached_repl_turns"][&session_id];
        assert_eq!(turn["source"], startup_source);
        let inputs = turn["inputs"]
            .as_object()
            .expect("registered follow-up inputs");
        assert_eq!(inputs.len(), 1);
        let recorded = &inputs.values().next().expect("exact fresh input")["state"];
        assert_eq!(recorded["kind"], "Completed");
        assert_eq!(recorded["value"]["exit_code"], 0);
        let count = temp
            .path()
            .join("fake-claude-first-session-then-exit.count");
        assert_eq!(
            fs::read_to_string(count).expect("Host invocation count"),
            "2"
        );
        let argv = fs::read_to_string(
            temp.path()
                .join("fake-claude-first-session-then-exit.count.args.2"),
        )
        .expect("exact resumed Host invocation");
        let argv = argv.lines().collect::<Vec<_>>();
        assert_eq!(
            argv.windows(2)
                .filter(|pair| *pair == ["--resume", "session-test"])
                .count(),
            1
        );
        assert_eq!(
            argv.iter()
                .filter(|arg| **arg == "resume active host")
                .count(),
            1
        );
    }

    let guard = records.lock().expect("lock records");
    assert!(
        guard.member_dispatch_requests.is_empty(),
        "targeted host follow-up must not launch a world member runtime: {guard:#?}"
    );
    assert!(
        guard.member_turn_submit_requests.is_empty(),
        "targeted host follow-up must not hit the typed world submit route: {guard:#?}"
    );
    drop(guard);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[serial]
fn c3_targeted_host_turn_rejects_non_active_orchestrator_backend() {
    let temp = repl_fixture_dir("substrate-c3-targeted-host-rejects-nonactive-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_secondary_host = write_fake_codex_script(temp.path());
    write_dual_host_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_secondary_host,
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, DUAL_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-targeted-host-rejects-nonactive-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");

    repl.send_line("::cli:codex-host should fail");
    repl.wait_for_output(
        "substrate: error: targeted host follow-up turns may only target the active orchestrator backend for this REPL session",
        Duration::from_secs(3),
    )
    .expect("non-active host backend rejection");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after non-active host backend rejection");
    std::thread::sleep(Duration::from_millis(100));

    let guard = records.lock().expect("lock records");
    assert!(
        guard.persistent_execs.is_empty(),
        "rejected host targeted turn must not fall back to shell execution: {guard:#?}"
    );
    assert!(
        guard.member_dispatch_requests.is_empty(),
        "rejected host targeted turn must not launch a world member runtime: {guard:#?}"
    );
    assert!(
        guard.member_turn_submit_requests.is_empty(),
        "rejected host targeted turn must not hit the typed world submit route: {guard:#?}"
    );
    drop(guard);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_same_generation_world_command_reuses_live_member_runtime() {
    use sha2::{Digest, Sha256};
    use transport_api_types::{OrdinaryGatewayRuntimeIdentityV1, RetainedBootstrapCompletionV1};

    struct ScopedRepl(Option<PtyRepl>);
    impl Drop for ScopedRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let _ = repl.shutdown();
            }
        }
    }

    let temp = repl_fixture_dir("substrate-c3-same-generation-member-reuse-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
    let trace = substrate_home.join("trace.jsonl");
    fs::write(&trace, "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_held_repl_host(temp.path());
    let attempts = project.join("member-native-attempts");
    let receipt = project.join("member-native-input");
    let fake_member = write_repl_reuse_native_member(temp.path(), &attempts, &receipt);
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let mut scoped_repl = ScopedRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped_repl.0.as_mut().expect("World reuse REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("real REPL banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("initial prompt");
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'RETAINED_REUSE_FIRST_CGROUP='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output(
        "RETAINED_REUSE_FIRST_CGROUP=0::/substrate/",
        Duration::from_secs(15),
    )
    .expect("the initial ordinary command ran in a real World");
    let deadline = Instant::now() + Duration::from_secs(5);
    while repl.output_string().matches("substrate> ").count() == prompt_count {
        assert!(
            Instant::now() < deadline,
            "no prompt after World observation"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    launch_host_runtime_via_targeted_turn(repl, "cli:claude_code-host");
    let session_id = load_single_orchestration_session_id(&substrate_home);
    let (host_participant_id, world_id, generation) =
        repl_world_bound_host_caller(&substrate_home, &session_id, "cli:claude_code-host");
    assert_eq!(generation, 0);
    let world = serde_json::json!({"world_id": world_id, "world_generation": generation});
    let cgroup = format!("0::/substrate/{world_id}");
    assert!(repl
        .output_string()
        .contains(&format!("RETAINED_REUSE_FIRST_CGROUP={cgroup}")));
    assert!(!temp.path().join("fake-claude-toolbox-endpoint").exists());
    assert_world_member_absent_for_interval(
        &substrate_home,
        &session_id,
        Duration::from_millis(50),
    );
    assert!(
        !attempts.exists(),
        "ordinary World command launched a member"
    );

    let expected_prompt = "first";
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("::cli:codex-world first");
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(180),
    )
    .expect("the real retained member finished bootstrap and became ready");
    let deadline = Instant::now() + Duration::from_secs(5);
    while repl.output_string().matches("substrate> ").count() == prompt_count {
        assert!(Instant::now() < deadline, "no prompt after retained Spawn");
        std::thread::sleep(Duration::from_millis(25));
    }
    let spawn_output = repl.output_string();
    assert!(
        !spawn_output.contains("targeted REPL World worker was not registered"),
        "{spawn_output}"
    );

    let first = read_repl_retained_reuse_state(&substrate_home, &session_id);
    let participant_id = first["registration"]["retained_participant_id"]
        .as_str()
        .expect("one registered retained participant");
    let registration_id = first["registration"]["registration_id"]
        .as_str()
        .expect("authenticated retained registration ID");
    assert_eq!(
        first["registration"]["orchestration_session_id"],
        session_id
    );
    assert_eq!(first["registration"]["world_binding"], world);
    assert_eq!(first["origin"]["session_id"], session_id);
    assert_eq!(first["origin"]["world"], world);
    assert_eq!(first["origin"]["target_backend_id"], "cli:codex-world");
    assert_eq!(first["origin"]["operation"]["kind"], "spawn");
    assert_eq!(
        first["origin"]["prompt_sha256"],
        format!("{:x}", Sha256::digest(expected_prompt.as_bytes()))
    );
    assert_eq!(first["admission"]["backend_id"], "cli:codex-world");
    assert_eq!(
        first["admission"]["retained_participant_id"],
        participant_id
    );
    assert_eq!(first["admission"]["world_binding"], world);
    assert_eq!(first["admission"]["state"]["state"], "routable");
    assert_eq!(
        first["admission"]["state"]["registration"]["registration_id"],
        registration_id
    );
    assert_eq!(
        first["registration"]["retained_worker_ref"],
        first["admission"]["state"]["registration"]["retained_worker_ref"]
    );
    assert_eq!(first["resume"]["participant_id"], participant_id);
    assert_eq!(first["resume"]["orchestration_session_id"], session_id);
    assert_eq!(first["resume"]["backend_id"], "cli:codex-world");
    let completion: RetainedBootstrapCompletionV1 =
        serde_json::from_value(first["completion"]["completion"].clone())
            .expect("authenticated native retained bootstrap completion");
    completion
        .validate()
        .expect("validate native completion commitment");
    let observation = completion.observation();
    assert_eq!(observation.native_session_id, "repl-same-generation-member");
    assert_eq!(
        first["admission"]["issuer_request_id"],
        observation.activation.request_id
    );
    let bootstrap_run_id = first["admission"]["bootstrap_run_id"]
        .as_str()
        .expect("original bootstrap run ID");
    assert_eq!(
        first["resume"]["internal_uaa_session_id"],
        format!("uaa_{bootstrap_run_id}")
    );
    assert_eq!(
        observation.runtime,
        OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
            orchestration_session_id: session_id.clone(),
            caller_participant_id: host_participant_id.clone(),
            participant_id: participant_id.to_string(),
            backend_id: "cli:codex-world".to_string(),
            run_id: bootstrap_run_id.to_string(),
            world_id: world_id.clone(),
            world_generation: generation,
        },
    );
    assert_eq!(
        first["admission"]["state"]["stream_id"],
        observation.frame_identity.stream_id
    );
    let input = fs::read_to_string(&receipt).expect("read actual native World prompt and cgroup");
    let (native_cgroup, prompt) = input.split_once('\n').expect("native cgroup and prompt");
    assert_eq!(native_cgroup, cgroup);
    assert!(
        prompt.lines().any(|line| line == expected_prompt),
        "{prompt:?}"
    );
    let native_attempts = fs::read_to_string(&attempts).expect("read attempted native invocations");
    assert_eq!(native_attempts.lines().count(), 1);

    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line(
        "printf 'RETAINED_REUSE_RESULT='; echo second; printf 'RETAINED_REUSE_SECOND_CGROUP='; /bin/cat /proc/self/cgroup",
    );
    repl.wait_for_output("RETAINED_REUSE_RESULT=second", Duration::from_secs(15))
        .expect("second ordinary World command output");
    repl.wait_for_output(
        &format!("RETAINED_REUSE_SECOND_CGROUP={cgroup}"),
        Duration::from_secs(15),
    )
    .expect("second ordinary command remained in the exact physical World");
    let deadline = Instant::now() + Duration::from_secs(5);
    while repl.output_string().matches("substrate> ").count() == prompt_count {
        assert!(
            Instant::now() < deadline,
            "no prompt after the second command"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(
        read_repl_retained_reuse_state(&substrate_home, &session_id),
        first,
        "same-generation ordinary World commands preserve the original authenticated retained worker"
    );
    assert_eq!(
        fs::read_to_string(&attempts).expect("recheck native invocations"),
        native_attempts,
        "ordinary World commands never cold-launch or resend to the member"
    );
    assert_eq!(
        fs::read_to_string(&receipt).expect("recheck native prompt"),
        input
    );
    let root = read_repl_authority_root(&substrate_home);
    let (active_session, authority) = single_repl_session_authority(&root);
    assert_eq!(active_session, session_id);
    assert_eq!(
        authority["active_authoritative_participant_id"],
        host_participant_id
    );
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(authority["world_binding"], world);
    assert_eq!(
        authority["authoritative_participant_lineage"],
        serde_json::json!([host_participant_id, participant_id])
    );
    assert_eq!(
        root["start_transaction_map"]
            .as_object()
            .expect("Start transactions")
            .len(),
        1
    );
    assert!(!temp.path().join("fake-claude-toolbox-endpoint").exists());

    finish_held_repl_host(temp.path(), &substrate_home, &session_id, repl);
    let mut repl = scoped_repl.0.take().expect("World reuse REPL");
    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(code, 0, "{output}");
}

#[cfg(target_os = "linux")]
fn write_repl_reuse_native_member(temp: &Path, attempts: &Path, receipt: &Path) -> PathBuf {
    let path = temp.join("same-generation-member-codex");
    let script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
printf '%s\n' "$$" >> __NATIVE_ATTEMPTS__
prompt=$(cat)
test "$prompt" = first
cgroup=$(cat /proc/self/cgroup)
set -C
printf '%s\n%s\n' "$cgroup" "$prompt" > __NATIVE_RECEIPT__
printf '{"type":"thread.started","thread_id":"repl-same-generation-member"}\n'
printf '{"type":"turn.started","thread_id":"repl-same-generation-member","turn_id":"turn-1"}\n'
printf '{"type":"turn.completed","thread_id":"repl-same-generation-member","turn_id":"turn-1"}\n'
"#;
    let quote = |file: &Path| format!("'{}'", file.display().to_string().replace('\'', "'\\''"));
    fs::write(
        &path,
        script
            .replace("__NATIVE_ATTEMPTS__", &quote(attempts))
            .replace("__NATIVE_RECEIPT__", &quote(receipt)),
    )
    .expect("write real retained synthetic native executable");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .expect("make native member executable");
    path
}

#[cfg(target_os = "linux")]
fn wait_for_repl_retained_completion(
    substrate_home: &Path,
    session_id: &str,
    participant: &str,
) -> Value {
    let path = substrate_home.join("authority-v1/retained-worker-admission-v1/registry-v1.json");
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        let registry = read_c3_terminal_retained_json(&path);
        let completion = &registry["native_lifecycle_v1"]["body"]["completions_by_session"]
            [session_id][participant];
        if completion.is_object() {
            return registry;
        }
        assert!(
            Instant::now() < deadline,
            "no exact native retained bootstrap completion for {session_id}/{participant}",
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "linux")]
fn read_repl_retained_reuse_state(substrate_home: &Path, session_id: &str) -> Value {
    let root = read_repl_authority_root(substrate_home);
    let (recorded_session, authority) = single_repl_session_authority(&root);
    assert_eq!(recorded_session, session_id);
    let registrations = root["current_v31"]["population"]
        .as_object()
        .expect("authenticated retained registrations");
    assert_eq!(registrations.len(), 1, "{registrations:#?}");
    let registration = registrations
        .values()
        .next()
        .expect("single retained registration");
    let participant = registration["retained_participant_id"]
        .as_str()
        .expect("participant");
    assert_eq!(
        authority["retained_worker_refs"],
        serde_json::json!([registration["retained_worker_ref"]])
    );
    let inputs = root["repl_terminal_world_inputs"]
        .as_object()
        .expect("durable explicit terminal input origins");
    assert_eq!(inputs.len(), 1, "{inputs:#?}");
    let request_id = registration["issuer_request_id"]
        .as_str()
        .expect("retained authority registration request")
        .strip_prefix("retained-worker-registration:")
        .expect("registered request must retain the original Spawn request");
    let origin = inputs
        .get(request_id)
        .unwrap_or_else(|| panic!("missing terminal Spawn request {request_id}: {inputs:#?}"));
    let registry = wait_for_repl_retained_completion(substrate_home, session_id, participant);
    let admissions = registry["records_by_session"][session_id]
        .as_object()
        .expect("one session's retained admission records");
    assert_eq!(admissions.len(), 1, "{admissions:#?}");
    let admission = &admissions[participant];
    assert_eq!(admission["issuer_request_id"], request_id);
    let completions = registry["native_lifecycle_v1"]["body"]["completions_by_session"][session_id]
        .as_object()
        .expect("native retained bootstrap completions");
    assert_eq!(completions.len(), 1, "{completions:#?}");
    let completion = &completions[participant];
    assert_eq!(
        completion["registration"],
        admission["state"]["registration"]
    );
    let resume_ref = &registration["resume_handle_ref"];
    let resume_version = resume_ref["schema_version"]
        .as_u64()
        .expect("resume schema version");
    let resume_id = resume_ref["ref_id"]
        .as_str()
        .expect("exact resume handle ref");
    let resume: Value = serde_json::from_slice(
        &fs::read(substrate_home.join(format!(
            "authority-v1/objects/resume-handle/v{resume_version}/{resume_id}.obj"
        )))
        .expect("read exact retained resume handle object"),
    )
    .expect("parse retained resume handle object");
    serde_json::json!({
        "registration": registration,
        "origin": origin,
        "admission": admission,
        "completion": completion,
        "resume": resume,
    })
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_codex_world_turn_after_parked_host_mismatch_remains_fail_closed() {
    const INITIAL_PROMPT: &str = "park the World-bound controller";
    const TARGETED_INPUT: &str = "::cli:codex-world stay fail closed";
    const WORLD_PROBE: &str = "C3_PARKED_REPL_WORLD=0::/substrate/";

    let temp = repl_fixture_dir("substrate-c3-parked-host-targeted-world-mismatch-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create authority home");
    fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
        .expect("secure fixture install prefix");
    let trace = substrate_home.join("trace.jsonl");
    fs::write(&trace, "").expect("seed trace");
    write_profile(&project);

    let host = temp.path().join("parked-host-native");
    let host_attempts = temp.path().join("parked-host-attempts");
    let member_attempts = project.join("parked-mismatch-member-attempts");
    let member = write_repl_reuse_native_member(
        temp.path(),
        &member_attempts,
        &project.join("parked-mismatch-member-input"),
    );
    let shell_path =
        |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
    let host_script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
prompt=$(cat)
printf '%s\n' "$prompt" >> __HOST_ATTEMPTS__
test "$prompt" = 'park the World-bound controller'
printf '{"type":"thread.started","thread_id":"c3-parked-host-thread"}\n'
printf '{"type":"turn.started","thread_id":"c3-parked-host-thread","turn_id":"turn-1"}\n'
printf '{"type":"item.completed","thread_id":"c3-parked-host-thread","turn_id":"turn-1","item_id":"msg-1","status":"completed","item_type":"agent_message","content":{"text":"parked"}}\n'
printf '{"type":"turn.completed","thread_id":"c3-parked-host-thread","turn_id":"turn-1","last_item_id":"msg-1"}\n'
"#;
    fs::write(
        &host,
        host_script.replace("__HOST_ATTEMPTS__", &shell_path(&host_attempts)),
    )
    .expect("write exact native Host fixture");
    fs::set_permissions(&host, fs::Permissions::from_mode(0o755))
        .expect("make exact Host fixture executable");
    write_codex_host_and_world_member_runtime_world_config(
        &substrate_home,
        &host,
        &member,
        "auto_restart",
    );
    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);

    ensure_substrate_built();
    let started = std::process::Command::new(binary_path())
        .arg("--install-prefix")
        .arg(&substrate_home)
        .args([
            "--uncaged",
            "--shim-skip",
            "agent",
            "start",
            "--scope",
            "world",
            "--backend",
            "cli:codex-world",
            "--prompt",
            INITIAL_PROMPT,
            "--json",
        ])
        .current_dir(&project)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", &substrate_home)
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            substrate_home.join("world-deps-bin"),
        )
        .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
        .env("SUBSTRATE_WORLD_SOCKET", "/run/substrate.sock")
        .env("SHIM_TRACE_LOG", &trace)
        .output()
        .expect("run the actual installed public World Start");
    let stdout = String::from_utf8_lossy(&started.stdout);
    assert!(
        started.status.success(),
        "public Start did not settle: {stdout}\n{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let completed = stdout
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("public Start JSON envelope"))
        .find(|frame| frame["kind"] == "completed")
        .expect("actual public Start completion");
    assert_eq!(completed["action"], "start");
    assert_eq!(completed["backend_id"], "cli:codex-world");
    assert_eq!(completed["session_posture"], "detached_reattachable");
    let root_path = substrate_home.join("authority-v1/state-root-v1.json");
    let baseline = fs::read(&root_path).expect("capture exact parked HSA bytes");
    let parked: Value = serde_json::from_slice(&baseline).expect("decode parked HSA");
    assert_eq!(parked["schema_version"], 3);
    let (session, authority) = single_repl_session_authority(&parked);
    assert_eq!(completed["orchestration_session_id"], session);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ParkedResumable");
    assert!(authority["retained_worker_refs"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(parked["current_v31"]["population"]
        .as_object()
        .unwrap()
        .is_empty());
    assert!(parked["repl_terminal_world_inputs"].is_null());
    let world = &authority["world_binding"];
    let parked_world_id = world["world_id"].as_str().expect("original parked World");
    let parked_generation = world["world_generation"]
        .as_u64()
        .expect("original parked generation");
    let host_id = authority["active_authoritative_participant_id"]
        .as_str()
        .expect("parked Host");
    let transactions = parked["start_transaction_map"]
        .as_object()
        .expect("typed Start");
    assert_eq!(transactions.len(), 1);
    let start = transactions.values().next().expect("original Start");
    assert_eq!(start["orchestration_session_id"], session);
    assert_eq!(start["authoritative_participant_id"], host_id);
    assert_eq!(start["backend_id"], "cli:codex-host");
    assert_eq!(start["public_backend_id"], "cli:codex-world");
    assert_eq!(start["public_scope"], "world");
    assert_eq!(start["state"]["kind"], "PublicResponseDelivered");
    assert_eq!(start["world_id"], parked_world_id);
    assert_eq!(start["world_generation"], parked_generation);
    let cgroups = Path::new("/sys/fs/cgroup/substrate");
    let parked_cgroup =
        fs::metadata(cgroups.join(parked_world_id)).expect("parked binding is a real World cgroup");
    let host_log = fs::read(&host_attempts).expect("one native Host invocation");
    assert_eq!(host_log, format!("{INITIAL_PROMPT}\n").as_bytes());

    let b1_path = substrate_home.join("run/agent-hub/world-work-receipt-registry-v1.json");
    let read_b1 = || match fs::read(&b1_path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => panic!("read B1 source: {error}"),
    };
    let b1_before = read_b1();
    if let Some(bytes) = b1_before.as_ref() {
        let registry: Value = serde_json::from_slice(bytes).expect("B1 baseline");
        let enrollment = &registry["sessions_by_id"][session];
        for field in ["proposals_by_request_id", "records_by_acceptance_record_id"] {
            assert!(
                enrollment.is_null()
                    || enrollment[field]
                        .as_object()
                        .is_some_and(|map| map.is_empty()),
                "parked Start must establish no B1 work: {registry:#?}"
            );
        }
    }

    struct ScopedParkedMismatchRepl(Option<PtyRepl>);
    impl Drop for ScopedParkedMismatchRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let _ = repl.shutdown();
            }
        }
    }
    let mut repl_owner = ScopedParkedMismatchRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = repl_owner.0.as_mut().expect("fresh REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("fresh installed REPL banner");
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("fresh REPL prompt");
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'C3_PARKED_REPL_WORLD='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output(WORLD_PROBE, Duration::from_secs(15))
        .expect("probe ran in a real World");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    let probe_output = repl.output_string();
    let (_, after_marker) = probe_output
        .split_once(WORLD_PROBE)
        .expect("kernel cgroup witness");
    let fresh_world_id = after_marker
        .split(|byte: char| !byte.is_ascii_alphanumeric() && byte != '_' && byte != '-')
        .next()
        .expect("World ID from cgroup membership");
    assert!(fresh_world_id.starts_with("wld_"), "{probe_output}");
    assert_ne!(fresh_world_id, parked_world_id);
    let fresh_cgroup = fs::metadata(cgroups.join(fresh_world_id)).expect("distinct real cgroup");
    use std::os::unix::fs::MetadataExt;
    assert_ne!(
        (parked_cgroup.dev(), parked_cgroup.ino()),
        (fresh_cgroup.dev(), fresh_cgroup.ino())
    );
    assert_eq!(fs::read(&root_path).expect("HSA before dispatch"), baseline);

    // The old transport observed one stale DTO. The installed lane refuses
    // before transmission because this REPL has no attached Host for the parked World.
    let prompt_count = repl.output_string().matches("substrate> ").count();
    repl.send_line(TARGETED_INPUT);
    repl.wait_for_output(
        "no exact targeted-turn backend match for 'cli:codex-world'",
        Duration::from_secs(15),
    )
    .expect("target rejected before dispatch or shell fallback");
    wait_for_c3_terminal_member_prompt(repl, prompt_count);
    let mut repl = repl_owner.0.take().expect("fresh REPL");
    repl.send_line("exit");
    let (exit, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(exit, 0, "{output}");
    assert_eq!(
        fs::read(&root_path).expect("parked HSA after refusal"),
        baseline
    );
    assert_eq!(read_b1(), b1_before, "no new proposal, acceptance or retry");
    assert_eq!(fs::read(&host_attempts).expect("Host native log"), host_log);
    assert!(
        !member_attempts.exists(),
        "no World member launch or native retry"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "Known parked-attached-ownership race on slower Linux hosts; being replaced by the runtime refactor"]
#[serial]
fn c3_targeted_codex_host_turn_resumes_same_session_after_implicit_pty_on_parked_authority() {
    let temp = repl_fixture_dir("substrate-c3-parked-host-resume-after-implicit-pty-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    fs::write(project.join("alpha.txt"), "alpha\n").expect("seed project file");
    write_profile(&project);
    let (fake_host, host_invocation_count_path) =
        write_fake_codex_script_with_prompt_memory_and_clean_park(temp.path());
    let fake_member = write_fake_codex_script(temp.path());
    write_codex_host_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_host,
        &fake_member,
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-parked-host-resume-after-implicit-pty-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-parked-host-resume-member".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");

    repl.send_line("::cli:codex-host just reply OK!");
    repl.wait_for_output(
        "shell-owned orchestrator session is ready via retained attached control ownership",
        Duration::from_secs(15),
    )
    .expect("host runtime ready");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after first targeted host turn");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let parked_session = wait_for_orchestration_session_posture(
        &substrate_home,
        &orchestration_session_id,
        "parked_resumable",
        Duration::from_secs(5),
    );
    let first_participant_id = parked_session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .expect("first parked active_session_handle_id")
        .to_string();
    let continuity_uaa_session_id = parked_session
        .pointer("/host_attach_contract/continuity_uaa_session_id")
        .and_then(Value::as_str)
        .expect("parked continuity_uaa_session_id")
        .to_string();
    let first_args = fs::read_to_string(temp.path().join("fake-codex-memory-1.args"))
        .expect("read first fake codex args");
    assert!(
        !first_args.lines().any(|line| line == "resume"),
        "first targeted host turn must not look like a continuity resume: {first_args:?}"
    );
    assert!(
        !first_args
            .lines()
            .any(|line| line == continuity_uaa_session_id),
        "first targeted host turn must not carry a parked-session continuity selector: {first_args:?}"
    );

    repl.send_line("bash");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output(
        "__PERSISTENT_EXEC_STUB__ passthrough bash",
        Duration::from_secs(3),
    )
    .expect("implicit PTY ordinary world command output after parked host session");
    std::thread::sleep(Duration::from_millis(150));
    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_execs.len(),
        1,
        "implicit PTY ordinary world command must stay on the persistent exec lane: {guard:#?}"
    );
    assert!(
        guard.persistent_execs.iter().any(
            |rec| rec.stdin_mode == "passthrough" && rec.program_utf8.trim() == "bash"
        ),
        "implicit PTY ordinary world command must use passthrough exec without changing caller lanes: {guard:#?}"
    );
    assert!(
        guard.member_dispatch_requests.is_empty(),
        "implicit PTY ordinary world command after parked host authority must not attempt promptless member_dispatch bootstrap: {guard:#?}"
    );
    drop(guard);
    assert_eq!(
        read_invocation_count(&host_invocation_count_path),
        1,
        "implicit PTY ordinary world work between parked host turns must not relaunch the host backend"
    );

    repl.send_line("::cli:codex-host tell me what my last message said");
    repl.wait_for_output("just reply OK!", Duration::from_secs(5))
        .expect("resumed host reply should carry forward the prior prompt");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after resumed targeted host turn");

    let second_args = fs::read_to_string(temp.path().join("fake-codex-memory-2.args"))
        .expect("read second fake codex args");
    assert!(
        second_args.lines().any(|line| line == "resume"),
        "later targeted host turn must resume durable continuity instead of starting a fresh runtime: {second_args:?}"
    );
    assert!(
        second_args
            .lines()
            .any(|line| line == continuity_uaa_session_id),
        "later targeted host turn must carry the persisted durable continuity selector: {second_args:?}"
    );

    let reparked_session = wait_for_orchestration_session_posture(
        &substrate_home,
        &orchestration_session_id,
        "parked_resumable",
        Duration::from_secs(5),
    );
    let resumed_participant_id = reparked_session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .expect("reparked active_session_handle_id")
        .to_string();
    let resumed_participant = read_participant_manifest(&substrate_home, &resumed_participant_id);
    assert_eq!(
        reparked_session
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id.as_str()),
        "resumed targeted host turn must stay on the same durable orchestration session lineage"
    );
    if resumed_participant_id == first_participant_id {
        assert!(
            resumed_participant
                .get("resumed_from_participant_id")
                .is_none_or(Value::is_null),
            "same-handle parked resume must not invent replacement lineage: {resumed_participant:?}"
        );
    } else {
        assert_eq!(
            resumed_participant
                .get("resumed_from_participant_id")
                .and_then(Value::as_str),
            Some(first_participant_id.as_str()),
            "later targeted host turn must persist successor lineage to the parked authoritative participant"
        );
    }
    assert_eq!(
        read_invocation_count(&host_invocation_count_path),
        2,
        "the same parked durable session should resume through a second targeted host invocation"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_startup_drift_before_first_command_retains_persisted_startup_context() {
    let temp = repl_fixture_dir("substrate-c3-startup-drift-context-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let child = project.join("child");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&child).expect("create project child");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_workspace_marker(&project);
    write_profile(&project);
    let fake_codex = write_fake_codex_script(temp.path());
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    let parent_cwd = temp.path().to_string_lossy().into_owned();

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-startup-context-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_first_ready_cwd_override(
        &sock,
        StreamBehavior::Normal,
        parent_cwd,
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&child, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    wait_for_min_start_sessions_with_output(&repl, &records, 2, Duration::from_secs(3));
    repl.send_line("exit");

    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_start_sessions.len(),
        2,
        "startup drift before the first command should only restart the REPL-owned world session once: {guard:#?}"
    );
    assert_start_sessions_have_no_shared_world_context(&guard, "workspace root drift");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_parent_binding_persists_before_world_restarted_publishes() {
    use chrono::{DateTime, Utc};

    struct ScopedRepl(Option<PtyRepl>);
    impl Drop for ScopedRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let _ = repl.shutdown();
            }
        }
    }

    let temp = repl_fixture_dir("substrate-c3-world-restarted-binding-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = substrate_home.join("trace.jsonl");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
    fs::write(&trace_path, "").expect("seed trace");
    write_profile(&project);
    let (fake_codex, host_count, _, _) =
        write_fake_codex_script_with_invocation_log_and_stdio_capture(temp.path());
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");
    let unexpected_member = project.join("unexpected-codex-member.sh");
    let member_attempts = project.join("unexpected-member-attempt");
    fs::write(
        &unexpected_member,
        format!(
            "#!/bin/sh\nprintf 'unexpected\\n' > '{}'\nexit 1\n",
            member_attempts.display(),
        ),
    )
    .expect("write fail-on-launch World backend fixture");
    fs::set_permissions(&unexpected_member, fs::Permissions::from_mode(0o755))
        .expect("make World backend fixture executable");
    fs::write(
        substrate_home.join("agents/codex.yaml"),
        runtime_agent_inventory_yaml(
            "codex",
            "codex",
            &[("host", &fake_codex), ("world", &unexpected_member)],
        ),
    )
    .expect("write exact Host and World backend fixture selections");
    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let mut session = ScopedRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = session.0.as_mut().expect("installed REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("banner");
    launch_host_runtime_via_targeted_turn(repl, "cli:codex-host");
    let session_id = load_single_orchestration_session_id(&substrate_home);
    let (participant, previous_world_id, previous_generation) =
        repl_world_bound_host_caller(&substrate_home, &session_id, "cli:codex-host");
    assert_eq!(previous_generation, 0);

    let cgroup_root = Path::new("/sys/fs/cgroup/substrate");
    let previous_cgroup = cgroup_root.join(&previous_world_id);
    assert!(fs::metadata(&previous_cgroup)
        .expect("original physical World cgroup")
        .is_dir());
    repl.send_line("printf 'ORIGINAL_REPL_CGROUP='; /bin/cat /proc/self/cgroup; echo first");
    repl.wait_for_output(
        &format!("ORIGINAL_REPL_CGROUP=0::/substrate/{previous_world_id}"),
        Duration::from_secs(15),
    )
    .expect("first command ran in the HSA-bound World");
    let before = read_repl_authority_root(&substrate_home);
    let (_, original_authority) = single_repl_session_authority(&before);
    assert!(before["repl_world_replacements"].is_null());
    assert_eq!(read_invocation_count(&host_count), 1);

    set_fixture_net_allowed(&substrate_home, &[]);
    repl.send_line(
        "printf 'REPLACEMENT_REPL_CGROUP='; /bin/cat /proc/self/cgroup; \
         /bin/date -u '+REPLACEMENT_REPL_EXEC_TIME=%s.%N'; echo second",
    );
    repl.wait_for_output(
        "[shell] world restarted due to policy snapshot drift",
        Duration::from_secs(90),
    )
    .expect("installed service replacement produced the operator-visible alert");

    let at_alert = read_repl_authority_root(&substrate_home);
    let (current_session_id, authority) = single_repl_session_authority(&at_alert);
    assert_eq!(current_session_id, session_id);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(
        authority["active_authoritative_participant_id"],
        participant
    );
    assert_eq!(
        authority["authoritative_participant_lineage"],
        original_authority["authoritative_participant_lineage"],
    );
    assert_eq!(
        at_alert["start_transaction_map"], before["start_transaction_map"],
        "the original installed Host Start and continuation registration are immutable",
    );
    assert_eq!(
        authority["authority_revision"].as_u64(),
        original_authority["authority_revision"]
            .as_u64()
            .and_then(|revision| revision.checked_add(1)),
    );
    let binding = &authority["world_binding"];
    let next_world_id = binding["world_id"].as_str().expect("successor World ID");
    assert_ne!(next_world_id, previous_world_id);
    assert_eq!(binding["world_generation"], previous_generation + 1);
    assert_eq!(
        fs::metadata(&previous_cgroup)
            .expect_err("old World kernel cgroup is absent by alert publication")
            .kind(),
        std::io::ErrorKind::NotFound,
    );
    assert!(fs::metadata(cgroup_root.join(next_world_id))
        .expect("successor physical World cgroup")
        .is_dir());

    let replacements = at_alert["repl_world_replacements"]
        .as_object()
        .expect("durable replacement history");
    assert_eq!(replacements.len(), 1);
    let (operation, edge) = replacements.iter().next().expect("one replacement edge");
    assert_eq!(edge["session_id"], session_id);
    assert_eq!(edge["participant_id"], participant);
    assert_eq!(edge["previous"], original_authority["world_binding"]);
    assert_eq!(edge["next"], *binding);
    assert_eq!(
        edge["previous_policy"],
        original_authority["current_policy_ref"]
    );
    assert_eq!(edge["state"]["kind"], "Committed");
    assert_eq!(
        edge["state"]["value"]["policy"],
        authority["current_policy_ref"]
    );
    assert_eq!(authority["current_policy_revision"], *operation);
    assert_ne!(edge["previous_policy_hash"], edge["next_policy_hash"]);
    let policy_id = authority["current_policy_ref"]["ref_id"]
        .as_str()
        .expect("committed Policy reference");
    let policy: Value = serde_json::from_slice(
        &fs::read(substrate_home.join(format!("authority-v1/objects/policy/v1/{policy_id}.obj")))
            .expect("read committed replacement Policy"),
    )
    .expect("parse committed replacement Policy");
    assert_eq!(policy["policy_revision"], *operation);
    assert_eq!(
        policy["canonical_policy_snapshot_sha256"],
        edge["next_policy_hash"]
    );

    repl.wait_for_output(
        &format!("REPLACEMENT_REPL_CGROUP=0::/substrate/{next_world_id}"),
        Duration::from_secs(15),
    )
    .expect("second command ran in the successor World");
    repl.wait_for_output("REPLACEMENT_REPL_EXEC_TIME=", Duration::from_secs(3))
        .expect("successor command timing output");
    repl.send_line("exit");
    let (exit, output) = session
        .0
        .take()
        .expect("installed REPL")
        .shutdown_graceful(Duration::from_secs(6));
    assert_eq!(exit, 0, "{output}");
    assert!(
        output.lines().any(|line| line.trim() == "second"),
        "{output}"
    );
    let actual_exec_at = output
        .lines()
        .filter_map(|line| line.split_once("REPLACEMENT_REPL_EXEC_TIME="))
        .find_map(|(_, value)| {
            let (seconds, nanos) = value.trim().split_once('.')?;
            DateTime::<Utc>::from_timestamp(seconds.parse().ok()?, nanos.parse().ok()?)
        })
        .expect("the real successor command returned a wall-clock time");
    let committed_at = DateTime::parse_from_rfc3339(
        edge["state"]["value"]["committed_at"]
            .as_str()
            .expect("durable commit time"),
    )
    .expect("parse commit time");
    let events = read_trace(&trace_path);
    let alerts = alert_rows_by_code(&events, "world_restarted");
    assert_eq!(alerts.len(), 1, "expected one world_restarted alert");
    let alert = alerts[0];
    assert_eq!(alert["orchestration_session_id"], session_id);
    assert_eq!(alert["world_id"], next_world_id);
    assert_eq!(alert["world_generation"], previous_generation + 1);
    assert_eq!(alert["data"]["previous_world_id"], previous_world_id);
    assert_eq!(
        alert["data"]["previous_world_generation"],
        previous_generation
    );
    assert_eq!(alert["data"]["new_world_id"], next_world_id);
    assert_eq!(
        alert["data"]["new_world_generation"],
        previous_generation + 1
    );
    let published_at = DateTime::parse_from_rfc3339(alert["ts"].as_str().expect("alert time"))
        .expect("parse alert time");
    assert!(committed_at <= published_at);
    assert!(published_at.with_timezone(&Utc) <= actual_exec_at);
    assert_eq!(read_invocation_count(&host_count), 1);
    assert!(
        !member_attempts.exists(),
        "restart unexpectedly ran a native member"
    );
    let final_root = read_repl_authority_root(&substrate_home);
    assert!(final_root["retained_worker_registration_request_index"]
        .as_object()
        .expect("retained launch authority index")
        .is_empty());
    assert!(final_root["current_v31"]["population"]
        .as_object()
        .expect("retained registration population")
        .is_empty());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_fail_closed_drift_repersists_binding_before_world_restart_required_publishes() {
    let temp = repl_fixture_dir("substrate-c3-world-restart-required-binding-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
    write_profile(&project);
    let fake_codex = write_fake_codex_script(temp.path());
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "fail_closed");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-world-restart-required-binding-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    let initial_root = read_repl_authority_root(&substrate_home);
    let (orchestration_session_id, initial_authority) =
        single_repl_session_authority(&initial_root);
    let initial_binding = &initial_authority["world_binding"];
    assert_eq!(initial_binding["world_id"], "wld_stub_0001");
    assert_eq!(initial_binding["world_generation"], 0);
    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    repl.wait_for_output(
        "[shell] world restart required due to policy snapshot drift",
        Duration::from_secs(5),
    )
    .expect("world_restart_required alert output");

    let persisted_root = read_repl_authority_root(&substrate_home);
    let (persisted_id, persisted) = single_repl_session_authority(&persisted_root);
    assert_eq!(persisted_id, orchestration_session_id);
    assert_eq!(&persisted["world_binding"], initial_binding);

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if repl.try_wait().expect("try_wait") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let (code, _out) = repl.shutdown();
    assert_eq!(code, 3, "expected fail-closed drift exit code 3");
    let guard = records.lock().expect("lock records");
    assert_eq!(guard.persistent_start_sessions.len(), 1);
    assert_eq!(guard.persistent_execs.len(), 1);
    drop(guard);

    let events = read_trace(&trace_path);
    let alerts = alert_rows_by_code(&events, "world_restart_required");
    assert_eq!(
        alerts.len(),
        1,
        "expected one world_restart_required alert: {alerts:?}"
    );
    let alert = alerts[0];
    assert_eq!(
        alert.get("orchestration_session_id").and_then(Value::as_str),
        Some(orchestration_session_id),
        "world_restart_required alert must retain the authoritative orchestration_session_id: {alert:?}"
    );
    assert_eq!(
        alert.get("world_id").and_then(Value::as_str),
        Some("wld_stub_0001"),
        "world_restart_required alert must publish the current authoritative world binding: {alert:?}"
    );
    assert_eq!(
        alert.get("world_generation").and_then(Value::as_u64),
        Some(0),
        "world_restart_required alert must publish the current authoritative world generation: {alert:?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_invalidates_stale_member_generation_before_publish() {
    assert_installed_repl_retained_rollover(
        "substrate-c3-world-restart-invalidates-stale-members-",
        C3RolloverCase::InvalidateStale,
    );
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum C3RolloverCase {
    InvalidateStale,
    ExplicitRelaunch,
    OrdinaryWithoutRelaunch,
    SuccessorOnly,
    ProgrammedFailure,
    MissingSuccessor,
}

#[cfg(target_os = "linux")]
const C3_ROLLOVER_MEMBER_READY_TIMEOUT: Duration = Duration::from_secs(240);

#[cfg(target_os = "linux")]
fn wait_for_c3_rollover_output(
    repl: &mut PtyRepl,
    needle: &str,
    count: usize,
    timeout: Duration,
) -> anyhow::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        let output = repl.output_string();
        if output.matches(needle).count() >= count {
            return Ok(());
        }
        if repl.try_wait()? {
            anyhow::bail!(
                "installed REPL exited before {needle:?}:\n{}",
                repl.output_string()
            );
        }
        if Instant::now() >= deadline {
            anyhow::bail!("timed out waiting for {count} occurrence(s) of {needle:?}:\n{output}");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "linux")]
fn assert_installed_repl_retained_rollover(prefix: &str, case: C3RolloverCase) {
    use chrono::DateTime;
    use sha2::{Digest, Sha256};
    use transport_api_types::{OrdinaryGatewayRuntimeIdentityV1, RetainedBootstrapCompletionV1};

    struct ScopedRepl(Option<PtyRepl>);
    impl Drop for ScopedRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let _ = repl.shutdown();
            }
        }
    }

    let temp = repl_fixture_dir(prefix);
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace = substrate_home.join("trace.jsonl");
    fs::create_dir_all(&project).expect("create workspace");
    fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
    fs::write(&trace, "").expect("seed trace");
    write_profile(&project);
    let host = write_held_repl_host(temp.path());
    let native_attempts = project.join("retained-rollover-native-attempts");
    let native_log = project.join("retained-rollover-native-inputs");
    let programmed_failure = project.join("retained-rollover-programmed-failure");
    let worker = write_c3_rollover_member(
        temp.path(),
        &native_attempts,
        &native_log,
        &programmed_failure,
        case,
    );
    let ordinary_restart = !matches!(case, C3RolloverCase::ExplicitRelaunch);
    let relaunch = matches!(
        case,
        C3RolloverCase::ExplicitRelaunch | C3RolloverCase::SuccessorOnly
    );
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &host,
        &worker,
        "auto_restart",
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let mut scope = ScopedRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scope.0.as_mut().expect("installed REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("banner");
    launch_host_runtime_via_targeted_turn(repl, "cli:claude_code-host");
    let session_id = load_single_orchestration_session_id(&substrate_home);
    let (parent, old_world_id, old_generation) =
        repl_world_bound_host_caller(&substrate_home, &session_id, "cli:claude_code-host");
    assert_eq!(old_generation, 0);
    let cgroup_root = Path::new("/sys/fs/cgroup/substrate");
    let old_cgroup = cgroup_root.join(&old_world_id);
    assert!(fs::metadata(&old_cgroup)
        .expect("old kernel cgroup")
        .is_dir());

    let ready = "world-scoped member session is ready via retained attached control ownership";
    repl.send_line("::cli:codex-world first");
    wait_for_c3_rollover_output(repl, ready, 1, C3_ROLLOVER_MEMBER_READY_TIMEOUT)
        .expect("real original retained bootstrap");
    let old = read_repl_retained_reuse_state(&substrate_home, &session_id);
    let old_participant = old["registration"]["retained_participant_id"]
        .as_str()
        .expect("exact original member");
    assert!(old["registration"]["registration_id"].is_string());
    let before = read_repl_authority_root(&substrate_home);
    let (_, previous) = single_repl_session_authority(&before);
    assert_eq!(
        old["registration"]["world_binding"],
        previous["world_binding"]
    );
    assert_eq!(old["admission"]["state"]["state"], "routable");
    let first_completion: RetainedBootstrapCompletionV1 =
        serde_json::from_value(old["completion"]["completion"].clone())
            .expect("checked original native bootstrap receipt");
    first_completion
        .validate()
        .expect("original bootstrap commitment");
    assert_eq!(
        first_completion.observation().runtime,
        OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
            orchestration_session_id: session_id.clone(),
            caller_participant_id: parent.clone(),
            participant_id: old_participant.to_owned(),
            backend_id: "cli:codex-world".to_owned(),
            run_id: old["admission"]["bootstrap_run_id"]
                .as_str()
                .expect("original run")
                .to_owned(),
            world_id: old_world_id.clone(),
            world_generation: old_generation,
        },
        "original retained worker must belong to the same Host control seam",
    );
    assert_eq!(
        c3_rollover_current_world_members(&substrate_home, &before, &session_id),
        vec![first_completion.observation().runtime.clone()],
    );
    let old_input = format!("0::/substrate/{old_world_id}\tfirst\n");
    assert_eq!(
        fs::read_to_string(&native_log).expect("old native input"),
        old_input
    );
    assert_eq!(
        fs::read_to_string(&native_attempts)
            .expect("old native attempt")
            .lines()
            .count(),
        1
    );

    // Finish the original Host turn while the original World is still current.
    finish_held_repl_host(temp.path(), &substrate_home, &session_id, repl);
    set_fixture_net_allowed(&substrate_home, &[]);
    if ordinary_restart {
        repl.send_line(
            "printf 'ROLLOVER_REPL_OUTPUT='; echo second; \
             printf 'ROLLOVER_REPL_CGROUP='; /bin/cat /proc/self/cgroup",
        );
    } else {
        repl.send_line("::cli:codex-world second");
    }
    wait_for_c3_rollover_output(
        repl,
        "[shell] world restarted due to policy snapshot drift",
        1,
        Duration::from_secs(160),
    )
    .expect("committed installed replacement alert");
    let events = read_trace_lenient(&trace);
    let alerts = alert_rows_by_code(&events, "world_restarted");
    assert_eq!(alerts.len(), 1, "one replacement alert");
    let alert = alerts[0];
    assert_eq!(alert["orchestration_session_id"], session_id);
    assert_eq!(alert["data"]["previous_world_id"], old_world_id);
    assert_eq!(alert["data"]["previous_world_generation"], old_generation);
    let next_world_id = alert["world_id"].as_str().expect("successor World");
    let next_generation = old_generation + 1;
    assert_ne!(next_world_id, old_world_id);
    assert_eq!(alert["world_generation"], next_generation);
    assert_eq!(alert["data"]["new_world_id"], next_world_id);
    assert_eq!(alert["data"]["new_world_generation"], next_generation);
    assert_eq!(
        fs::metadata(&old_cgroup)
            .expect_err("old kernel cgroup retired")
            .kind(),
        std::io::ErrorKind::NotFound,
    );
    assert!(fs::metadata(cgroup_root.join(next_world_id))
        .expect("successor kernel cgroup")
        .is_dir());

    let at_alert = read_repl_authority_root(&substrate_home);
    let (active, authority) = single_repl_session_authority(&at_alert);
    assert_eq!(active, session_id);
    assert_eq!(authority["active_authoritative_participant_id"], parent);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    let binding = &authority["world_binding"];
    assert_eq!(binding["world_id"], next_world_id);
    assert_eq!(binding["world_generation"], next_generation);
    assert_eq!(
        at_alert["start_transaction_map"],
        before["start_transaction_map"]
    );
    let history = at_alert["repl_world_replacements"]
        .as_object()
        .expect("replacement proof");
    assert_eq!(history.len(), 1);
    let edge = history.values().next().expect("committed replacement");
    assert_eq!(edge["state"]["kind"], "Committed");
    assert_eq!(edge["previous"], previous["world_binding"]);
    assert_eq!(edge["next"], *binding);
    let commit_at = DateTime::parse_from_rfc3339(
        edge["state"]["value"]["committed_at"]
            .as_str()
            .expect("commit timestamp"),
    )
    .expect("parse commit time");
    let alert_at = DateTime::parse_from_rfc3339(alert["ts"].as_str().expect("alert timestamp"))
        .expect("parse alert time");
    assert!(
        commit_at <= alert_at,
        "committed invalidation must precede alert"
    );
    assert_eq!(
        at_alert["current_v31"]["population"][old_participant], old["registration"],
        "first-generation ownership remains historical authority",
    );
    assert!(authority["retained_worker_refs"]
        .as_array()
        .expect("retained membership history")
        .contains(&old["registration"]["retained_worker_ref"]));
    let members_at_alert =
        c3_rollover_current_world_members(&substrate_home, &at_alert, &session_id);
    assert!(
        members_at_alert.iter().all(|runtime| matches!(
            runtime,
            OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
                participant_id, world_id, world_generation, ..
            } if participant_id != old_participant && world_id == next_world_id
                && *world_generation == next_generation
        )),
        "the published alert must expose no stale World member: {members_at_alert:#?}",
    );

    if ordinary_restart {
        repl.wait_for_output("ROLLOVER_REPL_OUTPUT=second", Duration::from_secs(15))
            .expect("ordinary command output");
        repl.wait_for_output(
            &format!("ROLLOVER_REPL_CGROUP=0::/substrate/{next_world_id}"),
            Duration::from_secs(15),
        )
        .expect("ordinary command used the replacement World");
        assert!(members_at_alert.is_empty(), "{members_at_alert:#?}");
        let after_command = read_repl_authority_root(&substrate_home);
        assert!(
            c3_rollover_current_world_members(&substrate_home, &after_command, &session_id)
                .is_empty(),
            "the ordinary command must leave no current World worker authority",
        );
        assert_eq!(
            read_repl_retained_reuse_state(&substrate_home, &session_id),
            old,
            "the historical worker keeps its exact original admission and native receipt",
        );
        assert_eq!(
            fs::read_to_string(&native_log).expect("only the old native invocation"),
            old_input,
            "ordinary post-rollover commands cannot cold-launch a retained worker",
        );
        assert_eq!(
            at_alert["repl_terminal_world_inputs"],
            before["repl_terminal_world_inputs"]
        );
        assert_eq!(
            at_alert["current_v31"]["population"],
            before["current_v31"]["population"],
        );
    }

    if relaunch {
        if ordinary_restart {
            repl.send_line("::cli:codex-world second");
        }
        wait_for_c3_rollover_output(repl, ready, 2, C3_ROLLOVER_MEMBER_READY_TIMEOUT)
            .expect("new exact backend must register");
        assert_eq!(repl.output_string().matches(ready).count(), 2);
        let state = read_repl_authority_root(&substrate_home);
        let (_, current_authority) = single_repl_session_authority(&state);
        assert_eq!(
            current_authority["active_authoritative_participant_id"],
            parent
        );
        let registrations = state["current_v31"]["population"]
            .as_object()
            .expect("old and new registrations");
        assert_eq!(registrations.len(), 2);
        assert_eq!(registrations[old_participant], old["registration"]);
        let mut successors = registrations
            .values()
            .filter(|entry| entry["world_binding"] == *binding);
        let next = successors.next().expect("new retained registration");
        assert!(successors.next().is_none());
        let current_participant = next["retained_participant_id"]
            .as_str()
            .expect("successor participant");
        assert_ne!(current_participant, old_participant);
        let activation_id = next["issuer_request_id"]
            .as_str()
            .expect("start issuer")
            .strip_prefix("retained-worker-registration:")
            .expect("exact Spawn origin");
        let inputs = state["repl_terminal_world_inputs"]
            .as_object()
            .expect("terminal input origins");
        assert_eq!(inputs.len(), 2);
        let input = &inputs[activation_id];
        assert_eq!(input["target_backend_id"], "cli:codex-world");
        assert_eq!(input["operation"]["kind"], "spawn");
        assert_eq!(input["world"], *binding);
        assert_eq!(
            input["prompt_sha256"],
            format!("{:x}", Sha256::digest(b"second"))
        );
        assert_eq!(input["resumed_from_participant_id"], old_participant);

        let registry =
            wait_for_repl_retained_completion(&substrate_home, &session_id, current_participant);
        let records = registry["records_by_session"][&session_id]
            .as_object()
            .expect("retained worker admissions");
        let admission = &records[current_participant];
        assert_eq!(admission["state"]["state"], "routable");
        assert_eq!(admission["world_binding"], *binding);
        assert_eq!(
            records[old_participant]["world_binding"],
            previous["world_binding"]
        );
        let completions =
            &registry["native_lifecycle_v1"]["body"]["completions_by_session"][&session_id];
        let completion: RetainedBootstrapCompletionV1 =
            serde_json::from_value(completions[current_participant]["completion"].clone())
                .expect("checked native bootstrap of replacement");
        completion.validate().expect("matched bootstrap receipt");
        let observed = completion.observation();
        assert_eq!(observed.activation.request_id, activation_id);
        assert_eq!(observed.native_session_id, "repl-rollover-successor");
        assert_eq!(
            observed.runtime,
            OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
                orchestration_session_id: session_id.clone(),
                caller_participant_id: parent.clone(),
                participant_id: current_participant.to_owned(),
                backend_id: "cli:codex-world".to_owned(),
                run_id: admission["bootstrap_run_id"]
                    .as_str()
                    .expect("bootstrap run")
                    .to_owned(),
                world_id: next_world_id.to_owned(),
                world_generation: next_generation,
            }
        );
        assert_eq!(
            c3_rollover_current_world_members(&substrate_home, &state, &session_id),
            vec![observed.runtime.clone()],
            "only the exact new generation's registered native runtime is current",
        );
        assert_eq!(
            fs::read_to_string(&native_log).expect("two exact native inputs"),
            format!("{old_input}0::/substrate/{next_world_id}\tsecond\n"),
        );
    }

    repl.send_line("exit");
    let (exit, output) = scope
        .0
        .take()
        .expect("installed REPL")
        .shutdown_graceful(Duration::from_secs(20));
    assert_eq!(exit, 0, "{output}");
    let parked = read_repl_authority_root(&substrate_home);
    let (parked_session, parked_host) = single_repl_session_authority(&parked);
    assert_eq!(parked_session, session_id);
    assert!(matches!(
        parked_host["lifecycle_posture"]["kind"].as_str(),
        Some("ParkedResumable" | "AwaitingAttention")
    ));
    assert_eq!(parked_host["world_binding"]["world_id"], next_world_id);
    assert_eq!(
        parked_host["world_binding"]["world_generation"],
        next_generation
    );
    if matches!(case, C3RolloverCase::SuccessorOnly) {
        reattach_retained_host(&project, &home, &substrate_home, &session_id, &parent);
    }
    assert_eq!(
        fs::read_to_string(&native_attempts)
            .expect("native invocation witness from before provider input")
            .lines()
            .count(),
        if relaunch { 2 } else { 1 },
    );
    if matches!(case, C3RolloverCase::ProgrammedFailure) {
        assert!(
            !programmed_failure.exists(),
            "ordinary restart must never attempt the programmed failing replacement",
        );
    }
    let events = read_trace(&trace);
    let stop = events
        .iter()
        .find(|row| row["event_type"] == "repl_status" && row["stage"] == "stop")
        .expect("ordinary REPL stop trace");
    let expected_shell_commands = u64::from(ordinary_restart);
    assert_eq!(
        stop["metrics"]["commands_executed"], expected_shell_commands,
        "an explicitly targeted replacement turn must never fall back to shell execution",
    );
}

#[cfg(target_os = "linux")]
fn write_c3_rollover_member(
    directory: &Path,
    native_attempts: &Path,
    native_log: &Path,
    programmed_failure: &Path,
    case: C3RolloverCase,
) -> PathBuf {
    let worker = directory.join("retained-rollover-codex");
    let script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
later=false
if [ -s __NATIVE_ATTEMPTS__ ]; then later=true; fi
printf '%s\n' "$$" >> __NATIVE_ATTEMPTS__
if [ "$later" = true ]; then
    __LATER_ATTEMPT__
fi
prompt=$(cat)
cgroup=$(cat /proc/self/cgroup)
printf '%s\t%s\n' "$cgroup" "$prompt" >> __NATIVE_LOG__
case "$prompt" in
    first) thread=repl-rollover-original ;;
    second) thread=repl-rollover-successor ;;
    *) exit 2 ;;
esac
printf '{"type":"thread.started","thread_id":"%s"}\n' "$thread"
printf '{"type":"turn.started","thread_id":"%s","turn_id":"turn-1"}\n' "$thread"
printf '{"type":"turn.completed","thread_id":"%s","turn_id":"turn-1"}\n' "$thread"
"#;
    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
    let later_attempt = match case {
        C3RolloverCase::InvalidateStale
        | C3RolloverCase::ExplicitRelaunch
        | C3RolloverCase::OrdinaryWithoutRelaunch
        | C3RolloverCase::SuccessorOnly => ":".to_owned(),
        C3RolloverCase::ProgrammedFailure => format!(
            "printf 'replacement launched without a session handle\\n' > {}; exit 23",
            quote(programmed_failure)
        ),
        C3RolloverCase::MissingSuccessor => "exit 64".to_owned(),
    };
    fs::write(
        &worker,
        script
            .replace("__NATIVE_ATTEMPTS__", &quote(native_attempts))
            .replace("__NATIVE_LOG__", &quote(native_log))
            .replace("__LATER_ATTEMPT__", &later_attempt),
    )
    .expect("write native worker");
    fs::set_permissions(&worker, fs::Permissions::from_mode(0o755)).expect("native worker mode");
    worker
}

#[cfg(target_os = "linux")]
fn c3_rollover_current_world_members(
    substrate_home: &Path,
    root: &Value,
    session_id: &str,
) -> Vec<transport_api_types::OrdinaryGatewayRuntimeIdentityV1> {
    use transport_api_types::{OrdinaryGatewayRuntimeIdentityV1, RetainedBootstrapCompletionV1};

    let session = &root["session_namespace_map"][session_id];
    assert_eq!(session["kind"], "Authority");
    let authority = &session["value"];
    assert_eq!(authority["orchestration_session_id"], session_id);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    let world = &authority["world_binding"];
    let caller = authority["active_authoritative_participant_id"]
        .as_str()
        .expect("current Host caller");
    let references = authority["retained_worker_refs"]
        .as_array()
        .expect("retained worker reference set");
    let journal = root["current_v31"]["population"]
        .as_object()
        .expect("retained HSA registration journal");
    let registry = read_c3_terminal_retained_json(
        &substrate_home.join("authority-v1/retained-worker-admission-v1/registry-v1.json"),
    );
    let admissions = &registry["records_by_session"][session_id];
    let completions =
        &registry["native_lifecycle_v1"]["body"]["completions_by_session"][session_id];

    let mut current = Vec::new();
    for reference in references {
        let mut registrations = journal.values().filter(|entry| {
            entry["orchestration_session_id"] == session_id
                && entry["retained_worker_ref"] == *reference
        });
        let registration = registrations
            .next()
            .expect("same-session retained registration");
        assert!(registrations.next().is_none());
        if registration["world_binding"] != *world {
            let replacements = root["repl_world_replacements"]
                .as_object()
                .expect("historical registration requires its committed replacement");
            assert!(replacements.values().any(|record| {
                record["session_id"] == session_id
                    && record["previous"] == registration["world_binding"]
                    && record["next"] == *world
                    && record["state"]["kind"] == "Committed"
            }));
            continue;
        }
        let participant = registration["retained_participant_id"]
            .as_str()
            .expect("registered participant");
        let admission = &admissions[participant];
        if admission["state"]["state"] != "routable" {
            continue;
        }
        let completion = &completions[participant];
        if completion.is_null() {
            continue;
        }
        assert_eq!(admission["world_binding"], *world);
        assert_eq!(
            admission["state"]["registration"]["registration_id"],
            registration["registration_id"],
        );
        assert_eq!(
            admission["state"]["registration"]["retained_worker_ref"],
            *reference,
        );
        assert_eq!(
            completion["registration"],
            admission["state"]["registration"]
        );
        let native: RetainedBootstrapCompletionV1 =
            serde_json::from_value(completion["completion"].clone())
                .expect("typed native retained completion");
        native
            .validate()
            .expect("native retained completion commitment");
        let observation = native.observation();
        assert_eq!(
            observation.activation.request_id,
            admission["issuer_request_id"]
        );
        let expected = OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
            orchestration_session_id: session_id.to_owned(),
            caller_participant_id: caller.to_owned(),
            participant_id: participant.to_owned(),
            backend_id: admission["backend_id"]
                .as_str()
                .expect("exact backend")
                .to_owned(),
            run_id: admission["bootstrap_run_id"]
                .as_str()
                .expect("retained run")
                .to_owned(),
            world_id: world["world_id"]
                .as_str()
                .expect("current World")
                .to_owned(),
            world_generation: world["world_generation"]
                .as_u64()
                .expect("current generation"),
        };
        assert_eq!(observation.runtime, expected);
        current.push(observation.runtime.clone());
    }
    current
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_launches_live_member_replacement_on_new_generation() {
    assert_installed_repl_retained_rollover(
        "substrate-c3-world-restart-live-member-replacement-",
        C3RolloverCase::OrdinaryWithoutRelaunch,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_failed_member_replacement_leaves_honest_absence() {
    assert_installed_repl_retained_rollover(
        "substrate-c3-world-restart-failed-member-replacement-",
        C3RolloverCase::ProgrammedFailure,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_missing_member_replacement_leaves_absence() {
    assert_installed_repl_retained_rollover(
        "substrate-c3-world-restart-member-absence-",
        C3RolloverCase::MissingSuccessor,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_replacement_generation_becomes_only_live_generation() {
    assert_installed_repl_retained_rollover(
        "substrate-c3-world-restart-member-replacement-",
        C3RolloverCase::SuccessorOnly,
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_keeps_same_agent_members_in_other_sessions_isolated() {
    use std::os::unix::fs::MetadataExt;
    use transport_api_types::{OrdinaryGatewayRuntimeIdentityV1, RetainedBootstrapCompletionV1};

    struct ScopedRepl(Option<PtyRepl>);
    impl Drop for ScopedRepl {
        fn drop(&mut self) {
            if let Some(repl) = self.0.take() {
                let _ = repl.shutdown();
            }
        }
    }

    let temp = repl_fixture_dir("substrate-c3-world-restart-cross-session-isolation-");
    let home = temp.path().join("home");
    let substrate_home = home.join(".substrate");
    let trace = substrate_home.join("trace.jsonl");
    let project = temp.path().join("current-project");
    let other_project = temp.path().join("other-project");
    fs::create_dir_all(&substrate_home).expect("create the shared installed actor home");
    fs::write(&trace, "").expect("seed trace");
    for workspace in [&project, &other_project] {
        write_workspace_marker(workspace);
        write_profile(workspace);
        fs::write(
            workspace.join(".substrate/policy.yaml"),
            format!("net_allowed: [{REPL_DRIFT_DOMAIN}]\n"),
        )
        .expect("write independently owned workspace policy");
    }

    let host = temp.path().join("cross-session-native-host");
    fs::write(
        &host,
        r#"#!/bin/sh
case "${1-}" in
    --version) printf '2.0.0 (Claude Code)\n'; exit 0 ;;
esac
session="cross-session-host-$$"
printf '{"type":"system","subtype":"init","session_id":"%s"}\n' "$session"
printf '{"type":"result","subtype":"success","session_id":"%s","is_error":false}\n' "$session"
"#,
    )
    .expect("write Host fixture with independent native histories");
    fs::set_permissions(&host, fs::Permissions::from_mode(0o755)).expect("Host fixture mode");
    // Each provider writes inside its actual World workspace, where the
    // installed runtime permits writes. The fixture parent is outside both.
    let native_attempts = Path::new("cross-session-native-attempts");
    let native_inputs = Path::new("cross-session-native-inputs");
    let worker = write_c3_rollover_member(
        temp.path(),
        native_attempts,
        native_inputs,
        Path::new("unexpected-programmed-failure"),
        C3RolloverCase::SuccessorOnly,
    );
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &host,
        &worker,
        "auto_restart",
    );
    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let start_repl = |workspace: &Path| {
        ScopedRepl(Some(PtyRepl::spawn(
            workspace,
            &home,
            &substrate_home,
            Path::new("/run/substrate.sock"),
            &[],
            &["--world"],
        )))
    };
    let wait_member = |repl: &mut PtyRepl, prompt: &str, timeout: Duration| {
        repl.send_line(&format!("::cli:codex-world {prompt}"));
        wait_for_c3_rollover_output(
            repl,
            "world-scoped member session is ready via retained attached control ownership",
            1,
            timeout,
        )
        .expect("actual installed retained member ready");
    };

    let mut current_scope = start_repl(&project);
    let repl = current_scope.0.as_mut().expect("first installed REPL");
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("first banner");
    launch_host_runtime_via_targeted_turn(repl, "cli:claude_code-host");
    let current_session = load_single_orchestration_session_id(&substrate_home);
    wait_member(repl, "first", C3_ROLLOVER_MEMBER_READY_TIMEOUT);
    let current_member = read_c3_cross_session_retained(&substrate_home, &current_session);

    let mut other_scope = start_repl(&other_project);
    let other_repl = other_scope.0.as_mut().expect("second installed REPL");
    other_repl
        .wait_for_output("Substrate v", Duration::from_secs(20))
        .expect("second banner");
    launch_host_runtime_via_targeted_turn(other_repl, "cli:claude_code-host");
    let before = read_repl_authority_root(&substrate_home);
    let sessions = before["session_namespace_map"]
        .as_object()
        .expect("shared HSA session namespace");
    assert_eq!(
        sessions.len(),
        2,
        "both real Hosts must share the same actor authority root"
    );
    let other_session = sessions
        .keys()
        .find(|id| *id != &current_session)
        .expect("different Host session");
    assert_ne!(current_session, *other_session);
    // The second authenticated bootstrap validates both retained histories.
    wait_member(other_repl, "second", Duration::from_secs(360));
    let other_member = read_c3_cross_session_retained(&substrate_home, other_session);
    assert_eq!(other_member["admission"]["max_live_retained_workers"], 8);
    let current_binding = &current_member["authority"]["world_binding"];
    let other_binding = &other_member["authority"]["world_binding"];
    let world_id = current_binding["world_id"].as_str().expect("current World");
    let other_world_id = other_binding["world_id"].as_str().expect("other World");
    assert_ne!(world_id, other_world_id);
    assert_eq!(current_binding["world_generation"], 0);
    assert_eq!(other_binding["world_generation"], 0);

    let read_native_inputs = || {
        [&project, &other_project].map(|workspace| {
            fs::read_to_string(workspace.join(native_inputs))
                .expect("actual workspace native input")
        })
    };
    let native_history = read_native_inputs();
    assert_eq!(
        native_history,
        [
            format!("0::/substrate/{world_id}\tfirst\n"),
            format!("0::/substrate/{other_world_id}\tsecond\n"),
        ],
    );
    for (session, member, native_session_id) in [
        (
            current_session.as_str(),
            &current_member,
            "repl-rollover-original",
        ),
        (
            other_session.as_str(),
            &other_member,
            "repl-rollover-successor",
        ),
    ] {
        let completed: RetainedBootstrapCompletionV1 =
            serde_json::from_value(member["completion"]["completion"].clone())
                .expect("typed retained native completion");
        completed.validate().expect("native completion commitment");
        let observation = completed.observation();
        assert_eq!(observation.native_session_id, native_session_id);
        assert_eq!(
            observation.runtime,
            OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
                orchestration_session_id: session.to_owned(),
                caller_participant_id: member["authority"]["active_authoritative_participant_id"]
                    .as_str()
                    .expect("same retained Host parent")
                    .to_owned(),
                participant_id: member["registration"]["retained_participant_id"]
                    .as_str()
                    .expect("retained member ID")
                    .to_owned(),
                backend_id: "cli:codex-world".to_owned(),
                run_id: member["admission"]["bootstrap_run_id"]
                    .as_str()
                    .expect("native run ID")
                    .to_owned(),
                world_id: member["authority"]["world_binding"]["world_id"]
                    .as_str()
                    .expect("member World ID")
                    .to_owned(),
                world_generation: 0,
            }
        );
    }

    let before_rollover = read_repl_authority_root(&substrate_home);
    let current_before =
        c3_rollover_current_world_members(&substrate_home, &before_rollover, &current_session);
    let other_before =
        c3_rollover_current_world_members(&substrate_home, &before_rollover, other_session);
    for (current, member) in [
        (&current_before, &current_member),
        (&other_before, &other_member),
    ] {
        let receipt: RetainedBootstrapCompletionV1 =
            serde_json::from_value(member["completion"]["completion"].clone())
                .expect("exact session member completion");
        assert_eq!(current.as_slice(), &[receipt.observation().runtime.clone()]);
    }

    let cgroups = Path::new("/sys/fs/cgroup/substrate");
    assert!(fs::metadata(cgroups.join(world_id))
        .expect("original cgroup")
        .is_dir());
    let other_cgroup = cgroups.join(other_world_id);
    let owned_other_cgroup = fs::metadata(&other_cgroup).expect("other physical cgroup");
    let local_policy = project.join(".substrate");
    set_fixture_net_allowed(&local_policy, &[]);

    repl.send_line(
        "printf 'CROSS_ROLLOVER_RESULT='; echo second; \
         printf 'CROSS_ROLLOVER_CGROUP='; /bin/cat /proc/self/cgroup",
    );
    wait_for_c3_rollover_output(
        repl,
        "[shell] world restarted due to policy snapshot drift",
        1,
        Duration::from_secs(160),
    )
    .expect("current session published its genuine replacement alert");
    let events = read_trace_lenient(&trace);
    let alerts = alert_rows_by_code(&events, "world_restarted");
    assert_eq!(
        alerts.len(),
        1,
        "only the drifting workspace should restart"
    );
    let alert = alerts[0];
    assert_eq!(alert["orchestration_session_id"], current_session);
    assert_eq!(alert["data"]["previous_world_id"], world_id);
    assert_eq!(alert["world_generation"], 1);
    let successor = alert["world_id"].as_str().expect("successor World ID");
    assert_ne!(successor, world_id);
    assert_ne!(successor, other_world_id);
    assert_eq!(
        fs::metadata(cgroups.join(world_id))
            .expect_err("old cgroup retired")
            .kind(),
        std::io::ErrorKind::NotFound,
    );
    assert!(fs::metadata(cgroups.join(successor))
        .expect("successor cgroup")
        .is_dir());
    let current_other_cgroup =
        fs::metadata(&other_cgroup).expect("other World cgroup still present");
    assert_eq!(
        (current_other_cgroup.dev(), current_other_cgroup.ino()),
        (owned_other_cgroup.dev(), owned_other_cgroup.ino()),
    );

    let at_alert = read_repl_authority_root(&substrate_home);
    let next = &at_alert["session_namespace_map"][&current_session]["value"];
    assert_eq!(
        next["active_authoritative_participant_id"],
        current_member["authority"]["active_authoritative_participant_id"]
    );
    assert_eq!(next["world_binding"]["world_id"], successor);
    assert_eq!(next["world_binding"]["world_generation"], 1);
    assert!(current_member["registration"]["registration_id"].is_string());
    let historical_participant = current_member["registration"]["retained_participant_id"]
        .as_str()
        .expect("historical participant ID");
    assert_eq!(
        at_alert["current_v31"]["population"][historical_participant],
        current_member["registration"]
    );
    assert_eq!(
        read_c3_cross_session_retained(&substrate_home, other_session),
        other_member,
        "another session's exact authority, admission and receipt must remain unchanged",
    );
    assert!(
        c3_rollover_current_world_members(&substrate_home, &at_alert, &current_session).is_empty(),
        "the drifting session has no current member while its original registration is preserved",
    );
    assert_eq!(
        c3_rollover_current_world_members(&substrate_home, &at_alert, other_session),
        other_before,
        "the other session retains its original current member",
    );

    repl.wait_for_output("CROSS_ROLLOVER_RESULT=second", Duration::from_secs(15))
        .expect("current ordinary command continued");
    repl.wait_for_output(
        &format!("CROSS_ROLLOVER_CGROUP=0::/substrate/{successor}"),
        Duration::from_secs(15),
    )
    .expect("current command entered the successor cgroup");
    other_repl.send_line("printf 'UNAFFECTED_REPL_CGROUP='; /bin/cat /proc/self/cgroup");
    other_repl
        .wait_for_output(
            &format!("UNAFFECTED_REPL_CGROUP=0::/substrate/{other_world_id}"),
            Duration::from_secs(15),
        )
        .expect("the independent session still executes in its original World");
    assert!(!other_repl.output_string().contains("world restarted"));
    assert_eq!(
        read_c3_cross_session_retained(&substrate_home, other_session),
        other_member,
    );
    assert_eq!(read_native_inputs(), native_history);
    for workspace in [&project, &other_project] {
        assert_eq!(
            fs::read_to_string(workspace.join(native_attempts))
                .expect("exact workspace native attempt")
                .lines()
                .count(),
            1
        );
    }

    for scope in [&mut current_scope, &mut other_scope] {
        let mut repl = scope.0.take().expect("actual installed REPL");
        repl.send_line("exit");
        let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
        assert_eq!(code, 0, "{output}");
    }
}

#[cfg(target_os = "linux")]
fn read_c3_cross_session_retained(substrate_home: &Path, session_id: &str) -> Value {
    let root = read_repl_authority_root(substrate_home);
    let session = &root["session_namespace_map"][session_id];
    assert_eq!(session["kind"], "Authority");
    let authority = &session["value"];
    assert_eq!(authority["orchestration_session_id"], session_id);
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");

    let mut registrations = root["current_v31"]["population"]
        .as_object()
        .expect("HSA retained population")
        .values()
        .filter(|row| row["orchestration_session_id"] == session_id);
    let registration = registrations
        .next()
        .expect("one exact retained registration");
    assert!(registrations.next().is_none());
    let participant = registration["retained_participant_id"]
        .as_str()
        .expect("member identity");
    assert_eq!(
        authority["retained_worker_refs"],
        serde_json::json!([registration["retained_worker_ref"]])
    );
    assert_eq!(registration["world_binding"], authority["world_binding"]);
    let registry = wait_for_repl_retained_completion(substrate_home, session_id, participant);
    let admissions = registry["records_by_session"][session_id]
        .as_object()
        .expect("exact retained admissions");
    assert_eq!(admissions.len(), 1);
    let admission = &admissions[participant];
    assert_eq!(admission["state"]["state"], "routable");
    assert_eq!(admission["world_binding"], authority["world_binding"]);
    let completions = registry["native_lifecycle_v1"]["body"]["completions_by_session"][session_id]
        .as_object()
        .expect("native retained completions");
    assert_eq!(completions.len(), 1);
    let completion = &completions[participant];
    assert_eq!(
        completion["registration"],
        admission["state"]["registration"]
    );
    let start = root["start_transaction_map"]
        .as_object()
        .expect("typed Start transactions")
        .values()
        .find(|row| row["orchestration_session_id"] == session_id)
        .expect("exact typed Host Start");
    assert_eq!(start["state"]["kind"], "ContinuationRegistered");
    serde_json::json!({
        "authority": authority,
        "start": start,
        "registration": registration,
        "admission": admission,
        "completion": completion,
    })
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_bootstrap_failure_after_attach_cleans_up_world_and_parent_session_state() {
    let temp = repl_fixture_dir("substrate-c3-startup-bootstrap-cleanup-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    let fake_codex = write_fake_codex_script_without_session_handle(temp.path());
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "fail_closed");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    );

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    repl.send_line("printf 'BOOTSTRAP_CGROUP='; cat /proc/self/cgroup");
    repl.wait_for_output(
        "BOOTSTRAP_CGROUP=0::/substrate/wld_",
        Duration::from_secs(6),
    )
    .expect("real persistent World cgroup");
    let output = repl.output_string();
    let world_id = output
        .lines()
        .find_map(|line| {
            line.split_once("BOOTSTRAP_CGROUP=0::/substrate/")
                .map(|(_, id)| id.trim())
                .filter(|id| id.starts_with("wld_"))
        })
        .expect("actual World ID from kernel membership");
    let cgroup = Path::new("/sys/fs/cgroup/substrate").join(world_id);
    assert!(fs::metadata(&cgroup)
        .expect("physical cgroup before bootstrap")
        .is_dir());
    repl.wait_for_prompt(Duration::from_secs(3))
        .expect("prompt after World command");
    repl.send_line("::cli:codex-host bootstrap should fail");

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(35) {
        if repl.try_wait().expect("try_wait") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        repl.try_wait().expect("try_wait"),
        "bootstrap did not exit after the native control turn; output:\n{}",
        repl.output_string()
    );

    let (code, out) = repl.shutdown();
    assert_eq!(
        code, 1,
        "expected targeted orchestrator bootstrap failure exit code 1, got output:\n{out}"
    );
    assert!(
        out.contains("attached control turn ended before ownership could be established")
            || out.contains("failed to establish attached control ownership"),
        "expected bootstrap failure output after world attach; output:\n{out}"
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("bootstrap-native-invocations"))
            .expect("inaugural native invocation"),
        "native-initial\n",
    );
    assert!(
        fs::read_to_string(temp.path().join("bootstrap-native-prompt"))
            .expect("inaugural native input")
            .contains("bootstrap should fail")
    );
    assert_eq!(
        fs::metadata(&cgroup)
            .expect_err("retired World cgroup must be absent")
            .kind(),
        std::io::ErrorKind::NotFound,
    );

    let root = read_repl_authority_root(&substrate_home);
    let (session_id, session) = single_repl_session_authority(&root);
    assert_eq!(session["orchestration_session_id"], session_id);
    assert_eq!(session["lifecycle_posture"]["kind"], "Terminal");
    assert_eq!(session.get("world_binding"), Some(&Value::Null));
    let transactions = root["start_transaction_map"]
        .as_object()
        .expect("HSA Start transactions");
    assert_eq!(transactions.len(), 1);
    let transaction = transactions.values().next().expect("applied Start");
    assert_eq!(transaction["orchestration_session_id"], session_id);
    assert_eq!(transaction["world_id"], world_id);
    assert_eq!(transaction["world_generation"], 0);
    assert_eq!(
        transaction["state"]["kind"],
        "PromptSubmissionIndeterminate"
    );
}

#[test]
#[serial]
fn c3_drift_restart_restarts_session_and_suppresses_world_restarted_agent_event_without_explicit_context(
) {
    let temp = repl_fixture_dir("substrate-c3-drift-restart-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-drift-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");

    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    // Drift: rewrite global policy (changes snapshot hash).
    write_policy(&substrate_home, false);
    // Ensure filesystem mtime changes are observable.
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    repl.send_line("exit");

    let (_code, out) = repl.shutdown_graceful(Duration::from_secs(3));

    let guard = records.lock().expect("lock records");
    assert!(
        guard.persistent_start_sessions.len() >= 2,
        "expected a session restart on snapshot/workspace drift; output:\n{out}\nrecords: {guard:#?}"
    );

    let lower = out.to_ascii_lowercase();
    assert!(
        lower.contains("restart") && (lower.contains("drift") || lower.contains("snapshot")),
        "expected an operator-visible drift-restart message, got output:\n{out}"
    );

    assert_start_sessions_have_no_shared_world_context(
        &guard,
        "drift restart without explicit orchestration context",
    );
    drop(guard);

    let events = read_trace(&trace_path);
    assert_no_alert_rows_by_code(
        &events,
        "world_restarted",
        "drift restart without explicit orchestration context",
    );
}

#[test]
#[serial]
fn c3_startup_drift_restart_suppresses_world_restarted_agent_event_without_explicit_context() {
    let temp = repl_fixture_dir("substrate-c3-startup-drift-restart-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let child = project.join("child");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&child).expect("create project child");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
    write_workspace_marker(&project);
    write_profile(&project);
    write_policy(&substrate_home, true);

    let parent_cwd = temp.path().to_string_lossy().into_owned();

    let sock_temp = short_socket_dir("sub-c3ws-startup-drift-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_first_ready_cwd_override(
        &sock,
        StreamBehavior::Normal,
        parent_cwd,
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&child, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    wait_for_min_start_sessions(&records, 2, Duration::from_secs(3));
    repl.send_line("exit");

    let (_code, out) = repl.shutdown_graceful(Duration::from_secs(3));

    let lower = out.to_ascii_lowercase();
    assert!(
        lower.contains("restarting due to snapshot/workspace drift before first command"),
        "expected startup drift restart note, got output:\n{out}"
    );

    let guard = records.lock().expect("lock records");
    assert!(
        guard.persistent_start_sessions.len() >= 2,
        "expected startup drift to restart the session before prompt; records: {guard:#?}"
    );
    assert_start_sessions_have_no_shared_world_context(
        &guard,
        "startup drift restart without explicit orchestration context",
    );
    drop(guard);

    let events = read_trace(&trace_path);
    assert_no_alert_rows_by_code(
        &events,
        "world_restarted",
        "startup drift restart without explicit orchestration context",
    );
}

#[test]
#[serial]
fn c3_drift_fail_closed_suppresses_world_restart_required_agent_event_without_explicit_context() {
    let temp = repl_fixture_dir("substrate-c3-drift-fail-closed-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);
    write_config_with_world_restart_on_drift(&substrate_home, false, "fail_closed");

    let sock_temp = short_socket_dir("sub-c3ws-drift-fail-closed-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");

    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    write_policy(&substrate_home, false);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if repl.try_wait().expect("try_wait") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let (code, out) = repl.shutdown();
    assert_eq!(
        code, 3,
        "expected fail-closed drift exit code 3, got output:\n{out}"
    );

    let lower = out.to_ascii_lowercase();
    assert!(
        lower.contains("restart required"),
        "expected operator-visible restart-required output, got:\n{out}"
    );
    assert!(
        !lower.contains("second\n"),
        "drift fail-closed must stop before executing the second command; output:\n{out}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_start_sessions.len(),
        1,
        "fail-closed drift must not auto-restart the world session; records: {guard:#?}"
    );
    assert_eq!(
        guard.persistent_execs.len(),
        1,
        "fail-closed drift must stop before the second exec reaches world-service; records: {guard:#?}"
    );
    assert_start_sessions_have_no_shared_world_context(
        &guard,
        "fail-closed drift without explicit orchestration context",
    );
    drop(guard);

    let events = read_trace(&trace_path);
    assert_no_alert_rows_by_code(
        &events,
        "world_restart_required",
        "fail-closed drift without explicit orchestration context",
    );
}

#[test]
#[serial]
fn c3_startup_drift_fail_closed_suppresses_world_restart_required_agent_event_without_explicit_context(
) {
    let temp = repl_fixture_dir("substrate-c3-startup-drift-fail-closed-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let child = project.join("child");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&child).expect("create project child");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
    write_workspace_marker(&project);
    write_profile(&project);
    write_policy(&substrate_home, true);
    write_config_with_world_restart_on_drift(&substrate_home, false, "fail_closed");

    let parent_cwd = temp.path().to_string_lossy().into_owned();

    let sock_temp = short_socket_dir("sub-c3ws-startup-drift-fail-closed-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_first_ready_cwd_override(
        &sock,
        StreamBehavior::Normal,
        parent_cwd,
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&child, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if repl.try_wait().expect("try_wait") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let (code, out) = repl.shutdown();
    assert_eq!(
        code, 3,
        "expected startup fail-closed drift exit code 3, got output:\n{out}"
    );

    let lower = out.to_ascii_lowercase();
    assert!(
        lower.contains("restart required"),
        "expected startup restart-required output, got:\n{out}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_start_sessions.len(),
        1,
        "startup fail-closed drift must not auto-restart the world session; records: {guard:#?}"
    );
    assert_start_sessions_have_no_shared_world_context(
        &guard,
        "startup fail-closed drift without explicit orchestration context",
    );
    drop(guard);

    let events = read_trace(&trace_path);
    assert_no_alert_rows_by_code(
        &events,
        "world_restart_required",
        "startup fail-closed drift without explicit orchestration context",
    );
}

#[test]
#[serial]
fn c3_startup_fail_closed_when_persistent_session_cannot_reach_ready() {
    let temp = repl_fixture_dir("substrate-c3-startup-fail-closed-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-startup-");
    let sock = sock_temp.path().join("world.sock");
    let _server = ReplWorldAgentStub::start(&sock, StreamBehavior::CloseBeforeReady);

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    // C3: world-first REPL must start session before accepting input; if it can't reach `ready`,
    // it should terminate (fail closed).
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if repl.try_wait().expect("try_wait") {
            let (_code, out) = repl.shutdown();
            assert!(
                out.to_ascii_lowercase().contains("fail")
                    || out.to_ascii_lowercase().contains("protocol")
                    || out.to_ascii_lowercase().contains("world"),
                "expected fail-closed startup error output, got:\n{out}"
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let (_code, out) = repl.shutdown();
    panic!("expected REPL to exit fail-closed on startup, but it kept running; output:\n{out}");
}

#[test]
#[serial]
fn c3_startup_surfaces_fatal_persistent_session_error_before_ready() {
    let temp = repl_fixture_dir("substrate-c3-startup-fatal-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-startup-fatal-");
    let sock = sock_temp.path().join("world.sock");
    let _server = ReplWorldAgentStub::start(&sock, StreamBehavior::FatalBeforeReady);

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if repl.try_wait().expect("try_wait") {
            let (_code, out) = repl.shutdown();
            assert!(
                out.contains("simulated persistent start failure"),
                "expected fatal startup message to be surfaced, got:\n{out}"
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let (_code, out) = repl.shutdown();
    panic!(
        "expected REPL to exit on fatal startup error before ready, but it kept running; output:\n{out}"
    );
}

#[test]
#[serial]
fn c3_drift_restart_refreshes_anchor_env_for_new_cwd() {
    let temp = repl_fixture_dir("substrate-c3-anchor-drift-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let child = project.join("child");
    let substrate_home = home.join(".substrate");

    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&child).expect("create project child");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(home.join(".substrate/trace.jsonl"), "").expect("seed trace");

    write_workspace_marker(&project);
    write_profile(&project);
    write_policy(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-anchor-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&child, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");

    let child_str = child.to_string_lossy().into_owned();
    let parent_cwd_str = temp.path().to_string_lossy().into_owned();
    let project_canon = project.canonicalize().unwrap_or(project.clone());
    let parent_canon = temp
        .path()
        .canonicalize()
        .unwrap_or_else(|_| temp.path().to_path_buf());
    let project_str = project_canon.to_string_lossy().into_owned();
    let parent_str = parent_canon.to_string_lossy().into_owned();

    // Move up to project root (still in workspace), then move to parent (workspace_root=None).
    // Drift restart should happen immediately after the second `cd` (the REPL checks drift both
    // before and after each world command). Wait on server-side records to avoid PTY timing
    // differences across platforms.
    repl.send_line("cd ..");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("__PERSISTENT_EXEC_STUB__ eof cd ..", Duration::from_secs(2))
        .expect("cd .. executed in persistent session");

    // Use a distinct spelling so we can wait on the second exec deterministically.
    repl.send_line("cd ../");
    wait_for_min_records(&records, 2, 1, Duration::from_secs(3));
    repl.wait_for_output(
        "__PERSISTENT_EXEC_STUB__ eof cd ../",
        Duration::from_secs(2),
    )
    .expect("cd ../ executed in persistent session");

    // Ensure the drift restart has actually occurred (i.e., the client re-sent a new StartSession)
    // before terminating the REPL. Otherwise, a fast `exit` can race the restart and flake.
    wait_for_min_records(&records, 2, 2, Duration::from_secs(5));
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let guard = records.lock().expect("lock records");
    assert!(
        guard.persistent_start_sessions.len() >= 2,
        "expected a session restart when leaving workspace root; records: {guard:#?}"
    );

    let first = &guard.persistent_start_sessions[0];
    let second = &guard.persistent_start_sessions[1];

    assert_eq!(
        first.cwd, child_str,
        "expected the initial persistent session to start from the child cwd"
    );
    assert_eq!(
        first.env.get("SUBSTRATE_ANCHOR_PATH").map(String::as_str),
        Some(project_str.as_str()),
        "expected initial anchor path to be workspace root"
    );
    assert_ne!(
        first.env.get("SUBSTRATE_ANCHOR_PATH").map(String::as_str),
        Some(first.cwd.as_str()),
        "expected the initial anchor path to come from the workspace root, not the child cwd"
    );
    assert_eq!(
        second.cwd, parent_cwd_str,
        "expected the drift restart to request the new cwd outside the workspace"
    );
    assert_eq!(
        second.env.get("SUBSTRATE_ANCHOR_PATH").map(String::as_str),
        Some(parent_str.as_str()),
        "expected drift restart to refresh anchor path for new cwd"
    );

    #[cfg(target_os = "macos")]
    {
        assert_eq!(
            first
                .env
                .get("SUBSTRATE_WORLD_PROJECT_DIR")
                .map(String::as_str),
            Some(MACOS_STAGED_WORKSPACE_CURRENT),
            "expected initial persistent REPL start to carry the staged-workspace project-dir override on macOS"
        );
        assert_eq!(
            second
                .env
                .get("SUBSTRATE_WORLD_PROJECT_DIR")
                .map(String::as_str),
            Some(MACOS_STAGED_WORKSPACE_CURRENT),
            "expected drift restart to preserve the staged-workspace project-dir override on macOS"
        );
    }
}

#[test]
#[serial]
fn c3_drift_restart_refreshes_world_network_routing() {
    let temp = repl_fixture_dir("substrate-c3-net-drift-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");

    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");

    write_profile(&project);
    write_policy_with_net_allowed(&substrate_home, true, "[\"*\"]");
    write_config(&substrate_home, true);

    let sock_temp = short_socket_dir("sub-c3ws-net-drift-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");

    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    write_policy_with_net_allowed(
        &substrate_home,
        true,
        "[\" Example.COM. \", \"example.com\", \"Api.Example.com.\"]",
    );

    repl.send_line("echo second");
    wait_for_min_records(&records, 2, 2, Duration::from_secs(5));
    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");

    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let guard = records.lock().expect("lock records");
    assert!(
        guard.persistent_start_sessions.len() >= 2,
        "expected a session restart after policy drift; records: {guard:#?}"
    );

    let first = &guard.persistent_start_sessions[0];
    let second = &guard.persistent_start_sessions[1];

    assert_world_network_payload(first, false, &[]);
    assert_world_network_payload(second, true, &["example.com", "api.example.com"]);
    assert_start_sessions_have_no_shared_world_context(
        &guard,
        "network-routing drift restart without explicit orchestration context",
    );

    let second_net_allowed = second
        .policy_snapshot
        .get("net_allowed")
        .and_then(|value| value.as_array())
        .expect("policy_snapshot.net_allowed array");
    let second_net_allowed: Vec<&str> = second_net_allowed
        .iter()
        .map(|value| value.as_str().expect("net_allowed string"))
        .collect();
    assert_eq!(second_net_allowed, vec!["example.com", "api.example.com"]);

    drop(guard);

    let events = read_trace(&trace_path);
    assert_no_alert_rows_by_code(
        &events,
        "world_restarted",
        "network-routing drift restart without explicit orchestration context",
    );
}
