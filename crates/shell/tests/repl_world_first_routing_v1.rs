#![cfg(any(target_os = "linux", target_os = "macos"))]

#[path = "support/mod.rs"]
mod support;

use serde_json::Value;
use serial_test::serial;
#[cfg(target_os = "linux")]
use std::collections::VecDeque;
use std::fs;
use std::io::Write;
#[cfg(target_os = "linux")]
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixListener;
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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
fn write_fake_codex_script_first_success_then_fail_without_session_handle(temp: &Path) -> PathBuf {
    let path = temp.join("fake-codex-first-success-then-fail.sh");
    let state_path = temp.join("fake-codex-first-success-then-fail.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nif [ \"$count\" -eq 1 ]; then\n  trap 'exit 0' INT TERM\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  while :; do sleep 1; done\nfi\nprintf 'bootstrap-without-session-handle\\n'\n",
        state_path.display()
    );
    fs::write(&path, body).expect("write fake codex replacement failure script");
    let mut perms = fs::metadata(&path)
        .expect("fake codex metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex permissions");
    path
}

#[cfg(target_os = "linux")]
fn write_fake_codex_script_without_session_handle(temp: &Path) -> PathBuf {
    let path = temp.join("fake-codex-no-session-handle.sh");
    let body = "#!/bin/sh\nprintf 'bootstrap-without-session-handle\\n'\n";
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
fn send_execute_cancel_request(path: &Path, span_id: &str) {
    let request = transport_api_types::ExecuteCancelRequestV1 {
        span_id: span_id.to_string(),
        sig: "INT".to_string(),
    };
    let body = serde_json::to_vec(&request).expect("serialize execute cancel request");
    let mut stream = UnixStream::connect(path)
        .unwrap_or_else(|_| panic!("connect world socket {}", path.display()));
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
    let response_text = String::from_utf8_lossy(&response);
    assert!(
        response_text.starts_with("HTTP/1.1 200"),
        "execute cancel request must succeed: {response_text}"
    );
}

#[cfg(target_os = "linux")]
fn read_http_request(stream: &mut UnixStream) -> Option<(Vec<u8>, String, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut header_end = None;
    let mut expected_len = None;

    for _ in 0..64 {
        let mut chunk = [0u8; 1024];
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);

        if header_end.is_none() {
            if let Some(pos) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let header = String::from_utf8_lossy(&buffer[..pos + 4]).to_string();
                expected_len = header.lines().find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    if key.eq_ignore_ascii_case("content-length") {
                        value.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                });
            }
        }

        if let Some(end) = header_end {
            if let Some(len) = expected_len {
                if buffer.len() >= end + len {
                    let header = String::from_utf8_lossy(&buffer[..end]).to_string();
                    let body = buffer[end..end + len].to_vec();
                    return Some((buffer[..end + len].to_vec(), header, body));
                }
            } else {
                let header = String::from_utf8_lossy(&buffer[..end]).to_string();
                return Some((buffer[..end].to_vec(), header, Vec::new()));
            }
        }
    }

    None
}

#[cfg(target_os = "linux")]
fn write_http_stream_start(stream: &mut UnixStream) {
    stream
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
        )
        .expect("write stream response headers");
    stream.flush().expect("flush stream response headers");
}

#[cfg(target_os = "linux")]
fn write_chunked_frame(stream: &mut UnixStream, frame: &transport_api_types::ExecuteStreamFrame) {
    let mut payload = serde_json::to_vec(frame).expect("serialize stream frame");
    payload.push(b'\n');
    let header = format!("{:X}\r\n", payload.len());
    stream
        .write_all(header.as_bytes())
        .expect("write chunk header");
    stream.write_all(&payload).expect("write chunk payload");
    stream.write_all(b"\r\n").expect("write chunk terminator");
    stream.flush().expect("flush chunked frame");
}

#[cfg(target_os = "linux")]
fn finish_chunked_stream(stream: &mut UnixStream) {
    stream
        .write_all(b"0\r\n\r\n")
        .expect("finish chunked stream");
    stream.flush().expect("flush finished chunked stream");
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug)]
enum MemberTurnInterceptScript {
    ControlAck,
    GenericReply,
    DriftedControlAckWorldId(String),
    UnsupportedWorkerEvent {
        event_class: String,
        message: String,
    },
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug)]
struct ForkChildPersistenceConfig {
    substrate_home: PathBuf,
    child_session_handle_id: String,
}

#[cfg(target_os = "linux")]
fn runtime_frame_identity(frame_sequence: u64) -> transport_api_types::RuntimeFrameIdentityV1 {
    transport_api_types::RuntimeFrameIdentityV1 {
        schema_version: transport_api_types::RUNTIME_FRAME_IDENTITY_SCHEMA_VERSION_V1,
        stream_id: "rts_repl_world_first_fixture".to_string(),
        frame_sequence,
    }
}

#[cfg(target_os = "linux")]
fn runtime_event_identity(event_sequence: u64) -> transport_api_types::RuntimeEventIdentityV1 {
    transport_api_types::RuntimeEventIdentityV1 {
        event_id: format!("evt_repl_world_first_fixture_{event_sequence}"),
        event_sequence,
    }
}

#[cfg(target_os = "linux")]
fn member_stream_event(
    event_class: &str,
    message: &str,
    submit: &transport_api_types::MemberTurnSubmitRequestV1,
    world_id: Option<&str>,
) -> substrate_common::agent_events::AgentEvent {
    substrate_common::agent_events::AgentEvent {
        ts: chrono::Utc::now(),
        kind: substrate_common::agent_events::AgentEventKind::TaskProgress,
        data: serde_json::json!({
            "event_class": event_class,
            "payload": {
                "message": message
            }
        }),
        agent_id: "codex".to_string(),
        orchestration_session_id: submit.orchestration_session_id.clone(),
        run_id: submit.run_id.clone(),
        parent_run_id: None,
        participant_id: Some(submit.participant_id.clone()),
        parent_participant_id: None,
        resumed_from_participant_id: None,
        backend_id: Some(submit.backend_id.clone()),
        thread_id: Some("thread-control-43".to_string()),
        role: Some("member".to_string()),
        world_id: Some(world_id.unwrap_or(&submit.world_id).to_string()),
        world_generation: Some(submit.world_generation),
        cmd_id: None,
        span_id: Some("member-turn-span".to_string()),
        event_identity: Some(runtime_event_identity(1)),
        worker_event: None,
        channel: Some("worker.reply".to_string()),
        identity_tuple: None,
        placement_posture: None,
        project: None,
    }
}

#[cfg(target_os = "linux")]
fn control_ack_stream_event(
    submit: &transport_api_types::MemberTurnSubmitRequestV1,
) -> substrate_common::agent_events::AgentEvent {
    member_stream_event("control_ack", "prepare_handoff received", submit, None)
}

#[cfg(target_os = "linux")]
fn generic_reply_stream_event(
    participant_id: &str,
    backend_id: &str,
    orchestration_session_id: &str,
    world_id: &str,
    world_generation: u64,
) -> substrate_common::agent_events::AgentEvent {
    substrate_common::agent_events::AgentEvent {
        ts: chrono::Utc::now(),
        kind: substrate_common::agent_events::AgentEventKind::TaskProgress,
        data: serde_json::json!({
            "type": "item.completed",
            "thread_id": "thread-direct",
            "turn_id": "turn-fork-command",
            "item_id": "msg-fork-command",
            "status": "completed",
            "item_type": "agent_message",
            "content": {
                "text": "fork command delivered"
            }
        }),
        agent_id: "codex".to_string(),
        orchestration_session_id: orchestration_session_id.to_string(),
        run_id: "req_toolbox_fork_command".to_string(),
        parent_run_id: None,
        participant_id: Some(participant_id.to_string()),
        parent_participant_id: None,
        resumed_from_participant_id: None,
        backend_id: Some(backend_id.to_string()),
        thread_id: Some("thread-direct".to_string()),
        role: Some("member".to_string()),
        world_id: Some(world_id.to_string()),
        world_generation: Some(world_generation),
        cmd_id: None,
        span_id: Some("member-turn-span".to_string()),
        event_identity: Some(runtime_event_identity(1)),
        worker_event: None,
        channel: Some("worker.reply".to_string()),
        identity_tuple: None,
        placement_posture: None,
        project: None,
    }
}

#[cfg(target_os = "linux")]
fn persist_test_fork_child_participant_manifest(
    config: &ForkChildPersistenceConfig,
    member_dispatch: &transport_api_types::MemberDispatchRequest,
) {
    let member_dispatch = member_dispatch.common();
    let source_participant_id = member_dispatch
        .parent_participant_id
        .expect("fork child persistence requires source parent_participant_id");
    let mut child = read_participant_manifest(&config.substrate_home, source_participant_id);
    let timestamp = chrono::Utc::now().to_rfc3339();

    child["participant_id"] = Value::String(member_dispatch.participant_id.to_string());
    child["orchestration_session_id"] =
        Value::String(member_dispatch.orchestration_session_id.to_string());
    child["state"] = Value::String("ready".to_string());
    child["opened_at"] = Value::String(timestamp.clone());
    child["last_transition_at"] = Value::String(timestamp.clone());
    child["world_id"] = Value::String(member_dispatch.world_id.to_string());
    child["world_generation"] = Value::from(member_dispatch.world_generation);
    child["orchestrator_participant_id"] =
        Value::String(member_dispatch.orchestrator_participant_id.to_string());
    child["parent_participant_id"] = Value::String(source_participant_id.to_string());
    child["resumed_from_participant_id"] = Value::Null;
    child["fork_source_participant_id"] = Value::Null;

    let internal = child
        .get_mut("internal")
        .and_then(Value::as_object_mut)
        .expect("child participant internal object");
    internal.insert(
        "lease_token".to_string(),
        Value::String(format!("lease_{}", member_dispatch.participant_id)),
    );
    internal.insert(
        "uaa_session_id".to_string(),
        Value::String(config.child_session_handle_id.clone()),
    );
    internal.insert(
        "latest_run_id".to_string(),
        Value::String(member_dispatch.run_id.to_string()),
    );
    internal.insert(
        "last_heartbeat_at".to_string(),
        Value::String(timestamp.clone()),
    );
    internal.insert("last_event_at".to_string(), Value::String(timestamp));

    let participant_path = canonical_participant_path(
        &config.substrate_home,
        member_dispatch.orchestration_session_id,
        member_dispatch.participant_id,
    );
    if let Some(parent) = participant_path.parent() {
        fs::create_dir_all(parent).expect("create canonical participant dir");
    }
    fs::write(
        participant_path,
        serde_json::to_vec_pretty(&child).expect("serialize persisted fork child manifest"),
    )
    .expect("write persisted fork child manifest");
}

#[cfg(target_os = "linux")]
fn start_member_turn_intercept_proxy_with_scripts(
    listen_path: &Path,
    backend_path: &Path,
    scripts: Vec<MemberTurnInterceptScript>,
) -> (
    Arc<Mutex<Vec<transport_api_types::MemberTurnSubmitRequestV1>>>,
    Arc<AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    start_member_turn_intercept_proxy_with_scripts_and_fork_child_persistence(
        listen_path,
        backend_path,
        scripts,
        None,
    )
}

#[cfg(target_os = "linux")]
fn start_member_turn_intercept_proxy_with_scripts_and_fork_child_persistence(
    listen_path: &Path,
    backend_path: &Path,
    scripts: Vec<MemberTurnInterceptScript>,
    fork_child_persistence: Option<ForkChildPersistenceConfig>,
) -> (
    Arc<Mutex<Vec<transport_api_types::MemberTurnSubmitRequestV1>>>,
    Arc<AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    let _ = fs::remove_file(listen_path);
    let listener = UnixListener::bind(listen_path)
        .unwrap_or_else(|_| panic!("bind proxy socket {}", listen_path.display()));
    listener
        .set_nonblocking(true)
        .expect("set proxy listener nonblocking");

    let intercepted_requests = Arc::new(Mutex::new(Vec::new()));
    let intercepted_requests_for_thread = Arc::clone(&intercepted_requests);
    let scripted_responses = Arc::new(Mutex::new(VecDeque::from(scripts)));
    let scripted_responses_for_thread = Arc::clone(&scripted_responses);
    let fork_child_persistence = fork_child_persistence.map(Arc::new);
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_for_thread = Arc::clone(&shutdown);
    let backend_path = backend_path.to_path_buf();

    let handle = std::thread::spawn(move || {
        while !shutdown_for_thread.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut client, _addr)) => {
                    let backend_path = backend_path.clone();
                    let intercepted_requests = Arc::clone(&intercepted_requests_for_thread);
                    let scripted_responses = Arc::clone(&scripted_responses_for_thread);
                    let fork_child_persistence = fork_child_persistence.clone();
                    std::thread::spawn(move || {
                        let Some((raw_request, header, body)) = read_http_request(&mut client)
                        else {
                            return;
                        };
                        let first_line = header.lines().next().unwrap_or("");
                        if first_line.starts_with("POST /v1/member_turn/stream ") {
                            let parsed: transport_api_types::MemberTurnSubmitRequestV1 =
                                serde_json::from_slice(&body)
                                    .expect("parse intercepted member turn submit");
                            intercepted_requests
                                .lock()
                                .expect("lock intercepted member turn submits")
                                .push(parsed.clone());

                            if let Some(script) = scripted_responses
                                .lock()
                                .expect("lock scripted member turn responses")
                                .pop_front()
                            {
                                let event = match script {
                                    MemberTurnInterceptScript::ControlAck => {
                                        control_ack_stream_event(&parsed)
                                    }
                                    MemberTurnInterceptScript::GenericReply => {
                                        generic_reply_stream_event(
                                            &parsed.participant_id,
                                            &parsed.backend_id,
                                            &parsed.orchestration_session_id,
                                            &parsed.world_id,
                                            parsed.world_generation,
                                        )
                                    }
                                    MemberTurnInterceptScript::DriftedControlAckWorldId(
                                        world_id,
                                    ) => member_stream_event(
                                        "control_ack",
                                        "prepare_handoff received",
                                        &parsed,
                                        Some(&world_id),
                                    ),
                                    MemberTurnInterceptScript::UnsupportedWorkerEvent {
                                        event_class,
                                        message,
                                    } => member_stream_event(&event_class, &message, &parsed, None),
                                };

                                write_http_stream_start(&mut client);
                                write_chunked_frame(
                                    &mut client,
                                    &transport_api_types::ExecuteStreamFrame::Start {
                                        frame_identity: runtime_frame_identity(1),
                                        span_id: "member-turn-span".to_string(),
                                    },
                                );
                                write_chunked_frame(
                                    &mut client,
                                    &transport_api_types::ExecuteStreamFrame::Event {
                                        frame_identity: runtime_frame_identity(2),
                                        event,
                                    },
                                );
                                write_chunked_frame(
                                    &mut client,
                                    &transport_api_types::ExecuteStreamFrame::Exit {
                                        frame_identity: runtime_frame_identity(3),
                                        event_identity: runtime_event_identity(2),
                                        terminal_identity:
                                            transport_api_types::RuntimeTerminalIdentityV1::from(
                                                &runtime_event_identity(2),
                                            ),
                                        exit: 0,
                                        span_id: "member-turn-span".to_string(),
                                        scopes_used: Vec::new(),
                                        fs_diff: None,
                                        process_telemetry:
                                            transport_api_types::ProcessTelemetry::default(),
                                    },
                                );
                                finish_chunked_stream(&mut client);
                                return;
                            }
                        }
                        if first_line.starts_with("POST /v1/execute/stream ") {
                            if let Some(config) = fork_child_persistence.as_deref() {
                                if let Ok(parsed) = serde_json::from_slice::<
                                    transport_api_types::ExecuteRequest,
                                >(&body)
                                {
                                    if let Some(member_dispatch) = parsed.member_dispatch.as_ref() {
                                        if member_dispatch.common().parent_participant_id.is_some()
                                        {
                                            persist_test_fork_child_participant_manifest(
                                                config,
                                                member_dispatch,
                                            );
                                        }
                                    }
                                }
                            }
                        }

                        let deadline = Instant::now() + Duration::from_secs(2);
                        let mut backend = loop {
                            match UnixStream::connect(&backend_path) {
                                Ok(stream) => break stream,
                                Err(err) if Instant::now() < deadline => {
                                    let _ = err;
                                    std::thread::sleep(Duration::from_millis(10));
                                }
                                Err(_) => {
                                    panic!("connect backend socket {}", backend_path.display())
                                }
                            }
                        };
                        backend
                            .write_all(&raw_request)
                            .expect("forward proxied request");
                        backend.flush().expect("flush proxied request");

                        let mut client_reader =
                            client.try_clone().expect("clone proxied client reader");
                        let mut backend_writer =
                            backend.try_clone().expect("clone proxied backend writer");
                        let upstream = std::thread::spawn(move || {
                            let _ = std::io::copy(&mut client_reader, &mut backend_writer);
                            let _ = backend_writer.shutdown(std::net::Shutdown::Write);
                        });

                        let _ = std::io::copy(&mut backend, &mut client);
                        let _ = client.shutdown(std::net::Shutdown::Write);
                        let _ = upstream.join();
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    (intercepted_requests, shutdown, handle)
}

#[cfg(target_os = "linux")]
fn start_member_turn_intercept_proxy(
    listen_path: &Path,
    backend_path: &Path,
) -> (
    Arc<Mutex<Vec<transport_api_types::MemberTurnSubmitRequestV1>>>,
    Arc<AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    start_member_turn_intercept_proxy_with_scripts(
        listen_path,
        backend_path,
        vec![MemberTurnInterceptScript::ControlAck],
    )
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(target_os = "linux")]
fn canonical_participant_path(
    substrate_home: &Path,
    orchestration_session_id: &str,
    participant_id: &str,
) -> PathBuf {
    canonical_participants_dir(substrate_home, orchestration_session_id)
        .join(format!("{participant_id}.json"))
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

#[cfg(target_os = "linux")]
fn assert_session_world_binding(
    session: &Value,
    expected_world_id: Option<&str>,
    expected_world_generation: Option<u64>,
) {
    assert_eq!(
        session.pointer("/world_id").and_then(Value::as_str),
        expected_world_id,
        "unexpected persisted parent world_id: {session:?}"
    );
    assert_eq!(
        session.pointer("/world_generation").and_then(Value::as_u64),
        expected_world_generation,
        "unexpected persisted parent world_generation: {session:?}"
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

#[cfg(target_os = "linux")]
fn write_live_world_member_manifest(
    substrate_home: &Path,
    orchestration_session_id: &str,
    participant_id: &str,
    orchestrator_participant_id: &str,
    world_id: &str,
    world_generation: u64,
) {
    fs::create_dir_all(canonical_participants_dir(
        substrate_home,
        orchestration_session_id,
    ))
    .expect("create canonical participants dir");
    let ts = "2026-04-30T12:00:00Z";
    let payload = serde_json::json!({
        "participant_id": participant_id,
        "orchestration_session_id": orchestration_session_id,
        "agent_id": "codex-world",
        "backend_id": "cli:codex-world",
        "role": "member",
        "protocol": "substrate.agent.session",
        "execution": { "scope": "world" },
        "state": "ready",
        "opened_at": ts,
        "last_transition_at": ts,
        "world_id": world_id,
        "world_generation": world_generation,
        "parent_session_handle_id": Value::Null,
        "resumed_from_session_handle_id": Value::Null,
        "orchestrator_participant_id": orchestrator_participant_id,
        "internal": {
            "resolved_agent_kind": "codex",
            "resolved_binary_path": "/usr/bin/codex",
            "shell_owner_pid": std::process::id(),
            "lease_token": format!("lease_{participant_id}"),
            "uaa_session_id": "uaa_session",
            "latest_run_id": Value::Null,
            "cancel_supported": true,
            "control_owner_retained": true,
            "event_stream_active": true,
            "completion_observer_retained": true,
            "ownership_mode": "member_runtime",
            "ownership_valid": true,
            "ownership_verified_at": ts,
            "last_heartbeat_at": ts,
            "last_event_at": ts,
            "terminal_observed_at": Value::Null,
            "termination_reason": Value::Null,
            "last_error_bucket": Value::Null,
            "last_error_message": Value::Null
        }
    });
    fs::write(
        canonical_participant_path(substrate_home, orchestration_session_id, participant_id),
        serde_json::to_vec_pretty(&payload).expect("serialize participant manifest"),
    )
    .expect("write participant manifest");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(target_os = "linux")]
fn live_world_member_generations_for_session(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<(String, u64)> {
    let mut live = session_participant_manifests(substrate_home, orchestration_session_id)
        .into_iter()
        .filter(|manifest| manifest.get("role").and_then(Value::as_str) == Some("member"))
        .filter(|manifest| {
            manifest.pointer("/execution/scope").and_then(Value::as_str) == Some("world")
        })
        .filter(participant_is_authoritative_live)
        .filter_map(|manifest| {
            Some((
                manifest.get("participant_id")?.as_str()?.to_string(),
                manifest.get("world_generation")?.as_u64()?,
            ))
        })
        .collect::<Vec<_>>();
    live.sort();
    live
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn authoritative_live_participant_manifest_for_backend<'a>(
    manifests: &'a [Value],
    backend_id: &str,
) -> &'a Value {
    manifests
        .iter()
        .find(|manifest| manifest.get("backend_id").and_then(Value::as_str) == Some(backend_id))
        .unwrap_or_else(|| panic!("missing authoritative-live participant for {backend_id}"))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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
                root["retained_worker_registration_journal"]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(target_os = "linux")]
fn wait_for_world_restarted_alert_without_stale_liveness(
    trace_path: &Path,
    substrate_home: &Path,
    orchestration_session_id: &str,
    stale_generation: u64,
    timeout: Duration,
) -> Value {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let events = read_trace_lenient(trace_path);
        let alert = events.into_iter().find(|event| {
            event.get("event_type").and_then(Value::as_str) == Some("agent_event")
                && event.get("kind").and_then(Value::as_str) == Some("alert")
                && event.pointer("/data/code").and_then(Value::as_str) == Some("world_restarted")
                && event
                    .get("orchestration_session_id")
                    .and_then(Value::as_str)
                    == Some(orchestration_session_id)
        });
        let stale_live =
            live_world_member_generations_for_session(substrate_home, orchestration_session_id)
                .into_iter()
                .filter(|(_, generation)| *generation == stale_generation)
                .collect::<Vec<_>>();
        if let Some(alert) = alert {
            assert!(
                stale_live.is_empty(),
                "world_restarted published before stale generation {stale_generation} invalidated: alert={alert:?} stale_live={stale_live:?}"
            );
            return alert;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    panic!(
        "timed out waiting for world_restarted without stale live generation {stale_generation}; live={:?}; trace={:?}",
        live_world_member_generations_for_session(substrate_home, orchestration_session_id),
        read_trace_lenient(trace_path),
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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
    let temp = repl_fixture_dir("substrate-c3-targeted-world-fork-child-submit-");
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

    let sock_temp = short_socket_dir("sub-c3ws-targeted-world-fork-child-submit-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-targeted-world-source".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-targeted-world-child".to_string(),
                exit_code_on_cancel: 130,
            },
        ],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy_with_scripts_and_fork_child_persistence(
            &proxy_sock,
            &backend_sock,
            vec![MemberTurnInterceptScript::GenericReply],
            Some(ForkChildPersistenceConfig {
                substrate_home: substrate_home.clone(),
                child_session_handle_id: "session-targeted-world-child".to_string(),
            }),
        );

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let source_member = &live_members[0];
    let source_participant_id = source_member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("source participant_id")
        .to_string();
    let source_orchestrator_participant_id = source_member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("source orchestrator_participant_id")
        .to_string();
    let world_id = source_member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("source world_id")
        .to_string();
    let world_generation = source_member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("source world_generation");

    let fork = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_targeted_world_follow_up_fork",
            "idempotency_key": "idem_targeted_world_follow_up_fork",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "fork_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": source_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_fork",
                "prompt": "bootstrap a retained child for the follow-up route",
                "fork_reason": "cover same-backend follow-up reuse",
                "fork_strategy": "exact_source_retained",
            }
        }),
    );
    assert_eq!(fork.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        fork.pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("fork_world_worker")
    );
    let child_participant_id = fork
        .pointer("/outcome/child_participant_id")
        .and_then(Value::as_str)
        .expect("fork child participant id")
        .to_string();
    assert_ne!(child_participant_id, source_participant_id);

    let fork_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        2,
        Duration::from_secs(5),
    );
    assert!(
        fork_live_members.iter().any(|manifest| {
            manifest.get("participant_id").and_then(Value::as_str)
                == Some(child_participant_id.as_str())
        }),
        "fork must publish the authoritative live child before the source is stopped: {fork_live_members:?}"
    );

    let stop = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_targeted_world_follow_up_stop_source",
            "idempotency_key": "idem_targeted_world_follow_up_stop_source",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "stop_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": source_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_stop"
            }
        }),
    );
    assert_eq!(stop.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        stop.pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("stop_world_worker")
    );
    assert_eq!(
        stop.pointer("/outcome/target_participant_id")
            .and_then(Value::as_str),
        Some(source_participant_id.as_str())
    );

    let surviving_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    assert_eq!(
        surviving_members[0]
            .get("participant_id")
            .and_then(Value::as_str),
        Some(child_participant_id.as_str()),
        "stopping the source must leave the retained fork child as the only live world member"
    );

    let member_dispatch_count_before_follow_up = {
        let guard = records.lock().expect("lock records");
        guard.member_dispatch_requests.len()
    };

    repl.send_line("::cli:codex-world second");
    let submit_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < submit_deadline
        && member_turn_submits
            .lock()
            .expect("lock intercepted member turn submits")
            .is_empty()
    {
        std::thread::sleep(Duration::from_millis(25));
    }
    repl.wait_for_output(
        "targeted follow-up turn completed for cli:codex-world",
        Duration::from_secs(3),
    )
    .expect("typed submit route completion");

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        member_dispatch_count_before_follow_up,
        "generic targeted follow-up must reuse the surviving retained child instead of relaunching the backend: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    let submit = intercepted_turns
        .last()
        .expect("member turn submit request");
    assert_eq!(submit.orchestration_session_id, orchestration_session_id);
    assert_eq!(submit.participant_id, child_participant_id);
    assert_eq!(
        submit.orchestrator_participant_id,
        source_orchestrator_participant_id
    );
    assert_eq!(submit.backend_id, "cli:codex-world");
    assert_eq!(submit.world_id, world_id);
    assert_eq!(submit.world_generation, world_generation);
    assert_eq!(submit.prompt, "second");
    drop(intercepted_turns);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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
#[test]
#[serial]
fn c3_internal_toolbox_run_world_task_streams_registered_task_run_id_before_terminal_result_and_ephemeral_inspect_uses_it(
) {
    let temp = repl_fixture_dir("substrate-c3-toolbox-run-world-task-");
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
            allowed_actions: &["run_world_task", "inspect_world_worker"],
            allowed_modes: &["ephemeral"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-run-world-task-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let mut server = Some(ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-run-world-task".to_string(),
            exit_code_on_cancel: 0,
        }],
    ));
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.as_ref().expect("world stub should exist").records();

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

    let (orchestrator_participant_id, world_id, world_generation) = repl_world_bound_host_caller(
        &substrate_home,
        &orchestration_session_id,
        "cli:claude_code-host",
    );

    let mut run_response_reader = start_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_run_world_task_live_id",
            "idempotency_key": "idem_toolbox_run_world_task_live_id",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "run_world_task",
            "mode": "ephemeral",
            "target_backend_id": "cli:codex-world",
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "task",
                "prompt": "hold the in-flight world task open until the host inspects it"
            }
        }),
    );
    let task_run_id =
        read_internal_toolbox_world_dispatch_started_task_run_id(&mut run_response_reader);
    assert!(
        task_run_id.starts_with("member-span-"),
        "run_world_task must surface the authoritative member dispatch span id: {task_run_id}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "run_world_task must still be in flight when the started event is delivered: {guard:#?}"
    );
    drop(guard);

    let inspect = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_inspect_live_task",
            "idempotency_key": "idem_toolbox_inspect_live_task",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id,
            "action": "inspect_world_worker",
            "mode": "ephemeral",
            "target_backend_id": "cli:codex-world",
            "task_run_id": task_run_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_inspect"
            }
        }),
    );
    assert_eq!(inspect.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        inspect
            .pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("inspect_world_worker")
    );
    assert_eq!(
        inspect
            .pointer("/outcome/target_participant_id")
            .and_then(Value::as_str),
        Some(task_run_id.as_str())
    );
    assert_eq!(
        inspect
            .pointer("/outcome/target_backend_id")
            .and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        inspect.pointer("/outcome/world_id").and_then(Value::as_str),
        Some(world_id.as_str())
    );
    assert_eq!(
        inspect
            .pointer("/outcome/world_generation")
            .and_then(Value::as_u64),
        Some(world_generation)
    );
    assert_eq!(
        inspect
            .pointer("/outcome/snapshot/participant_state")
            .and_then(Value::as_str),
        Some("running")
    );

    send_execute_cancel_request(&backend_sock, &task_run_id);
    wait_for_min_execute_cancel_requests(&records, 1, Duration::from_secs(3));

    let run_response = read_internal_toolbox_world_dispatch_result(&mut run_response_reader);
    assert_eq!(run_response.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        run_response
            .pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("run_world_task")
    );
    assert_eq!(
        run_response
            .pointer("/outcome/task_run_id")
            .and_then(Value::as_str),
        Some(task_run_id.as_str())
    );
    assert_eq!(
        run_response
            .pointer("/outcome/state")
            .and_then(Value::as_str),
        Some("completed")
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    drop(server.take());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_run_world_task_ephemeral_cancel_uses_registered_task_run_id_and_execute_cancel_surface(
) {
    let temp = repl_fixture_dir("substrate-c3-toolbox-run-world-task-cancel-");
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
            allowed_actions: &["run_world_task", "cancel_world_work"],
            allowed_modes: &["ephemeral"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-run-world-task-cancel-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let mut server = Some(ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-run-world-task-cancel".to_string(),
            exit_code_on_cancel: 130,
        }],
    ));
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.as_ref().expect("world stub should exist").records();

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

    let (orchestrator_participant_id, world_id, world_generation) = repl_world_bound_host_caller(
        &substrate_home,
        &orchestration_session_id,
        "cli:claude_code-host",
    );

    let mut run_response_reader = start_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_run_world_task_cancel",
            "idempotency_key": "idem_toolbox_run_world_task_cancel",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "run_world_task",
            "mode": "ephemeral",
            "target_backend_id": "cli:codex-world",
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "task",
                "prompt": "hold the in-flight world task open until the host cancels it"
            }
        }),
    );
    let task_run_id =
        read_internal_toolbox_world_dispatch_started_task_run_id(&mut run_response_reader);
    assert!(
        task_run_id.starts_with("member-span-"),
        "run_world_task must surface the authoritative member dispatch span id: {task_run_id}"
    );

    let cancel = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_cancel_live_task",
            "idempotency_key": "idem_toolbox_cancel_live_task",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id,
            "action": "cancel_world_work",
            "mode": "ephemeral",
            "target_backend_id": "cli:codex-world",
            "task_run_id": task_run_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_cancel",
                "reason": "operator requested cancel",
                "graceful": false
            }
        }),
    );
    assert_eq!(cancel.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        cancel
            .pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("cancel_world_work")
    );
    assert_eq!(
        cancel.pointer("/outcome/mode").and_then(Value::as_str),
        Some("ephemeral")
    );
    assert_eq!(
        cancel
            .pointer("/outcome/target_participant_id")
            .and_then(Value::as_str),
        Some(task_run_id.as_str())
    );
    assert_eq!(
        cancel
            .pointer("/outcome/target_backend_id")
            .and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        cancel.pointer("/outcome/world_id").and_then(Value::as_str),
        Some(world_id.as_str())
    );
    assert_eq!(
        cancel
            .pointer("/outcome/world_generation")
            .and_then(Value::as_u64),
        Some(world_generation)
    );
    assert_eq!(
        cancel.pointer("/outcome/state").and_then(Value::as_str),
        Some("cancelled")
    );
    assert_eq!(
        cancel
            .pointer("/outcome/closeout/participant_state")
            .and_then(Value::as_str),
        None
    );
    assert_eq!(
        cancel
            .pointer("/outcome/closeout/session_state")
            .and_then(Value::as_str),
        None
    );

    wait_for_min_execute_cancel_requests(&records, 1, Duration::from_secs(3));
    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "ephemeral cancel must reuse the active task seam instead of re-materializing a fresh launch request: {guard:#?}"
    );
    assert_eq!(
        guard.execute_cancel_requests.len(),
        1,
        "ephemeral cancel must route exactly one execute-cancel request: {guard:#?}"
    );
    assert_eq!(
        guard.execute_cancel_requests[0].span_id, task_run_id,
        "ephemeral cancel must target the authoritative in-flight task_run_id: {guard:#?}"
    );
    assert_eq!(
        guard.execute_cancel_requests[0].sig, "TERM",
        "ephemeral cancel must preserve the exact graceful=false signal mapping: {guard:#?}"
    );
    assert!(
        guard.execute_cancel_requests
            .iter()
            .all(|request| request.span_id == task_run_id),
        "ephemeral cancel retries must stay pinned to the authoritative in-flight task_run_id: {guard:#?}"
    );
    drop(guard);

    let run_response = read_internal_toolbox_world_dispatch_result(&mut run_response_reader);
    assert_eq!(run_response.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        run_response
            .pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("run_world_task")
    );
    assert_eq!(
        run_response
            .pointer("/outcome/task_run_id")
            .and_then(Value::as_str),
        Some(task_run_id.as_str())
    );
    assert_eq!(
        run_response
            .pointer("/outcome/state")
            .and_then(Value::as_str),
        Some("cancelled")
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    drop(server.take());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_run_world_task_fast_completion_still_streams_registered_task_run_id_before_terminal_result(
) {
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

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-run-world-task-fast-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let mut server = Some(ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndExit {
            session_handle_id: "session-toolbox-run-world-task-fast".to_string(),
            exit_code: 0,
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

    let (orchestrator_participant_id, world_id, world_generation) = repl_world_bound_host_caller(
        &substrate_home,
        &orchestration_session_id,
        "cli:claude_code-host",
    );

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
                "prompt": "complete this world task immediately after registration"
            }
        }),
    );
    let task_run_id =
        read_internal_toolbox_world_dispatch_started_task_run_id(&mut run_response_reader);
    assert!(
        task_run_id.starts_with("member-span-"),
        "fast run_world_task must surface the authoritative member dispatch span id: {task_run_id}"
    );

    let run_response = read_internal_toolbox_world_dispatch_result(&mut run_response_reader);
    assert_eq!(run_response.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        run_response
            .pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("run_world_task")
    );
    assert_eq!(
        run_response
            .pointer("/outcome/task_run_id")
            .and_then(Value::as_str),
        Some(task_run_id.as_str())
    );
    assert_eq!(
        run_response
            .pointer("/outcome/state")
            .and_then(Value::as_str),
        Some("completed")
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    drop(server.take());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_control_directive_routes_rendered_prompt_to_exact_retained_member() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-control-directive-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "fork_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: true,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-control-directive-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-control-directive".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy(&proxy_sock, &backend_sock);

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
        member_orchestrator_participant_id, orchestrator_participant_id,
        "control-directive delivery must preserve exact retained-worker ownership"
    );

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_control_directive",
            "idempotency_key": "idem_toolbox_control_directive",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "continue_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_continue_control_directive",
                "directive_kind": "prepare_handoff",
                "directive_text": "timing:before_stop",
                "thread_id": "thread-control-43"
            }
        }),
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "unsupported control_directive payloads must fail before launching any additional member runtime work: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        0,
        "unsupported control_directive payloads must fail before submitting any retained member turn: {intercepted_turns:#?}"
    );
    drop(intercepted_turns);

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported control_directive payloads must fail closed at the frozen host-tool contract boundary: {response:#?}"
    );
    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "control_ack must not persist durable obligations on the routed toolbox path"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_progress_ack_routes_seen_progress_without_durable_side_effects() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-progress-ack-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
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
            progress_acks_allowed: true,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-progress-ack-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-progress-ack".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy_with_scripts(
            &proxy_sock,
            &backend_sock,
            vec![MemberTurnInterceptScript::UnsupportedWorkerEvent {
                event_class: "progress_update".to_string(),
                message: "still making progress".to_string(),
            }],
        );

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
        member_orchestrator_participant_id, orchestrator_participant_id,
        "progress_ack delivery must preserve exact retained-worker ownership"
    );

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_progress_ack",
            "idempotency_key": "idem_toolbox_progress_ack",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "continue_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_continue_progress_ack",
                "thread_id": "thread-progress-46"
            }
        }),
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "unsupported progress_ack payloads must fail before launching any additional member runtime work: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        0,
        "unsupported progress_ack payloads must fail before submitting any retained member turn: {intercepted_turns:#?}"
    );
    drop(intercepted_turns);

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported progress_ack payloads must fail closed at the frozen host-tool contract boundary: {response:#?}"
    );
    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "progress_ack must not persist durable obligations on the routed toolbox path"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_progress_ack_fail_closed_for_control_and_fork_worker_events() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-progress-ack-fail-closed-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "continue_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: true,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-progress-ack-fail-closed-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-progress-ack-fail-closed".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy_with_scripts(
            &proxy_sock,
            &backend_sock,
            vec![
                MemberTurnInterceptScript::ControlAck,
                MemberTurnInterceptScript::UnsupportedWorkerEvent {
                    event_class: "fork_command".to_string(),
                    message: "not in packet 3".to_string(),
                },
                MemberTurnInterceptScript::UnsupportedWorkerEvent {
                    event_class: "control_directive".to_string(),
                    message: "not in packet 3".to_string(),
                },
            ],
        );

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let _member_orchestrator_participant_id = member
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

    let send_progress_ack = |request_id: &str, idempotency_key: &str, thread_id: &str| {
        send_internal_toolbox_world_dispatch_request(
            &toolbox_path,
            &serde_json::json!({
                "request_id": request_id,
                "idempotency_key": idempotency_key,
                "orchestration_session_id": orchestration_session_id.clone(),
                "caller_participant_id": orchestrator_participant_id.clone(),
                "action": "continue_world_worker",
                "mode": "retained",
                "target_backend_id": "cli:codex-world",
                "target_participant_id": member_participant_id.clone(),
                "world_id": world_id.clone(),
                "world_generation": world_generation,
                "payload": {
                    "payload_kind": "worker_continue_progress_ack",
                    "thread_id": thread_id,
                }
            }),
        )
    };

    let control_ack_response = send_progress_ack(
        "req_toolbox_progress_ack_control_ack",
        "idem_toolbox_progress_ack_control_ack",
        "thread-progress-46-control-ack",
    );
    assert_eq!(
        control_ack_response.get("ok").and_then(Value::as_bool),
        Some(false)
    );
    assert!(
        control_ack_response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported progress_ack payloads must fail at argument validation before control_ack worker-event handling: {control_ack_response:#?}"
    );

    let fork_command_response = send_progress_ack(
        "req_toolbox_progress_ack_fork_command",
        "idem_toolbox_progress_ack_fork_command",
        "thread-progress-46-fork-command",
    );
    assert_eq!(
        fork_command_response.get("ok").and_then(Value::as_bool),
        Some(false)
    );
    assert!(
        fork_command_response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported progress_ack payloads must fail at argument validation before deferred fork_command handling: {fork_command_response:#?}"
    );

    let control_directive_response = send_progress_ack(
        "req_toolbox_progress_ack_control_directive",
        "idem_toolbox_progress_ack_control_directive",
        "thread-progress-46-control-directive",
    );
    assert_eq!(
        control_directive_response
            .get("ok")
            .and_then(Value::as_bool),
        Some(false)
    );
    assert!(
        control_directive_response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported progress_ack payloads must fail at argument validation before deferred control_directive handling: {control_directive_response:#?}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "progress_ack fail-closed coverage must keep reusing the retained member instead of relaunching it: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        0,
        "unsupported progress_ack payloads must fail before submitting any retained member turn: {intercepted_turns:#?}"
    );
    drop(intercepted_turns);

    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "progress_ack fail-closed coverage must not persist durable obligations"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_control_ack_fail_closed_for_invalid_contexts_and_out_of_scope_worker_events()
{
    let temp = repl_fixture_dir("substrate-c3-toolbox-control-ack-fail-closed-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "continue_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: true,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-control-ack-fail-closed-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-control-ack-fail-closed".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let unsupported_worker_event_cases = [
        ("fork_command", "thread-control-44-unsupported-fork-command"),
        (
            "control_directive",
            "thread-control-44-unsupported-control-directive",
        ),
        (
            "attention_required",
            "thread-control-44-unsupported-attention-required",
        ),
    ];
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy_with_scripts(
            &proxy_sock,
            &backend_sock,
            vec![
                MemberTurnInterceptScript::ControlAck,
                MemberTurnInterceptScript::DriftedControlAckWorldId("world-drifted".to_string()),
                MemberTurnInterceptScript::UnsupportedWorkerEvent {
                    event_class: unsupported_worker_event_cases[0].0.to_string(),
                    message: "not in slice 44".to_string(),
                },
                MemberTurnInterceptScript::UnsupportedWorkerEvent {
                    event_class: unsupported_worker_event_cases[1].0.to_string(),
                    message: "not in slice 44".to_string(),
                },
                MemberTurnInterceptScript::UnsupportedWorkerEvent {
                    event_class: unsupported_worker_event_cases[2].0.to_string(),
                    message: "not in slice 44".to_string(),
                },
            ],
        );

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
        member_orchestrator_participant_id, orchestrator_participant_id,
        "Packet 3 fail-closed coverage must keep exact retained-worker ownership"
    );

    let send_request = |request_id: &str, idempotency_key: &str, payload: serde_json::Value| {
        send_internal_toolbox_world_dispatch_request(
            &toolbox_path,
            &serde_json::json!({
                "request_id": request_id,
                "idempotency_key": idempotency_key,
                "orchestration_session_id": orchestration_session_id.clone(),
                "caller_participant_id": orchestrator_participant_id.clone(),
                "action": "continue_world_worker",
                "mode": "retained",
                "target_backend_id": "cli:codex-world",
                "target_participant_id": member_participant_id.clone(),
                "world_id": world_id.clone(),
                "world_generation": world_generation,
                "payload": payload,
            }),
        )
    };

    let generic_continue_response = send_request(
        "req_toolbox_control_ack_invalid_context",
        "idem_toolbox_control_ack_invalid_context",
        serde_json::json!({
            "payload_kind": "worker_continue",
            "prompt": "continue current work",
            "thread_id": "thread-generic-44"
        }),
    );
    assert_eq!(
        generic_continue_response.get("ok").and_then(Value::as_bool),
        Some(false)
    );
    assert!(
        generic_continue_response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "unsupported_worker_event_class: continue_world_worker accepts control_ack only for typed control_directive delivery"
            )),
        "generic continue must fail closed for control_ack: {generic_continue_response:#?}"
    );

    let world_drift_response = send_request(
        "req_toolbox_control_ack_world_drift",
        "idem_toolbox_control_ack_world_drift",
        serde_json::json!({
            "payload_kind": "worker_continue_control_directive",
            "directive_kind": "prepare_handoff",
            "directive_text": "timing:before_stop",
            "thread_id": "thread-control-44-drift"
        }),
    );
    assert_eq!(
        world_drift_response.get("ok").and_then(Value::as_bool),
        Some(false)
    );
    assert!(
        world_drift_response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported typed control_directive payloads must fail at argument validation before world-drift routing is considered: {world_drift_response:#?}"
    );

    for (event_class, thread_id) in unsupported_worker_event_cases {
        let unsupported_event_response = send_request(
            &format!("req_toolbox_control_ack_unsupported_label_{event_class}"),
            &format!("idem_toolbox_control_ack_unsupported_label_{event_class}"),
            serde_json::json!({
                "payload_kind": "worker_continue_control_directive",
                "directive_kind": "prepare_handoff",
                "directive_text": "timing:before_stop",
                "thread_id": thread_id,
            }),
        );
        assert_eq!(
            unsupported_event_response
                .get("ok")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert!(
            unsupported_event_response
                .get("error")
                .and_then(Value::as_str)
                .is_some_and(|error| error.contains(
                    "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
                )),
            "unsupported typed control_directive payloads must fail at argument validation before worker-event-class handling for {event_class}: {unsupported_event_response:#?}"
        );
    }

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "Packet 3 fail-closed proofs must keep reusing the retained member instead of relaunching it: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        1,
        "only the in-contract generic continue payload should reach the retained member-turn seam: {intercepted_turns:#?}"
    );
    for submit in intercepted_turns.iter() {
        assert_eq!(submit.orchestration_session_id, orchestration_session_id);
        assert_eq!(submit.participant_id, member_participant_id);
        assert_eq!(
            submit.orchestrator_participant_id,
            member_orchestrator_participant_id
        );
        assert_eq!(submit.backend_id, "cli:codex-world");
        assert_eq!(submit.world_id, world_id);
        assert_eq!(submit.world_generation, world_generation);
    }
    drop(intercepted_turns);

    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "Packet 3 fail-closed routing proofs must not persist durable obligations"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_fork_command_reuses_retained_fork_bootstrap_with_explicit_lineage() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-fork-command-success-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "continue_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: true,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-fork-command-success-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-toolbox-fork-source".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-toolbox-fork-child".to_string(),
                exit_code_on_cancel: 130,
            },
        ],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy_with_scripts_and_fork_child_persistence(
            &proxy_sock,
            &backend_sock,
            vec![MemberTurnInterceptScript::GenericReply],
            Some(ForkChildPersistenceConfig {
                substrate_home: substrate_home.clone(),
                child_session_handle_id: "session-toolbox-fork-child".to_string(),
            }),
        );

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let source_member = &live_members[0];
    let source_participant_id = source_member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("source participant_id")
        .to_string();
    let source_orchestrator_participant_id = source_member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("source orchestrator_participant_id")
        .to_string();
    let world_id = source_member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("source world_id")
        .to_string();
    let world_generation = source_member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("source world_generation");
    assert_eq!(
        source_orchestrator_participant_id, orchestrator_participant_id,
        "fork-command routing must preserve exact retained-worker ownership"
    );

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_fork_command",
            "idempotency_key": "idem_toolbox_fork_command",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "continue_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": source_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_continue_fork_command",
                "child_prompt": "Investigate the flaky Linux replay trace.",
                "fork_reason": "parallelize_investigation",
                "fork_strategy": "exact_source_retained",
                "thread_id": "thread-fork-command-45"
            }
        }),
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "unsupported fork-command payloads must fail before launching any additional retained child bootstrap: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        0,
        "unsupported fork-command payloads must fail before submitting any retained member turn: {intercepted_turns:#?}"
    );
    drop(intercepted_turns);

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported fork-command payloads must fail closed at the frozen host-tool contract boundary: {response:#?}"
    );

    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "fork-command routing must not persist durable obligations when the child allocation succeeds"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_fork_command_rejects_live_retained_worker_cap_before_delivery() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-fork-command-cap-deny-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "continue_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 1,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: true,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-fork-command-cap-deny-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-fork-source".to_string(),
            exit_code_on_cancel: 130,
        }],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy(&proxy_sock, &backend_sock);

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let source_member = &live_members[0];
    let source_participant_id = source_member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("source participant_id")
        .to_string();
    let world_id = source_member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("source world_id")
        .to_string();
    let world_generation = source_member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("source world_generation");

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_fork_command_live_cap",
            "idempotency_key": "idem_toolbox_fork_command_live_cap",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "continue_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": source_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_continue_fork_command",
                "child_prompt": "Investigate the flaky Linux replay trace.",
                "fork_reason": "parallelize_investigation",
                "fork_strategy": "exact_source_retained",
                "thread_id": "thread-fork-command-cap-deny-45"
            }
        }),
    );

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported fork-command payloads must fail at the frozen host-tool contract boundary before concurrency-cap checks: {response:#?}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "fork-command capacity denial must fail before launching a retained child bootstrap: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        0,
        "fork-command capacity denial must fail before submitting any retained member turn: {intercepted_turns:#?}"
    );
    drop(intercepted_turns);

    let live_participants_after = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
    );
    assert_eq!(
        live_participants_after.len(),
        2,
        "pre-delivery fork-command cap denial must not register any additional authoritative participant: {live_participants_after:?}"
    );
    let live_members_after = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(3),
    );
    assert_eq!(
        live_members_after
            .iter()
            .filter(|manifest| {
                manifest.get("participant_id").and_then(Value::as_str)
                    == Some(source_participant_id.as_str())
            })
            .count(),
        1,
        "pre-delivery fork-command cap denial must leave only the exact retained source authoritative-live: {live_members_after:?}"
    );

    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "pre-delivery fork-command cap denial must not persist durable obligations"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_fork_command_fail_closed_before_child_registration() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-fork-command-fail-closed-");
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
    write_member_runtime_policy_with_world_dispatch_control_directives(
        &substrate_home,
        WorldDispatchPolicyArgs {
            require_world: true,
            member_backend_id: "cli:codex-world",
            enabled: true,
            allowed_backends: &["cli:codex-world"],
            allowed_actions: &["spawn_world_worker", "continue_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: true,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-fork-command-fail-closed-");
    let backend_sock = sock_temp.path().join("backend-world.sock");
    let proxy_sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &backend_sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-toolbox-fork-source".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ExitWithoutReady { exit_code: 73 },
        ],
    );
    wait_for_socket_path(&backend_sock, Duration::from_secs(2));
    let records = server.records();
    let (member_turn_submits, proxy_shutdown, proxy_thread) =
        start_member_turn_intercept_proxy_with_scripts(
            &proxy_sock,
            &backend_sock,
            vec![MemberTurnInterceptScript::GenericReply],
        );

    let mut repl = PtyRepl::spawn(
        &project,
        &home,
        &substrate_home,
        &proxy_sock,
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let source_member = &live_members[0];
    let source_participant_id = source_member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("source participant_id")
        .to_string();
    let world_id = source_member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("source world_id")
        .to_string();
    let world_generation = source_member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("source world_generation");

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_fork_command",
            "idempotency_key": "idem_toolbox_fork_command",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "continue_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": source_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_continue_fork_command",
                "child_prompt": "Investigate the flaky Linux replay trace.",
                "fork_reason": "parallelize_investigation",
                "fork_strategy": "exact_source_retained",
                "thread_id": "thread-fork-command-45"
            }
        }),
    );

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains(
                "invalid_tool_arguments: tool continue_world_worker received arguments that do not match the frozen contract"
            )),
        "unsupported fork-command payloads must fail at the frozen host-tool contract boundary before any bootstrap failure path: {response:#?}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "unsupported fork-command payloads must fail before attempting any retained child bootstrap: {guard:#?}"
    );
    drop(guard);

    let intercepted_turns = member_turn_submits
        .lock()
        .expect("lock intercepted member turn submits");
    assert_eq!(
        intercepted_turns.len(),
        0,
        "unsupported fork-command payloads must fail before submitting any retained member turn: {intercepted_turns:#?}"
    );
    drop(intercepted_turns);

    let live_participants_after = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
    );
    assert_eq!(
        live_participants_after.len(),
        2,
        "pre-registration fork-command failure must not register an additional authoritative participant: {live_participants_after:?}"
    );
    let live_members_after = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(3),
    );
    assert_eq!(
        live_members_after
            .iter()
            .filter(|manifest| manifest.get("participant_id").and_then(Value::as_str) == Some(source_participant_id.as_str()))
            .count(),
        1,
        "pre-registration fork-command failure must leave only the exact retained source authoritative-live: {live_members_after:?}"
    );

    let obligations_dir = canonical_obligations_dir(&substrate_home, &orchestration_session_id);
    let obligation_count = fs::read_dir(&obligations_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .count();
    assert_eq!(
        obligation_count, 0,
        "pre-registration fork-command failure must not persist durable obligations"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    proxy_shutdown.store(true, Ordering::SeqCst);
    proxy_thread
        .join()
        .expect("join member turn intercept proxy");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_rejects_stale_attached_host_owner_before_delivery() {
    let temp = repl_fixture_dir("substrate-c3-toolbox-stop-stale-attached-owner-");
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
            allowed_actions: &["spawn_world_worker", "stop_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-stop-stale-attached-owner-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-stop-stale-attached-owner".to_string(),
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
    );
    let orchestrator = authoritative_live_participant_manifest_for_backend(
        &live_participants,
        "cli:claude_code-host",
    );
    let stale_orchestrator_participant_id = orchestrator
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("orchestrator participant_id")
        .to_string();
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
        member_orchestrator_participant_id, stale_orchestrator_participant_id,
        "stale-owner regression fixture must begin with the retained worker bound to the original attached host"
    );

    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    let mut persisted_session = read_orchestration_session(&session_path);
    let mut stale_orchestrator =
        read_participant_manifest(&substrate_home, &stale_orchestrator_participant_id);
    let successor_participant_id = format!("{stale_orchestrator_participant_id}_successor");
    let successor_uaa_session_id = "uaa_toolbox_stop_stale_owner_successor";

    let mut successor = stale_orchestrator.clone();
    successor["participant_id"] = Value::String(successor_participant_id.clone());
    successor["resumed_from_participant_id"] =
        Value::String(stale_orchestrator_participant_id.clone());
    successor["internal"]["uaa_session_id"] = Value::String(successor_uaa_session_id.to_string());
    successor["internal"]["attached_client_present"] = Value::Bool(true);
    successor["internal"]["resume_eligible"] = Value::Bool(true);

    stale_orchestrator["internal"]["attached_client_present"] = Value::Bool(false);
    stale_orchestrator["internal"]["resume_eligible"] = Value::Bool(true);

    persisted_session["active_session_handle_id"] = Value::String(successor_participant_id.clone());
    persisted_session["attached_participant_id"] = Value::String(successor_participant_id.clone());
    persisted_session["posture"] = Value::String("active_attached".to_string());
    if let Some(contract) = persisted_session
        .get_mut("host_attach_contract")
        .and_then(Value::as_object_mut)
    {
        contract.insert(
            "continuity_uaa_session_id".to_string(),
            Value::String(successor_uaa_session_id.to_string()),
        );
    }

    fs::write(
        &session_path,
        serde_json::to_vec_pretty(&persisted_session)
            .expect("serialize persisted successor session"),
    )
    .expect("persist successor session truth");
    fs::write(
        canonical_participant_path(
            &substrate_home,
            &orchestration_session_id,
            &stale_orchestrator_participant_id,
        ),
        serde_json::to_vec_pretty(&stale_orchestrator)
            .expect("serialize stale orchestrator participant"),
    )
    .expect("persist stale orchestrator participant");
    fs::write(
        canonical_participant_path(
            &substrate_home,
            &orchestration_session_id,
            &successor_participant_id,
        ),
        serde_json::to_vec_pretty(&successor)
            .expect("serialize successor orchestrator participant"),
    )
    .expect("persist successor orchestrator participant");

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_stop_stale_attached_owner",
            "idempotency_key": "idem_toolbox_stop_stale_attached_owner",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": stale_orchestrator_participant_id.clone(),
            "action": "stop_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_stop"
            }
        }),
    );

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.starts_with("caller_not_authoritative:")),
        "stale attached-host owner rejection must preserve the stale-authority wording floor: {response:#?}"
    );
    assert_eq!(
        response.get("error").and_then(Value::as_str),
        Some(
            format!(
                "caller_not_authoritative: orchestration session {} authoritative orchestrator participant is {} not {}",
                orchestration_session_id,
                successor_participant_id,
                stale_orchestrator_participant_id
            )
            .as_str()
        ),
        "stale attached-host owner stop requests must fail at the authoritative caller gate"
    );
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| !error.contains("owner_unreachable")),
        "stale attached-host owner rejection must stay explanation-ready instead of collapsing into generic transport handling: {response:#?}"
    );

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
        "stale attached-host owner rejection must leave the exact retained worker authoritative-live"
    );
    let member_after = read_participant_manifest(&substrate_home, &member_participant_id);
    assert_eq!(
        member_after.get("state").and_then(Value::as_str),
        Some("ready"),
        "pre-delivery stale owner rejection must not stop the retained worker: {member_after:?}"
    );
    assert!(
        member_after
            .pointer("/internal/termination_reason")
            .is_none_or(Value::is_null),
        "pre-delivery stale owner rejection must not persist stop closeout state: {member_after:?}"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_treats_disappearing_private_stop_delivery_as_fail_closed()
{
    let temp = repl_fixture_dir("substrate-c3-toolbox-stop-disappearing-private-delivery-");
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
            allowed_actions: &["spawn_world_worker", "stop_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-stop-disappearing-private-delivery-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-stop-disappearing-private-delivery".to_string(),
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let world_id = member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("member world_id")
        .to_string();
    let world_generation = member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("member world_generation");

    let stop_transport_path = private_stop_transport_path_for_home(
        &substrate_home,
        &orchestration_session_id,
        &member_participant_id,
    );
    wait_for_socket_path(&stop_transport_path, Duration::from_secs(3));
    fs::remove_file(&stop_transport_path).unwrap_or_else(|_| {
        panic!(
            "remove disappearing private stop transport fixture {}",
            stop_transport_path.display()
        )
    });
    assert!(
        !stop_transport_path.exists(),
        "disappearing private stop delivery fixture must remove the published socket path"
    );

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_stop_disappearing_private_delivery",
            "idempotency_key": "idem_toolbox_stop_disappearing_private_delivery",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "stop_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_stop"
            }
        }),
    );

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    let error = response
        .get("error")
        .and_then(Value::as_str)
        .expect("disappearing private stop delivery must surface an error");
    assert!(
        response
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains("missing_transport:")),
        "disappearing private stop delivery must surface the stable missing_transport wording: {response:#?}"
    );
    assert!(
        error.contains(
            format!(
                "owner_unreachable: recovery_failed: failed to deliver stop_world_worker to retained worker {}",
                member_participant_id
            )
            .as_str()
        ),
        "disappearing private stop delivery must stay fail-closed instead of claiming durable stop success: {response:#?}"
    );
    assert!(
        error.contains("failed to connect to private stop transport"),
        "disappearing private stop delivery must preserve the missing-transport wording floor: {response:#?}"
    );
    assert!(
        error.contains("No such file or directory"),
        "disappearing private stop delivery must keep the path-missing transport explanation distinct from refused transport: {response:#?}"
    );
    assert!(
        error.contains("durable stop closeout was not observed"),
        "disappearing private stop delivery must explain that durable stopped proof never arrived: {response:#?}"
    );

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
        "failed private stop delivery must leave the exact retained worker authoritative-live"
    );
    let member_after = read_participant_manifest(&substrate_home, &member_participant_id);
    assert_eq!(
        member_after.get("state").and_then(Value::as_str),
        Some("ready"),
        "disappearing private stop delivery must not mark the retained worker stopped: {member_after:?}"
    );
    assert!(
        member_after
            .pointer("/internal/termination_reason")
            .is_none_or(Value::is_null),
        "failed private stop delivery must not persist durable stop closeout state: {member_after:?}"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.execute_cancel_requests.len(),
        0,
        "disappearing private stop delivery must not fabricate downstream cancel delivery as durable stop success: {guard:#?}"
    );
    drop(guard);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_keeps_refused_transport_text_distinct_from_missing_transport(
) {
    let temp = repl_fixture_dir("substrate-c3-toolbox-stop-refused-private-delivery-");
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
            allowed_actions: &["spawn_world_worker", "stop_world_worker"],
            allowed_modes: &["retained"],
            max_live_retained_workers: 8,
            control_directives_allowed: false,
            progress_acks_allowed: false,
            fork_commands_allowed: false,
        },
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-stop-refused-private-delivery-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-stop-refused-private-delivery".to_string(),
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let world_id = member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("member world_id")
        .to_string();
    let world_generation = member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("member world_generation");

    let stop_transport_path = private_stop_transport_path_for_home(
        &substrate_home,
        &orchestration_session_id,
        &member_participant_id,
    );
    wait_for_socket_path(&stop_transport_path, Duration::from_secs(3));
    fs::remove_file(&stop_transport_path).unwrap_or_else(|_| {
        panic!(
            "unlink live stop transport before refused-transport fixture {}",
            stop_transport_path.display()
        )
    });
    let stale_listener = UnixListener::bind(&stop_transport_path).unwrap_or_else(|_| {
        panic!(
            "bind refused-transport stale stop socket fixture {}",
            stop_transport_path.display()
        )
    });
    drop(stale_listener);
    assert!(
        stop_transport_path.exists(),
        "refused-transport fixture must leave a stale socket path behind"
    );

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_stop_refused_private_delivery",
            "idempotency_key": "idem_toolbox_stop_refused_private_delivery",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "stop_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_stop"
            }
        }),
    );

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        response
            .pointer("/outcome/outcome_kind")
            .and_then(Value::as_str),
        Some("stop_world_worker"),
        "refused private stop delivery should now complete through detached durable closeout on the exact same-caller stop seam: {response:#?}"
    );
    assert_eq!(
        response
            .pointer("/outcome/target_participant_id")
            .and_then(Value::as_str),
        Some(member_participant_id.as_str())
    );
    assert!(
        response
            .pointer("/outcome/summary")
            .and_then(Value::as_str)
            .is_some_and(|summary| summary.contains("detached durable closeout")),
        "refused private stop delivery should disclose detached durable closeout after the stale exact-target stop socket refuses: {response:#?}"
    );

    let member_after = read_participant_manifest(&substrate_home, &member_participant_id);
    assert_eq!(
        member_after.get("state").and_then(Value::as_str),
        Some("stopped"),
        "refused private stop delivery should persist durable stopped state through detached closeout: {member_after:?}"
    );
    assert!(
        member_after
            .pointer("/internal/termination_reason")
            .and_then(Value::as_str)
            .is_some_and(|reason| reason.contains("stopped")),
        "refused private stop delivery should persist the detached durable stop closeout proof: {member_after:?}"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_internal_toolbox_stop_world_worker_keeps_caller_result_failed_when_later_state_reads_stopped()
{
    let temp = repl_fixture_dir("substrate-c3-toolbox-stop-missing-terminal-proof-");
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

    let sock_temp = short_socket_dir("sub-c3ws-toolbox-stop-missing-terminal-proof-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
            session_handle_id: "session-toolbox-stop-missing-terminal-proof".to_string(),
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

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");

    let live_participants = authoritative_live_participant_manifests_for_session(
        &substrate_home,
        &orchestration_session_id,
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
    let world_id = member
        .get("world_id")
        .and_then(Value::as_str)
        .expect("member world_id")
        .to_string();
    let world_generation = member
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("member world_generation");

    let stop_transport_path = private_stop_transport_path_for_home(
        &substrate_home,
        &orchestration_session_id,
        &member_participant_id,
    );
    wait_for_socket_path(&stop_transport_path, Duration::from_secs(3));
    fs::remove_file(&stop_transport_path).unwrap_or_else(|_| {
        panic!(
            "remove missing-terminal-proof stop transport fixture {}",
            stop_transport_path.display()
        )
    });
    assert!(
        !stop_transport_path.exists(),
        "missing-terminal-proof fixture must remove the published stop socket path"
    );

    let response = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_stop_missing_terminal_proof",
            "idempotency_key": "idem_toolbox_stop_missing_terminal_proof",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id.clone(),
            "action": "stop_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id.clone(),
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_stop"
            }
        }),
    );

    assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    let error = response
        .get("error")
        .and_then(Value::as_str)
        .expect("missing terminal proof must surface an error");
    assert!(
        error.contains("owner_unreachable: recovery_failed:"),
        "missing terminal proof must surface the stable recovery_failed wording: {response:#?}"
    );
    assert!(
        error.contains("durable stop closeout was not observed"),
        "missing terminal proof must fail closed instead of claiming durable stop success: {response:#?}"
    );

    let later_ts = "2026-07-03T00:00:00Z";
    let participant_path = canonical_participant_path(
        &substrate_home,
        &orchestration_session_id,
        &member_participant_id,
    );
    let mut later_member = read_participant_manifest(&substrate_home, &member_participant_id);
    later_member["state"] = Value::String("stopped".to_string());
    later_member["last_transition_at"] = Value::String(later_ts.to_string());
    later_member["internal"]["terminal_observed_at"] = Value::String(later_ts.to_string());
    later_member["internal"]["termination_reason"] =
        Value::String("later_read_side_stop".to_string());
    fs::write(
        participant_path,
        serde_json::to_vec_pretty(&later_member).expect("serialize later stopped participant"),
    )
    .expect("persist later stopped participant");

    let later_inspect = send_internal_toolbox_world_dispatch_request(
        &toolbox_path,
        &serde_json::json!({
            "request_id": "req_toolbox_inspect_after_failed_stop",
            "idempotency_key": "idem_toolbox_inspect_after_failed_stop",
            "orchestration_session_id": orchestration_session_id.clone(),
            "caller_participant_id": orchestrator_participant_id,
            "action": "inspect_world_worker",
            "mode": "retained",
            "target_backend_id": "cli:codex-world",
            "target_participant_id": member_participant_id.clone(),
            "world_id": world_id,
            "world_generation": world_generation,
            "payload": {
                "payload_kind": "worker_inspect"
            }
        }),
    );
    assert_eq!(
        later_inspect.get("ok").and_then(Value::as_bool),
        Some(true),
        "later inspect should surface the changed read-side worker state without reinterpreting the earlier failed stop episode: {later_inspect:#?}"
    );
    assert_eq!(
        later_inspect
            .pointer("/outcome/snapshot/participant_state")
            .and_then(Value::as_str),
        Some("stopped"),
        "later inspect must be able to observe a stopped worker after the failed stop episode"
    );
    assert_eq!(
        later_inspect
            .pointer("/outcome/snapshot/authoritative_live")
            .and_then(Value::as_bool),
        Some(false),
        "later inspect must report that the retained worker is no longer authoritative-live"
    );
    assert_eq!(
        response.get("ok").and_then(Value::as_bool),
        Some(false),
        "later inspect-state observation must not retroactively convert the earlier caller-visible stop result into success"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_world_turn_relaunches_exact_backend_after_world_restart() {
    let temp = repl_fixture_dir("substrate-c3-targeted-world-relaunch-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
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
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-targeted-world-relaunch-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-first-member".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-replacement-member".to_string(),
                exit_code_on_cancel: 130,
            },
        ],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");
    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");
    let first_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let first_member = &first_live_members[0];
    let first_member_id = first_member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("first member participant_id")
        .to_string();
    let orchestrator_participant_id = first_member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("member orchestrator_participant_id")
        .to_string();

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("::cli:codex-world second");
    let alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(30),
    );
    wait_for_min_member_dispatch_requests(&records, 2, Duration::from_secs(3));
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after replacement launch turn");

    let replacement_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let replacement = &replacement_live_members[0];
    let replacement_id = replacement
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("replacement participant_id")
        .to_string();
    assert_ne!(
        replacement_id, first_member_id,
        "targeted follow-up after restart must relaunch a distinct exact-backend member runtime"
    );
    assert_eq!(
        replacement.get("world_generation").and_then(Value::as_u64),
        Some(1),
        "replacement member must bind to the new world generation"
    );
    assert_eq!(
        replacement.get("world_id").and_then(Value::as_str),
        alert.get("world_id").and_then(Value::as_str),
        "replacement member must bind to the replacement world id"
    );
    assert_eq!(
        replacement
            .get("orchestrator_participant_id")
            .and_then(Value::as_str),
        Some(orchestrator_participant_id.as_str()),
        "replacement member must preserve the retained-control seam"
    );
    assert_eq!(
        replacement
            .get("resumed_from_participant_id")
            .and_then(Value::as_str),
        Some(first_member_id.as_str()),
        "replacement member must preserve lineage to the stale exact-backend runtime"
    );

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_execs.len(),
        0,
        "targeted world follow-up must not fall back to shell/persistent exec after restart: {guard:#?}"
    );
    assert_eq!(
        guard.member_dispatch_requests.len(),
        2,
        "targeted world follow-up after restart must relaunch the exact backend slot once: {guard:#?}"
    );
    assert!(
        guard.member_turn_submit_requests.is_empty(),
        "replacement targeted turn should ride launch-time initial_prompt instead of a second typed submit: {guard:#?}"
    );
    let replacement_dispatch = guard
        .member_dispatch_requests
        .get(1)
        .and_then(|request| request.member_dispatch.as_ref())
        .expect("replacement member dispatch request");
    let replacement_dispatch = replacement_dispatch.common();
    assert_eq!(replacement_dispatch.initial_prompt, Some("second"));
    assert_eq!(
        replacement_dispatch.resolved_runtime.binary_path,
        replacement
            .pointer("/internal/resolved_binary_path")
            .and_then(Value::as_str)
            .expect("replacement resolved binary path"),
        "replacement member relaunch must use the retained parity subset for resolved runtime truth"
    );
    drop(guard);

    let stale = read_participant_manifest(&substrate_home, &first_member_id);
    assert_eq!(
        stale.get("state").and_then(Value::as_str),
        Some("invalidated"),
        "stale generation member must remain invalidated after targeted relaunch submit: {stale:?}"
    );
    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(&persisted, Some("wld_stub_0002"), Some(1));

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

    repl.send_line("::cli:claude_code-host resume active host");
    repl.wait_for_output(
        "submitted targeted follow-up turn to cli:claude_code-host",
        Duration::from_secs(3),
    )
    .expect("targeted host submit started");
    repl.wait_for_output(
        "targeted follow-up turn completed for cli:claude_code-host",
        Duration::from_secs(3),
    )
    .expect("targeted host submit completion");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after targeted host submit");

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
    let temp = repl_fixture_dir("substrate-c3-same-generation-member-reuse-");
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

    let sock_temp = short_socket_dir("sub-c3ws-member-reuse-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-first-member".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ExitWithoutReady { exit_code: 1 },
        ],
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
    let first_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let first_member_id = first_live_members[0]
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("first member participant_id")
        .to_string();

    repl.send_line("echo second");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    std::thread::sleep(Duration::from_millis(100));

    let members = world_member_manifests_for_session(&substrate_home, &orchestration_session_id);
    assert_eq!(
        members.len(),
        1,
        "same-generation second command must reuse the existing member instead of creating a sibling: {members:?}"
    );
    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(2),
    );
    let member = &live_members[0];
    assert_eq!(
        member.get("participant_id").and_then(Value::as_str),
        Some(first_member_id.as_str()),
        "same-generation second command must reuse the live member"
    );
    assert_eq!(
        member.get("world_generation").and_then(Value::as_u64),
        Some(0)
    );
    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "same-generation ordinary world commands must preserve the existing member instead of promptlessly relaunching it: {guard:#?}"
    );
    drop(guard);

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_targeted_codex_world_turn_after_parked_host_mismatch_remains_fail_closed() {
    let temp = repl_fixture_dir("substrate-c3-parked-host-targeted-world-mismatch-");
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

    let sock_temp = short_socket_dir("sub-c3ws-parked-host-targeted-world-mismatch-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");

    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let parked_session = wait_for_orchestration_session_posture(
        &substrate_home,
        &orchestration_session_id,
        "parked_resumable",
        Duration::from_secs(5),
    );
    let initial_world_id = parked_session
        .get("world_id")
        .and_then(Value::as_str)
        .expect("parked session world_id")
        .to_string();
    let initial_world_generation = parked_session
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("parked session world_generation");
    let recovered_world_id = format!("wld_targeted_fail_closed_{orchestration_session_id}");
    server.push_member_dispatch_script(MemberDispatchStreamScript::FailExactWorldIdMismatch {
        expected_world_id: recovered_world_id.clone(),
    });
    server.push_member_dispatch_script(MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
        session_handle_id: "session-targeted-world-should-not-retry".to_string(),
        exit_code_on_cancel: 130,
    });

    repl.send_line("::cli:codex-world stay fail closed");
    repl.wait_for_output("member_dispatch.world_id mismatch", Duration::from_secs(3))
        .expect("targeted world turn mismatch output");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("prompt after targeted world mismatch");
    std::thread::sleep(Duration::from_millis(150));

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "targeted ::cli:codex-world mismatch must fail closed without a retry attempt: {guard:#?}"
    );
    assert_eq!(
        guard.member_turn_submit_requests.len(),
        0,
        "targeted ::cli:codex-world mismatch must fail before submit-turn routing: {guard:#?}"
    );
    drop(guard);

    let persisted_session = read_orchestration_session(&orchestration_session_path(
        &substrate_home,
        &orchestration_session_id,
    ));
    assert_session_world_binding(
        &persisted_session,
        Some(initial_world_id.as_str()),
        Some(initial_world_generation),
    );
    assert!(
        authoritative_live_world_member_manifests_for_session(
            &substrate_home,
            &orchestration_session_id,
        )
        .is_empty(),
        "targeted ::cli:codex-world mismatch must not leave an authoritative live member"
    );
    assert_eq!(
        read_invocation_count(&host_invocation_count_path),
        1,
        "targeted world mismatch must not relaunch the parked host backend"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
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
    let temp = repl_fixture_dir("substrate-c3-world-restarted-binding-");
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
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-world-restarted-binding-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    repl.wait_for_output(
        "[shell] world restarted due to policy snapshot drift",
        Duration::from_secs(5),
    )
    .expect("world_restarted alert output");

    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(&persisted, Some("wld_stub_0002"), Some(1));

    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let events = read_trace(&trace_path);
    let alerts = alert_rows_by_code(&events, "world_restarted");
    assert_eq!(
        alerts.len(),
        1,
        "expected one world_restarted alert: {alerts:?}"
    );
    let alert = alerts[0];
    assert_eq!(
        alert
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id.as_str()),
        "world_restarted alert must retain the authoritative orchestration_session_id: {alert:?}"
    );
    assert_eq!(
        alert.get("world_id").and_then(Value::as_str),
        Some("wld_stub_0002"),
        "world_restarted alert must publish the replacement world binding: {alert:?}"
    );
    assert_eq!(
        alert.get("world_generation").and_then(Value::as_u64),
        Some(1),
        "world_restarted alert must publish the replacement world generation: {alert:?}"
    );
    assert_eq!(
        alert
            .pointer("/data/previous_world_id")
            .and_then(Value::as_str),
        Some("wld_stub_0001"),
        "world_restarted alert must retain the previous world_id: {alert:?}"
    );
    assert_eq!(
        alert.pointer("/data/new_world_id").and_then(Value::as_str),
        Some("wld_stub_0002"),
        "world_restarted alert must retain the replacement world_id: {alert:?}"
    );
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
    let temp = repl_fixture_dir("substrate-c3-world-restart-invalidates-stale-members-");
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
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-world-restart-invalidates-stale-members-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    let initial_session = read_orchestration_session(&session_path);
    let world_id = initial_session
        .get("world_id")
        .and_then(Value::as_str)
        .expect("initial world_id")
        .to_string();
    let orchestrator_participant_id = initial_session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .expect("active_session_handle_id")
        .to_string();

    let stale_member_ids = (0..256)
        .map(|idx| format!("ash_member_stale_{idx:03}"))
        .collect::<Vec<_>>();
    for participant_id in &stale_member_ids {
        write_live_world_member_manifest(
            &substrate_home,
            &orchestration_session_id,
            participant_id,
            &orchestrator_participant_id,
            &world_id,
            0,
        );
    }

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    let alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(30),
    );
    assert_eq!(
        alert.get("world_generation").and_then(Value::as_u64),
        Some(1),
        "world_restarted alert must publish replacement generation: {alert:?}"
    );

    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(&persisted, Some("wld_stub_0002"), Some(1));
    assert!(
        live_world_member_generations_for_session(&substrate_home, &orchestration_session_id)
            .is_empty(),
        "stale generation members must not remain authoritative-live after restart"
    );
    for participant_id in &stale_member_ids {
        let manifest = read_participant_manifest(&substrate_home, participant_id);
        assert_eq!(
            manifest.get("state").and_then(Value::as_str),
            Some("invalidated"),
            "stale member must be invalidated: {manifest:?}"
        );
        assert_eq!(
            manifest
                .pointer("/internal/termination_reason")
                .and_then(Value::as_str),
            Some("world generation invalidated by replacement binding"),
            "stale member invalidation reason must explain generation rollover: {manifest:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_launches_live_member_replacement_on_new_generation() {
    let temp = repl_fixture_dir("substrate-c3-world-restart-live-member-replacement-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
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
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-live-member-replacement-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-first-member".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-replacement-member".to_string(),
                exit_code_on_cancel: 130,
            },
        ],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");
    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");
    let first_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let first_member = &first_live_members[0];
    let first_member_id = first_member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("first member participant_id")
        .to_string();
    let orchestrator_participant_id = first_member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("member orchestrator_participant_id")
        .to_string();

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    let alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(30),
    );
    wait_for_min_records(&records, 1, 2, Duration::from_secs(3));
    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "ordinary restart must not cold-launch a replacement member runtime on the ordinary command lane: {guard:#?}"
    );
    assert_eq!(
        guard.persistent_execs.len(),
        1,
        "ordinary restart should only execute the follow-up world command after the replacement world starts: {guard:#?}"
    );
    drop(guard);

    let replacement_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(5),
    );
    assert!(
        replacement_live_members.is_empty(),
        "ordinary restart must leave honest absence until a later targeted world turn resumes member continuity"
    );

    let stale = read_participant_manifest(&substrate_home, &first_member_id);
    assert_eq!(
        stale.get("state").and_then(Value::as_str),
        Some("invalidated"),
        "previous generation member must be invalidated after restart even when no replacement member is auto-launched: {stale:?}"
    );
    assert_eq!(
        stale
            .get("orchestrator_participant_id")
            .and_then(Value::as_str),
        Some(orchestrator_participant_id.as_str()),
        "stale member invalidation must preserve the retained-control seam identity: {stale:?}"
    );
    assert_eq!(
        alert.get("world_id").and_then(Value::as_str),
        Some("wld_stub_0002"),
        "restart alert must still publish the replacement world binding: {alert:?}"
    );
    assert_eq!(
        alert.get("world_generation").and_then(Value::as_u64),
        Some(1),
        "restart alert must still publish the replacement world generation: {alert:?}"
    );

    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(&persisted, Some("wld_stub_0002"), Some(1));

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_failed_member_replacement_leaves_honest_absence() {
    let temp = repl_fixture_dir("substrate-c3-world-restart-failed-member-replacement-");
    let home = temp.path().join("home");
    let project = temp.path().join("project");
    let substrate_home = home.join(".substrate");
    let trace_path = home.join(".substrate/trace.jsonl");
    fs::create_dir_all(&home).expect("create home");
    fs::create_dir_all(&project).expect("create project");
    fs::create_dir_all(&substrate_home).expect("create substrate home");
    fs::write(&trace_path, "").expect("seed trace");
    write_profile(&project);
    let fake_orchestrator = write_fake_claude_script(temp.path());
    let fake_member =
        write_fake_codex_script_first_success_then_fail_without_session_handle(temp.path());
    write_orchestrator_and_world_member_runtime_world_config(
        &substrate_home,
        &fake_orchestrator,
        &fake_member,
        "auto_restart",
    );

    admit_native_host_fixture(&substrate_home, CLAUDE_HOST_AND_CODEX_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-failed-member-replacement-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &sock,
        StreamBehavior::Normal,
        vec![
            MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                session_handle_id: "session-first-member".to_string(),
                exit_code_on_cancel: 130,
            },
            MemberDispatchStreamScript::ExitWithoutReady { exit_code: 1 },
        ],
    );
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:claude_code-host");
    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);

    launch_world_member_via_targeted_turn(&mut repl, &records, "cli:codex-world", "first");
    let first_live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    let first_member_id = first_live_members[0]
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("first member participant_id")
        .to_string();

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    let _alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(15),
    );
    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let guard = records.lock().expect("lock records");
    assert_eq!(
        guard.persistent_execs.len(),
        1,
        "ordinary restart must still execute the second world command without attempting a replacement member bootstrap: {guard:#?}"
    );
    assert!(
        guard.persistent_start_sessions.len() >= 2,
        "world restart should still allocate the replacement world before continuing ordinary world execution: {guard:#?}"
    );
    assert_eq!(
        guard.member_dispatch_requests.len(),
        1,
        "ordinary restart must not attempt a second member_dispatch even when the next member bootstrap would fail: {guard:#?}"
    );
    drop(guard);

    let live_members = wait_for_live_world_member_count(
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(5),
    );
    assert!(
        live_members.is_empty(),
        "replacement failure must leave no authoritative-live world member"
    );
    let stale = read_participant_manifest(&substrate_home, &first_member_id);
    assert_eq!(
        stale.get("state").and_then(Value::as_str),
        Some("invalidated"),
        "ordinary restart must not resurrect the stale member: {stale:?}"
    );
    assert!(
        world_member_manifests_for_session(&substrate_home, &orchestration_session_id)
            .into_iter()
            .all(|manifest| !participant_is_authoritative_live(&manifest)),
        "ordinary restart must leave honest absence rather than any authoritative-live member"
    );
    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(&persisted, Some("wld_stub_0002"), Some(1));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_missing_member_replacement_leaves_absence() {
    let temp = repl_fixture_dir("substrate-c3-world-restart-member-absence-");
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
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-world-restart-member-absence-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    let initial_session = read_orchestration_session(&session_path);
    write_live_world_member_manifest(
        &substrate_home,
        &orchestration_session_id,
        "ash_member_stale_only",
        initial_session
            .get("active_session_handle_id")
            .and_then(Value::as_str)
            .expect("active_session_handle_id"),
        initial_session
            .get("world_id")
            .and_then(Value::as_str)
            .expect("initial world_id"),
        0,
    );

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    let _alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(5),
    );
    assert!(
        live_world_member_generations_for_session(&substrate_home, &orchestration_session_id)
            .is_empty(),
        "missing member replacement must leave absence rather than stale liveness"
    );

    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let stale = read_participant_manifest(&substrate_home, "ash_member_stale_only");
    assert_eq!(
        stale.get("state").and_then(Value::as_str),
        Some("invalidated"),
        "stale member must remain invalidated when no replacement is created: {stale:?}"
    );
    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(&persisted, Some("wld_stub_0002"), Some(1));
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_replacement_generation_becomes_only_live_generation() {
    let temp = repl_fixture_dir("substrate-c3-world-restart-member-replacement-");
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
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-world-restart-member-replacement-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    let initial_session = read_orchestration_session(&session_path);
    let orchestrator_participant_id = initial_session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .expect("active_session_handle_id")
        .to_string();
    write_live_world_member_manifest(
        &substrate_home,
        &orchestration_session_id,
        "ash_member_old_generation",
        &orchestrator_participant_id,
        initial_session
            .get("world_id")
            .and_then(Value::as_str)
            .expect("initial world_id"),
        0,
    );

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    let alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(5),
    );
    let replacement_world_id = alert
        .get("world_id")
        .and_then(Value::as_str)
        .expect("replacement world_id")
        .to_string();
    let replacement_generation = alert
        .get("world_generation")
        .and_then(Value::as_u64)
        .expect("replacement world_generation");
    write_live_world_member_manifest(
        &substrate_home,
        &orchestration_session_id,
        "ash_member_new_generation",
        &orchestrator_participant_id,
        &replacement_world_id,
        replacement_generation,
    );
    assert_eq!(
        live_world_member_generations_for_session(&substrate_home, &orchestration_session_id),
        vec![("ash_member_new_generation".to_string(), 1)],
        "replacement generation must become the only authoritative-live world member generation"
    );

    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let stale = read_participant_manifest(&substrate_home, "ash_member_old_generation");
    assert_eq!(
        stale.get("state").and_then(Value::as_str),
        Some("invalidated"),
        "stale generation must not remain live after replacement is present: {stale:?}"
    );
    let persisted = read_orchestration_session(&session_path);
    assert_session_world_binding(
        &persisted,
        Some(replacement_world_id.as_str()),
        Some(replacement_generation),
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn c3_world_restart_keeps_same_agent_members_in_other_sessions_isolated() {
    let temp = repl_fixture_dir("substrate-c3-world-restart-cross-session-isolation-");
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
    write_orchestrator_runtime_world_config(&substrate_home, &fake_codex, "auto_restart");

    admit_native_host_fixture(&substrate_home, CODEX_HOST_AND_WORLD);
    set_fixture_net_allowed(&substrate_home, &[REPL_DRIFT_DOMAIN]);

    let sock_temp = short_socket_dir("sub-c3ws-cross-session-isolation-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    launch_host_runtime_via_targeted_turn(&mut repl, "cli:codex-host");
    repl.send_line("echo first");
    wait_for_min_records(&records, 1, 1, Duration::from_secs(3));
    repl.wait_for_output("first", Duration::from_secs(3))
        .expect("first command output");

    let orchestration_session_id = load_single_orchestration_session_id(&substrate_home);
    let session_path = orchestration_session_path(&substrate_home, &orchestration_session_id);
    let initial_session = read_orchestration_session(&session_path);
    let orchestrator_participant_id = initial_session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .expect("active_session_handle_id")
        .to_string();
    let initial_world_id = initial_session
        .get("world_id")
        .and_then(Value::as_str)
        .expect("initial world_id")
        .to_string();

    write_live_world_member_manifest(
        &substrate_home,
        &orchestration_session_id,
        "ash_member_current_session",
        &orchestrator_participant_id,
        &initial_world_id,
        0,
    );

    let other_orchestration_session_id = "orch_other_same_agent";
    write_live_world_member_manifest(
        &substrate_home,
        other_orchestration_session_id,
        "ash_member_other_session",
        "ash_other_orchestrator",
        "wld_other_0001",
        0,
    );
    assert_eq!(
        live_world_member_generations_for_session(&substrate_home, other_orchestration_session_id),
        vec![("ash_member_other_session".to_string(), 0)],
        "fixture must start with an independently live same-agent member in the other session"
    );

    set_fixture_net_allowed(&substrate_home, &[]);
    std::thread::sleep(Duration::from_millis(25));

    repl.send_line("echo second");
    let alert = wait_for_world_restarted_alert_without_stale_liveness(
        &trace_path,
        &substrate_home,
        &orchestration_session_id,
        0,
        Duration::from_secs(5),
    );
    assert_eq!(
        alert.get("world_generation").and_then(Value::as_u64),
        Some(1),
        "restart must still advance the active session generation: {alert:?}"
    );

    assert_eq!(
        live_world_member_generations_for_session(&substrate_home, &orchestration_session_id),
        Vec::<(String, u64)>::new(),
        "current-session stale members must be suppressed after restart"
    );
    assert_eq!(
        live_world_member_generations_for_session(&substrate_home, other_orchestration_session_id),
        vec![("ash_member_other_session".to_string(), 0)],
        "same-agent members in other orchestration sessions must stay isolated from current-session invalidation"
    );

    repl.wait_for_output("second", Duration::from_secs(3))
        .expect("second command output");
    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));

    let current = read_participant_manifest(&substrate_home, "ash_member_current_session");
    assert_eq!(
        current.get("state").and_then(Value::as_str),
        Some("invalidated"),
        "current-session stale member must be invalidated by the restart: {current:?}"
    );

    let other = read_participant_manifest(&substrate_home, "ash_member_other_session");
    assert_eq!(
        other.get("state").and_then(Value::as_str),
        Some("ready"),
        "same-agent member from another orchestration session must stay live: {other:?}"
    );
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

    let sock_temp = short_socket_dir("sub-c3ws-startup-bootstrap-cleanup-");
    let sock = sock_temp.path().join("world.sock");
    let server = ReplWorldAgentStub::start(&sock, StreamBehavior::Normal);
    let records = server.records();

    let mut repl = PtyRepl::spawn(&project, &home, &substrate_home, &sock, &[], &["--world"]);

    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_prompt(Duration::from_secs(2))
        .expect("initial prompt");
    repl.send_line("::cli:codex-host bootstrap should fail");
    wait_for_min_start_sessions_with_output(&repl, &records, 1, Duration::from_secs(3));

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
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

    let root = read_repl_authority_root(&substrate_home);
    let sessions = root["session_namespace_map"]
        .as_object()
        .expect("HSA sessions");
    assert!(sessions.len() <= 1, "at most one failed REPL session");
    if let Some((session_id, entry)) = sessions.iter().next() {
        let session = &entry["value"];
        assert_eq!(session["orchestration_session_id"], session_id.as_str());
        match entry["kind"].as_str() {
            Some("Authority") => assert_eq!(
                session.get("world_binding"),
                Some(&Value::Null),
                "failed bootstrap left a World binding on parent {session_id}"
            ),
            Some("StartTombstone") => (),
            kind => panic!("failed bootstrap left unresolved session {session_id}: {kind:?}"),
        }
    }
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
