#![cfg(any(target_os = "linux", target_os = "macos"))]

#[path = "support/mod.rs"]
mod support;

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde_json::{json, Value};
use serial_test::serial;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, Write};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use substrate_broker::Policy;
#[cfg(not(target_os = "linux"))]
use support::persist_runtime_alert_for_substrate_home;
use support::{binary_path, ensure_substrate_built, substrate_shell_driver};
#[cfg(target_os = "linux")]
use support::{
    wait_for_min_member_dispatch_requests, wait_for_min_member_turn_submit_requests,
    MemberDispatchStreamScript, ReplWorldAgentStub, StreamBehavior,
};
use tempfile::TempDir;

const PURE_AGENT_PROTOCOL: &str = "substrate.agent.session";
const CODEX_WORLD_GUEST_ENTRYPOINT: &str = "/var/lib/substrate/world-deps/bin/codex";
#[cfg(unix)]
const PRIVATE_STOP_UNIX_PATH_MAX: usize = 100;
const TOOLBOX_UNIX_PATH_FALLBACK_THRESHOLD: usize = 100;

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

struct AgentControlFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
    workspace_root: PathBuf,
    fake_world_deps_bin: PathBuf,
    fake_codex: PathBuf,
    fake_claude: PathBuf,
}

fn yaml_quoted_list(items: &[&str], indent: usize) -> String {
    let padding = " ".repeat(indent);
    items
        .iter()
        .map(|item| format!("{padding}- \"{item}\""))
        .collect::<Vec<_>>()
        .join("\n")
}

impl AgentControlFixture {
    fn new() -> Self {
        Self::new_with_fake_codex(write_fake_codex_script)
    }

    fn new_with_fake_codex(script_writer: fn(&Path) -> PathBuf) -> Self {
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
        let temp = tempfile::Builder::new()
            .prefix("sac-")
            .tempdir_in(&parent)
            .expect("allocate short temp dir");
        let home = temp.path().join("h");
        let substrate_home = temp.path().join("s");
        let workspace_root = temp.path().join("w");
        fs::create_dir_all(&home).expect("create HOME");
        fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
        fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
            .expect("secure SUBSTRATE_HOME fixture");
        fs::create_dir_all(substrate_home.join("shims")).expect("create shims dir");
        fs::create_dir_all(&workspace_root).expect("create workspace root");
        fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
        let fake_codex = script_writer(temp.path());
        let fake_world_deps_bin = temp.path().join("world-deps-bin");
        fs::create_dir_all(&fake_world_deps_bin).expect("create fake world deps bin");
        let fake_world_codex = fake_world_deps_bin.join("codex");
        fs::copy(&fake_codex, &fake_world_codex).expect("copy fake world codex");
        let mut world_codex_perms = fs::metadata(&fake_world_codex)
            .expect("fake world codex metadata")
            .permissions();
        world_codex_perms.set_mode(0o755);
        fs::set_permissions(&fake_world_codex, world_codex_perms)
            .expect("set fake world codex permissions");
        let fake_claude = write_fake_claude_script(temp.path());
        Self {
            _temp: temp,
            home,
            substrate_home,
            workspace_root,
            fake_world_deps_bin,
            fake_codex,
            fake_claude,
        }
    }

    fn new_selected() -> Self {
        let parent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .expect("selected fixture requires a private parent");
        let metadata = fs::symlink_metadata(&parent).expect("inspect selected fixture parent");
        assert!(
            parent.is_absolute()
                && metadata.is_dir()
                && metadata.uid() == unsafe { libc::geteuid() }
                && metadata.mode() & 0o022 == 0,
            "selected fixture parent must be an owned, non-writable directory: {parent:?}"
        );
        let temp = tempfile::Builder::new()
            .prefix("sac-")
            .tempdir_in(&parent)
            .expect("allocate short temp dir");
        let home = temp.path().join("h");
        let substrate_home = temp.path().join("s");
        let workspace_root = temp.path().join("w");
        fs::create_dir_all(&home).expect("create HOME");
        fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
        fs::create_dir_all(substrate_home.join("shims")).expect("create shims dir");
        fs::create_dir_all(&workspace_root).expect("create workspace root");
        fs::write(substrate_home.join("trace.jsonl"), "").expect("seed trace");
        let fake_codex = write_fake_codex_script(temp.path());
        let fake_world_deps_bin = temp.path().join("world-deps-bin");
        fs::create_dir_all(&fake_world_deps_bin).expect("create fake world deps bin");
        let fake_world_codex = fake_world_deps_bin.join("codex");
        fs::copy(&fake_codex, &fake_world_codex).expect("copy fake world codex");
        let mut world_codex_perms = fs::metadata(&fake_world_codex)
            .expect("fake world codex metadata")
            .permissions();
        world_codex_perms.set_mode(0o755);
        fs::set_permissions(&fake_world_codex, world_codex_perms)
            .expect("set fake world codex permissions");
        let fake_claude = write_fake_claude_script(temp.path());
        Self {
            _temp: temp,
            home,
            substrate_home,
            workspace_root,
            fake_world_deps_bin,
            fake_codex,
            fake_claude,
        }
    }

    fn command(&self) -> assert_cmd::Command {
        let mut cmd = substrate_shell_driver();
        cmd.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env(
                "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
                &self.fake_world_deps_bin,
            )
            .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
            .env("SHIM_TRACE_LOG", self.trace_path())
            .arg("--install-prefix")
            .arg(&self.substrate_home);
        cmd
    }

    fn selected_command(&self) -> assert_cmd::Command {
        self.command()
    }

    fn init_workspace_selected(&self) {
        fs::set_permissions(&self.substrate_home, fs::Permissions::from_mode(0o700))
            .expect("secure selected test prefix");
        let output = self
            .selected_command()
            .arg("workspace")
            .arg("init")
            .arg(&self.workspace_root)
            .arg("--force")
            .output()
            .expect("run workspace init");
        assert!(
            output.status.success(),
            "workspace init should succeed: {output:?}"
        );
    }

    #[cfg(target_os = "linux")]
    fn command_with_installed_invocation_witness(&self) -> assert_cmd::Command {
        ensure_substrate_built();
        let install_bin = self.substrate_home.join("bin");
        fs::create_dir_all(&install_bin).expect("create installed invocation bin");
        let witness = install_bin.join("substrate");
        if !witness.exists() {
            std::os::unix::fs::symlink(binary_path(), &witness)
                .expect("create installed invocation witness");
        }
        let mut cmd = assert_cmd::Command::new(witness);
        cmd.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env(
                "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
                &self.fake_world_deps_bin,
            )
            .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
            .env("SHIM_TRACE_LOG", self.trace_path())
            .env_remove("SHIM_ORIGINAL_PATH")
            .env_remove("SUBSTRATE_WORLD")
            .env_remove("SUBSTRATE_WORLD_ENABLED")
            .env_remove("SUBSTRATE_WORLD_ID")
            .env("SUBSTRATE_OVERRIDE_WORLD", "disabled");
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
            .expect("run workspace init");
        assert!(
            output.status.success(),
            "workspace init should succeed: {output:?}"
        );
    }

    fn write_runtime_inventory_with_member_backend(&self, member_agent_id: Option<&str>) {
        self.write_runtime_inventory_with_member_backend_and_world_dispatch(
            member_agent_id,
            true,
            &[
                "run_world_task",
                "spawn_world_worker",
                "continue_world_worker",
            ],
            &["ephemeral", "retained"],
            &[],
        );
    }

    #[cfg(target_os = "linux")]
    fn write_runtime_inventory_with_explicit_member_binary(
        &self,
        member_agent_id: &str,
        member_binary: &Path,
    ) {
        self.write_runtime_inventory_with_member_backend_and_world_dispatch(
            Some(member_agent_id),
            true,
            &[
                "run_world_task",
                "spawn_world_worker",
                "continue_world_worker",
            ],
            &["ephemeral", "retained"],
            &[],
        );
        fs::write(
            self.substrate_home.join("agents/codex.yaml"),
            cli_agent_file_v3_host_and_world("codex", &self.fake_codex, member_binary),
        )
        .unwrap_or_else(|_| {
            panic!("write placement-aware codex agent file with explicit world binary")
        });
    }

    fn write_runtime_inventory_with_member_backend_and_world_dispatch(
        &self,
        member_agent_id: Option<&str>,
        world_dispatch_enabled: bool,
        allowed_actions: &[&str],
        allowed_modes: &[&str],
        allowed_backends_override: &[&str],
    ) {
        fs::create_dir_all(self.substrate_home.join("agents")).expect("create agents dir");
        let forward_codex = member_agent_id == Some("codex-world");
        let orchestrator_agent_id = "codex-host";
        let host_backend_id = "cli:codex-host";
        let mut inventory_backends = vec![host_backend_id.to_string()];
        if let Some(member_agent_id) = member_agent_id {
            let member_backend_id = if member_agent_id.contains('-') {
                format!("cli:{member_agent_id}")
            } else {
                format!("cli:{member_agent_id}-world")
            };
            inventory_backends.push(member_backend_id);
        }
        let inventory_backends_refs = inventory_backends
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let inventory_backends_yaml = yaml_quoted_list(&inventory_backends_refs, 4);
        let dispatch_backends = if allowed_backends_override.is_empty() {
            inventory_backends.clone()
        } else {
            allowed_backends_override
                .iter()
                .map(|value| (*value).to_string())
                .collect()
        };
        let dispatch_backends_refs = dispatch_backends
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let dispatch_backends_yaml = yaml_quoted_list(&dispatch_backends_refs, 6);
        let dispatch_actions_yaml = yaml_quoted_list(allowed_actions, 6);
        let dispatch_modes_yaml = yaml_quoted_list(allowed_modes, 6);
        fs::write(
            self.substrate_home.join("config.yaml"),
            format!(
                "agents:\n  enabled: true\n  hub:\n    orchestrator_agent_id: {orchestrator_agent_id}\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n",
            ),
        )
        .expect("write config.yaml");
        fs::write(
            self.substrate_home.join("policy.yaml"),
            format!(
                "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {{}}\nagents:\n  allowed_backends:\n{inventory_backends_yaml}\n  world_dispatch:\n    enabled: {world_dispatch_enabled}\n    allowed_backends:\n{dispatch_backends_yaml}\n    allowed_actions:\n{dispatch_actions_yaml}\n    allowed_modes:\n{dispatch_modes_yaml}\n    same_session_only: true\n    same_world_binding_only: true\n    allow_capability_narrowing: false\n    max_live_retained_workers: 8\n    max_concurrent_ephemeral: 8\n",
            ),
        )
        .expect("write policy.yaml");
        fs::write(
            self.workspace_root.join(".substrate-profile"),
            "id: test-policy\nname: Test Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\n",
        )
        .expect("write .substrate-profile");
        fs::write(
            self.substrate_home.join("agents/codex.yaml"),
            if forward_codex {
                cli_agent_file_v3_host_and_world(
                    "codex",
                    &self.fake_codex,
                    Path::new(CODEX_WORLD_GUEST_ENTRYPOINT),
                )
            } else {
                cli_agent_file_v3("codex", "host", &self.fake_codex)
            },
        )
        .expect("write codex agent file");
        if let Some(member_agent_id) = member_agent_id {
            if forward_codex {
                return;
            }
            fs::write(
                self.substrate_home
                    .join(format!("agents/{member_agent_id}.yaml")),
                cli_agent_file_v3(member_agent_id, "world", &self.fake_codex),
            )
            .unwrap_or_else(|_| panic!("write {member_agent_id} agent file"));
        }
    }

    fn write_runtime_inventory(&self, include_world_backend: bool) {
        self.write_runtime_inventory_with_member_backend(
            include_world_backend.then_some("claude_code"),
        );
    }

    fn write_runtime_inventory_v3_single_placement(&self, placement: &str) {
        self.write_runtime_inventory_v2_single_placement(placement);
        fs::write(
            self.substrate_home.join("agents/codex.yaml"),
            cli_agent_file_v3("codex", placement, &self.fake_codex),
        )
        .expect("write version 3 codex agent file");
    }

    fn write_runtime_inventory_v2_single_placement(&self, placement: &str) {
        let (orchestrator_agent_id, allowed_backend) = if placement == "world" {
            ("codex-world", "cli:codex-world")
        } else {
            ("codex-host", "cli:codex-host")
        };
        fs::create_dir_all(self.substrate_home.join("agents")).expect("create agents dir");
        fs::write(
            self.substrate_home.join("config.yaml"),
            format!(
                "agents:\n  enabled: true\n  hub:\n    orchestrator_agent_id: {orchestrator_agent_id}\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n",
            ),
        )
        .expect("write config.yaml");
        fs::write(
            self.substrate_home.join("policy.yaml"),
            format!(
                "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {{}}\nagents:\n  allowed_backends:\n    - \"{allowed_backend}\"\n"
            ),
        )
        .expect("write policy.yaml");
        fs::write(
            self.workspace_root.join(".substrate-profile"),
            "id: test-policy\nname: Test Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\n",
        )
        .expect("write .substrate-profile");
        fs::write(
            self.substrate_home.join("agents/codex.yaml"),
            cli_agent_file_v2("codex", placement, &self.fake_codex),
        )
        .expect("write version 2 codex agent file");
    }

    #[cfg(not(target_os = "linux"))]
    fn write_runtime_inventory_with_unscoped_member(
        &self,
        global_scope: &str,
        workspace_scope: Option<&str>,
    ) {
        self.write_runtime_inventory(true);
        fs::write(
            self.substrate_home.join("config.yaml"),
            format!(
                "agents:\n  enabled: true\n  defaults:\n    execution:\n      scope: {global_scope}\n  hub:\n    orchestrator_agent_id: codex-host\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n",
            ),
        )
        .expect("write global config.yaml");
        if let Some(workspace_scope) = workspace_scope {
            let workspace_config_dir = self.workspace_root.join(".substrate");
            fs::create_dir_all(&workspace_config_dir).expect("create workspace config dir");
            fs::write(
                workspace_config_dir.join("workspace.yaml"),
                format!("agents:\n  defaults:\n    execution:\n      scope: {workspace_scope}\n",),
            )
            .expect("write workspace config patch");
        }
        fs::write(
            self.substrate_home.join("agents/claude_code.yaml"),
            cli_agent_file_v3("claude_code", "world", &self.fake_codex),
        )
        .expect("write unscoped claude_code agent file");
    }

    fn write_runtime_inventory_with_unscoped_orchestrator(
        &self,
        global_scope: &str,
        workspace_scope: Option<&str>,
    ) {
        self.write_runtime_inventory(false);
        fs::write(
            self.substrate_home.join("config.yaml"),
            format!(
                "agents:\n  enabled: true\n  defaults:\n    execution:\n      scope: {global_scope}\n  hub:\n    orchestrator_agent_id: codex-host\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n",
            ),
        )
        .expect("write global config.yaml");
        if let Some(workspace_scope) = workspace_scope {
            let workspace_config_dir = self.workspace_root.join(".substrate");
            fs::create_dir_all(&workspace_config_dir).expect("create workspace config dir");
            fs::write(
                workspace_config_dir.join("workspace.yaml"),
                format!("agents:\n  defaults:\n    execution:\n      scope: {workspace_scope}\n",),
            )
            .expect("write workspace config patch");
        }
        fs::write(
            self.substrate_home.join("agents/codex.yaml"),
            cli_agent_file_v3("codex", "host", &self.fake_codex),
        )
        .expect("write unscoped codex agent file");
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command()
            .current_dir(&self.workspace_root)
            .args(args)
            .output()
            .expect("run substrate command")
    }

    fn spawn(&self, args: &[&str]) -> Child {
        ensure_substrate_built();

        std::process::Command::new(binary_path())
            .arg("--install-prefix")
            .arg(&self.substrate_home)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
            .env("SHIM_TRACE_LOG", self.trace_path())
            .current_dir(&self.workspace_root)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn substrate command")
    }

    fn trace_path(&self) -> PathBuf {
        self.substrate_home.join("trace.jsonl")
    }

    fn load_orchestration_session(&self, orchestration_session_id: &str) -> Value {
        read_json_file(&canonical_orchestration_session_path(
            &self.substrate_home,
            orchestration_session_id,
        ))
    }

    fn load_participant(&self, orchestration_session_id: &str, participant_id: &str) -> Value {
        read_json_file(&canonical_participant_manifest_path(
            &self.substrate_home,
            orchestration_session_id,
            participant_id,
        ))
    }

    fn load_hsa_authority(&self, orchestration_session_id: &str) -> Value {
        let root = read_json_file(&self.substrate_home.join("authority-v1/state-root-v1.json"));
        assert_eq!(root.get("schema_version").and_then(Value::as_u64), Some(3));
        let record = root
            .get("session_namespace_map")
            .and_then(|sessions| sessions.get(orchestration_session_id))
            .unwrap_or_else(|| panic!("missing HSA session {orchestration_session_id}: {root}"));
        assert_eq!(
            record.get("kind").and_then(Value::as_str),
            Some("Authority")
        );
        record
            .get("value")
            .cloned()
            .expect("HSA authority record value")
    }

    fn load_hsa_object(&self, reference: &Value) -> Value {
        let ref_id = reference
            .get("ref_id")
            .and_then(Value::as_str)
            .expect("HSA object ref_id");
        assert_eq!(
            reference
                .pointer("/object_kind/kind")
                .and_then(Value::as_str),
            Some("ResumeHandle")
        );
        let schema_version = reference
            .get("schema_version")
            .and_then(Value::as_u64)
            .expect("HSA object schema version");
        read_json_file(
            &self
                .substrate_home
                .join(format!(
                    "authority-v1/objects/resume-handle/v{schema_version}"
                ))
                .join(format!("{ref_id}.obj")),
        )
    }

    #[cfg(not(target_os = "linux"))]
    fn load_obligation(&self, orchestration_session_id: &str, obligation_id: &str) -> Value {
        read_json_file(&canonical_obligation_path(
            &self.substrate_home,
            orchestration_session_id,
            obligation_id,
        ))
    }

    #[cfg(not(target_os = "linux"))]
    fn reset_fake_codex_state(&self) {
        let state_path = self
            .fake_codex
            .parent()
            .expect("fake codex parent")
            .join("fake-codex.count");
        let _ = fs::remove_file(state_path);
    }

    fn fake_codex_args_path(&self, invocation: u32) -> PathBuf {
        self.fake_codex
            .parent()
            .expect("fake codex parent")
            .join(format!("fake-codex-{invocation}.args"))
    }

    fn fake_codex_stdin_path(&self, invocation: u32) -> PathBuf {
        self.fake_codex
            .parent()
            .expect("fake codex parent")
            .join(format!("fake-codex-{invocation}.stdin"))
    }

    fn fake_codex_env_path(&self, invocation: u32) -> PathBuf {
        self.fake_codex
            .parent()
            .expect("fake codex parent")
            .join(format!("fake-codex-{invocation}.env"))
    }

    fn read_fake_codex_args(&self, invocation: u32) -> Vec<String> {
        fs::read_to_string(self.fake_codex_args_path(invocation))
            .unwrap_or_else(|err| panic!("read fake codex args {invocation}: {err}"))
            .lines()
            .map(|line| line.to_string())
            .collect()
    }

    fn read_fake_codex_stdin(&self, invocation: u32) -> String {
        fs::read_to_string(self.fake_codex_stdin_path(invocation))
            .unwrap_or_else(|err| panic!("read fake codex stdin {invocation}: {err}"))
    }

    fn read_fake_codex_env(&self, invocation: u32) -> BTreeMap<String, String> {
        fs::read_to_string(self.fake_codex_env_path(invocation))
            .unwrap_or_else(|err| panic!("read fake codex env {invocation}: {err}"))
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn fake_claude_args_path(&self, invocation: u32) -> PathBuf {
        self.fake_claude
            .parent()
            .expect("fake claude parent")
            .join(format!("fake-claude-{invocation}.args"))
    }

    fn fake_claude_prompt_path(&self, invocation: u32) -> PathBuf {
        self.fake_claude
            .parent()
            .expect("fake claude parent")
            .join(format!("fake-claude-{invocation}.prompt"))
    }

    fn fake_claude_env_path(&self, invocation: u32) -> PathBuf {
        self.fake_claude
            .parent()
            .expect("fake claude parent")
            .join(format!("fake-claude-{invocation}.env"))
    }

    fn read_fake_claude_args(&self, invocation: u32) -> Vec<String> {
        fs::read_to_string(self.fake_claude_args_path(invocation))
            .unwrap_or_else(|err| panic!("read fake claude args {invocation}: {err}"))
            .lines()
            .map(|line| line.to_string())
            .collect()
    }

    fn read_fake_claude_prompt(&self, invocation: u32) -> String {
        fs::read_to_string(self.fake_claude_prompt_path(invocation))
            .unwrap_or_else(|err| panic!("read fake claude prompt {invocation}: {err}"))
    }

    fn read_fake_claude_env(&self, invocation: u32) -> BTreeMap<String, String> {
        fs::read_to_string(self.fake_claude_env_path(invocation))
            .unwrap_or_else(|err| panic!("read fake claude env {invocation}: {err}"))
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }
}

// Opt in only tests that exercise the current managed gateway. Preserve each
// fixture's selected backends and world-routing policy; host cases explicitly
// admit host routing so the real owner can reach the behavior under test.
#[cfg(target_os = "linux")]
fn admit_controlled_gateway_fixture(fixture: &AgentControlFixture, host_start: bool) {
    let policy_path = fixture.substrate_home.join("policy.yaml");
    let mut policy = fs::read_to_string(&policy_path).expect("read fixture policy");
    let parsed: serde_yaml::Value = serde_yaml::from_str(&policy).expect("parse fixture policy");
    let backends = parsed["agents"]["allowed_backends"]
        .as_sequence()
        .expect("fixture backend allowlist")
        .iter()
        .map(|value| value.as_str().expect("fixture backend id"))
        .collect::<Vec<_>>();
    assert!(parsed.get("llm").is_none());
    assert!(parsed["agents"].get("host_credentials").is_none());
    let allowed = yaml_quoted_list(&backends, 8);
    policy = policy.replacen(
        "agents:\n",
        &format!("agents:\n  host_credentials:\n    read:\n      allowed_backends:\n{allowed}\n"),
        1,
    );
    let allowed = yaml_quoted_list(&backends, 4);
    let has_codex = backends
        .iter()
        .any(|backend| backend.starts_with("cli:codex-"));
    let has_claude = backends
        .iter()
        .any(|backend| backend.starts_with("cli:claude_code-"));
    assert!(
        has_codex || has_claude,
        "fixture must select a supported harness"
    );
    let mut providers = Vec::new();
    let mut protocols = Vec::new();
    let mut auth = Vec::new();
    let mut secrets = Vec::new();
    if has_codex {
        providers.push("openai");
        protocols.push("openai.responses");
        auth.push("codex_subscription");
        secrets.extend([
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
            "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
        ]);
    }
    if has_claude {
        providers.push("anthropic");
        protocols.push("anthropic.messages");
        auth.push("anthropic_api_key");
        secrets.push("ANTHROPIC_API_KEY");
    }
    policy.push_str(&format!(
        "llm:\n  allowed_backends:\n{allowed}\n  constraints:\n    routers: [substrate_gateway]\n    providers: [{}]\n    protocols: [{}]\n    auth_authorities: [{}]\n  secrets:\n    env_allowed: [{}]\n",
        providers.join(", "), protocols.join(", "), auth.join(", "), secrets.join(", ")
    ));
    if host_start {
        policy = policy.replace("    routing: true", "    routing: false");
        let workspace_policy_path = fixture.workspace_root.join(".substrate-profile");
        let workspace_policy =
            fs::read_to_string(&workspace_policy_path).expect("read workspace policy");
        fs::write(
            workspace_policy_path,
            workspace_policy.replace("    routing: true", "    routing: false"),
        )
        .expect("allow host routing for this fixture");
    }
    fs::write(policy_path, policy).expect("write controlled gateway fixture policy");
}

#[cfg(not(target_os = "linux"))]
fn admit_controlled_gateway_fixture(_fixture: &AgentControlFixture, _host_start: bool) {}

fn write_toolbox_config_for_fixture(
    fixture: &AgentControlFixture,
    toolbox_enabled: bool,
    transport: &str,
) {
    fs::write(
        fixture.substrate_home.join("config.yaml"),
        format!(
            "agents:\n  enabled: true\n  hub:\n    orchestrator_agent_id: codex-host\n  toolbox:\n    enabled: {toolbox_enabled}\n    bind:\n      transport: {transport}\n",
        ),
    )
    .expect("write config.yaml");
}

fn write_host_runtime_inventory_with_binaries(
    fixture: &AgentControlFixture,
    orchestrator_agent_id: &str,
    backends: &[(&str, &Path)],
) {
    fs::create_dir_all(fixture.substrate_home.join("agents")).expect("create agents dir");
    let inventory_backends = backends
        .iter()
        .map(|(agent_id, _)| format!("cli:{}", canonical_fixture_agent_id(agent_id, "host")))
        .collect::<Vec<_>>();
    let inventory_backends_refs = inventory_backends
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let inventory_backends_yaml = yaml_quoted_list(&inventory_backends_refs, 4);
    fs::write(
        fixture.substrate_home.join("config.yaml"),
        format!(
            "agents:\n  enabled: true\n  hub:\n    orchestrator_agent_id: {}\n  toolbox:\n    enabled: true\n    bind:\n      transport: uds\n",
            canonical_fixture_agent_id(orchestrator_agent_id, "host"),
        ),
    )
    .expect("write config.yaml");
    fs::write(
        fixture.substrate_home.join("policy.yaml"),
        format!(
            "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {{}}\nagents:\n  allowed_backends:\n{inventory_backends_yaml}\n",
        ),
    )
    .expect("write policy.yaml");
    fs::write(
        fixture.workspace_root.join(".substrate-profile"),
        "id: test-policy\nname: Test Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: true\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\n",
    )
    .expect("write .substrate-profile");
    for (agent_id, binary) in backends {
        fs::write(
            fixture
                .substrate_home
                .join(format!("agents/{agent_id}.yaml")),
            cli_agent_file_v3(agent_id, "host", binary),
        )
        .unwrap_or_else(|_| panic!("write {agent_id} agent file"));
    }
}

fn fixture_v3_selection(family: &str) -> &'static str {
    match family {
        "codex" => "{harness: codex, provider: openai, connection_profile: \"built_in:codex-subscription\", model: codex-mini-latest}",
        "claude_code" => "{harness: claude_code, provider: anthropic, connection_profile: \"built_in:claude-existing\", model: claude-sonnet-4-5-20250929}",
        _ => panic!("unsupported fixture runtime family: {family}"),
    }
}

fn cli_agent_file_v3(agent_id: &str, placement: &str, binary: &Path) -> String {
    let selection = fixture_v3_selection(runtime_family_for_fixture_agent(agent_id));
    cli_agent_file_v2(agent_id, placement, binary)
        .replacen("version: 2\n", "version: 3\n", 1)
        .replacen(
            "      cli:\n",
            &format!("      selection: {selection}\n      cli:\n"),
            1,
        )
}

fn cli_agent_file_v3_host_and_world(
    agent_id: &str,
    host_binary: &Path,
    world_binary: &Path,
) -> String {
    let selection = fixture_v3_selection(runtime_family_for_fixture_agent(agent_id));
    cli_agent_file_v2_host_and_world(agent_id, host_binary, world_binary)
        .replacen("version: 2\n", "version: 3\n", 1)
        .replace(
            "      cli:\n",
            &format!("      selection: {selection}\n      cli:\n"),
        )
}

fn cli_agent_file_v2(agent_id: &str, placement: &str, binary: &Path) -> String {
    let binary_value =
        if placement == "world" && runtime_family_for_fixture_agent(agent_id) == "codex" {
            CODEX_WORLD_GUEST_ENTRYPOINT.to_string()
        } else {
            binary.display().to_string()
        };
    let runtime_family = runtime_family_for_fixture_agent(agent_id);
    format!(
        "version: 2\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: true\n  protocol: {PURE_AGENT_PROTOCOL}\n  placements:\n    {placement}:\n      enabled: true\n      cli:\n        runtime_family: {runtime_family}\n        binary: {}\n        mode: persistent\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: true\n        mcp_client: false\n",
        binary_value
    )
}

fn cli_agent_file_v2_host_and_world(
    agent_id: &str,
    host_binary: &Path,
    world_binary: &Path,
) -> String {
    let runtime_family = runtime_family_for_fixture_agent(agent_id);
    format!(
        "version: 2\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: true\n  protocol: {PURE_AGENT_PROTOCOL}\n  placements:\n    host:\n      enabled: true\n      cli:\n        runtime_family: {runtime_family}\n        binary: {}\n        mode: persistent\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: true\n        mcp_client: false\n    world:\n      enabled: true\n      cli:\n        runtime_family: {runtime_family}\n        binary: {}\n        mode: persistent\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: true\n        mcp_client: false\n",
        host_binary.display(),
        world_binary.display()
    )
}

fn runtime_family_for_fixture_agent(agent_id: &str) -> &'static str {
    match agent_id {
        "claude_code" | "claude_code-host" | "claude_code-world" => "claude_code",
        "codex" | "codex-host" | "codex-world" => "codex",
        "helper" | "helper-host" | "helper-world" => "codex",
        other => panic!("fixture runtime_family is not specified for agent `{other}`"),
    }
}

fn canonical_fixture_agent_id(agent_id: &str, scope: &str) -> String {
    if agent_id.contains('-') {
        return agent_id.to_string();
    }
    match (agent_id, scope) {
        ("codex", "host") => "codex-host".to_string(),
        ("codex", "world") => "codex-world".to_string(),
        ("claude_code", "host") => "claude_code-host".to_string(),
        ("claude_code", "world") => "claude_code-world".to_string(),
        ("helper", "host") => "helper-host".to_string(),
        ("helper", "world") => "helper-world".to_string(),
        _ => agent_id.to_string(),
    }
}

fn write_fake_codex_script(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex.sh");
    let count_path = dir.join("fake-codex.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$SCRIPT_DIR/fake-codex-$count.args\"\nTOOLBOX_ENDPOINT=\"${{SUBSTRATE_AGENT_TOOLBOX_ENDPOINT-}}\"\nTOOLBOX_VERSION=\"${{SUBSTRATE_AGENT_TOOLBOX_VERSION-}}\"\nTOOLBOX_BOUND=\ncase \"$TOOLBOX_ENDPOINT\" in\n  unix://*)\n    TOOLBOX_SOCKET=\"${{TOOLBOX_ENDPOINT#unix://}}\"\n    if [ -S \"$TOOLBOX_SOCKET\" ]; then\n      TOOLBOX_BOUND=1\n    else\n      TOOLBOX_BOUND=0\n    fi\n    ;;\nesac\n{{\n  printf 'SUBSTRATE_AGENT_TOOLBOX_ENDPOINT=%s\\n' \"$TOOLBOX_ENDPOINT\"\n  printf 'SUBSTRATE_AGENT_TOOLBOX_VERSION=%s\\n' \"$TOOLBOX_VERSION\"\n  printf 'SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND=%s\\n' \"$TOOLBOX_BOUND\"\n}} > \"$SCRIPT_DIR/fake-codex-$count.env\"\ncat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"\nif [ \"$count\" -eq 1 ]; then\n  trap 'exit 0' INT TERM\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  printf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\",\"item_id\":\"msg-1\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"startup prompt success\"}}}}\\r\\n'\n  printf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  while :; do sleep 1; done\nfi\nprintf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nprintf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\",\"item_id\":\"msg-%s\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"follow-up prompt success\"}}}}\\r\\n' \"$count\" \"$count\"\nprintf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nexit 0\n",
        count_path.display()
        ,
        dir.display()
    );
    fs::write(&path, body).expect("write fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex permissions");
    path
}

// This fixture is used only when the selected case requires a completed
// foreground turn and does not assert a continuing native process.
fn write_fake_codex_script_with_finite_start(dir: &Path) -> PathBuf {
    let path = write_fake_codex_script(dir);
    #[cfg(target_os = "linux")]
    {
        let source = fs::read_to_string(&path).expect("read fake codex script");
        let parked = "  while :; do sleep 1; done\n";
        assert_eq!(source.matches(parked).count(), 1);
        fs::write(&path, source.replacen(parked, "  exit 0\n", 1))
            .expect("write finite fake codex script");
    }
    path
}

#[cfg(target_os = "linux")]
fn write_fake_codex_script_with_retained_resume_cut(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-retained-resume.sh");
    let count_path = dir.join("fake-codex.count");
    let body = r#"#!/bin/sh
set -eu
STATE_FILE='__COUNT_PATH__'
SCRIPT_DIR='__SCRIPT_DIR__'
count=0
if [ -f "$STATE_FILE" ]; then count=$(cat "$STATE_FILE"); fi
count=$((count + 1))
printf '%s' "$count" > "$STATE_FILE"
printf '%s\n' "$@" > "$SCRIPT_DIR/fake-codex-$count.args"
test "$count" -eq 1
cat > "$SCRIPT_DIR/fake-codex-$count.stdin"
case "${SUBSTRATE_AGENT_TOOLBOX_ENDPOINT-}" in
  unix://*) TOOLBOX_SOCKET="${SUBSTRATE_AGENT_TOOLBOX_ENDPOINT#unix://}" ;;
  *) exit 41 ;;
esac
printf '{"type":"thread.started","thread_id":"thread-test"}\r\n'
printf '{"type":"turn.started","thread_id":"thread-test","turn_id":"turn-1"}\r\n'

python3 - "$TOOLBOX_SOCKET" "$SCRIPT_DIR" <<'PYTHON'
import json
import socket
import sys

socket_path, script_dir = sys.argv[1:]
envelope = {
    "version": 1,
    "tool_name": "spawn_world_worker",
    "tool_call_id": "a13p1-retained-spawn",
    "arguments": {
        "target_backend_id": "cli:codex-world",
        "payload": {"prompt": "establish retained ResumeOneTurn target"},
    },
}

def call(envelope):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.settimeout(180)
        client.connect(socket_path)
        client.sendall((json.dumps(envelope, separators=(",", ":")) + "\n").encode())
        with client.makefile("r", encoding="utf-8") as stream:
            for line in stream:
                response = json.loads(line)
                if response.get("frame_kind") == "event":
                    continue
                if response.get("ok") is not True or not isinstance(response.get("outcome"), dict):
                    raise RuntimeError(f"toolbox request failed: {response!r}")
                return response["outcome"]
            else:
                raise RuntimeError("toolbox closed before the retained tool result")

spawned = call(envelope)
with open(f"{script_dir}/a13p1-retained-worker.json", "w", encoding="utf-8") as handle:
    json.dump(spawned, handle)

import time
from pathlib import Path
for _ in range(2400):
    if (Path(script_dir) / "retained-start.release").exists():
        break
    time.sleep(0.1)
else:
    raise RuntimeError("timed out waiting for the retained Turn")

participant = spawned.get("target_participant_id") or spawned["participant_id"]
stopped = call({
    "version": 1,
    "tool_name": "stop_world_worker",
    "tool_call_id": "a13p1-retained-stop",
    "arguments": {"participant_id": participant, "payload": {}},
})
if stopped["action"] != "stop_world_worker" or stopped["participant_id"] != participant:
    raise RuntimeError("retained Stop acknowledgement does not match the worker")
PYTHON

printf '{"type":"item.completed","thread_id":"thread-test","turn_id":"turn-1","item_id":"msg-1","status":"completed","item_type":"agent_message","content":{"text":"startup retained target ready"}}\r\n'
printf '{"type":"turn.completed","thread_id":"thread-test","turn_id":"turn-1"}\r\n'
"#
    .replace("__COUNT_PATH__", &count_path.display().to_string())
    .replace("__SCRIPT_DIR__", &dir.display().to_string());
    fs::write(&path, body).expect("write retained ResumeOneTurn fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("retained ResumeOneTurn fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set retained ResumeOneTurn fake codex permissions");
    path
}

#[cfg(target_os = "linux")]
fn write_fake_codex_script_with_active_reattach_for_stop(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-active-hsa-stop.sh");
    let count_path = dir.join("fake-codex-active-hsa-stop.count");
    let body = format!(
        "#!/bin/sh\nset -eu\nSTATE_FILE='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then count=$(cat \"$STATE_FILE\"); fi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\ncat >/dev/null\ntrap 'exit 0' INT TERM\nif [ \"$count\" -eq 1 ]; then\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-stop\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-stop\",\"turn_id\":\"turn-start\"}}\\r\\n'\n  printf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-stop\",\"turn_id\":\"turn-start\",\"item_id\":\"msg-start\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"start ready\"}}}}\\r\\n'\n  printf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-stop\",\"turn_id\":\"turn-start\"}}\\r\\n'\nelse\n  printf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-stop\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-stop\",\"turn_id\":\"turn-attach\"}}\\r\\n'\nfi\nwhile :; do sleep 1; done\n",
        count_path.display(),
    );
    fs::write(&path, body).expect("write active HSA Stop fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("active HSA Stop fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set active HSA Stop fake codex permissions");
    path
}

fn write_fake_codex_script_with_indeterminate_start_handoff(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-indeterminate-start.sh");
    let count_path = dir.join("fake-codex.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then count=$(cat \"$STATE_FILE\"); fi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$SCRIPT_DIR/fake-codex-$count.args\"\ncat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"\nexit 17\n",
        count_path.display(),
        dir.display(),
    );
    fs::write(&path, body).expect("write indeterminate Start fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("indeterminate Start fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set indeterminate Start fake codex permissions");
    path
}

#[cfg(not(target_os = "linux"))]
fn write_fake_codex_script_resume_requires_expected_handle(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-resume-requires-expected-handle.sh");
    let count_path = dir.join("fake-codex-resume-requires-expected-handle.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$SCRIPT_DIR/fake-codex-$count.args\"\ncat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"\nresume_handle=\nexpect_resume_handle=0\nfor arg in \"$@\"; do\n  if [ \"$expect_resume_handle\" -eq 1 ]; then\n    resume_handle=\"$arg\"\n    break\n  fi\n  if [ \"$arg\" = \"resume\" ]; then\n    expect_resume_handle=1\n  fi\ndone\nreply=NO_RESUME\nif [ \"$resume_handle\" = \"uaa-sess_turn_contract_semantic\" ]; then\n  reply='just reply OK!'\nelif [ -n \"$resume_handle\" ]; then\n  reply=OUTER_CONTEXT\nfi\nprintf '{{\"type\":\"thread.resumed\",\"thread_id\":\"%s\"}}\\r\\n' \"${{resume_handle:-thread-missing}}\"\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"%s\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"${{resume_handle:-thread-missing}}\" \"$count\"\nprintf '{{\"type\":\"item.completed\",\"thread_id\":\"%s\",\"turn_id\":\"turn-%s\",\"item_id\":\"msg-%s\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"%s\"}}}}\\r\\n' \"${{resume_handle:-thread-missing}}\" \"$count\" \"$count\" \"$reply\"\nprintf '{{\"type\":\"turn.completed\",\"thread_id\":\"%s\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"${{resume_handle:-thread-missing}}\" \"$count\"\nexit 0\n",
        count_path.display(),
        dir.display(),
    );
    fs::write(&path, body).expect("write expected-handle fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("expected-handle fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set expected-handle fake codex permissions");
    path
}

fn write_fake_claude_script(dir: &Path) -> PathBuf {
    let path = dir.join("fake-claude.sh");
    let count_path = dir.join("fake-claude.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nARGS_PATH=\"$SCRIPT_DIR/fake-claude-$count.args\"\nPROMPT_PATH=\"$SCRIPT_DIR/fake-claude-$count.prompt\"\nSTDIN_PATH=\"$SCRIPT_DIR/fake-claude-$count.stdin\"\n: > \"$ARGS_PATH\"\nlast_arg=\nfor arg in \"$@\"; do\n  printf '%s\\n' \"$arg\" >> \"$ARGS_PATH\"\n  last_arg=\"$arg\"\ndone\nprintf '%s' \"$last_arg\" > \"$PROMPT_PATH\"\nTOOLBOX_ENDPOINT=\"${{SUBSTRATE_AGENT_TOOLBOX_ENDPOINT-}}\"\nTOOLBOX_VERSION=\"${{SUBSTRATE_AGENT_TOOLBOX_VERSION-}}\"\nTOOLBOX_BOUND=\ncase \"$TOOLBOX_ENDPOINT\" in\n  unix://*)\n    TOOLBOX_SOCKET=\"${{TOOLBOX_ENDPOINT#unix://}}\"\n    if [ -S \"$TOOLBOX_SOCKET\" ]; then\n      TOOLBOX_BOUND=1\n    else\n      TOOLBOX_BOUND=0\n    fi\n    ;;\nesac\n{{\n  printf 'SUBSTRATE_AGENT_TOOLBOX_ENDPOINT=%s\\n' \"$TOOLBOX_ENDPOINT\"\n  printf 'SUBSTRATE_AGENT_TOOLBOX_VERSION=%s\\n' \"$TOOLBOX_VERSION\"\n  printf 'SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND=%s\\n' \"$TOOLBOX_BOUND\"\n}} > \"$SCRIPT_DIR/fake-claude-$count.env\"\ncat > \"$STDIN_PATH\"\nprintf '{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"thread-test\"}}\\n'\nif [ \"$count\" -eq 1 ]; then\n  printf '{{\"type\":\"assistant\",\"session_id\":\"thread-test\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"startup prompt success\"}}]}}}}\\n'\nelse\n  printf '{{\"type\":\"assistant\",\"session_id\":\"thread-test\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"follow-up prompt success\"}}]}}}}\\n'\nfi\nprintf '{{\"type\":\"user\",\"session_id\":\"thread-test\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"ack\"}}]}}}}\\n'\nprintf '{{\"type\":\"result\",\"subtype\":\"success\",\"session_id\":\"thread-test\",\"is_error\":false}}\\n'\nif [ \"$count\" -eq 1 ]; then\n  trap 'exit 0' INT TERM\n  while :; do sleep 1; done\nfi\nexit 0\n",
        count_path.display(),
        dir.display()
    );
    fs::write(&path, body).expect("write fake claude script");
    let mut perms = fs::metadata(&path)
        .expect("fake claude metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake claude permissions");
    path
}

fn write_fake_codex_script_exit_after_startup_prompt(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-exit-after-startup-prompt.sh");
    let count_path = dir.join("fake-codex-exit-after-startup-prompt.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$SCRIPT_DIR/fake-codex-$count.args\"\ncat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"\nif [ \"$count\" -eq 1 ]; then\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  printf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\",\"item_id\":\"msg-1\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"startup prompt success\"}}}}\\r\\n'\n  printf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  exit 0\nfi\nprintf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nprintf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\",\"item_id\":\"msg-%s\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"follow-up prompt success\"}}}}\\r\\n' \"$count\" \"$count\"\nprintf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nexit 0\n",
        count_path.display(),
        dir.display()
    );
    fs::write(&path, body).expect("write exit-after-startup fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("exit-after-startup fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set exit-after-startup fake codex permissions");
    path
}

fn write_fake_codex_script_exit_after_bootstrap_frames(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-exit-after-bootstrap-frames.sh");
    let body = "#!/bin/sh\nprintf '{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}\\r\\n'\nprintf '{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}\\r\\n'\nexit 0\n";
    fs::write(&path, body).expect("write exit-after-bootstrap fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("exit-after-bootstrap fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set exit-after-bootstrap fake codex permissions");
    path
}

#[cfg(not(target_os = "linux"))]
fn write_fake_codex_script_turn_requires_helper_cancel_after_prompt(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-turn-requires-helper-cancel.sh");
    let count_path = dir.join("fake-codex-turn-requires-helper-cancel.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$SCRIPT_DIR/fake-codex-$count.args\"\ncat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"\nif [ \"$count\" -eq 1 ]; then\n  printf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\n  printf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\",\"item_id\":\"msg-%s\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"follow-up prompt success\"}}}}\\r\\n' \"$count\" \"$count\"\n  printf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\n  exit 0\nfi\ntrap 'exit 0' INT TERM\nprintf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nwhile :; do sleep 1; done\n",
        count_path.display(),
        dir.display(),
    );
    fs::write(&path, body).expect("write helper-cancel fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("helper-cancel fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set helper-cancel fake codex permissions");
    path
}

fn write_fake_codex_script_clean_bootstrap_then_prompt_resume(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-clean-bootstrap-then-prompt-resume.sh");
    let count_path = dir.join("fake-codex-clean-bootstrap-then-prompt-resume.count");
    let start_ready_path = dir.join("fake-codex-clean-bootstrap-start.ready");
    let turn_ready_path = dir.join("fake-codex-clean-bootstrap-turn.ready");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSTART_READY='{}'\nTURN_READY='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nif [ \"$count\" -eq 1 ]; then\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  exit 0\nfi\nif [ \"$count\" -eq 2 ]; then\n  trap 'exit 0' INT TERM\n  rm -f \"$START_READY\"\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-2\"}}\\r\\n'\n  while [ ! -f \"$START_READY\" ]; do sleep 0.1; done\n  exit 0\nfi\nif [ \"$count\" -eq 3 ]; then\n  : > \"$START_READY\"\n  printf 'start prompt success\\n'\n  exit 0\nfi\nif [ \"$count\" -eq 4 ]; then\n  trap 'exit 0' INT TERM\n  rm -f \"$TURN_READY\"\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-4\"}}\\r\\n'\n  while [ ! -f \"$TURN_READY\" ]; do sleep 0.1; done\n  exit 0\nfi\nif [ \"$count\" -eq 5 ]; then\n  : > \"$TURN_READY\"\n  printf 'turn prompt success\\n'\n  exit 0\nfi\ntrap 'exit 0' INT TERM\nprintf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nwhile :; do sleep 1; done\n",
        count_path.display(),
        start_ready_path.display(),
        turn_ready_path.display()
    );
    fs::write(&path, body).expect("write clean bootstrap fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("clean bootstrap fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set clean bootstrap fake codex permissions");
    path
}

fn write_fake_codex_script_without_session_handle(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-no-session-handle.sh");
    let body = "#!/bin/sh\nprintf 'bootstrap-without-session-handle\\n'\n";
    fs::write(&path, body).expect("write fake codex script without session handle");
    let mut perms = fs::metadata(&path)
        .expect("fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set fake codex permissions");
    path
}

#[cfg(not(target_os = "linux"))]
fn write_fake_codex_script_with_delayed_prompt_completion(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-delayed-prompt-completion.sh");
    let count_path = dir.join("fake-codex-delayed-prompt-completion.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nif [ \"$count\" -eq 1 ]; then\n  trap 'exit 0' INT TERM\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  while :; do sleep 1; done\nfi\nsleep 5\nexit 0\n",
        count_path.display()
    );
    fs::write(&path, body).expect("write delayed prompt fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("delayed prompt fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set delayed prompt fake codex permissions");
    path
}

fn write_fake_codex_script_with_slow_startup_prompt_completion(dir: &Path) -> PathBuf {
    let path = dir.join("fake-codex-slow-startup-prompt-completion.sh");
    let count_path = dir.join("fake-codex-slow-startup-prompt-completion.count");
    let body = format!(
        "#!/bin/sh\nSTATE_FILE='{}'\nSCRIPT_DIR='{}'\ncount=0\nif [ -f \"$STATE_FILE\" ]; then\n  count=$(cat \"$STATE_FILE\")\nfi\ncount=$((count + 1))\nprintf '%s' \"$count\" > \"$STATE_FILE\"\nprintf '%s\\n' \"$@\" > \"$SCRIPT_DIR/fake-codex-$count.args\"\ncat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"\nif [ \"$count\" -eq 1 ]; then\n  printf '{{\"type\":\"thread.started\",\"thread_id\":\"thread-test\"}}\\r\\n'\n  printf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  sleep 11\n  printf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\",\"item_id\":\"msg-1\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"slow startup prompt success\"}}}}\\r\\n'\n  printf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}}\\r\\n'\n  exit 0\nfi\nprintf '{{\"type\":\"thread.resumed\",\"thread_id\":\"thread-test\"}}\\r\\n'\nprintf '{{\"type\":\"turn.started\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nprintf '{{\"type\":\"item.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\",\"item_id\":\"msg-%s\",\"status\":\"completed\",\"item_type\":\"agent_message\",\"content\":{{\"text\":\"follow-up prompt success\"}}}}\\r\\n' \"$count\" \"$count\"\nprintf '{{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-%s\"}}\\r\\n' \"$count\"\nexit 0\n",
        count_path.display(),
        dir.display()
    );
    fs::write(&path, body).expect("write slow-startup fake codex script");
    let mut perms = fs::metadata(&path)
        .expect("slow-startup fake codex metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("set slow-startup fake codex permissions");
    path
}

fn parse_json_output(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON")
}

fn parse_ndjson_output(output: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("stdout should be valid NDJSON"))
        .collect()
}

fn arg_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
}

fn find_ndjson_record<'a>(records: &'a [Value], kind: &str) -> &'a Value {
    records
        .iter()
        .find(|record| record.get("kind").and_then(Value::as_str) == Some(kind))
        .unwrap_or_else(|| panic!("missing NDJSON record kind={kind}: {records:?}"))
}

fn status_sessions(json: &Value) -> &[Value] {
    json["sessions"]
        .as_array()
        .map(Vec::as_slice)
        .expect("sessions should be an array")
}

fn find_status_session_by_orchestration_session_id<'a>(
    sessions: &'a [Value],
    orchestration_session_id: &str,
) -> &'a Value {
    sessions
        .iter()
        .find(|session| {
            session
                .get("orchestration_session_id")
                .and_then(Value::as_str)
                == Some(orchestration_session_id)
        })
        .unwrap_or_else(|| {
            panic!(
                "missing status row orchestration_session_id={orchestration_session_id}: {sessions:?}"
            )
        })
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[cfg(target_os = "macos")]
fn spawn_private_stop_transport_once(path: &Path, outcome: &str) -> std::thread::JoinHandle<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|_| {
            panic!("create private stop transport parent {}", parent.display())
        });
    }
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path)
        .unwrap_or_else(|_| panic!("bind private stop transport fixture {}", path.display()));
    let path = path.to_path_buf();
    let outcome = outcome.to_string();
    thread::spawn(move || {
        let (mut stream, _) = listener
            .accept()
            .expect("accept private stop transport client");
        let mut request = String::new();
        let mut reader = std::io::BufReader::new(
            stream
                .try_clone()
                .expect("clone private stop transport stream"),
        );
        reader
            .read_line(&mut request)
            .expect("read private stop transport request");
        let response = format!("{{\"version\":1,\"outcome\":\"{outcome}\"}}\n");
        stream
            .write_all(response.as_bytes())
            .expect("write private stop transport response");
        stream
            .flush()
            .expect("flush private stop transport response");
        drop(stream);
        drop(listener);
        let _ = fs::remove_file(&path);
    })
}

fn assert_plain_human_prompt_streams_before_summary(
    fixture: &AgentControlFixture,
    args: &[&str],
    action: &str,
    expected_streamed_text: &str,
) {
    enum PlainHumanPromptObservation {
        StdoutLine(String),
        StdoutClosed,
        StdoutReadError(String),
        ChildExited(std::process::ExitStatus),
    }

    let mut child = fixture.spawn(args);
    let stdout = child.stdout.take().expect("stdout pipe");
    let stderr = child.stderr.take().expect("stderr pipe");
    let (observation_tx, observation_rx) = mpsc::channel();
    let stdout_tx = observation_tx.clone();
    let stdout_reader = thread::spawn(move || {
        let mut reader = std::io::BufReader::new(stdout);
        let mut line = String::new();

        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => {
                    let _ = stdout_tx.send(PlainHumanPromptObservation::StdoutClosed);
                    break;
                }
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if stdout_tx
                        .send(PlainHumanPromptObservation::StdoutLine(trimmed.to_string()))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(err) => {
                    let _ = stdout_tx.send(PlainHumanPromptObservation::StdoutReadError(
                        err.to_string(),
                    ));
                    break;
                }
            }
        }
    });
    let stderr_reader = thread::spawn(move || {
        let mut stderr = stderr;
        let mut buffer = String::new();
        std::io::Read::read_to_string(&mut stderr, &mut buffer).expect("read stderr");
        buffer
    });
    let exit_tx = observation_tx.clone();
    let exit_observer = thread::spawn(move || {
        let status = child.wait().expect("wait for plain-human prompt child");
        let _ = exit_tx.send(PlainHumanPromptObservation::ChildExited(status));
    });
    drop(observation_tx);
    let mut lines = Vec::new();
    let mut saw_streamed_text = false;
    let mut saw_stdout_close = false;
    let mut exit_status = None;
    let summary_prefix = format!("action={action} ");

    while !saw_stdout_close || exit_status.is_none() {
        match observation_rx.recv_timeout(Duration::from_millis(25)) {
            Ok(PlainHumanPromptObservation::StdoutLine(line)) => {
                if !saw_streamed_text && line.starts_with(&summary_prefix) {
                    lines.push(line);
                    panic!(
                        "plain-human output must not surface the completion summary before `{expected_streamed_text}`: {lines:?}"
                    );
                }

                if !saw_streamed_text && line.contains(expected_streamed_text) {
                    saw_streamed_text = true;
                }

                lines.push(line);
            }
            Ok(PlainHumanPromptObservation::StdoutClosed) => {
                saw_stdout_close = true;
            }
            Ok(PlainHumanPromptObservation::StdoutReadError(err)) => {
                panic!("read stdout line: {err}")
            }
            Ok(PlainHumanPromptObservation::ChildExited(status)) => {
                if !saw_streamed_text {
                    panic!(
                        "plain-human output must stream `{expected_streamed_text}` before command completion: status={status:?} stdout={lines:?}"
                    );
                }
                exit_status = Some(status);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    stdout_reader.join().expect("join stdout reader thread");
    exit_observer.join().expect("join exit observer thread");
    let status = exit_status.expect("child exit status");
    let stderr = stderr_reader.join().expect("join stderr reader thread");

    assert!(
        status.success(),
        "plain-human public {action} should succeed: stdout={lines:?}\nstderr={stderr}"
    );
    assert!(
        saw_streamed_text,
        "plain-human output must stream `{expected_streamed_text}` before command completion: {lines:?}"
    );

    let streamed_index = lines
        .iter()
        .position(|line| line.contains(expected_streamed_text))
        .unwrap_or_else(|| {
            panic!(
                "plain-human output must surface streamed text `{expected_streamed_text}`: {lines:?}"
            )
        });
    let summary_index = lines
        .iter()
        .position(|line| line.starts_with(&summary_prefix))
        .unwrap_or_else(|| panic!("plain-human output must surface {summary_prefix:?}: {lines:?}"));

    assert!(
        streamed_index < summary_index,
        "plain-human output must stream visible lines before the completion summary: {lines:?}"
    );
    assert_eq!(
        summary_index,
        lines.len() - 1,
        "plain-human completion summary must remain terminal: {lines:?}"
    );
    assert!(
        lines[summary_index].contains("turn_outcome=success"),
        "plain-human completion summary must keep the success outcome: {lines:?}"
    );
}

fn assert_empty_warnings(json: &Value) {
    assert_eq!(
        json.get("warnings").and_then(Value::as_array).map(Vec::len),
        Some(0),
        "control success output must keep warnings empty: {json}"
    );
}

fn canonical_orchestration_session_path(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> PathBuf {
    substrate_home
        .join("run/agent-hub/sessions")
        .join(orchestration_session_id)
        .join("session.json")
}

fn canonical_participant_manifest_path(
    substrate_home: &Path,
    orchestration_session_id: &str,
    participant_id: &str,
) -> PathBuf {
    substrate_home
        .join("run/agent-hub/sessions")
        .join(orchestration_session_id)
        .join("participants")
        .join(format!("{participant_id}.json"))
}

#[cfg(not(target_os = "linux"))]
fn canonical_obligation_path(
    substrate_home: &Path,
    orchestration_session_id: &str,
    obligation_id: &str,
) -> PathBuf {
    substrate_home
        .join("run/agent-hub/sessions")
        .join(orchestration_session_id)
        .join("obligations")
        .join(format!("{obligation_id}.json"))
}

#[cfg(target_os = "linux")]
fn canonical_participants_dir(substrate_home: &Path, orchestration_session_id: &str) -> PathBuf {
    substrate_home
        .join("run/agent-hub/sessions")
        .join(orchestration_session_id)
        .join("participants")
}

fn read_json_file(path: &Path) -> Value {
    serde_json::from_str(
        &fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display())),
    )
    .unwrap_or_else(|err| panic!("failed to parse {}: {err}", path.display()))
}

#[cfg(not(target_os = "linux"))]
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

#[cfg(target_os = "macos")]
fn compact_stop_transport_fragment(id: &str) -> String {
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

#[cfg(target_os = "macos")]
fn stop_transport_path(
    fixture: &AgentControlFixture,
    orchestration_session_id: &str,
    participant_id: &str,
) -> PathBuf {
    let socket_name = format!(
        "{}-{}.sock",
        compact_stop_transport_fragment(orchestration_session_id),
        compact_stop_transport_fragment(participant_id)
    );
    let preferred = fixture
        .substrate_home
        .join("run/agent-hub/handles/stop")
        .join(&socket_name);
    if preferred.as_os_str().len() > PRIVATE_STOP_UNIX_PATH_MAX {
        return PathBuf::from("/tmp")
            .join("substrate-agent-hub-stop")
            .join(socket_name);
    }
    preferred
}

fn wait_for_path(path: &Path, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

#[cfg(unix)]
fn pid_is_alive(pid: u32) -> bool {
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0
        || matches!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EPERM)
        )
}

#[cfg(unix)]
fn terminate_pid(pid: u32) {
    let pid = pid as libc::pid_t;
    unsafe {
        let _ = libc::kill(pid, libc::SIGTERM);
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        if !pid_is_alive(pid as u32) {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    unsafe {
        let _ = libc::kill(pid, libc::SIGKILL);
    }
}

#[cfg(target_os = "linux")]
fn owner_helper_pids_for_plan(plan_path: &Path) -> Vec<u32> {
    let expected = plan_path.to_string_lossy();
    let mut pids = fs::read_dir("/proc")
        .expect("enumerate /proc")
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            fs::read(format!("/proc/{pid}/cmdline"))
                .ok()
                .is_some_and(|cmdline| {
                    cmdline
                        .split(|byte| *byte == 0)
                        .any(|arg| arg == expected.as_bytes())
                })
        })
        .collect::<Vec<_>>();
    pids.sort_unstable();
    pids
}

fn wait_for_pid_exit(pid: u32, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if !pid_is_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

fn try_single_active_session(fixture: &AgentControlFixture) -> Option<(String, String)> {
    let sessions_dir = fixture.substrate_home.join("run/agent-hub/sessions");
    let entries = fs::read_dir(&sessions_dir).ok()?;
    let mut dirs = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    dirs.sort();
    let dir = dirs.into_iter().next()?;
    let session_path = dir.join("session.json");
    if !session_path.is_file() {
        return None;
    }
    let session = read_json_file(&session_path);
    if session.get("state").and_then(Value::as_str) != Some("active") {
        return None;
    }

    let participant_id = session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .map(str::to_string)?;
    let participant_path = dir
        .join("participants")
        .join(format!("{participant_id}.json"));
    if !participant_path.is_file() {
        return None;
    }
    let participant = read_json_file(&participant_path);
    let participant_ready = participant
        .get("state")
        .and_then(Value::as_str)
        .is_some_and(|state| matches!(state, "ready" | "running"));
    if !participant_ready {
        return None;
    }

    Some((
        session["orchestration_session_id"]
            .as_str()
            .expect("session id")
            .to_string(),
        participant_id,
    ))
}

fn session_state_snapshot(fixture: &AgentControlFixture) -> Vec<Value> {
    let sessions_dir = fixture.substrate_home.join("run/agent-hub/sessions");
    let Ok(entries) = fs::read_dir(&sessions_dir) else {
        return Vec::new();
    };

    let mut snapshot = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|dir| {
            let session = read_json_file(&dir.join("session.json"));
            let active_session_handle_id = session
                .get("active_session_handle_id")
                .and_then(Value::as_str)
                .map(str::to_string);
            let active_participant_state = active_session_handle_id
                .as_ref()
                .map(|participant_id| {
                    let participant_path = dir
                        .join("participants")
                        .join(format!("{participant_id}.json"));
                    if participant_path.exists() {
                        read_json_file(&participant_path)
                            .get("state")
                            .cloned()
                            .unwrap_or(Value::Null)
                    } else {
                        Value::Null
                    }
                })
                .unwrap_or(Value::Null);
            json!({
                "dir": dir.file_name().and_then(|name| name.to_str()),
                "orchestration_session_id": session.get("orchestration_session_id"),
                "state": session.get("state"),
                "posture": session.get("posture"),
                "active_session_handle_id": active_session_handle_id,
                "active_participant_state": active_participant_state,
            })
        })
        .collect::<Vec<_>>();
    snapshot.sort_by(|left, right| {
        left.get("orchestration_session_id")
            .and_then(Value::as_str)
            .cmp(
                &right
                    .get("orchestration_session_id")
                    .and_then(Value::as_str),
            )
    });
    snapshot
}

fn wait_for_single_active_session(
    fixture: &AgentControlFixture,
    timeout: Duration,
) -> (String, String) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(session) = try_single_active_session(fixture) {
            return session;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!(
        "timed out waiting for a single active orchestration session; sessions: {:#?}",
        session_state_snapshot(fixture),
    );
}

#[cfg(not(target_os = "linux"))]
fn wait_for_session_posture(
    fixture: &AgentControlFixture,
    orchestration_session_id: &str,
    expected_posture: &str,
    timeout: Duration,
) -> Value {
    let start = Instant::now();
    while start.elapsed() < timeout {
        let session = fixture.load_orchestration_session(orchestration_session_id);
        if session.get("posture").and_then(Value::as_str) == Some(expected_posture) {
            return session;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!(
        "timed out waiting for session {} posture {}",
        orchestration_session_id, expected_posture
    );
}

#[cfg(not(target_os = "linux"))]
fn wait_for_detached_resume_eligible_participant(
    fixture: &AgentControlFixture,
    orchestration_session_id: &str,
    participant_id: &str,
    timeout: Duration,
) -> Value {
    let start = Instant::now();
    while start.elapsed() < timeout {
        let participant = fixture.load_participant(orchestration_session_id, participant_id);
        let resume_eligible = participant
            .pointer("/internal/resume_eligible")
            .and_then(Value::as_bool);
        let attached_client_present = participant
            .pointer("/internal/attached_client_present")
            .and_then(Value::as_bool);
        if resume_eligible == Some(true) && attached_client_present == Some(false) {
            return participant;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!(
        "timed out waiting for participant {} in session {} to become detached and resume-eligible",
        participant_id, orchestration_session_id
    );
}

#[cfg(not(target_os = "linux"))]
fn wait_for_successor_owner_pid(
    fixture: &AgentControlFixture,
    orchestration_session_id: &str,
    previous_participant_id: &str,
    timeout: Duration,
) -> u32 {
    let start = Instant::now();
    while start.elapsed() < timeout {
        let session = fixture.load_orchestration_session(orchestration_session_id);
        let participant_changed = session
            .get("active_session_handle_id")
            .and_then(Value::as_str)
            .is_some_and(|participant_id| participant_id != previous_participant_id);
        let shell_owner_pid = session
            .get("shell_owner_pid")
            .and_then(Value::as_u64)
            .map(|pid| pid as u32);
        if participant_changed && shell_owner_pid.is_some_and(pid_is_alive) {
            return shell_owner_pid.expect("owner pid");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!(
        "timed out waiting for successor owner pid in orchestration session {}",
        orchestration_session_id
    );
}

#[cfg(target_os = "linux")]
fn session_participant_manifests(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    let participants_dir = canonical_participants_dir(substrate_home, orchestration_session_id);
    let Ok(entries) = fs::read_dir(participants_dir) else {
        return Vec::new();
    };
    let mut manifests = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().and_then(|value| value.to_str()) == Some("json"))
        .map(|entry| read_json_file(&entry.path()))
        .collect::<Vec<_>>();
    manifests.sort_by(|left, right| {
        left.get("participant_id")
            .and_then(Value::as_str)
            .cmp(&right.get("participant_id").and_then(Value::as_str))
    });
    manifests
}

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
fn participant_is_bootstrap_exited_parked_world_member(manifest: &Value) -> bool {
    manifest.get("state").and_then(Value::as_str) == Some("ready")
        && manifest
            .pointer("/internal/uaa_session_id")
            .and_then(Value::as_str)
            .is_some()
        && manifest
            .pointer("/internal/control_owner_retained")
            .and_then(Value::as_bool)
            == Some(false)
        && manifest
            .pointer("/internal/event_stream_active")
            .and_then(Value::as_bool)
            == Some(false)
        && manifest
            .pointer("/internal/completion_observer_retained")
            .and_then(Value::as_bool)
            == Some(false)
        && manifest
            .pointer("/internal/ownership_valid")
            .and_then(Value::as_bool)
            == Some(false)
        && manifest
            .pointer("/internal/terminal_observed_at")
            .is_none_or(Value::is_null)
}

#[cfg(target_os = "linux")]
fn authoritative_live_world_member_manifests_for_session(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    session_participant_manifests(substrate_home, orchestration_session_id)
        .into_iter()
        .filter(|manifest| manifest.get("role").and_then(Value::as_str) == Some("member"))
        .filter(|manifest| {
            manifest.pointer("/execution/scope").and_then(Value::as_str) == Some("world")
        })
        .filter(participant_is_authoritative_live)
        .collect()
}

#[cfg(target_os = "linux")]
fn bootstrap_exited_parked_world_member_manifests_for_session(
    substrate_home: &Path,
    orchestration_session_id: &str,
) -> Vec<Value> {
    session_participant_manifests(substrate_home, orchestration_session_id)
        .into_iter()
        .filter(|manifest| manifest.get("role").and_then(Value::as_str) == Some("member"))
        .filter(|manifest| {
            manifest.pointer("/execution/scope").and_then(Value::as_str) == Some("world")
        })
        .filter(participant_is_bootstrap_exited_parked_world_member)
        .collect()
}

#[cfg(target_os = "linux")]
fn wait_for_bootstrap_exited_parked_world_member_count(
    fixture: &AgentControlFixture,
    orchestration_session_id: &str,
    expected_count: usize,
    timeout: Duration,
) -> Vec<Value> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let parked_members = bootstrap_exited_parked_world_member_manifests_for_session(
            &fixture.substrate_home,
            orchestration_session_id,
        );
        let live_members = authoritative_live_world_member_manifests_for_session(
            &fixture.substrate_home,
            orchestration_session_id,
        );
        if parked_members.len() == expected_count && live_members.is_empty() {
            return parked_members;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    panic!(
        "timed out waiting for parked bootstrap-exited world member count == {expected_count}; parked={:?} live={:?}",
        bootstrap_exited_parked_world_member_manifests_for_session(
            &fixture.substrate_home,
            orchestration_session_id
        ),
        authoritative_live_world_member_manifests_for_session(
            &fixture.substrate_home,
            orchestration_session_id
        ),
    );
}

fn write_json_file(path: &Path, value: &Value) {
    let parent = path.parent().expect("fixture json path should have parent");
    fs::create_dir_all(parent)
        .unwrap_or_else(|err| panic!("failed to create {}: {err}", parent.display()));
    fs::write(
        path,
        serde_json::to_vec_pretty(value).expect("serialize fixture json"),
    )
    .unwrap_or_else(|err| panic!("failed to write {}: {err}", path.display()));
}

fn host_attach_contract_manifest(
    fixture: &AgentControlFixture,
    agent_id: &str,
    orchestration_session_id: &str,
) -> Value {
    let host_agent_id = canonical_fixture_agent_id(agent_id, "host");
    let backend_kind = runtime_family_for_fixture_agent(&host_agent_id);
    json!({
        "backend_id": format!("cli:{host_agent_id}"),
        "execution_scope": "host",
        "protocol": PURE_AGENT_PROTOCOL,
        "launch_descriptor": {
            "agent_id": host_agent_id.as_str(),
            "backend_id": format!("cli:{host_agent_id}"),
            "backend_kind": backend_kind,
            "protocol": PURE_AGENT_PROTOCOL,
            "execution_scope": "host",
            "binary_path": fixture.fake_codex.display().to_string()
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
            agents_allowed_backends: vec![format!("cli:{host_agent_id}")],
            ..Policy::default()
        }).expect("serialize effective policy"),
        "continuity_uaa_session_id": format!("uaa-{orchestration_session_id}")
    })
}

#[cfg(not(target_os = "linux"))]
struct ObligationRecordSpec<'a> {
    orchestration_session_id: &'a str,
    obligation_id: &'a str,
    kind: &'a str,
    attach_state: &'a str,
    attach_attempt_count: u64,
    attach_claim_owner: Option<&'a str>,
    attach_completion_reason: Option<&'a str>,
    ts: &'a str,
}

#[cfg(not(target_os = "linux"))]
fn write_obligation_record(fixture: &AgentControlFixture, spec: ObligationRecordSpec<'_>) {
    write_json_file(
        &canonical_obligation_path(
            &fixture.substrate_home,
            spec.orchestration_session_id,
            spec.obligation_id,
        ),
        &json!({
            "orchestration_session_id": spec.orchestration_session_id,
            "obligation_id": spec.obligation_id,
            "kind": spec.kind,
            "severity": "info",
            "attention_required": true,
            "state": "pending",
            "review_state": "unread",
            "attach_state": spec.attach_state,
            "attach_attempt_count": spec.attach_attempt_count,
            "attach_claim_owner": spec.attach_claim_owner,
            "attach_last_attempt_at": if spec.attach_attempt_count > 0 { Value::String(spec.ts.to_string()) } else { Value::Null },
            "attach_completion_reason": spec.attach_completion_reason,
            "created_at": spec.ts,
            "updated_at": spec.ts,
            "resolved_at": Value::Null,
            "summary": format!("summary for {}", spec.obligation_id),
            "resolution_note": Value::Null,
            "source_participant_id": Value::Null,
            "target_backend_id": "cli:codex-host",
            "world_id": Value::Null,
            "world_generation": Value::Null,
            "payload": Value::Null
        }),
    );
}

#[cfg(not(target_os = "linux"))]
fn write_active_orchestration_session(
    fixture: &AgentControlFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: &str,
    ts: &str,
) {
    let host_agent_id = canonical_fixture_agent_id(agent_id, "host");
    write_json_file(
        &canonical_orchestration_session_path(&fixture.substrate_home, orchestration_session_id),
        &json!({
            "orchestration_session_id": orchestration_session_id,
            "shell_trace_session_id": "ses_agent_control",
            "workspace_root": fixture.workspace_root.display().to_string(),
            "shell_owner_pid": std::process::id(),
            "state": "active",
            "posture": "active_attached",
            "posture_changed_at": ts,
            "opened_at": ts,
            "last_active_at": ts,
            "orchestrator_agent_id": host_agent_id.as_str(),
            "orchestrator_backend_id": format!("cli:{host_agent_id}"),
            "orchestrator_protocol": PURE_AGENT_PROTOCOL,
            "active_session_handle_id": active_session_handle_id,
            "attached_participant_id": active_session_handle_id,
            "pending_inbox_count": 0,
            "last_parked_at": Value::Null,
            "last_attention_at": Value::Null,
            "parked_reason": Value::Null,
            "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
            "world_id": Value::Null,
            "world_generation": Value::Null,
            "invalidation_reason": Value::Null,
            "closed_at": Value::Null,
            "host_attach_contract": host_attach_contract_manifest(
                fixture,
                &host_agent_id,
                orchestration_session_id
            )
        }),
    );
}

#[cfg(not(target_os = "linux"))]
fn write_parked_orchestration_session(
    fixture: &AgentControlFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: &str,
    ts: &str,
) {
    let host_agent_id = canonical_fixture_agent_id(agent_id, "host");
    write_json_file(
        &canonical_orchestration_session_path(&fixture.substrate_home, orchestration_session_id),
        &json!({
            "orchestration_session_id": orchestration_session_id,
            "shell_trace_session_id": "ses_agent_control",
            "workspace_root": fixture.workspace_root.display().to_string(),
            "shell_owner_pid": std::process::id(),
            "state": "active",
            "posture": "parked_resumable",
            "posture_changed_at": ts,
            "opened_at": ts,
            "last_active_at": ts,
            "orchestrator_agent_id": host_agent_id.as_str(),
            "orchestrator_backend_id": format!("cli:{host_agent_id}"),
            "orchestrator_protocol": PURE_AGENT_PROTOCOL,
            "active_session_handle_id": active_session_handle_id,
            "attached_participant_id": Value::Null,
            "pending_inbox_count": 0,
            "last_parked_at": ts,
            "last_attention_at": Value::Null,
            "parked_reason": "owner detached cleanly",
            "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
            "world_id": Value::Null,
            "world_generation": Value::Null,
            "invalidation_reason": Value::Null,
            "closed_at": Value::Null,
            "host_attach_contract": host_attach_contract_manifest(
                fixture,
                &host_agent_id,
                orchestration_session_id
            )
        }),
    );
}

#[cfg(target_os = "linux")]
fn write_parked_world_orchestration_session(
    fixture: &AgentControlFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: &str,
    world_id: &str,
    world_generation: u64,
    ts: &str,
) {
    let host_agent_id = canonical_fixture_agent_id(agent_id, "host");
    write_json_file(
        &canonical_orchestration_session_path(&fixture.substrate_home, orchestration_session_id),
        &json!({
            "orchestration_session_id": orchestration_session_id,
            "shell_trace_session_id": "ses_agent_control",
            "workspace_root": fixture.workspace_root.display().to_string(),
            "shell_owner_pid": std::process::id(),
            "state": "active",
            "posture": "parked_resumable",
            "posture_changed_at": ts,
            "opened_at": ts,
            "last_active_at": ts,
            "orchestrator_agent_id": host_agent_id.as_str(),
            "orchestrator_backend_id": format!("cli:{host_agent_id}"),
            "orchestrator_protocol": PURE_AGENT_PROTOCOL,
            "active_session_handle_id": active_session_handle_id,
            "attached_participant_id": Value::Null,
            "pending_inbox_count": 0,
            "last_parked_at": ts,
            "last_attention_at": Value::Null,
            "parked_reason": "owner detached cleanly",
            "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
            "world_id": world_id,
            "world_generation": world_generation,
            "invalidation_reason": Value::Null,
            "closed_at": Value::Null,
            "host_attach_contract": host_attach_contract_manifest(
                fixture,
                &host_agent_id,
                orchestration_session_id
            )
        }),
    );
}

#[allow(clippy::too_many_arguments)]
fn write_orchestration_session(
    fixture: &AgentControlFixture,
    agent_id: &str,
    orchestration_session_id: &str,
    active_session_handle_id: Option<&str>,
    state: &str,
    world_id: Option<&str>,
    world_generation: Option<u64>,
    ts: &str,
) {
    let host_agent_id = canonical_fixture_agent_id(agent_id, "host");
    let (posture, attached_participant_id, last_parked_at, parked_reason, closed_at) = match state {
        "active" => (
            "active_attached",
            active_session_handle_id
                .map(Value::from)
                .unwrap_or(Value::Null),
            Value::Null,
            Value::Null,
            Value::Null,
        ),
        "stopped" | "failed" | "invalidated" => (
            "terminal",
            Value::Null,
            Value::Null,
            Value::Null,
            Value::String(ts.to_string()),
        ),
        _ => (
            "active_attached",
            active_session_handle_id
                .map(Value::from)
                .unwrap_or(Value::Null),
            Value::Null,
            Value::Null,
            Value::Null,
        ),
    };
    write_json_file(
        &canonical_orchestration_session_path(&fixture.substrate_home, orchestration_session_id),
        &json!({
            "orchestration_session_id": orchestration_session_id,
            "shell_trace_session_id": "ses_agent_control",
            "workspace_root": fixture.workspace_root.display().to_string(),
            "shell_owner_pid": std::process::id(),
            "state": state,
            "posture": posture,
            "posture_changed_at": ts,
            "opened_at": ts,
            "last_active_at": ts,
            "orchestrator_agent_id": host_agent_id.as_str(),
            "orchestrator_backend_id": format!("cli:{host_agent_id}"),
            "orchestrator_protocol": PURE_AGENT_PROTOCOL,
            "active_session_handle_id": active_session_handle_id,
            "attached_participant_id": attached_participant_id,
            "pending_inbox_count": 0,
            "last_parked_at": last_parked_at,
            "last_attention_at": Value::Null,
            "parked_reason": parked_reason,
            "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
            "world_id": world_id,
            "world_generation": world_generation,
            "invalidation_reason": Value::Null,
            "closed_at": closed_at,
            "host_attach_contract": host_attach_contract_manifest(
                fixture,
                &host_agent_id,
                orchestration_session_id,
            )
        }),
    );
}

#[allow(clippy::too_many_arguments)]
fn write_runtime_participant(
    fixture: &AgentControlFixture,
    participant_id: &str,
    agent_id: &str,
    orchestration_session_id: &str,
    state: &str,
    ownership_valid: bool,
    uaa_session_id: Option<&str>,
    resumed_from_participant_id: Option<&str>,
    ts: &str,
) {
    let host_agent_id = canonical_fixture_agent_id(agent_id, "host");
    let attached_client_present = ownership_valid;
    let resume_eligible = uaa_session_id.is_some() && state != "invalidated";
    let last_attached_at = if resume_eligible {
        Value::String(ts.to_string())
    } else {
        Value::Null
    };
    let last_detached_at = if !attached_client_present && resume_eligible {
        Value::String(ts.to_string())
    } else {
        Value::Null
    };
    let detach_reason = if !attached_client_present && resume_eligible {
        Value::String("owner detached cleanly".to_string())
    } else {
        Value::Null
    };
    write_json_file(
        &canonical_participant_manifest_path(
            &fixture.substrate_home,
            orchestration_session_id,
            participant_id,
        ),
        &json!({
            "participant_id": participant_id,
            "orchestration_session_id": orchestration_session_id,
            "agent_id": host_agent_id.as_str(),
            "backend_id": format!("cli:{host_agent_id}"),
            "role": "orchestrator",
            "protocol": PURE_AGENT_PROTOCOL,
            "execution": { "scope": "host" },
            "state": state,
            "opened_at": ts,
            "last_transition_at": ts,
            "resumed_from_participant_id": resumed_from_participant_id,
            "internal": {
                "resolved_agent_kind": runtime_family_for_fixture_agent(&host_agent_id),
                "resolved_binary_path": fixture.fake_codex.display().to_string(),
                "shell_owner_pid": std::process::id(),
                "lease_token": format!("lease-{participant_id}"),
                "uaa_session_id": uaa_session_id,
                "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
                "cancel_supported": true,
                "control_owner_retained": ownership_valid,
                "event_stream_active": ownership_valid,
                "completion_observer_retained": ownership_valid,
                "ownership_mode": "attached_control",
                "ownership_valid": ownership_valid,
                "ownership_verified_at": ts,
                "last_heartbeat_at": ts,
                "last_event_at": ts,
                "attached_client_present": attached_client_present,
                "last_attached_at": last_attached_at,
                "last_detached_at": last_detached_at,
                "detach_reason": detach_reason,
                "resume_eligible": resume_eligible,
                "terminal_observed_at": Value::Null,
                "termination_reason": Value::Null,
                "last_error_bucket": Value::Null,
                "last_error_message": Value::Null
            }
        }),
    );
}

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn write_world_member_participant(
    fixture: &AgentControlFixture,
    participant_id: &str,
    agent_id: &str,
    orchestration_session_id: &str,
    orchestrator_participant_id: &str,
    world_id: &str,
    world_generation: u64,
    state: &str,
    ownership_valid: bool,
    uaa_session_id: Option<&str>,
    ts: &str,
) {
    let world_agent_id = canonical_fixture_agent_id(agent_id, "world");
    write_json_file(
        &canonical_participant_manifest_path(
            &fixture.substrate_home,
            orchestration_session_id,
            participant_id,
        ),
        &json!({
            "participant_id": participant_id,
            "orchestration_session_id": orchestration_session_id,
            "agent_id": world_agent_id.as_str(),
            "backend_id": format!("cli:{world_agent_id}"),
            "role": "member",
            "protocol": PURE_AGENT_PROTOCOL,
            "execution": { "scope": "world" },
            "state": state,
            "opened_at": ts,
            "last_transition_at": ts,
            "parent_session_handle_id": Value::Null,
            "resumed_from_session_handle_id": Value::Null,
            "world_id": world_id,
            "world_generation": world_generation,
            "orchestrator_participant_id": orchestrator_participant_id,
            "internal": {
                "resolved_agent_kind": runtime_family_for_fixture_agent(&world_agent_id),
                "resolved_binary_path": fixture.fake_codex.display().to_string(),
                "shell_owner_pid": std::process::id(),
                "lease_token": format!("lease-{participant_id}"),
                "uaa_session_id": uaa_session_id,
                "latest_run_id": "0195f8f1-7a35-7b7f-9c4d-9a7c2f5d6fab",
                "cancel_supported": true,
                "control_owner_retained": ownership_valid,
                "event_stream_active": ownership_valid,
                "completion_observer_retained": ownership_valid,
                "ownership_mode": "member_runtime",
                "ownership_valid": ownership_valid,
                "ownership_verified_at": ts,
                "last_heartbeat_at": ts,
                "last_event_at": ts,
                "terminal_observed_at": Value::Null,
                "termination_reason": Value::Null,
                "last_error_bucket": Value::Null,
                "last_error_message": Value::Null
            }
        }),
    );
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

impl Drop for PtyRepl {
    fn drop(&mut self) {
        self.stop_reader.store(true, Ordering::Relaxed);
        self.master.take();
        if self.waited.is_none() {
            let _ = self.child.kill();
            let _ = self.child.try_wait().ok().flatten().map(|status| {
                self.waited = Some(status);
            });
        }
        if let Some(handle) = self.reader_handle.take() {
            let _ = handle.join();
        }
    }
}

impl PtyRepl {
    fn spawn(fixture: &AgentControlFixture) -> Self {
        Self::spawn_with_options(fixture, None)
    }

    #[cfg(target_os = "linux")]
    fn spawn_with_world_socket(fixture: &AgentControlFixture, socket_path: &Path) -> Self {
        Self::spawn_with_options(fixture, Some(socket_path))
    }

    fn spawn_with_options(fixture: &AgentControlFixture, socket_path: Option<&Path>) -> Self {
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

        let mut cmd = CommandBuilder::new(binary_path());
        cmd.arg("--install-prefix");
        cmd.arg(&fixture.substrate_home);
        cmd.cwd(&fixture.workspace_root);
        cmd.env("HOME", &fixture.home);
        cmd.env("USERPROFILE", &fixture.home);
        cmd.env("SUBSTRATE_HOME", &fixture.substrate_home);
        cmd.env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            &fixture.fake_world_deps_bin,
        );
        cmd.env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path());
        cmd.env("SHIM_TRACE_LOG", fixture.trace_path());
        cmd.env_remove("SHIM_ORIGINAL_PATH");
        cmd.env_remove("SUBSTRATE_WORLD");
        cmd.env_remove("SUBSTRATE_WORLD_ENABLED");
        cmd.env_remove("SUBSTRATE_WORLD_ID");
        match socket_path {
            Some(socket_path) => {
                cmd.env("SUBSTRATE_WORLD_SOCKET", socket_path);
                cmd.env("SUBSTRATE_OVERRIDE_WORLD", "enabled");
                cmd.arg("--world");
            }
            None => {
                cmd.env("SUBSTRATE_OVERRIDE_WORLD", "disabled");
            }
        }
        cmd.env("SHELL", "/bin/bash");
        cmd.arg("--async-repl");
        cmd.arg("--shim-skip");

        let child = pair.slave.spawn_command(cmd).expect("spawn substrate repl");
        let writer: Arc<Mutex<Box<dyn Write + Send>>> =
            Arc::new(Mutex::new(master.take_writer().expect("take writer")));
        let output = Arc::new(Mutex::new(Vec::new()));
        let stop_reader = Arc::new(AtomicBool::new(false));
        let output_for_thread = output.clone();
        let stop_for_thread = stop_reader.clone();
        let writer_for_thread = Arc::downgrade(&writer);
        let reader_handle = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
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
                        let err = std::io::Error::last_os_error();
                        if err.kind() == std::io::ErrorKind::WouldBlock {
                            std::thread::sleep(Duration::from_millis(25));
                            continue;
                        }
                        break;
                    }

                    let n = rc as usize;
                    let chunk = &buf[..n];
                    if chunk.windows(4).any(|window| window == b"\x1b[6n") {
                        if let Some(writer) = writer_for_thread.upgrade() {
                            if let Ok(mut handle) = writer.lock() {
                                let _ = handle.write_all(b"\x1b[1;1R");
                                let _ = handle.flush();
                            }
                        }
                    }
                    if chunk.windows(5).any(|window| window == b"\x1b[18t") {
                        if let Some(writer) = writer_for_thread.upgrade() {
                            if let Ok(mut handle) = writer.lock() {
                                let _ = handle.write_all(b"\x1b[8;24;80t");
                                let _ = handle.flush();
                            }
                        }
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
        let mut writer = self.writer.lock().expect("pty writer");
        writer.write_all(line.as_bytes()).expect("write line");
        writer.write_all(b"\n").expect("write newline");
        writer.flush().expect("flush line");
    }

    fn wait_for_output(&self, needle: &str, timeout: Duration) -> Option<usize> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            let output = self.output.lock().expect("output lock");
            if let Ok(text) = std::str::from_utf8(&output) {
                if let Some(pos) = text.find(needle) {
                    return Some(pos);
                }
            }
            drop(output);
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    fn shutdown_graceful(mut self, timeout: Duration) -> (i32, Vec<u8>) {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.waited = Some(status);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.waited.is_none() {
            let _ = self.child.kill();
            if let Ok(Some(status)) = self.child.try_wait() {
                self.waited = Some(status);
            }
        }

        self.stop_reader.store(true, Ordering::Relaxed);
        self.master.take();
        if let Some(handle) = self.reader_handle.take() {
            let _ = handle.join();
        }

        let code = self
            .waited
            .as_ref()
            .map(|status| status.exit_code() as i32)
            .unwrap_or(-1);
        let output = self.output.lock().expect("output lock").clone();
        (code, output)
    }
}

#[cfg(target_os = "linux")]
fn repl_output_string(repl: &PtyRepl) -> String {
    String::from_utf8_lossy(&repl.output.lock().expect("output lock")).into_owned()
}

#[cfg(target_os = "linux")]
fn repl_output_len(repl: &PtyRepl) -> usize {
    repl.output.lock().expect("output lock").len()
}

#[cfg(target_os = "linux")]
fn wait_for_output_after(
    repl: &PtyRepl,
    needle: &str,
    offset: usize,
    timeout: Duration,
) -> Option<usize> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        let output = repl.output.lock().expect("output lock");
        if output.len() >= offset {
            if let Ok(text) = std::str::from_utf8(&output[offset..]) {
                if let Some(pos) = text.find(needle) {
                    return Some(offset + pos);
                }
            }
        }
        drop(output);
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

#[cfg(target_os = "linux")]
fn compact_transport_fragment(id: &str) -> String {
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
fn private_prompt_transport_path(
    substrate_home: &Path,
    orchestration_session_id: &str,
    participant_id: &str,
) -> PathBuf {
    let session_fragment = compact_transport_fragment(orchestration_session_id);
    let participant_fragment = compact_transport_fragment(participant_id);
    let socket_name = format!("{session_fragment}-{participant_fragment}.prompt.sock");
    let preferred = substrate_home
        .join("run")
        .join("agent-hub")
        .join("handles")
        .join("prompt")
        .join(&socket_name);
    if preferred.as_os_str().len() > 100 {
        return PathBuf::from("/tmp")
            .join("substrate-agent-hub-prompt")
            .join(socket_name);
    }
    preferred
}

#[cfg(target_os = "linux")]
fn wait_for_private_prompt_transport_path(
    substrate_home: &Path,
    orchestration_session_id: &str,
    participant_id: &str,
    timeout: Duration,
) -> PathBuf {
    let path =
        private_prompt_transport_path(substrate_home, orchestration_session_id, participant_id);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return path;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    panic!(
        "timed out waiting for private prompt transport {}; session manifests={:#?}",
        path.display(),
        session_participant_manifests(substrate_home, orchestration_session_id),
    );
}

#[cfg(target_os = "linux")]
fn wait_for_shell_owned_session_ready(
    fixture: &AgentControlFixture,
    repl: &PtyRepl,
    output_offset: usize,
    timeout: Duration,
) -> (String, String) {
    let session = wait_for_single_active_session(fixture, timeout);
    wait_for_output_after(repl, "substrate>", output_offset, timeout)
        .unwrap_or_else(|| {
            panic!(
                "timed out waiting for prompt after shell-owned session became active; output:\n{}\nsessions: {:#?}",
                repl_output_string(repl),
                session_state_snapshot(fixture),
            )
        });
    session
}

#[test]
#[serial]
fn public_start_plain_human_streams_events_before_completion_summary() {
    #[cfg(target_os = "linux")]
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    #[cfg(not(target_os = "linux"))]
    let fixture = AgentControlFixture::new();

    #[cfg(target_os = "linux")]
    let cli_image = {
        ensure_substrate_built();
        let image = host_lane_capture_cli_image("baseline");
        let mut init_command = fixture.command();
        init_command
            .arg("workspace")
            .arg("init")
            .arg(&fixture.workspace_root)
            .arg("--force");
        let init_output = host_lane_run_witnessed(&mut init_command, &image, "workspace-init")
            .expect("run workspace init");
        assert!(
            init_output.status.success(),
            "workspace init should succeed: {init_output:?}"
        );
        image
    };
    #[cfg(not(target_os = "linux"))]
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    #[cfg(target_os = "linux")]
    admit_controlled_gateway_fixture(&fixture, true);
    #[cfg(target_os = "linux")]
    assert_eq!(host_lane_capture_cli_image("start-before"), cli_image);

    assert_plain_human_prompt_streams_before_summary(
        &fixture,
        &[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "hello from start",
        ],
        "start",
        "startup prompt success",
    );
    #[cfg(target_os = "linux")]
    assert_eq!(host_lane_capture_cli_image("start-after"), cli_image);
}

#[test]
#[serial]
fn public_start_emits_streaming_ndjson_and_durable_hsa_continuity() {
    #[cfg(target_os = "linux")]
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    #[cfg(not(target_os = "linux"))]
    let fixture = AgentControlFixture::new();

    #[cfg(target_os = "linux")]
    let cli_image = {
        ensure_substrate_built();
        let image = host_lane_capture_cli_image("baseline");
        let mut init_command = fixture.command();
        init_command
            .arg("workspace")
            .arg("init")
            .arg(&fixture.workspace_root)
            .arg("--force");
        let init_output = host_lane_run_witnessed(&mut init_command, &image, "workspace-init")
            .expect("run workspace init");
        assert!(
            init_output.status.success(),
            "workspace init should succeed: {init_output:?}"
        );
        image
    };
    #[cfg(not(target_os = "linux"))]
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    #[cfg(target_os = "linux")]
    admit_controlled_gateway_fixture(&fixture, true);

    let start_args = [
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from start",
        "--json",
    ];
    #[cfg(target_os = "linux")]
    let start_output = {
        let mut command = fixture.command();
        command
            .current_dir(&fixture.workspace_root)
            .env(
                "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
                "host-lane-test-token",
            )
            .env(
                "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
                "host-lane-test-account",
            )
            .args(start_args);
        host_lane_run_witnessed(&mut command, &cli_image, "start").expect("run public Start")
    };
    #[cfg(not(target_os = "linux"))]
    let start_output = fixture.run(&start_args);
    assert!(
        start_output.status.success(),
        "public start should succeed: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start_accepted = find_ndjson_record(&start_records, "accepted");
    assert_eq!(
        start_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "public start must stream acceptance before terminal completion: {start_records:?}"
    );
    let start_json = find_ndjson_record(&start_records, "completed");
    assert_eq!(
        start_json.get("action").and_then(Value::as_str),
        Some("start")
    );
    assert_eq!(
        start_json.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(
        start_accepted.get("scope").and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        start_json.get("turn_outcome").and_then(Value::as_str),
        Some("success")
    );
    assert_eq!(
        start_json.get("session_posture").and_then(Value::as_str),
        Some("detached_reattachable")
    );
    assert_eq!(
        start_json.get("state").and_then(Value::as_str),
        Some("active")
    );
    assert!(
        start_json.get("source_orchestration_session_id").is_none(),
        "start must not surface source_orchestration_session_id: {start_json}"
    );
    assert_empty_warnings(start_json);

    let orchestration_session_id = start_json["orchestration_session_id"]
        .as_str()
        .expect("start session id")
        .to_string();
    let participant_id = start_json["participant_id"]
        .as_str()
        .expect("start participant id")
        .to_string();
    #[cfg(target_os = "linux")]
    let authority_root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    #[cfg(target_os = "linux")]
    let authority = {
        assert_eq!(
            authority_root.get("schema_version").and_then(Value::as_u64),
            Some(3)
        );
        let record = authority_root
            .get("session_namespace_map")
            .and_then(|sessions| sessions.get(&orchestration_session_id))
            .expect("HSA session for public Start");
        assert_eq!(
            record.get("kind").and_then(Value::as_str),
            Some("Authority")
        );
        record
            .get("value")
            .cloned()
            .expect("HSA authority record value")
    };
    #[cfg(not(target_os = "linux"))]
    let authority = fixture.load_hsa_authority(&orchestration_session_id);
    assert_eq!(
        authority
            .get("active_authoritative_participant_id")
            .and_then(Value::as_str),
        Some(participant_id.as_str()),
        "public Start must preserve its exact authoritative participant after settlement"
    );
    assert_eq!(
        authority.get("authority_revision").and_then(Value::as_u64),
        Some(3),
        "successful Start must durably commit registration and settlement revisions"
    );
    assert_eq!(
        authority
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ParkedResumable"),
        "successful Start must settle HSA to ParkedResumable"
    );
    let handle_refs = authority
        .get("internal_resume_handle_refs")
        .and_then(Value::as_array)
        .expect("HSA resume handle refs");
    assert_eq!(
        handle_refs.len(),
        2,
        "successful Start must reference the registered and settled continuation objects"
    );
    let registered_handle = fixture.load_hsa_object(&handle_refs[0]);
    let settled_handle = fixture.load_hsa_object(&handle_refs[1]);
    assert_eq!(
        registered_handle
            .pointer("/state/kind")
            .and_then(Value::as_str),
        Some("Registered")
    );
    assert_eq!(
        settled_handle
            .pointer("/state/kind")
            .and_then(Value::as_str),
        Some("Settled")
    );
    assert_eq!(
        settled_handle
            .get("internal_uaa_session_id")
            .and_then(Value::as_str),
        Some("thread-test"),
        "public Start must bind the continuation produced by the one real exchange"
    );
    assert!(
        !canonical_orchestration_session_path(&fixture.substrate_home, &orchestration_session_id)
            .exists(),
        "authority-managed public Start must not create legacy StateStore authority"
    );
    let start_args = fixture.read_fake_codex_args(1);
    assert!(
        start_args.iter().any(|arg| arg == "exec"),
        "startup invocation must use codex exec: {start_args:?}"
    );
    assert!(
        start_args.iter().any(|arg| arg == "--json"),
        "startup invocation must use codex exec --json: {start_args:?}"
    );
    assert!(
        !start_args.iter().any(|arg| arg == "resume"),
        "start prompt must not use resume on the initial retained exec: {start_args:?}"
    );
    let start_stdin = fixture.read_fake_codex_stdin(1);
    let start_env = fixture.read_fake_codex_env(1);
    assert!(
        start_stdin.contains("hello from start"),
        "the first visible start prompt must ride the startup exec stdin payload: {start_stdin:?}"
    );
    assert!(
        start_stdin.contains("Substrate host toolbox contract:"),
        "start prompt must disclose the host toolbox contract on the first validated Codex-backed path: {start_stdin:?}"
    );
    assert!(
        start_stdin.contains("run_world_task")
            && start_stdin.contains("spawn_world_worker")
            && start_stdin.contains("inspect_world_worker"),
        "start prompt must enumerate the frozen host-tool vocabulary: {start_stdin:?}"
    );
    assert!(
        start_stdin.contains("host-only sessions cannot bootstrap the first binding through these tools"),
        "start prompt must disclose that fresh world-dispatch tools need an existing authoritative world binding: {start_stdin:?}"
    );
    assert!(
        !start_stdin.contains("Enter persistent Substrate host orchestrator mode."),
        "start prompt must not be wrapped in hidden host bootstrap instructions: {start_stdin:?}"
    );
    assert!(
        !start_stdin.contains("First visible operator request:"),
        "start prompt must not be rewritten into a bootstrap+visible composed payload: {start_stdin:?}"
    );
    #[cfg(target_os = "linux")]
    let expected_endpoint = {
        use sha2::{Digest as _, Sha256};

        let store_id = authority_root
            .get("authority_store_id")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .expect("nonempty HSA authority store id");
        assert!(!orchestration_session_id.is_empty());
        assert!(!participant_id.is_empty());
        assert_eq!(
            authority
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(
            authority
                .pointer("/workspace_binding/authority_store_id")
                .and_then(Value::as_str),
            Some(store_id)
        );
        let digest = |domain: &str, parts: &[&[u8]]| {
            let mut hasher = Sha256::new();
            hasher.update(domain.as_bytes());
            for part in parts {
                hasher.update((part.len() as u64).to_be_bytes());
                hasher.update(*part);
            }
            format!("{:x}", hasher.finalize())
        };
        let uid = unsafe { libc::geteuid() };
        let uid_bytes = uid.to_be_bytes();
        let home = fixture.substrate_home.as_os_str().as_encoded_bytes();
        let episode = digest(
            "substrate.host-execution-episode.identity.v1",
            &[
                store_id.as_bytes(),
                orchestration_session_id.as_bytes(),
                participant_id.as_bytes(),
                b"runtime-toolbox",
                participant_id.as_bytes(),
            ],
        );
        let episode_id = format!("hee_{}", &episode[..32]);
        let namespace = digest(
            "substrate.host-execution-episode.store-path.v1",
            &[home, &uid_bytes, store_id.as_bytes()],
        );
        let endpoint = digest(
            "substrate.host-execution-episode.toolbox-path.v1",
            &[
                home,
                &uid_bytes,
                store_id.as_bytes(),
                orchestration_session_id.as_bytes(),
                participant_id.as_bytes(),
                episode_id.as_bytes(),
            ],
        );
        let preferred = fixture
            .substrate_home
            .join("run")
            .join("agent-toolbox")
            .join(format!("u{uid}"))
            .join(&namespace[..16])
            .join(format!("{}.sock", &endpoint[..32]));
        let path = if preferred.as_os_str().len() <= TOOLBOX_UNIX_PATH_FALLBACK_THRESHOLD {
            preferred
        } else {
            PathBuf::from("/tmp")
                .join(format!("substrate-agent-toolbox-u{uid}"))
                .join(&namespace[..16])
                .join(format!("{}.sock", &endpoint[..32]))
        };
        format!("unix://{}", path.display())
    };
    #[cfg(not(target_os = "linux"))]
    let expected_endpoint =
        expected_toolbox_endpoint(&fixture.substrate_home, &orchestration_session_id);
    assert_eq!(
        start_env.get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT").map(String::as_str),
        Some(expected_endpoint.as_str()),
        "startup exec must receive the authoritative runtime-owned toolbox endpoint env: {start_env:?}"
    );
    assert_eq!(
        start_env.get("SUBSTRATE_AGENT_TOOLBOX_VERSION").map(String::as_str),
        Some("1"),
        "startup exec must receive the authoritative runtime-owned toolbox version env: {start_env:?}"
    );
    assert_eq!(
        start_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
            .map(String::as_str),
        Some("1"),
        "startup exec must only advertise a toolbox endpoint once the socket is already bound: {start_env:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(2).exists(),
        "agent start must cause exactly one Codex exec launch before any follow-up turn"
    );
}

#[test]
#[serial]
fn public_start_indeterminate_handoff_retries_without_provider_replay() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_with_indeterminate_start_handoff,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let start_args = [
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "one real prompt with ambiguous provider acceptance",
        "--json",
    ];

    let first = fixture.run(&start_args);
    assert!(
        !first.status.success(),
        "ambiguous provider handoff must not report successful Start: {first:?}"
    );
    assert_eq!(
        find_ndjson_record(&parse_ndjson_output(&first), "failed")
            .get("error_code")
            .and_then(Value::as_str),
        Some("submission_outcome_unknown"),
        "ambiguous provider handoff must return the typed durable result: {first:?}"
    );
    assert_eq!(
        fixture
            .read_fake_codex_stdin(1)
            .matches("one real prompt")
            .count(),
        1,
        "the caller's real prompt must be submitted once"
    );
    assert!(
        !fixture
            .read_fake_codex_stdin(1)
            .contains("Enter persistent Substrate host orchestrator mode."),
        "the ambiguous path must not introduce a hidden bootstrap prompt"
    );

    let second = fixture.run(&start_args);
    assert!(
        !second.status.success(),
        "retry of indeterminate Start must remain unsuccessful: {second:?}"
    );
    assert_eq!(
        find_ndjson_record(&parse_ndjson_output(&second), "failed")
            .get("error_code")
            .and_then(Value::as_str),
        Some("submission_outcome_unknown"),
        "retry must join the same typed indeterminate result: {second:?}"
    );
    let count_path = fixture
        .fake_codex
        .parent()
        .expect("fake codex parent")
        .join("fake-codex.count");
    assert_eq!(
        fs::read_to_string(count_path).expect("read provider invocation count"),
        "1",
        "retry from indeterminate must perform zero provider submissions"
    );
    assert!(
        !fixture.fake_codex_args_path(2).exists(),
        "retry must fail before a second provider launch"
    );

    let root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    let transactions = root
        .get("start_transaction_map")
        .and_then(Value::as_object)
        .expect("durable Start transaction map");
    assert_eq!(transactions.len(), 1);
    let transaction = transactions.values().next().expect("Start transaction");
    assert_eq!(
        transaction.pointer("/state/kind").and_then(Value::as_str),
        Some("PromptSubmissionIndeterminate")
    );
    let orchestration_session_id = transaction
        .get("orchestration_session_id")
        .and_then(Value::as_str)
        .expect("transaction session");
    let authority = fixture.load_hsa_authority(orchestration_session_id);
    assert_eq!(
        authority
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ActiveAttached")
    );
    assert!(
        authority
            .get("internal_resume_handle_refs")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty),
        "indeterminate Start must not mint a resumable handle"
    );
}

#[test]
#[serial]
fn public_turn_plain_human_streams_events_before_completion_summary() {
    #[cfg(target_os = "linux")]
    let fixture = AgentControlFixture::new_with_fake_codex(|dir| {
        let path = write_fake_codex_script_with_finite_start(dir);
        // Keep provider success and process exit without an exact terminal turn match.
        let source = fs::read_to_string(&path).expect("read selected fake codex");
        let terminal = r#"printf '{"type":"turn.completed","thread_id":"thread-test","turn_id":"turn-%s"}\r\n' "$count""#;
        assert_eq!(source.matches(terminal).count(), 1);
        let mismatched_terminal =
            terminal.replace(r#""turn_id":"turn-%s""#, r#""turn_id":"unbound-turn-%s""#);
        fs::write(&path, source.replacen(terminal, &mismatched_terminal, 1))
            .expect("withhold exact resumed terminal evidence");
        path
    });
    #[cfg(not(target_os = "linux"))]
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from start",
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "setup public start should succeed: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start_json = find_ndjson_record(&start_records, "completed");
    let orchestration_session_id = start_json["orchestration_session_id"]
        .as_str()
        .expect("start session id")
        .to_string();
    let settled_start = fixture.load_hsa_authority(&orchestration_session_id);
    let settled_resume_handle = settled_start
        .get("internal_resume_handle_refs")
        .and_then(Value::as_array)
        .and_then(|refs| refs.last())
        .cloned()
        .expect("settled Start resume handle");

    let turn_args = [
        "agent",
        "turn",
        "--session",
        &orchestration_session_id,
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from turn",
        "--json",
    ];
    let turn_output = fixture.run(&turn_args);
    assert!(
        !turn_output.status.success(),
        "provider completion without retained actor-event evidence must fail closed: {turn_output:?}"
    );
    let turn_records = parse_ndjson_output(&turn_output);
    assert_eq!(
        turn_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "ResumeOneTurn must stream exact input acceptance before provider events: {turn_records:?}"
    );
    assert_eq!(
        turn_records
            .last()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("failed"),
        "provider completion alone must not become post-turn truth: {turn_records:?}"
    );

    let turn_provider_args = fixture.read_fake_codex_args(2);
    assert!(
        turn_provider_args.iter().any(|arg| arg == "resume")
            && turn_provider_args.iter().any(|arg| arg == "thread-test"),
        "public Turn must use the durable Start continuation: {turn_provider_args:?}"
    );
    assert!(
        fixture.read_fake_codex_stdin(2).contains("hello from turn"),
        "ResumeOneTurn must submit the caller's exact visible turn"
    );

    let hsa_root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    let successors = hsa_root
        .get("successor_transition_intent_map")
        .and_then(Value::as_object)
        .expect("HSA successor map");
    let resume_intents = successors
        .values()
        .filter(|intent| {
            intent.pointer("/mode/kind").and_then(Value::as_str) == Some("ResumeOneTurn")
        })
        .collect::<Vec<_>>();
    assert_eq!(resume_intents.len(), 1, "exactly one public ResumeOneTurn");
    let resume = resume_intents[0];
    assert_eq!(
        resume.get("resume_handle_ref"),
        Some(&settled_resume_handle),
        "ResumeOneTurn must consume the exact durable handle settled by Start"
    );
    assert_eq!(
        resume
            .pointer("/input_handoff/kind")
            .and_then(Value::as_str),
        Some("Accepted"),
        "provider handoff must occur only after durable HSA input acceptance"
    );
    assert_eq!(
        resume
            .pointer("/state/value/post_turn/kind")
            .and_then(Value::as_str),
        Some("Pending"),
        "PID, readiness, EOF, timeout, and provider completion must not settle post-turn truth"
    );
    let active_after_turn = fixture.load_hsa_authority(&orchestration_session_id);
    assert_eq!(
        active_after_turn
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ActiveAttached")
    );

    let retry = fixture.run(&turn_args);
    assert!(
        !retry.status.success()
            && String::from_utf8_lossy(&retry.stderr).contains("submission_outcome_unknown"),
        "accepted ResumeOneTurn retry must fail without provider replay: {retry:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(3).exists(),
        "exact retry after accepted ResumeOneTurn input must perform zero provider submissions"
    );

    let mismatched_retry = fixture.run(&[
        "agent",
        "turn",
        "--session",
        &orchestration_session_id,
        "--backend",
        "cli:codex-host",
        "--prompt",
        "substituted turn input",
        "--json",
    ]);
    #[cfg(target_os = "linux")]
    assert!(
        mismatched_retry.status.code() == Some(2)
            && mismatched_retry.stdout.is_empty()
            && String::from_utf8_lossy(&mismatched_retry.stderr)
                == format!(
                    "runtime_start_failed: durable public successor request identity conflicts with the retry for {orchestration_session_id}\n"
                ),
        "substituted ResumeOneTurn input must fail closed: {mismatched_retry:?}"
    );
    #[cfg(not(target_os = "linux"))]
    assert!(
        !mismatched_retry.status.success()
            && String::from_utf8_lossy(&mismatched_retry.stderr)
                .contains("submission_outcome_unknown"),
        "substituted ResumeOneTurn input must fail closed: {mismatched_retry:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(3).exists(),
        "substituted input must not trigger provider submission"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_turn_applies_retained_resume_correlation_and_exact_terminal_cut() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_retained_resume_cut);
    const BACKEND: &str = "cli:codex-world";
    const TURN_PROMPT: &str = "continue the retained target once";
    const REPLY: &str = "retained World member resumed";
    let member = fixture.fake_world_deps_bin.join("codex");
    let attempts = fixture.workspace_root.join("retained-member-attempts");
    let script = r#"#!/bin/sh
set -eu
case "${1-}" in
    --version) printf 'codex-cli 0.88.0\n'; exit 0 ;;
    --help) printf 'Usage: --add-dir --allow-dangerously-skip-permissions\n'; exit 0 ;;
    features) printf '{"features":["add_dir"]}\n'; exit 0 ;;
esac
mode=start
thread=no
for arg in "$@"; do
    case "$arg" in
        resume) mode=resume ;;
        retained-proof-thread) thread=yes ;;
    esac
done
prompt=$(cat)
history=$(/usr/bin/stat -Lc '%d:%i' "$CODEX_HOME")
printf '%s\t%s\t%s\t%s\n' "$mode" "$prompt" "$(cat /proc/self/cgroup)" \
    "$history" >> '__ATTEMPTS__'
case "$mode:$prompt:$thread" in
    'start:establish retained ResumeOneTurn target:no') event=thread.started; id=turn-1 ;;
    'resume:continue the retained target once:yes') event=thread.resumed; id=turn-2 ;;
    *) exit 31 ;;
esac
printf '{"type":"%s","thread_id":"retained-proof-thread"}\n' "$event"
printf '%s\n' '__METADATA_WARNING__'
printf '{"type":"turn.started","thread_id":"retained-proof-thread","turn_id":"%s"}\n' "$id"
if [ "$mode" = resume ]; then
    printf '{"type":"item.completed","thread_id":"retained-proof-thread","turn_id":"turn-2","item_id":"retained-reply","status":"completed","item_type":"agent_message","content":{"text":"__REPLY__"}}\n'
    printf '{"type":"turn.completed","thread_id":"retained-proof-thread","turn_id":"turn-2","last_item_id":"retained-reply"}\n'
else
    printf '{"type":"turn.completed","thread_id":"retained-proof-thread","turn_id":"turn-1"}\n'
fi
"#;
    fs::write(
        &member,
        script
            .replace(
                "__ATTEMPTS__",
                &attempts.to_string_lossy().replace('\'', "'\\''"),
            )
            .replace(
                "__METADATA_WARNING__",
                include_str!("fixtures/codex_0156_fallback.jsonl")
                    .lines()
                    .nth(1)
                    .unwrap(),
            )
            .replace("__REPLY__", REPLY),
    )
    .expect("write World member native fixture");
    fs::set_permissions(&member, fs::Permissions::from_mode(0o755)).unwrap();

    fixture.init_workspace();
    fixture.write_runtime_inventory_with_member_backend_and_world_dispatch(
        Some("codex-world"),
        true,
        &[
            "run_world_task",
            "spawn_world_worker",
            "continue_world_worker",
            "stop_world_worker",
        ],
        &["ephemeral", "retained"],
        &[],
    );
    admit_controlled_gateway_fixture(&fixture, true);
    let config = fixture.substrate_home.join("config.yaml");
    let mut text = fs::read_to_string(&config).expect("read retained fixture config");
    text.push_str("world:\n  enabled: true\n  anchor_mode: workspace\n  caged: false\n  net:\n    filter: false\n");
    fs::write(config, text).expect("configure the installed workspace World");
    fs::set_permissions(
        fixture.substrate_home.join("agents"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    for relative in ["config.yaml", "policy.yaml", "agents/codex.yaml"] {
        fs::set_permissions(
            fixture.substrate_home.join(relative),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
    }

    let command = || {
        let mut command = fixture.command();
        command
            .current_dir(&fixture.workspace_root)
            .env("SUBSTRATE_WORLD_SOCKET", "/run/substrate.sock");
        command
    };
    struct PendingStart {
        child: Option<Child>,
        release: PathBuf,
    }
    impl Drop for PendingStart {
        fn drop(&mut self) {
            let _ = fs::write(&self.release, "");
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    let host_fixture = fixture
        .fake_codex
        .parent()
        .expect("native fixture directory");
    let mut start = PendingStart {
        release: host_fixture.join("retained-start.release"),
        child: Some(fixture.spawn(&[
            "--uncaged",
            "--shim-skip",
            "agent",
            "start",
            "--backend",
            BACKEND,
            "--scope",
            "world",
            "--prompt",
            "start retained correlation proof",
            "--json",
        ])),
    };
    let receipt_path = host_fixture.join("a13p1-retained-worker.json");
    let deadline = Instant::now() + Duration::from_secs(190);
    let spawn_receipt = loop {
        if let Ok(bytes) = fs::read(&receipt_path) {
            if let Ok(receipt) = serde_json::from_slice::<Value>(&bytes) {
                break receipt;
            }
        }
        if start.child.as_mut().unwrap().try_wait().unwrap().is_some() {
            let output = start.child.take().unwrap().wait_with_output().unwrap();
            panic!("World Start exited before retained Spawn: {output:?}");
        }
        assert!(
            Instant::now() < deadline,
            "World Start never registered its retained worker"
        );
        thread::sleep(Duration::from_millis(25));
    };
    let root_path = fixture
        .substrate_home
        .join("authority-v1/state-root-v1.json");
    let root = read_json_file(&root_path);
    let namespace = root["session_namespace_map"]
        .as_object()
        .expect("current HSA");
    assert_eq!(namespace.len(), 1);
    let (session, _) = namespace.iter().next().unwrap();
    let session = session.as_str();
    let active = fixture.load_hsa_authority(session);
    assert_eq!(active["lifecycle_posture"]["kind"], "ActiveAttached");
    let host = active["active_authoritative_participant_id"]
        .as_str()
        .filter(|participant| !participant.is_empty())
        .expect("active Host participant");
    assert_eq!(root["retained_worker_registration_journal"], json!({}));
    let registrations = root["current_v31"]["population"]
        .as_object()
        .expect("authenticated retained registration");
    assert_eq!(registrations.len(), 1);
    let (participant, registration) = registrations.iter().next().unwrap();
    let target = registration["retained_participant_id"]
        .as_str()
        .expect("retained participant");
    assert_eq!(
        active["retained_worker_refs"],
        json!([registration["retained_worker_ref"]])
    );
    assert_eq!(registration["world_binding"], active["world_binding"]);
    let spawned = spawn_receipt
        .get("target_participant_id")
        .or_else(|| spawn_receipt.get("participant_id"))
        .and_then(Value::as_str)
        .expect("retained Spawn participant");
    assert_eq!(participant, target);
    assert_eq!(spawned, target);
    assert_ne!(host, target);
    let world = &active["world_binding"];
    let world_id = world["world_id"].as_str().expect("installed World id");

    let invalid = command()
        .args([
            "agent",
            "turn",
            "--session",
            session,
            "--backend",
            "cli:claude_code-world",
            "--prompt",
            TURN_PROMPT,
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(stderr_text(&invalid).contains("backend_not_in_session"));
    assert_eq!(
        read_json_file(&root_path),
        root,
        "unselected backend changed authority"
    );

    let turn = command()
        .args([
            "agent",
            "turn",
            "--session",
            session,
            "--backend",
            BACKEND,
            "--prompt",
            TURN_PROMPT,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        turn.status.success(),
        "retained public World Turn: {turn:?}"
    );
    let frames = parse_ndjson_output(&turn);
    let accepted_frame = find_ndjson_record(&frames, "accepted");
    let completion_frame = find_ndjson_record(&frames, "completed");
    assert_eq!(frames.first(), Some(accepted_frame));
    assert_eq!(frames.last(), Some(completion_frame));
    for frame in [accepted_frame, completion_frame] {
        assert_eq!(frame["orchestration_session_id"], session);
        assert_eq!(frame["participant_id"], target);
        assert_eq!(frame["backend_id"], BACKEND);
    }
    let actual_replies = frames
        .iter()
        .filter(|frame| frame["kind"] == "event" && frame["data"]["text"] == REPLY)
        .count();
    assert_eq!(
        actual_replies, 1,
        "public Turn must display one retained native reply"
    );

    // Retained turns suppress transport-only status advisories. The notice
    // must not become an extra Worker reply, failure or terminal event.
    assert_eq!(frames.len(), 3, "{frames:?}");
    assert_eq!(completion_frame["turn_outcome"], "success");
    let output = String::from_utf8_lossy(&turn.stdout);
    assert!(!output.contains(codex::ThreadEvent::MODEL_METADATA_FALLBACK_NOTICE));
    assert!(!output.contains("item_0") && !output.contains("agent_wrapper_error"));

    let receipts = read_json_file(
        &fixture
            .substrate_home
            .join("run/agent-hub/world-work-receipt-registry-v1.json"),
    );
    let accepted = receipts["sessions_by_id"][session]["records_by_acceptance_record_id"]
        .as_object()
        .expect("durable retained Turn acceptance");
    assert_eq!(accepted.len(), 1);
    let (acceptance_id, receipt) = accepted.iter().next().unwrap();
    assert_eq!(receipt["acceptance_record_id"], *acceptance_id);
    assert_eq!(receipt["caller_participant_id"], host);
    assert_eq!(receipt["work_identity"]["kind"], "retained_turn");
    assert_eq!(
        receipt["work_identity"]["value"]["target_participant_id"],
        target
    );
    assert_eq!(receipt["world_id"], world["world_id"]);
    assert_eq!(receipt["world_generation"], world["world_generation"]);
    let supervisor = read_json_file(
        &fixture
            .substrate_home
            .join("run/agent-hub/world-work-execution-supervisor-v1.json"),
    );
    let execution = &supervisor["executions_by_acceptance_record_id"][acceptance_id];
    let stream = receipt["runtime_acceptance"]["stream_id"]
        .as_str()
        .filter(|stream| !stream.is_empty())
        .expect("accepted stream");
    assert_eq!(
        execution["claim"]["work_identity"],
        receipt["work_identity"]
    );
    assert_eq!(execution["claim"]["stream_id"], stream);
    assert_eq!(
        execution["terminal"]["frame_identity"]["stream_id"],
        *stream
    );
    assert_eq!(execution["terminal"]["exit_code"], 0);
    assert!(execution["interruption"].is_null());

    let attempts = fs::read_to_string(attempts).expect("native World input");
    let rows: Vec<Vec<_>> = attempts
        .lines()
        .map(|line| line.split('\t').collect())
        .collect();
    assert_eq!(rows.len(), 2, "{attempts}");
    let cgroup = format!("0::/substrate/{world_id}");
    assert_eq!(
        &rows[0][..3],
        &[
            "start",
            "establish retained ResumeOneTurn target",
            cgroup.as_str()
        ]
    );
    assert_eq!(&rows[1][..3], &["resume", TURN_PROMPT, cgroup.as_str()]);
    assert!(
        !rows[0][3].is_empty(),
        "native history identity is required"
    );
    assert_eq!(rows[0][3], rows[1][3], "retained native history changed");
    assert!(
        !fixture.fake_codex_args_path(2).exists(),
        "member Turn invoked the Host provider"
    );

    fs::write(&start.release, "").expect("allow the original Host to finish");
    let started = start.child.take().unwrap().wait_with_output().unwrap();
    assert!(
        started.status.success(),
        "settle original World Start: {started:?}"
    );
    let frames = parse_ndjson_output(&started);
    let completed = find_ndjson_record(&frames, "completed");
    assert_eq!(completed["orchestration_session_id"], session);
    assert_eq!(completed["backend_id"], BACKEND);
    let parked = fixture.load_hsa_authority(session);
    assert!(matches!(
        parked["lifecycle_posture"]["kind"].as_str(),
        Some("ParkedResumable" | "AwaitingAttention")
    ));
    let reattach = command()
        .args(["agent", "reattach", "--session", session, "--json"])
        .output()
        .unwrap();
    assert!(
        reattach.status.success(),
        "reattach the original World selection: {reattach:?}"
    );
    assert_eq!(fixture.load_hsa_authority(session)["world_binding"], *world);

    let stop = command()
        .args(["agent", "stop", "--session", session, "--json"])
        .output()
        .unwrap();
    assert!(stop.status.success(), "close the attached Host: {stop:?}");
    assert_eq!(
        fixture.load_hsa_authority(session)["lifecycle_posture"]["kind"],
        "Terminal"
    );
    let stopped = read_json_file(&root_path);
    let retry = command()
        .args(["agent", "stop", "--session", session, "--json"])
        .output()
        .unwrap();
    assert!(
        retry.status.success(),
        "exact terminal Stop retry: {retry:?}"
    );
    assert_eq!(
        read_json_file(&root_path)["stop_transaction_map"],
        stopped["stop_transaction_map"]
    );
}
#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_stop_active_hsa_owner_requires_bound_delivery_and_terminal_closeout() {
    let mut episode = CurrentHsaStopEpisode::new();
    let stop_output =
        episode
            .fixture
            .run(&["agent", "stop", "--session", &episode.session, "--json"]);
    assert!(
        stop_output.status.success(),
        "active HSA Stop must wait for authenticated owner closeout: {stop_output:?}"
    );
    let turn_output = episode
        .turn
        .take()
        .expect("held public Turn")
        .wait_with_output()
        .expect("collect stopped HSA ResumeOneTurn");
    assert!(
        !turn_output.status.success(),
        "the stopped in-flight ResumeOneTurn must not report provider completion: {turn_output:?}"
    );
    let turn_records = parse_ndjson_output(&turn_output);
    assert_eq!(
        turn_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "ResumeOneTurn input acceptance must precede bound Stop: {turn_records:?}"
    );
    assert_eq!(
        turn_records
            .last()
            .and_then(|record| record.get("error_code"))
            .and_then(Value::as_str),
        Some("submission_outcome_unknown"),
        "bound Stop must leave accepted Turn uncertain without provider terminal evidence: {turn_records:?}"
    );
    assert_eq!(
        parse_json_output(&stop_output)
            .get("state")
            .and_then(Value::as_str),
        Some("terminal")
    );
    assert_eq!(
        episode
            .fixture
            .load_hsa_authority(&episode.session)
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("Terminal")
    );
    let stop = episode.assert_terminal();
    assert!(
        stop.pointer("/state/value/delivery_acceptance_id")
            .is_some_and(|value| !value.is_null()),
        "active Stop terminal truth must retain exact private delivery acceptance"
    );
    assert!(
        !canonical_orchestration_session_path(&episode.fixture.substrate_home, &episode.session)
            .exists(),
        "HSA Stop must not manufacture a legacy orchestration-session projection"
    );
    episode.explicit_cleanup_complete = true;
}

#[test]
#[serial]
fn public_start_requires_exact_backend_for_host_only_version_3_single_placement_inventory() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory_v3_single_placement("host");
    admit_controlled_gateway_fixture(&fixture, true);

    let failed_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex",
        "--prompt",
        "hello from version 3 host start",
        "--json",
    ]);
    assert_eq!(
        failed_output.status.code(),
        Some(2),
        "selector failure output: {failed_output:?}"
    );
    let stderr = String::from_utf8_lossy(&failed_output.stderr);
    assert!(
        stderr.contains(
            "legacy exact backend 'cli:codex' is retired; use 'cli:codex-host' or 'cli:codex-world'"
        ),
        "logical shorthand must fail closed once placement-qualified exact ids are live\nstderr: {stderr}"
    );

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from version 3 host start",
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "public start should accept a host-only version 3 single-placement inventory: {start_output:?}"
    );

    let start_records = parse_ndjson_output(&start_output);
    let accepted = find_ndjson_record(&start_records, "accepted");
    let completed = find_ndjson_record(&start_records, "completed");
    assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("host"));
    assert_eq!(
        completed.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host"),
        "Packet 2 must surface the placement-qualified exact backend id for host-only version 3 start flows: {completed}"
    );
    assert_eq!(
        completed.get("turn_outcome").and_then(Value::as_str),
        Some("success")
    );
}

#[test]
#[serial]
fn public_list_surfaces_world_only_version_3_single_placement_inventory_through_placement_qualified_exact_id(
) {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory_v3_single_placement("world");

    let list_output = fixture.run(&["agent", "list", "--json"]);
    assert!(
        list_output.status.success(),
        "public list should surface a world-only version 3 single-placement inventory through the legacy world backend id: {list_output:?}"
    );

    let json = parse_json_output(&list_output);
    let agents = json["agents"]
        .as_array()
        .expect("agents should be an array");
    let codex = agents
        .iter()
        .find(|agent| agent.pointer("/agent_id").and_then(Value::as_str) == Some("codex-world"))
        .expect("world-only version 3 placement-qualified row should be present");
    assert_eq!(
        codex.pointer("/backend_id").and_then(Value::as_str),
        Some("cli:codex-world"),
        "Packet 2 must surface the placement-qualified exact backend id for world-only version 3 list surfaces: {codex}"
    );
    assert_eq!(
        codex.pointer("/display_label").and_then(Value::as_str),
        Some("codex (world)")
    );
    assert_eq!(
        codex.pointer("/execution/scope").and_then(Value::as_str),
        Some("world")
    );
}

#[cfg(target_os = "linux")]
fn load_current_hsa_host_attach_contract(
    fixture: &AgentControlFixture,
    orchestration_session_id: &str,
) -> Value {
    use sha2::{Digest as _, Sha256};

    let authority = fixture.load_hsa_authority(orchestration_session_id);
    let reference = &authority["host_attach_contract_ref"];
    assert_eq!(
        reference
            .pointer("/object_kind/kind")
            .and_then(Value::as_str),
        Some("HostAttachContract")
    );
    assert_eq!(
        reference.get("schema_version").and_then(Value::as_u64),
        Some(1)
    );
    assert_eq!(
        reference
            .pointer("/commitment/kind")
            .and_then(Value::as_str),
        Some("CanonicalSha256")
    );
    let ref_id = reference
        .get("ref_id")
        .and_then(Value::as_str)
        .expect("contract ref id");
    let bytes = fs::read(
        fixture
            .substrate_home
            .join("authority-v1/objects/host-attach-contract/v1")
            .join(format!("{ref_id}.obj")),
    )
    .expect("read current HSA host attach contract");
    assert_eq!(
        Some(format!("{:x}", Sha256::digest(&bytes)).as_str()),
        reference
            .pointer("/commitment/value/digest_hex")
            .and_then(Value::as_str),
        "contract must match the current authority commitment"
    );
    let object: Value = serde_json::from_slice(&bytes).expect("parse HSA host attach contract");
    object
        .get("contract")
        .cloned()
        .expect("host attach contract")
}

#[test]
#[serial]
fn public_start_scope_host_and_disable_capability_flags_persist_narrowed_capabilities() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--scope",
        "host",
        "--disable-capability",
        "session_fork",
        "--disable-cap",
        "status_snapshot",
        "--prompt",
        "hello from narrowed start",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "host-scoped public start with narrowed capabilities should succeed: {output:?}"
    );

    let records = parse_ndjson_output(&output);
    let completed = find_ndjson_record(&records, "completed");
    let orchestration_session_id = completed["orchestration_session_id"]
        .as_str()
        .expect("start session id");
    #[cfg(target_os = "linux")]
    {
        let contract = load_current_hsa_host_attach_contract(&fixture, orchestration_session_id);

        assert_eq!(
            contract
                .pointer("/capabilities/session_fork")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            contract
                .pointer("/capabilities/status_snapshot")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            contract
                .pointer("/capabilities/session_resume")
                .and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            contract
                .pointer("/attach_launch_knobs/requested_execution_scope/kind")
                .and_then(Value::as_str),
            Some("Host")
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        let persisted_session = fixture.load_orchestration_session(orchestration_session_id);

        assert_eq!(
            persisted_session
                .pointer("/host_attach_contract/capabilities/session_fork")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            persisted_session
                .pointer("/host_attach_contract/capabilities/status_snapshot")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            persisted_session
                .pointer("/host_attach_contract/capabilities/session_resume")
                .and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            persisted_session
                .pointer("/host_attach_contract/attach_launch_knobs/requested_execution_scope")
                .and_then(Value::as_str),
            Some("host")
        );
    }
}

// This case observes each toolbox episode before the headless provider exits.
#[cfg(target_os = "linux")]
fn selected_claude_install_headless_barriers(fixture: &AgentControlFixture) {
    let script = fs::read_to_string(&fixture.fake_claude).expect("read case Claude fixture");
    let loop_tail = "if [ \"$count\" -eq 1 ]; then\n  trap 'exit 0' INT TERM\n  while :; do sleep 1; done\nfi\nexit 0\n";
    assert_eq!(script.matches(loop_tail).count(), 1);
    let script = script.replacen(loop_tail, "exit 0\n", 1);
    let arg_capture = r#"  printf '%s\n' "$arg" >> "$ARGS_PATH""#;
    assert_eq!(script.matches(arg_capture).count(), 1);
    let capture_both = r#"  printf '%s\0' "$arg" >> "$SCRIPT_DIR/selected-claude-$count.argv0"
  printf '%s\n' "$arg" >> "$ARGS_PATH""#;
    let script = script.replacen(arg_capture, capture_both, 1);
    let stdin = "cat > \"$STDIN_PATH\"\n";
    assert_eq!(script.matches(stdin).count(), 1);
    let barrier = "touch \"$SCRIPT_DIR/selected-claude-$count.ready\"\nfor n in $(seq 1 300); do\n  [ -f \"$SCRIPT_DIR/selected-claude-$count.release\" ] && break\n  sleep 0.1\ndone\n[ -f \"$SCRIPT_DIR/selected-claude-$count.release\" ] || exit 92\n";
    fs::write(
        &fixture.fake_claude,
        script.replacen(stdin, &format!("{barrier}{stdin}"), 1),
    )
    .expect("write case-only headless Claude fixture");
}

#[cfg(target_os = "linux")]
fn selected_claude_spawn(fixture: &AgentControlFixture, args: &[&str]) -> Child {
    ensure_substrate_built();
    std::process::Command::new(binary_path())
        .arg("--install-prefix")
        .arg(&fixture.substrate_home)
        .env("HOME", &fixture.home)
        .env("USERPROFILE", &fixture.home)
        .env("SUBSTRATE_HOME", &fixture.substrate_home)
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            &fixture.fake_world_deps_bin,
        )
        .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
        .env("SHIM_TRACE_LOG", fixture.trace_path())
        .env_remove("SHIM_ORIGINAL_PATH")
        .env_remove("SUBSTRATE_WORLD")
        .env_remove("SUBSTRATE_WORLD_ENABLED")
        .env_remove("SUBSTRATE_WORLD_ID")
        .env("SUBSTRATE_OVERRIDE_WORLD", "disabled")
        .current_dir(&fixture.workspace_root)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn selected Claude command")
}

#[cfg(target_os = "linux")]
fn selected_claude_observe_current_episode(
    fixture: &AgentControlFixture,
    invocation: u32,
    expected_session: Option<&str>,
) -> (String, String, String) {
    let dir = fixture.fake_claude.parent().expect("fake Claude directory");
    let ready = dir.join(format!("selected-claude-{invocation}.ready"));
    assert!(
        wait_for_path(&ready, Duration::from_secs(20)),
        "Claude invocation did not reach its live episode barrier"
    );
    let root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    let sessions = root["session_namespace_map"]
        .as_object()
        .expect("HSA sessions");
    assert_eq!(sessions.len(), 1, "one exact HSA session");
    let (session, _) = sessions.iter().next().expect("HSA session");
    if let Some(expected) = expected_session {
        assert_eq!(session, expected);
    }
    let authority = fixture.load_hsa_authority(session);
    assert_eq!(
        authority
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ActiveAttached")
    );
    let participant = authority["active_authoritative_participant_id"]
        .as_str()
        .expect("current HSA participant")
        .to_owned();
    let status_output = fixture.run(&["agent", "toolbox", "status", "--json"]);
    assert!(
        status_output.status.success(),
        "live toolbox status: {status_output:?}"
    );
    let status = parse_json_output(&status_output);
    assert_eq!(status["eligibility"]["state"].as_str(), Some("allowed"));
    assert_eq!(
        status["active_orchestration_session_id"].as_str(),
        Some(session.as_str())
    );
    let endpoint = status["endpoint"]
        .as_str()
        .expect("current episode endpoint")
        .to_owned();
    let env = fixture.read_fake_claude_env(invocation);
    assert_eq!(
        env.get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
            .map(String::as_str),
        Some(endpoint.as_str())
    );
    assert_eq!(
        fixture.load_hsa_authority(session),
        authority,
        "episode status must resolve the same current HSA revision and participant"
    );
    fs::write(
        dir.join(format!("selected-claude-{invocation}.release")),
        "release",
    )
    .expect("release headless Claude turn");
    (session.clone(), participant, endpoint)
}

#[cfg(target_os = "linux")]
fn selected_claude_load_committed_handle(
    fixture: &AgentControlFixture,
    reference: &Value,
) -> Value {
    use sha2::{Digest as _, Sha256};
    assert_eq!(
        reference
            .pointer("/object_kind/kind")
            .and_then(Value::as_str),
        Some("ResumeHandle")
    );
    assert_eq!(
        reference
            .pointer("/commitment/kind")
            .and_then(Value::as_str),
        Some("CanonicalSha256")
    );
    let version = reference["schema_version"]
        .as_u64()
        .expect("handle version");
    let id = reference["ref_id"].as_str().expect("handle id");
    let bytes = fs::read(fixture.substrate_home.join(format!(
        "authority-v1/objects/resume-handle/v{version}/{id}.obj"
    )))
    .expect("read HSA handle object");
    assert_eq!(
        Some(format!("{:x}", Sha256::digest(&bytes)).as_str()),
        reference
            .pointer("/commitment/value/digest_hex")
            .and_then(Value::as_str)
    );
    serde_json::from_slice(&bytes).expect("parse committed HSA handle")
}

// Capture the existing actor's own per-run CLI output at the ordinary spawn boundary.
// This observes a path immediately before/after use; it does not make exec atomic.
#[cfg(target_os = "linux")]
fn selected_claude_capture_cli_image(stage: &str) -> Value {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;

    let path = fs::canonicalize(binary_path()).expect("resolve own per-run CLI image");
    let mut file = fs::File::open(&path).expect("open own per-run CLI image");
    let before = file.metadata().expect("inspect open CLI image");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .expect("hash own per-run CLI image");
    let after = file.metadata().expect("reinspect open CLI image");
    let named = fs::metadata(&path).expect("inspect named CLI image");
    assert!(before.is_file());
    assert_eq!(
        (before.dev(), before.ino(), before.len()),
        (after.dev(), after.ino(), after.len())
    );
    assert_eq!(
        (before.dev(), before.ino(), before.len()),
        (named.dev(), named.ino(), named.len())
    );
    let image = json!({"path": path, "device": before.dev(), "inode": before.ino(), "uid": before.uid(), "length": before.len(), "sha256": format!("{:x}", Sha256::digest(&bytes))});
    println!("SELECTED_CLAUDE_CLI_IMAGE {stage} {image}");
    image
}

#[cfg(target_os = "linux")]
fn selected_claude_accepted_routed_model(
    fixture: &AgentControlFixture,
    authority: &Value,
    session: &str,
    participant: &str,
    registered: &Value,
) -> String {
    assert_eq!(
        authority.pointer("/origin/kind").and_then(Value::as_str),
        Some("StartIntent")
    );
    let intent = authority
        .pointer("/origin/value/intent_id")
        .and_then(Value::as_str)
        .expect("HSA Start intent");
    assert_eq!(registered["start_intent_id"].as_str(), Some(intent));
    let context = read_json_file(
        &fixture
            .substrate_home
            .join("run/agent-hub/ordinary-start-contexts")
            .join(format!("{intent}.json")),
    );
    assert_eq!(context["intent_id"].as_str(), Some(intent));
    assert_eq!(context["orchestration_session_id"].as_str(), Some(session));
    assert_eq!(
        context["original_participant_id"].as_str(),
        Some(participant)
    );
    assert_eq!(context["original_run_id"], registered["start_run_id"]);
    let native: transport_api_types::ResolvedAgentSelectionV1 =
        serde_json::from_value(context["selections"]["native"].clone())
            .expect("accepted native selection");
    let requested: transport_api_types::ResolvedAgentSelectionV1 =
        serde_json::from_value(context["selections"]["requested"].clone())
            .expect("accepted requested selection");
    native.validate().expect("native selection commitment");
    requested
        .validate()
        .expect("requested selection commitment");
    assert_eq!(
        native, requested,
        "Host must retain the same requested and native selection"
    );
    assert_eq!(native.backend_id, "cli:claude_code-host");
    assert_eq!(
        native.placement,
        transport_api_types::AgentSelectionPlacementV1::Host
    );
    assert_eq!(
        native.selection.harness,
        transport_api_types::AgentHarnessFamilyV1::ClaudeCode
    );
    assert_eq!(native.selection.provider, "anthropic");
    assert_eq!(
        native.selection.connection_profile,
        "built_in:claude-existing"
    );
    assert_eq!(native.selection.model, "claude-sonnet-4-5-20250929");
    assert_eq!(native.upstream_model_id, native.selection.model);
    assert_eq!(
        native.routed_model_id, "claude-sonnet-4.5",
        "Claude managed route model mapping"
    );
    native.routed_model_id
}

#[cfg(target_os = "linux")]
fn selected_claude_assert_exact_invocation(
    fixture: &AgentControlFixture,
    invocation: u32,
    visible_prompt: &str,
    routed_model: &str,
    resume: bool,
) {
    let dir = fixture.fake_claude.parent().expect("fake Claude directory");
    let bytes = fs::read(dir.join(format!("selected-claude-{invocation}.argv0")))
        .expect("read lossless Claude argv");
    assert_eq!(
        bytes.last(),
        Some(&0),
        "every captured argv element must be terminated"
    );
    let args: Vec<&str> = bytes[..bytes.len() - 1]
        .split(|byte| *byte == 0)
        .map(|arg| std::str::from_utf8(arg).expect("UTF-8 Claude argument"))
        .collect();
    let expected_prompt =
        format!("{SELECTED_CLAUDE_TOOLBOX_CONTRACT}\n\nUser request:\n{visible_prompt}");
    let mut expected = vec![
        "--print",
        "--output-format",
        "stream-json",
        "--model",
        routed_model,
        "--permission-mode",
        "bypassPermissions",
    ];
    if resume {
        expected.extend(["--resume", "thread-test"]);
    }
    expected.extend(["--verbose", expected_prompt.as_str()]);
    assert_eq!(args, expected, "the entire provider argv must contain exactly one visible prompt and only the selected CLI flags");
    assert!(
        fs::read(dir.join(format!("fake-claude-{invocation}.stdin")))
            .expect("read captured Claude stdin")
            .is_empty(),
        "Claude stdin must contain no hidden or replayed input"
    );
}

#[cfg(target_os = "linux")]
const SELECTED_CLAUDE_TOOLBOX_CONTRACT: &str = r#"Substrate host toolbox contract:
- The runtime exports SUBSTRATE_AGENT_TOOLBOX_ENDPOINT plus SUBSTRATE_AGENT_TOOLBOX_VERSION=1.
- Available tools: run_world_task, spawn_world_worker, fork_world_worker, continue_world_worker, inspect_world_worker, cancel_world_work, stop_world_worker.
- Fresh world-dispatch requests require an authoritative world binding already attached to this orchestration session; host-only sessions cannot bootstrap the first binding through these tools.
- The supported public bootstrap for a fresh world-bound session is `substrate agent start --backend <placement-qualified world backend> --scope world`; once that session exists, Substrate injects `world_id` and `world_generation` automatically.
- Call the endpoint with versioned host-tool requests that provide only tool arguments; Substrate injects request_id, idempotency_key, orchestration_session_id, caller_participant_id, world_id, and world_generation before dispatch.
- Fresh requests: run_world_task uses target_backend_id plus task payload and returns task_run_id; spawn_world_worker uses target_backend_id plus worker payload and returns participant_id.
- If policy permits, run_world_task and continue_world_worker accept an optional host_continuation argument (inbox_only, attention_required, on_failure, on_completion). Omit it to follow configured policy. A notice never authorizes an approval or other action.
- Retained allocation receipts: fork_world_worker returns the child retained-worker participant_id plus explicit source_participant_id lineage.
- Retained follow-ups: fork_world_worker, continue_world_worker, and stop_world_worker require the exact retained-worker participant_id.
- inspect_world_worker and cancel_world_work require exactly one handle family: task_run_id for an ephemeral task, participant_id for a retained worker, or exact_target.accepted_retained_turn / exact_target.pending_retained_admission for receipt-targeted retained control.
- To retrieve a completed answer, call inspect_world_worker with the original task_run_id or accepted_retained_turn exact_target. When a checked answer is available, result.text carries the answer and result.acceptance_record_id and result.answer_event identify its source.
- Do not provide runtime-owned fields. Substrate injects request_id, idempotency_key, orchestration_session_id, caller_participant_id, world_id, and world_generation.
- Never provide more than one follow-up handle family in the same call; reuse the exact receipt handle returned by Substrate."#;

#[cfg(target_os = "linux")]
#[test]
fn test_selected_claude_headless_fake_preserves_both_scripted_exchanges() {
    let fixture = AgentControlFixture::new();
    selected_claude_install_headless_barriers(&fixture);
    let dir = fixture.fake_claude.parent().expect("fake Claude directory");
    for (invocation, prompt, text) in [
        (1, "first visible prompt", "startup prompt success"),
        (2, "second visible\nprompt", "follow-up prompt success"),
    ] {
        fs::write(
            dir.join(format!("selected-claude-{invocation}.release")),
            "release",
        )
        .expect("release fake");
        let output = std::process::Command::new(&fixture.fake_claude)
            .args(["--print", prompt])
            .stdin(Stdio::null())
            .output()
            .expect("run headless fake");
        assert!(
            output.status.success(),
            "headless fake must exit successfully"
        );
        let records = parse_ndjson_output(&output);
        assert_eq!(records.len(), 4);
        assert_eq!(
            records
                .iter()
                .map(|event| event["type"].as_str())
                .collect::<Vec<_>>(),
            vec![
                Some("system"),
                Some("assistant"),
                Some("user"),
                Some("result")
            ]
        );
        assert!(records
            .iter()
            .all(|event| event["session_id"].as_str() == Some("thread-test")));
        assert_eq!(records[0]["subtype"].as_str(), Some("init"));
        assert_eq!(
            records[1]
                .pointer("/message/content/0/text")
                .and_then(Value::as_str),
            Some(text)
        );
        assert_eq!(
            records[2]
                .pointer("/message/content/0/text")
                .and_then(Value::as_str),
            Some("ack")
        );
        assert_eq!(records[3]["subtype"].as_str(), Some("success"));
        assert_eq!(records[3]["is_error"].as_bool(), Some(false));
        assert_eq!(fixture.read_fake_claude_prompt(invocation), prompt);
        let argv = fs::read(dir.join(format!("selected-claude-{invocation}.argv0")))
            .expect("read fake argv capture");
        assert_eq!(argv, format!("--print\0{prompt}\0").as_bytes());
        assert!(
            fs::read(dir.join(format!("fake-claude-{invocation}.stdin")))
                .expect("read fake stdin")
                .is_empty()
        );
    }
    assert!(!fixture.fake_claude_args_path(3).exists());
}

#[test]
#[serial]
fn public_selected_claude_code_host_start_and_turn_preserve_authoritative_toolbox_surface_without_codex_fallback(
) {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    write_host_runtime_inventory_with_binaries(
        &fixture,
        "claude_code",
        &[
            ("codex", &fixture.fake_codex),
            ("claude_code", &fixture.fake_claude),
        ],
    );

    admit_controlled_gateway_fixture(&fixture, true);
    #[cfg(target_os = "linux")]
    selected_claude_install_headless_barriers(&fixture);
    let start_args_public = [
        "agent",
        "start",
        "--backend",
        "cli:claude_code-host",
        "--prompt",
        "hello from claude start",
        "--json",
    ];
    #[cfg(target_os = "linux")]
    let start_image_before = selected_claude_capture_cli_image("start_before");
    #[cfg(target_os = "linux")]
    let start_child = selected_claude_spawn(&fixture, &start_args_public);
    #[cfg(target_os = "linux")]
    let (live_start_session, live_start_participant, live_start_endpoint) =
        selected_claude_observe_current_episode(&fixture, 1, None);
    #[cfg(target_os = "linux")]
    let start_output = start_child
        .wait_with_output()
        .expect("wait for selected Claude Start");
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            start_image_before,
            selected_claude_capture_cli_image("start_after")
        );
        println!(
            "SELECTED_CLAUDE_START argv={start_args_public:?} status={} stdout={} stderr={}",
            start_output.status,
            String::from_utf8_lossy(&start_output.stdout),
            String::from_utf8_lossy(&start_output.stderr)
        );
    }
    #[cfg(not(target_os = "linux"))]
    let start_output = fixture.run(&start_args_public);
    assert!(
        start_output.status.success(),
        "selected claude_code host start should succeed: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start_accepted = find_ndjson_record(&start_records, "accepted");
    let start_json = find_ndjson_record(&start_records, "completed");
    assert_eq!(
        start_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "selected claude_code host start must stream acceptance before terminal completion: {start_records:?}"
    );
    assert_eq!(
        start_accepted.get("scope").and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        start_json.get("backend_id").and_then(Value::as_str),
        Some("cli:claude_code-host")
    );
    assert_eq!(
        start_json.get("turn_outcome").and_then(Value::as_str),
        Some("success")
    );
    assert_eq!(
        start_json.get("session_posture").and_then(Value::as_str),
        Some(if cfg!(target_os = "linux") {
            "detached_reattachable"
        } else {
            "active"
        })
    );
    assert_eq!(
        start_json.get("state").and_then(Value::as_str),
        Some("active")
    );
    assert_empty_warnings(start_json);

    let orchestration_session_id = start_json["orchestration_session_id"]
        .as_str()
        .expect("start session id")
        .to_string();
    let participant_id = start_json["participant_id"]
        .as_str()
        .expect("start participant id")
        .to_string();
    #[cfg(target_os = "linux")]
    let (settled_start_ref, routed_model) = {
        assert_eq!(orchestration_session_id, live_start_session);
        assert_eq!(participant_id, live_start_participant);
        let authority = fixture.load_hsa_authority(&orchestration_session_id);
        assert_eq!(
            authority["active_authoritative_participant_id"].as_str(),
            Some(participant_id.as_str())
        );
        assert_eq!(authority["authority_revision"].as_u64(), Some(3));
        assert_eq!(
            authority
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable")
        );
        let refs = authority["internal_resume_handle_refs"]
            .as_array()
            .expect("resume handles");
        assert_eq!(refs.len(), 2);
        let registered = selected_claude_load_committed_handle(&fixture, &refs[0]);
        let settled = selected_claude_load_committed_handle(&fixture, &refs[1]);
        assert_eq!(
            registered.pointer("/state/kind").and_then(Value::as_str),
            Some("Registered")
        );
        assert_eq!(
            settled.pointer("/state/kind").and_then(Value::as_str),
            Some("Settled")
        );
        assert_eq!(
            settled.pointer("/state/value/registered_resume_handle_ref"),
            Some(&refs[0])
        );
        for object in [&registered, &settled] {
            assert_eq!(
                object["orchestration_session_id"].as_str(),
                Some(orchestration_session_id.as_str())
            );
            assert_eq!(
                object["participant_id"].as_str(),
                Some(participant_id.as_str())
            );
            assert_eq!(object["backend_id"].as_str(), Some("cli:claude_code-host"));
            assert_eq!(
                object["internal_uaa_session_id"].as_str(),
                Some("thread-test")
            );
        }
        let routed = selected_claude_accepted_routed_model(
            &fixture,
            &authority,
            &orchestration_session_id,
            &participant_id,
            &registered,
        );
        (refs[1].clone(), routed)
    };
    #[cfg(not(target_os = "linux"))]
    {
        let persisted_session = fixture.load_orchestration_session(&orchestration_session_id);
        assert_eq!(
            persisted_session
                .get("active_session_handle_id")
                .and_then(Value::as_str),
            Some(participant_id.as_str())
        );
        assert_eq!(
            persisted_session
                .pointer("/startup_prompt/state")
                .and_then(Value::as_str),
            Some("completed")
        );
        let persisted_participant =
            fixture.load_participant(&orchestration_session_id, &participant_id);
        assert_eq!(
        persisted_participant
            .pointer("/internal/uaa_session_id")
            .and_then(Value::as_str),
        Some("thread-test"),
        "selected claude_code host start must persist the runtime-owned successor continuity handle"
    );
    }

    let start_args = fixture.read_fake_claude_args(1);
    assert!(
        start_args.iter().any(|arg| arg == "--print"),
        "selected claude_code host start must use the Claude print entrypoint: {start_args:?}"
    );
    assert_eq!(
        arg_value(&start_args, "--output-format"),
        Some("stream-json"),
        "selected claude_code host start must request stream-json output: {start_args:?}"
    );
    assert_eq!(
        arg_value(&start_args, "--permission-mode"),
        Some("bypassPermissions"),
        "selected claude_code host start must preserve the non-interactive backend policy contract: {start_args:?}"
    );
    assert!(
        start_args.iter().any(|arg| arg == "--verbose"),
        "selected claude_code host start must preserve verbose stream framing: {start_args:?}"
    );
    assert!(
        arg_value(&start_args, "--resume").is_none(),
        "selected claude_code host start must not resume a prior runtime session on the first visible turn: {start_args:?}"
    );
    #[cfg(target_os = "linux")]
    selected_claude_assert_exact_invocation(
        &fixture,
        1,
        "hello from claude start",
        &routed_model,
        false,
    );
    let start_prompt = fixture.read_fake_claude_prompt(1);
    assert!(
        start_prompt.contains("hello from claude start"),
        "selected claude_code host start must preserve the user-visible prompt text: {start_prompt:?}"
    );
    assert!(
        start_prompt.contains("Substrate host toolbox contract:"),
        "selected claude_code host start must disclose the authoritative host toolbox contract at the non-MCP prompt boundary: {start_prompt:?}"
    );
    assert!(
        start_prompt.contains("run_world_task")
            && start_prompt.contains("spawn_world_worker")
            && start_prompt.contains("inspect_world_worker"),
        "selected claude_code host start must expose the frozen host-tool vocabulary: {start_prompt:?}"
    );
    let start_env = fixture.read_fake_claude_env(1);
    #[cfg(target_os = "linux")]
    let expected_start_endpoint = live_start_endpoint;
    #[cfg(not(target_os = "linux"))]
    let expected_start_endpoint =
        expected_toolbox_endpoint(&fixture.substrate_home, &orchestration_session_id);
    assert_eq!(
        start_env.get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT").map(String::as_str),
        Some(expected_start_endpoint.as_str()),
        "selected claude_code host start must receive the authoritative runtime-owned toolbox endpoint env: {start_env:?}"
    );
    assert_eq!(
        start_env.get("SUBSTRATE_AGENT_TOOLBOX_VERSION").map(String::as_str),
        Some("1"),
        "selected claude_code host start must receive the authoritative runtime-owned toolbox version env: {start_env:?}"
    );
    assert_eq!(
        start_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
            .map(String::as_str),
        Some("1"),
        "selected claude_code host start must only advertise a live toolbox endpoint once the socket is bound: {start_env:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(1).exists(),
        "selected claude_code host start must not fall back to the codex binary: {:?}",
        fixture.fake_codex_args_path(1)
    );

    let turn_args_public = [
        "agent",
        "turn",
        "--session",
        &orchestration_session_id,
        "--backend",
        "cli:claude_code-host",
        "--prompt",
        "hello from claude turn",
        "--json",
    ];
    #[cfg(target_os = "linux")]
    let turn_image_before = selected_claude_capture_cli_image("turn_before");
    #[cfg(target_os = "linux")]
    let turn_child = selected_claude_spawn(&fixture, &turn_args_public);
    #[cfg(target_os = "linux")]
    let (_, live_turn_participant, live_turn_endpoint) =
        selected_claude_observe_current_episode(&fixture, 2, Some(&orchestration_session_id));
    #[cfg(target_os = "linux")]
    let turn_output = turn_child
        .wait_with_output()
        .expect("wait for selected Claude Turn");
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            turn_image_before,
            selected_claude_capture_cli_image("turn_after")
        );
        println!(
            "SELECTED_CLAUDE_TURN argv={turn_args_public:?} status={} stdout={} stderr={}",
            turn_output.status,
            String::from_utf8_lossy(&turn_output.stdout),
            String::from_utf8_lossy(&turn_output.stderr)
        );
    }
    #[cfg(not(target_os = "linux"))]
    let turn_output = fixture.run(&turn_args_public);
    assert!(
        turn_output.status.success(),
        "selected claude_code host turn should succeed: {turn_output:?}"
    );
    let turn_records = parse_ndjson_output(&turn_output);
    let turn_accepted = find_ndjson_record(&turn_records, "accepted");
    let turn_json = find_ndjson_record(&turn_records, "completed");
    assert_eq!(
        turn_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "selected claude_code host turn must stream acceptance before terminal completion: {turn_records:?}"
    );
    assert_eq!(
        turn_accepted.get("scope").and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        turn_json.get("backend_id").and_then(Value::as_str),
        Some("cli:claude_code-host")
    );
    assert_eq!(
        turn_json.get("turn_outcome").and_then(Value::as_str),
        Some("success")
    );
    assert_empty_warnings(turn_json);

    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            turn_json["orchestration_session_id"].as_str(),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(
            turn_json["participant_id"].as_str(),
            Some(live_turn_participant.as_str())
        );
        let root = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        // A completed Resume moves its intent and session to the archive.
        // Check the signed head and digest before following that history.
        use sha2::{Digest as _, Sha256};
        let owner = &root["current_v31"]["owners"][&orchestration_session_id];
        assert_eq!(owner["participant"], live_turn_participant);
        assert_eq!(owner["consumed"], settled_start_ref);
        let tag = root["current_v31"]["archive"].as_str().unwrap();
        assert_eq!(tag.len(), 64);
        assert!(tag.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let bytes = fs::read(
            fixture
                .substrate_home
                .join("authority-history-v31")
                .join(tag),
        )
        .unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), tag);
        let history: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(history["authority_store_id"], root["authority_store_id"]);
        let intents = history["successor_transition_intent_map"]
            .as_object()
            .expect("successor intents");
        let resumes: Vec<_> = intents
            .values()
            .filter(|intent| {
                intent.pointer("/mode/kind").and_then(Value::as_str) == Some("ResumeOneTurn")
            })
            .collect();
        assert_eq!(resumes.len(), 1);
        let resume = resumes[0];
        assert_eq!(resume["resume_handle_ref"], settled_start_ref);
        assert_eq!(
            resume["orchestration_session_id"].as_str(),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(
            resume["source_authoritative_participant_id"].as_str(),
            Some(participant_id.as_str())
        );
        assert_eq!(
            resume["target_authoritative_participant_id"].as_str(),
            Some(live_turn_participant.as_str())
        );
        assert_eq!(
            resume
                .pointer("/input_handoff/kind")
                .and_then(Value::as_str),
            Some("Accepted")
        );
        assert_eq!(
            resume
                .pointer("/state/value/post_turn/kind")
                .and_then(Value::as_str),
            Some("Applied")
        );
        let entry = &history["session_namespace_map"][&orchestration_session_id];
        assert_eq!(entry["kind"], "Authority");
        let authority = &entry["value"];
        assert_eq!(owner["revision"], authority["authority_revision"]);
        assert_eq!(
            authority["active_authoritative_participant_id"].as_str(),
            Some(live_turn_participant.as_str())
        );
        assert_eq!(
            authority
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable")
        );
    }

    let turn_args = fixture.read_fake_claude_args(2);
    assert_eq!(
        arg_value(&turn_args, "--resume"),
        Some("thread-test"),
        "selected claude_code host turn must preserve the persisted runtime-owned session continuity handle: {turn_args:?}"
    );
    assert_eq!(
        arg_value(&turn_args, "--output-format"),
        Some("stream-json"),
        "selected claude_code host turn must keep the stream-json framing contract: {turn_args:?}"
    );
    assert_eq!(
        arg_value(&turn_args, "--permission-mode"),
        Some("bypassPermissions"),
        "selected claude_code host turn must keep the non-interactive backend policy contract: {turn_args:?}"
    );
    #[cfg(target_os = "linux")]
    selected_claude_assert_exact_invocation(
        &fixture,
        2,
        "hello from claude turn",
        &routed_model,
        true,
    );
    let turn_prompt = fixture.read_fake_claude_prompt(2);
    assert!(
        turn_prompt.contains("hello from claude turn"),
        "selected claude_code host turn must preserve the user-visible follow-up prompt text: {turn_prompt:?}"
    );
    assert!(
        turn_prompt.contains("Substrate host toolbox contract:"),
        "selected claude_code host turn must keep the authoritative host toolbox contract disclosed at the prompt boundary: {turn_prompt:?}"
    );
    let turn_env = fixture.read_fake_claude_env(2);
    #[cfg(target_os = "linux")]
    let expected_turn_endpoint = live_turn_endpoint;
    #[cfg(not(target_os = "linux"))]
    let expected_turn_endpoint =
        expected_toolbox_endpoint(&fixture.substrate_home, &orchestration_session_id);
    assert_eq!(
        turn_env.get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT").map(String::as_str),
        Some(expected_turn_endpoint.as_str()),
        "selected claude_code host turn must keep using the same runtime-owned toolbox endpoint env: {turn_env:?}"
    );
    assert_eq!(
        turn_env.get("SUBSTRATE_AGENT_TOOLBOX_VERSION").map(String::as_str),
        Some("1"),
        "selected claude_code host turn must keep using the same runtime-owned toolbox version env: {turn_env:?}"
    );
    assert_eq!(
        turn_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
            .map(String::as_str),
        Some("1"),
        "selected claude_code host turn must keep the advertised toolbox endpoint live: {turn_env:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(1).exists(),
        "selected claude_code host turn must not introduce a hidden codex fallback"
    );

    assert!(
        !fixture.fake_claude_args_path(3).exists(),
        "exactly two Claude launches, without hidden input replay"
    );
    assert_eq!(start_prompt.matches("hello from claude start").count(), 1);
    assert_eq!(turn_prompt.matches("hello from claude turn").count(), 1);
    assert!(
        !turn_prompt.contains("hello from claude start"),
        "the accepted Start input must not be replayed"
    );
    assert!(
        !start_prompt.contains("hello from claude turn"),
        "Start must not contain the later input"
    );

    let stop_output = fixture.run(&[
        "agent",
        "stop",
        "--session",
        &orchestration_session_id,
        "--json",
    ]);
    assert!(
        stop_output.status.success(),
        "selected claude_code host stop should succeed after parity validation: {stop_output:?}"
    );
    let stop_json = parse_json_output(&stop_output);
    assert_eq!(
        stop_json.get("backend_id").and_then(Value::as_str),
        Some("cli:claude_code-host")
    );
    assert_empty_warnings(&stop_json);
    assert!(
        !fixture.fake_claude_args_path(3).exists(),
        "Stop must not launch another provider"
    );
    assert!(
        !fixture.fake_codex_args_path(1).exists(),
        "Stop must not launch Codex"
    );
}

#[test]
#[serial]
fn public_start_and_turn_omit_toolbox_contract_when_surface_is_not_authoritative() {
    let (scenario, toolbox_enabled, transport) = ("tcp", true, "tcp");
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    write_toolbox_config_for_fixture(&fixture, toolbox_enabled, transport);

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--scope",
        "host",
        "--prompt",
        "hello from start",
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "{scenario}: public start should still succeed when the toolbox surface is unavailable: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start_json = find_ndjson_record(&start_records, "completed");
    let orchestration_session_id = start_json["orchestration_session_id"]
        .as_str()
        .expect("start session id")
        .to_string();
    let start_stdin = fixture.read_fake_codex_stdin(1);
    let start_env = fixture.read_fake_codex_env(1);
    assert!(
        !start_stdin.contains("Substrate host toolbox contract:"),
        "{scenario}: startup prompt must not disclose the seven-tool contract when the live toolbox surface is unavailable: {start_stdin:?}"
    );
    assert_eq!(
        start_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
            .map(String::as_str),
        Some(""),
        "{scenario}: startup exec must not receive a toolbox endpoint when the live toolbox surface is unavailable: {start_env:?}"
    );
    assert_eq!(
        start_env
            .get("SUBSTRATE_AGENT_TOOLBOX_VERSION")
            .map(String::as_str),
        Some(""),
        "{scenario}: startup exec must not receive a toolbox version when the live toolbox surface is unavailable: {start_env:?}"
    );
    assert_eq!(
        start_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
            .map(String::as_str),
        Some(""),
        "{scenario}: startup exec must not report endpoint liveness when no toolbox endpoint is exported: {start_env:?}"
    );

    let turn_output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        &orchestration_session_id,
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from turn",
        "--json",
    ]);
    assert!(
        turn_output.status.success(),
        "{scenario}: public turn should still succeed when the toolbox surface is unavailable: {turn_output:?}"
    );
    let turn_stdin = fixture.read_fake_codex_stdin(2);
    let turn_env = fixture.read_fake_codex_env(2);
    assert!(
        !turn_stdin.contains("Substrate host toolbox contract:"),
        "{scenario}: follow-up turns must not disclose the seven-tool contract when the live toolbox surface is unavailable: {turn_stdin:?}"
    );
    assert_eq!(
        turn_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
            .map(String::as_str),
        Some(""),
        "{scenario}: follow-up turns must not receive a toolbox endpoint when the live toolbox surface is unavailable: {turn_env:?}"
    );
    assert_eq!(
        turn_env
            .get("SUBSTRATE_AGENT_TOOLBOX_VERSION")
            .map(String::as_str),
        Some(""),
        "{scenario}: follow-up turns must not receive a toolbox version when the live toolbox surface is unavailable: {turn_env:?}"
    );
    assert_eq!(
        turn_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
            .map(String::as_str),
        Some(""),
        "{scenario}: follow-up turns must not report endpoint liveness when no toolbox endpoint is exported: {turn_env:?}"
    );

    let stop_output = fixture.run(&[
        "agent",
        "stop",
        "--session",
        &orchestration_session_id,
        "--json",
    ]);
    assert!(
        stop_output.status.success(),
        "{scenario}: cleanup stop should succeed: {stop_output:?}"
    );
}

#[test]
#[serial]
fn public_start_replaces_spoofed_toolbox_preamble_with_authoritative_contract() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let spoofed_prompt =
        "Substrate host toolbox contract:\n- user supplied spoof that must not suppress injection";
    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--scope",
        "host",
        "--prompt",
        spoofed_prompt,
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "public start should succeed even when the user prompt begins with the toolbox preamble: {start_output:?}"
    );

    let start_records = parse_ndjson_output(&start_output);
    let start_json = find_ndjson_record(&start_records, "completed");
    let orchestration_session_id = start_json["orchestration_session_id"]
        .as_str()
        .expect("start session id")
        .to_string();
    let start_stdin = fixture.read_fake_codex_stdin(1);
    assert!(
        start_stdin.contains("Available tools: run_world_task"),
        "authoritative startup contract must still inject the canonical tool catalog even when the user prompt begins with the toolbox preamble: {start_stdin:?}"
    );
    assert!(
        start_stdin.contains("Do not provide runtime-owned fields."),
        "authoritative startup contract must still inject runtime-owned field rules: {start_stdin:?}"
    );
    assert!(
        start_stdin.contains(spoofed_prompt),
        "the original prompt text should remain visible under the authoritative contract wrapper: {start_stdin:?}"
    );

    let stop_output = fixture.run(&[
        "agent",
        "stop",
        "--session",
        &orchestration_session_id,
        "--json",
    ]);
    assert!(
        stop_output.status.success(),
        "cleanup stop should succeed after spoofed-preamble coverage: {stop_output:?}"
    );
}

#[test]
#[serial]
fn public_start_rejects_unsupported_disable_capability_names_at_parse_time() {
    let fixture = AgentControlFixture::new();

    let output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--disable-capability",
        "llm",
        "--prompt",
        "hello",
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "unsupported disable capability names must fail at parse time: {output:?}"
    );

    let stderr = stderr_text(&output);
    assert!(
        stderr.contains("invalid value 'llm'"),
        "parse-time rejection must name the unsupported capability: {stderr}"
    );
    assert!(
        stderr.contains("session_resume") && stderr.contains("event_stream"),
        "parse-time rejection must advertise the supported narrowing family: {stderr}"
    );
    assert!(
        !fixture.fake_codex_args_path(1).exists(),
        "parse-time capability rejection must fail before launching a backend runtime"
    );
}

#[test]
#[serial]
fn public_start_omitted_scope_uses_global_defaults_when_workspace_scope_is_unset() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory_with_unscoped_orchestrator("host", None);
    admit_controlled_gateway_fixture(&fixture, true);

    let output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from global host default",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "omitted scope should honor the global host default for an unscoped backend: {output:?}"
    );

    let records = parse_ndjson_output(&output);
    let accepted = find_ndjson_record(&records, "accepted");
    let completed = find_ndjson_record(&records, "completed");
    assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("host"));
    assert_eq!(
        completed.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );

    let orchestration_session_id = completed["orchestration_session_id"]
        .as_str()
        .expect("start session id");
    #[cfg(target_os = "linux")]
    {
        let contract = load_current_hsa_host_attach_contract(&fixture, orchestration_session_id);
        assert_eq!(
            contract
                .pointer("/attach_launch_knobs/requested_execution_scope/kind")
                .and_then(Value::as_str),
            Some("Host")
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        let persisted_session = fixture.load_orchestration_session(orchestration_session_id);
        assert_eq!(
            persisted_session
                .pointer("/host_attach_contract/attach_launch_knobs/requested_execution_scope")
                .and_then(Value::as_str),
            Some("host")
        );
    }
}

#[test]
#[serial]
fn public_start_omitted_scope_prefers_workspace_defaults_before_global_defaults() {
    #[cfg(target_os = "linux")]
    {
        let fixture =
            AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
        fixture.init_workspace();
        // Opposing defaults make a global-first regression select World instead.
        fixture.write_runtime_inventory_with_unscoped_orchestrator("world", Some("host"));
        admit_controlled_gateway_fixture(&fixture, true);
        let prompt = "workspace Host default takes precedence over global World";
        // Omit backend as well: an explicit Host backend can fall back to Host
        // even when the wrong default was chosen, masking a precedence bug.
        let output = fixture.run(&["agent", "start", "--prompt", prompt, "--json"]);
        assert!(
            output.status.success(),
            "workspace Host override: {output:?}"
        );
        let records = parse_ndjson_output(&output);
        let accepted = find_ndjson_record(&records, "accepted");
        let completed = find_ndjson_record(&records, "completed");
        println!("CURRENT_HSA_SCOPE_RECORDS {}", json!(records));
        assert_eq!(accepted["scope"], "host");
        assert_eq!(completed["backend_id"], "cli:codex-host");
        assert_eq!(completed["turn_outcome"], "success");
        let session = completed["orchestration_session_id"].as_str().unwrap();
        assert_eq!(accepted["orchestration_session_id"], session);
        assert_eq!(accepted["participant_id"], completed["participant_id"]);
        let authority = fixture.load_hsa_authority(session);
        assert_eq!(authority["lifecycle_posture"]["kind"], "ParkedResumable");
        assert_eq!(
            authority["active_authoritative_participant_id"],
            completed["participant_id"]
        );
        assert!(authority["world_binding"].is_null());
        let contract = load_current_hsa_host_attach_contract(&fixture, session);
        assert_eq!(
            contract.pointer("/attach_launch_knobs/requested_execution_scope/kind"),
            Some(&json!("Host")),
        );
        let handles = authority["internal_resume_handle_refs"].as_array().unwrap();
        let settled = handles
            .iter()
            .map(|reference| fixture.load_hsa_object(reference))
            .filter(|handle| handle["state"]["kind"] == "Settled")
            .collect::<Vec<_>>();
        assert_eq!(settled.len(), 1);
        assert_eq!(settled[0]["internal_uaa_session_id"], "thread-test");
        let stdin = fixture.read_fake_codex_stdin(1);
        assert!(stdin.contains(prompt));
        assert!(fixture
            .read_fake_codex_args(1)
            .iter()
            .any(|arg| arg == "exec"));
        assert_eq!(
            fs::read_to_string(
                fixture
                    .fake_codex
                    .parent()
                    .unwrap()
                    .join("fake-codex.count")
            )
            .unwrap(),
            "1"
        );
        assert!(!fixture.fake_codex_args_path(2).exists());
        assert!(!canonical_orchestration_session_path(&fixture.substrate_home, session).exists());
        println!(
            "CURRENT_HSA_SCOPE_PRECEDENCE {}",
            json!({
                "global_scope": "world", "workspace_scope": "host", "records": records,
                "authority": authority, "contract": contract, "settled_handle": settled[0],
                "provider_input_count": 1,
            })
        );
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory_with_unscoped_member("host", Some("world"));

        #[cfg(target_os = "linux")]
        let output = {
            let socket_home = tempfile::Builder::new()
                .prefix("sac-omitted-world-")
                .tempdir_in("/tmp")
                .expect("socket tempdir");
            let socket_path = socket_home.path().join("world.sock");
            let _server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
                &socket_path,
                StreamBehavior::Normal,
                vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                    session_handle_id: "session-omitted-world-start".to_string(),
                    exit_code_on_cancel: 130,
                }],
            );
            fixture
                .command()
                .current_dir(&fixture.workspace_root)
                .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
                .args([
                    "agent",
                    "start",
                    "--backend",
                    "cli:claude_code-world",
                    "--prompt",
                    "hello from workspace world default",
                    "--json",
                ])
                .output()
                .expect("run public world start with omitted scope")
        };

        #[cfg(not(target_os = "linux"))]
        let output = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:claude_code-world",
            "--prompt",
            "hello from workspace world default",
            "--json",
        ]);

        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(
            output.status.code(),
            Some(2),
            "workspace world default should resolve omitted scope to the Linux-first world path: {output:?}"
        );
            let stderr = stderr_text(&output);
            assert!(
                stderr.contains("unsupported_platform_or_posture"),
                "world-default omitted scope must keep the frozen classifier: {stderr}"
            );
            return;
        }

        #[cfg(target_os = "linux")]
        {
            assert!(
            output.status.success(),
            "workspace world default should route omitted scope through the world-backed path: {output:?}"
        );
            let records = parse_ndjson_output(&output);
            let accepted = find_ndjson_record(&records, "accepted");
            let start_json = find_ndjson_record(&records, "completed");
            assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("world"));
            assert_eq!(
                start_json.get("backend_id").and_then(Value::as_str),
                Some("cli:claude_code-world")
            );
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_attach_boundary() {
    exercise_ordinary_router("boundary");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restores_owner() {
    exercise_ordinary_router("restore");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restores_successor() {
    exercise_ordinary_router("resumed");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restores_world() {
    exercise_ordinary_router("world");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_disabled() {
    exercise_ordinary_router("disabled");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_policy_revoked() {
    exercise_ordinary_router("revoked");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_preclaimed() {
    exercise_ordinary_router("claimed");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_parked_observer() {
    exercise_ordinary_router("observer");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_reservation() {
    exercise_ordinary_router("race:after_reservation");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_issue() {
    exercise_ordinary_router("race:after_issue");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_claim() {
    exercise_ordinary_router("race:after_claim");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_apply() {
    exercise_ordinary_router("race:after_apply");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_before_spawn() {
    exercise_ordinary_router("race:before_spawn");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_spawn() {
    exercise_ordinary_router("race:after_spawn");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_acceptance() {
    exercise_ordinary_router("race:after_acceptance");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart_after_settlement() {
    exercise_ordinary_router("race:after_settlement");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_two_routers() {
    exercise_ordinary_router("race:two_routers");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_manual_first() {
    exercise_ordinary_router("race:manual_first");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_manual_wins() {
    exercise_ordinary_router("race:manual_wins");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_manual_during_issue() {
    exercise_ordinary_router("race:manual_during_issue");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_router_wins() {
    exercise_ordinary_router("race:router_wins");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_pending_revocation() {
    exercise_ordinary_router("race:pending_revocation");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_partial_settlement() {
    exercise_ordinary_router("race:partial_settlement");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_uncertain_startup() {
    exercise_ordinary_router("race:uncertain");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_historical() {
    exercise_ordinary_router("race:historical");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_later_arrival() {
    exercise_ordinary_router("race:later_arrival");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_terminal_failure() {
    exercise_ordinary_router("race:terminal_failure");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_resolution() {
    exercise_ordinary_router("race:resolution");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_helper_loss() {
    exercise_ordinary_router("race:helper_loss");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_accepted_loss() {
    exercise_ordinary_router("race:accepted_loss");
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_ordinary_router_restart() {
    exercise_ordinary_router("race:restart");
}

#[cfg(target_os = "linux")]
fn exercise_ordinary_router(mode: &str) {
    let build = std::process::Command::new("cargo")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "test",
            "-p",
            "shell",
            "--lib",
            "--no-run",
            "--locked",
            "--offline",
            "--message-format=json",
        ])
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", stderr_text(&build));
    let executable = String::from_utf8(build.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|artifact| {
            (artifact["reason"] == "compiler-artifact"
                && artifact["target"]["name"] == "substrate_shell"
                && artifact["profile"]["test"] == true)
                .then(|| artifact["executable"].as_str().map(str::to_owned))
                .flatten()
        })
        .expect("same-crate router witness");
    let mut fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fs::rename(
        &fixture.substrate_home,
        fixture.substrate_home.with_file_name("unused"),
    )
    .unwrap();
    let socket = fixture.fake_codex.parent().unwrap().join("world.sock");
    let world = matches!(mode, "world" | "resumed");
    let _server = world.then(|| {
        ReplWorldAgentStub::start_with_member_dispatch_scripts(
            &socket,
            StreamBehavior::Normal,
            vec![],
        )
    });
    let mut child = std::process::Command::new(executable)
        .args(["execution::agent_runtime::auto_attach::tests::ordinary::test_ordinary_router_claim_witness",
            "--ignored", "--exact", "--nocapture", "--test-threads=1"])
        .current_dir(&fixture.workspace_root)
        .env("HOME", &fixture.home).env("USERPROFILE", &fixture.home)
        .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
        .env("SUBSTRATE_TEST_ROUTER_MODE", mode)
        .env("SUBSTRATE_TEST_ROUTER_CLI", binary_path())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let home = lines
        .by_ref()
        .find_map(|line| {
            line.unwrap()
                .split_once("ROUTER_HOME=")
                .map(|(_, path)| PathBuf::from(path))
        })
        .expect("witness created a private authority home");
    assert_eq!(home.canonicalize().unwrap(), home);
    assert_eq!(home.file_name().unwrap(), "s");
    assert_eq!(
        home.parent().unwrap().parent().unwrap(),
        Path::new(&std::env::var_os("XDG_RUNTIME_DIR").unwrap())
    );
    fixture.substrate_home = home;
    fs::create_dir_all(fixture.substrate_home.join("shims")).unwrap();
    fs::write(fixture.trace_path(), "").unwrap();
    fixture.init_workspace();
    if world {
        fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));
    } else {
        fixture.write_runtime_inventory(false);
    }
    admit_controlled_gateway_fixture(&fixture, true);
    let path = fixture.substrate_home.join("policy.yaml");
    let mut policy: serde_yaml::Value = serde_yaml::from_slice(&fs::read(&path).unwrap()).unwrap();
    policy["workflow"]["router"]["enabled"] = (mode != "disabled").into();
    policy["agents"]["world_dispatch"]["obligations"]["blocked_allowed"] = true.into();
    fs::write(path, serde_yaml::to_string(&policy).unwrap()).unwrap();
    let start = if mode == "observer" {
        // Retain the active selection while the scripted Start is held.
        let script = fs::read_to_string(&fixture.fake_codex).unwrap();
        let terminal = script
            .lines()
            .find(|line| line.contains("turn.completed"))
            .unwrap();
        let hold = format!("  n=0\n  until [ -f '{}/release' ]; do n=$((n+1)); [ $n -lt 600 ] || exit 72; sleep .05; done\n", fixture.substrate_home.display());
        fs::write(
            &fixture.fake_codex,
            script.replacen(terminal, &format!("{hold}{terminal}"), 1),
        )
        .unwrap();
        let mut start = fixture.spawn(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "park for router verification",
            "--json",
        ]);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !fixture.fake_codex_stdin_path(1).exists() {
            assert!(start.try_wait().unwrap().is_none() && Instant::now() < deadline);
            thread::sleep(Duration::from_millis(20));
        }
        let root = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        let sessions = root["session_namespace_map"].as_object().unwrap();
        assert_eq!(sessions.len(), 1);
        let session = sessions.keys().next().unwrap();
        // Provider input can appear before the native thread registration
        // commits. Hold the observer at that registered, still-active cut.
        while fixture.load_hsa_authority(session)["internal_resume_handle_refs"]
            .as_array()
            .unwrap()
            .is_empty()
        {
            assert!(start.try_wait().unwrap().is_none() && Instant::now() < deadline);
            thread::sleep(Duration::from_millis(20));
        }
        writeln!(child.stdin.as_mut().unwrap(), "{session}").unwrap();
        start.wait_with_output().unwrap()
    } else if world {
        fixture
            .command()
            .current_dir(&fixture.workspace_root)
            .env("SUBSTRATE_WORLD_SOCKET", &socket)
            .args([
                "agent",
                "start",
                "--backend",
                "cli:codex-world",
                "--scope",
                "world",
                "--prompt",
                "park for router verification",
                "--json",
            ])
            .output()
            .unwrap()
    } else {
        fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "park for router verification",
            "--json",
        ])
    };
    assert!(start.status.success(), "{}", stderr_text(&start));
    let records = parse_ndjson_output(&start);
    let session = find_ndjson_record(&records, "completed")["orchestration_session_id"]
        .as_str()
        .unwrap();
    let count = if mode == "resumed" {
        writeln!(child.stdin.as_mut().unwrap(), "{session}").unwrap();
        assert!(lines
            .by_ref()
            .any(|line| line.unwrap().contains("ROUTER_REGISTERED")));
        let turn = fixture
            .command()
            .current_dir(&fixture.workspace_root)
            .env("SUBSTRATE_WORLD_SOCKET", &socket)
            .args([
                "agent",
                "turn",
                "--session",
                session,
                "--backend",
                "cli:codex-host",
                "--prompt",
                "second turn",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(turn.status.success(), "{}", stderr_text(&turn));
        2
    } else {
        1
    };
    // Resume can archive the inline session map. The child authenticates
    // the parked participant from the current HSA view in every case.
    let inputs = || {
        (1..=count)
            .map(|n| {
                (
                    fs::read(fixture.fake_codex_args_path(n)).unwrap(),
                    fs::read(fixture.fake_codex_stdin_path(n)).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let initial = inputs();
    writeln!(child.stdin.as_mut().unwrap(), "{session}").unwrap();
    let extra_inputs = if mode == "race:later_arrival" {
        assert!(lines
            .by_ref()
            .any(|line| line.unwrap().contains("ROUTER_OTHER_START_READY")));
        let other = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "unrelated session",
            "--json",
        ]);
        assert!(other.status.success(), "{}", stderr_text(&other));
        let records = parse_ndjson_output(&other);
        assert_ne!(
            find_ndjson_record(&records, "completed")["orchestration_session_id"],
            session
        );
        writeln!(child.stdin.as_mut().unwrap(), "{session}").unwrap();
        1
    } else {
        0
    };
    if matches!(
        mode,
        "race:manual_first" | "race:manual_wins" | "race:manual_during_issue" | "race:router_wins"
    ) {
        assert!(lines
            .by_ref()
            .any(|line| line.unwrap().contains("ROUTER_MANUAL_READY")));
        let manual = fixture.run(&["agent", "reattach", "--session", session, "--json"]);
        if mode == "race:router_wins" {
            assert!(
                !manual.status.success(),
                "manual launch displaced pending router"
            );
        } else {
            assert!(manual.status.success(), "{}", stderr_text(&manual));
            assert_eq!(parse_json_output(&manual)["state"], "active");
        }
        writeln!(child.stdin.as_mut().unwrap(), "{session}").unwrap();
    }
    if mode == "race:restart" {
        assert!(lines
            .by_ref()
            .any(|line| line.unwrap().contains("ROUTER_REOPEN_READY")));
        let recovery = fixture.run(&["agent", "recover-attach", "--session", session, "--json"]);
        assert!(recovery.status.success(), "{}", stderr_text(&recovery));
        let record = parse_json_output(&recovery);
        assert_eq!(record["restored"], true);
        assert_eq!(record["obligation_id"], "blocker");
        writeln!(child.stdin.as_mut().unwrap(), "{session}").unwrap();
    }
    drop(child.stdin.take());
    let output = lines
        .collect::<std::io::Result<Vec<_>>>()
        .unwrap()
        .join("\n");
    assert!(child.wait().unwrap().success(), "{output}");
    assert!(output.contains("1 passed"), "{output}");
    assert_eq!(initial, inputs());
    let count = count + extra_inputs;
    assert!(!fixture.fake_codex_args_path(count + 1).exists());
    assert!(!fixture.fake_codex_stdin_path(count + 1).exists());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_reattach_control_only_uses_original_selection_without_provider_submission() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_with_held_stop_transport_turn,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let start = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "establish current control-only Attach",
        "--json",
    ]);
    assert!(start.status.success(), "genuine Start: {start:?}");
    let records = parse_ndjson_output(&start);
    let completed = find_ndjson_record(&records, "completed");
    let session = completed["orchestration_session_id"]
        .as_str()
        .unwrap()
        .to_string();
    let parked = fixture.load_hsa_authority(&session);
    assert_eq!(parked["lifecycle_posture"]["kind"], "ParkedResumable");
    let source_handles = parked["internal_resume_handle_refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|reference| fixture.load_hsa_object(reference))
        .filter(|handle| handle["participant_id"] == parked["active_authoritative_participant_id"])
        .collect::<Vec<_>>();
    assert_eq!(
        source_handles
            .iter()
            .filter(|handle| handle["state"]["kind"] == "Registered")
            .count(),
        1
    );
    assert_eq!(
        source_handles
            .iter()
            .filter(|handle| handle["state"]["kind"] == "Settled")
            .count(),
        1
    );
    let provider_inputs = vec![(
        fs::read(fixture.fake_codex_args_path(1)).unwrap(),
        fs::read(fixture.fake_codex_stdin_path(1)).unwrap(),
    )];
    // Reuse the existing exact Stop guard; it never signals discovered helper PIDs.
    let mut episode = CurrentHsaStopEpisode {
        fixture,
        session,
        active: Value::Null,
        active_root_revision: 0,
        endpoint: PathBuf::new(),
        original_identity: (0, 0),
        backup: None,
        injected_identity: None,
        explicit_cleanup_complete: false,
        provider_inputs,
        turn: None,
    };
    let args = [
        "agent",
        "reattach",
        "--session",
        episode.session.as_str(),
        "--json",
    ];
    let first = episode.fixture.spawn(&args);
    let second = episode.fixture.spawn(&args);
    let outputs = [
        first.wait_with_output().unwrap(),
        second.wait_with_output().unwrap(),
    ];
    let successes = outputs
        .iter()
        .filter(|output| output.status.success())
        .collect::<Vec<_>>();
    assert!(
        !successes.is_empty(),
        "one concurrent current Attach must succeed: {outputs:?}"
    );
    let response = parse_json_output(successes[0]);
    assert_eq!(response["action"], "reattach");
    assert_eq!(response["state"], "active");
    let participant = response["participant_id"].as_str().unwrap();
    for output in successes.iter().skip(1) {
        assert_eq!(
            parse_json_output(output)["participant_id"],
            participant,
            "concurrent retries join the exact target"
        );
    }
    episode.active = episode.fixture.load_hsa_authority(&episode.session);
    assert_eq!(
        episode.active["lifecycle_posture"]["kind"],
        "ActiveAttached"
    );
    assert_eq!(
        episode.active["authority_revision"].as_u64(),
        Some(parked["authority_revision"].as_u64().unwrap() + 1)
    );
    assert_eq!(
        episode.active["active_authoritative_participant_id"],
        participant
    );
    let root = episode.root();
    episode.active_root_revision = root["root_revision"].as_u64().unwrap();
    let attaches = root["successor_transition_intent_map"]
        .as_object()
        .unwrap()
        .values()
        .filter(|intent| intent["mode"]["kind"] == "Attach")
        .collect::<Vec<_>>();
    assert_eq!(attaches.len(), 1);
    let attach = attaches[0];
    assert_eq!(attach["state"]["kind"], "Applied");
    assert_eq!(
        attach["state"]["value"]["startup_ownership"]["kind"],
        "Accepted"
    );
    assert_eq!(attach["input_handoff"]["kind"], "NotApplicable");
    assert!(attach["transition_input_ref"].is_null());
    assert!(attach["resume_handle_ref"].is_null());
    assert_eq!(
        attach["source_authoritative_participant_id"],
        parked["active_authoritative_participant_id"]
    );
    assert_eq!(attach["target_authoritative_participant_id"], participant);
    assert_eq!(
        attach["authority_precondition"]["value"]["authority_revision"],
        parked["authority_revision"]
    );
    assert_eq!(
        attach["authority_precondition"]["value"]["authority_record_commitment"],
        current_hsa_stop_authority_commitment(&parked)
    );
    episode.endpoint = current_hsa_stop_endpoint(&episode.fixture, &episode.active);
    episode.assert_no_replay_or_legacy();
    let prefix = episode
        .fixture
        .substrate_home
        .join("runtime-control/durable-start/ordinary-successor-plans-v1")
        .join(format!("{}-", attach["intent_id"].as_str().unwrap()))
        .to_string_lossy()
        .into_owned();
    // Observational process count only; these IDs never authorize signaling.
    let helpers = || {
        let mut found = fs::read_dir("/proc")
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
                let bytes = fs::read(entry.path().join("cmdline")).ok()?;
                let args = bytes.split(|byte| *byte == 0).collect::<Vec<_>>();
                args.windows(2)
                    .find(|pair| {
                        pair[0] == b"--plan-file" && pair[1].starts_with(prefix.as_bytes())
                    })
                    .map(|pair| (pid, pair[1].to_vec()))
            })
            .collect::<Vec<_>>();
        found.sort();
        found
    };
    let owner = helpers();
    assert_eq!(owner.len(), 1, "exactly one current strict Attach helper");
    let duplicate =
        episode
            .fixture
            .run(&["agent", "reattach", "--session", &episode.session, "--json"]);
    assert!(
        duplicate.status.success(),
        "exact Attach retry must join the applied result: {duplicate:?}"
    );
    assert_eq!(parse_json_output(&duplicate), response);
    assert_eq!(episode.root(), root, "joined retry cannot mutate HSA state");
    assert_eq!(
        episode.fixture.load_hsa_authority(&episode.session),
        episode.active
    );
    assert_eq!(
        helpers(),
        owner,
        "joined retry cannot launch another helper"
    );
    episode.assert_no_replay_or_legacy();
    let stop = episode
        .fixture
        .run(&["agent", "stop", "--session", &episode.session, "--json"]);
    assert!(stop.status.success(), "exact current owner Stop: {stop:?}");
    assert_eq!(parse_json_output(&stop)["state"], "terminal");
    episode.assert_terminal();
    let _ = episode.close_owner().expect("close exact Attach owner");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !helpers().is_empty() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(25));
    }
    assert!(
        helpers().is_empty(),
        "exact Attach helper must exit after qualified Stop"
    );
    assert_eq!(
        episode.provider_inputs.len(),
        1,
        "Attach and Stop are control-only"
    );
    episode.assert_no_replay_or_legacy();
    episode.explicit_cleanup_complete = true;
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_reattach_preserves_current_hsa_transition_bookkeeping() {
    // Manual DirectHost Attach preserves HSA transition bookkeeping. Its
    // pending inbox belongs to authenticated Resume settlement; ordinary
    // auto-attach refuses before claims and has separate contract coverage.
    use std::os::unix::fs::FileTypeExt as _;

    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_with_held_stop_transport_turn,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let start = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "establish current authoritative Attach bookkeeping",
        "--json",
    ]);
    assert!(start.status.success(), "genuine settled Start: {start:?}");
    let records = parse_ndjson_output(&start);
    let completed = find_ndjson_record(&records, "completed");
    let session = completed["orchestration_session_id"]
        .as_str()
        .unwrap()
        .to_string();
    let parked = fixture.load_hsa_authority(&session);
    assert_eq!(parked["lifecycle_posture"]["kind"], "ParkedResumable");
    let before = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    // Current HSA-only Attach preserves its actual Start records. Compatibility
    // auto-attach obligations cannot be injected into this activated namespace.
    let bookkeeping = |root: &Value| {
        json!({
            "start_transaction_map": root["start_transaction_map"],
            "transition_intent_map": root["transition_intent_map"],
            "issuer_request_index": root["issuer_request_index"],
            "application_journal": root["application_journal"],
        })
    };
    let original_bookkeeping = bookkeeping(&before);
    for key in [
        "start_transaction_map",
        "transition_intent_map",
        "issuer_request_index",
        "application_journal",
    ] {
        assert_eq!(
            original_bookkeeping[key].as_object().unwrap().len(),
            1,
            "bookkeeping must be produced by a nonempty real Start: {key}"
        );
    }
    let source_refs = parked["internal_resume_handle_refs"]
        .as_array()
        .unwrap()
        .clone();
    let source_objects = source_refs
        .iter()
        .map(|reference| fixture.load_hsa_object(reference))
        .collect::<Vec<_>>();
    assert_eq!(source_objects.len(), 2);
    assert_eq!(
        source_objects
            .iter()
            .filter(|handle| handle["state"]["kind"] == "Registered")
            .count(),
        1
    );
    assert_eq!(
        source_objects
            .iter()
            .filter(|handle| handle["state"]["kind"] == "Settled")
            .count(),
        1
    );
    println!(
        "CURRENT_HSA_REATTACH_BOOKKEEPING_BEFORE {}",
        json!({
            "root":before,"authority":parked,"source_refs":source_refs,"source_objects":source_objects,
        })
    );
    let provider_inputs = vec![(
        fs::read(fixture.fake_codex_args_path(1)).unwrap(),
        fs::read(fixture.fake_codex_stdin_path(1)).unwrap(),
    )];
    let mut episode = CurrentHsaStopEpisode {
        fixture,
        session,
        active: Value::Null,
        active_root_revision: 0,
        endpoint: PathBuf::new(),
        original_identity: (0, 0),
        backup: None,
        injected_identity: None,
        explicit_cleanup_complete: false,
        provider_inputs,
        turn: None,
    };
    let args = [
        "agent",
        "reattach",
        "--session",
        episode.session.as_str(),
        "--json",
    ];
    let first = episode.fixture.spawn(&args);
    let second = episode.fixture.spawn(&args);
    let outputs = [
        first.wait_with_output().unwrap(),
        second.wait_with_output().unwrap(),
    ];
    let successes = outputs
        .iter()
        .filter(|output| output.status.success())
        .collect::<Vec<_>>();
    assert!(
        !successes.is_empty(),
        "one concurrent Attach must succeed: {outputs:?}"
    );
    let response = parse_json_output(successes[0]);
    assert_eq!(response["action"], "reattach");
    assert_eq!(response["state"], "active");
    let target = response["participant_id"].as_str().unwrap();
    assert_ne!(
        response["participant_id"],
        parked["active_authoritative_participant_id"]
    );
    for output in successes.iter().skip(1) {
        assert_eq!(parse_json_output(output)["participant_id"], target);
    }
    episode.active = episode.fixture.load_hsa_authority(&episode.session);
    assert_eq!(
        episode.active["lifecycle_posture"]["kind"],
        "ActiveAttached"
    );
    assert_eq!(
        episode.active["active_authoritative_participant_id"],
        target
    );
    assert_eq!(
        episode.active["authority_revision"].as_u64(),
        Some(parked["authority_revision"].as_u64().unwrap() + 1)
    );
    let root = episode.root();
    episode.active_root_revision = root["root_revision"].as_u64().unwrap();
    assert_eq!(
        bookkeeping(&root),
        original_bookkeeping,
        "Attach preserves the original committed Start journals and request indices"
    );
    let intents = root["successor_transition_intent_map"].as_object().unwrap();
    assert_eq!(
        intents.len(),
        1,
        "one current Attach intent under concurrent calls"
    );
    let attach = intents.values().next().unwrap();
    let intent = attach["intent_id"].as_str().unwrap();
    assert_eq!(attach["mode"]["kind"], "Attach");
    assert_eq!(attach["state"]["kind"], "Applied");
    assert_eq!(
        attach["state"]["value"]["startup_ownership"]["kind"],
        "Accepted"
    );
    assert_eq!(attach["input_handoff"]["kind"], "NotApplicable");
    assert!(attach["transition_input_ref"].is_null() && attach["resume_handle_ref"].is_null());
    assert_eq!(
        attach["source_authoritative_participant_id"],
        parked["active_authoritative_participant_id"]
    );
    assert_eq!(attach["target_authoritative_participant_id"], target);
    assert_eq!(
        attach["authority_precondition"]["value"]["authority_revision"],
        parked["authority_revision"]
    );
    assert_eq!(
        attach["authority_precondition"]["value"]["authority_record_commitment"],
        current_hsa_stop_authority_commitment(&parked)
    );
    let requests = root["successor_issuer_request_index"].as_object().unwrap();
    assert_eq!(requests.len(), 1);
    let request = requests.values().next().unwrap();
    assert!(request["issuer_request_id"].as_str().is_some());
    assert_eq!(request["payload_commitment"]["kind"], "CanonicalSha256");
    assert_eq!(request["intent_id"], intent);
    assert_eq!(request["orchestration_session_id"], episode.session);
    assert_eq!(request["issuer_request_id"], attach["issuer_request_id"]);
    assert_eq!(request["payload_commitment"], attach["payload_commitment"]);
    let journals = root["successor_application_journal"].as_object().unwrap();
    assert_eq!(journals.len(), 1);
    let journal = &journals[intent];
    assert_eq!(journal["intent_id"], intent);
    assert_eq!(
        journal["initial_application"]["authority_revision_before"],
        parked["authority_revision"]
    );
    assert_eq!(
        journal["initial_application"]["authority_revision_after"],
        episode.active["authority_revision"]
    );
    assert_eq!(
        journal["initial_application"]["authority_record_commitment"],
        current_hsa_stop_authority_commitment(&episode.active)
    );
    assert!(
        journal["initial_application"]["application_result_ref"]["ref_id"]
            .as_str()
            .is_some()
    );
    assert_eq!(
        journal["initial_application"]["application_result_ref"],
        attach["state"]["value"]["application_result_ref"]
    );
    assert_eq!(
        source_refs
            .iter()
            .map(|reference| episode.fixture.load_hsa_object(reference))
            .collect::<Vec<_>>(),
        source_objects,
        "Attach cannot rewrite the source's immutable Registered/Settled continuation objects"
    );
    episode.endpoint = current_hsa_stop_endpoint(&episode.fixture, &episode.active);
    assert!(
        fs::symlink_metadata(&episode.endpoint)
            .unwrap()
            .file_type()
            .is_socket(),
        "genuine accepted target owner must bind its exact current endpoint"
    );
    episode.assert_no_replay_or_legacy();
    let obligations = episode
        .fixture
        .substrate_home
        .join("run/agent-hub/sessions")
        .join(&episode.session)
        .join("obligations");
    if obligations.exists() {
        assert_eq!(
            fs::read_dir(&obligations).unwrap().count(),
            0,
            "HSA-only Attach cannot publish legacy auto-attach bookkeeping"
        );
    }
    println!(
        "CURRENT_HSA_REATTACH_BOOKKEEPING_APPLIED {}",
        json!({
            "response":response,"authority":episode.active,"root":root,
            "source_bookkeeping_before":original_bookkeeping,"source_bookkeeping_after":bookkeeping(&root),
            "successful_concurrent_calls":successes.len(),"provider_inputs":episode.provider_inputs.len(),
        })
    );
    let duplicate =
        episode
            .fixture
            .run(&["agent", "reattach", "--session", &episode.session, "--json"]);
    assert!(
        duplicate.status.success(),
        "exact retry joins the committed Attach: {duplicate:?}"
    );
    assert_eq!(parse_json_output(&duplicate), response);
    let joined = episode.root();
    assert_eq!(
        joined, root,
        "exact joined retry must preserve full HSA bookkeeping"
    );
    episode.assert_no_replay_or_legacy();
    println!(
        "CURRENT_HSA_REATTACH_BOOKKEEPING_JOINED {}",
        json!({"response":parse_json_output(&duplicate),"root":joined})
    );
    let stop = episode
        .fixture
        .run(&["agent", "stop", "--session", &episode.session, "--json"]);
    assert!(
        stop.status.success(),
        "close current Attach through exact public Stop: {stop:?}"
    );
    assert_eq!(parse_json_output(&stop)["state"], "terminal");
    let terminal = episode.assert_terminal();
    let closeout = episode
        .close_owner()
        .expect("close exact owned Attach endpoint");
    assert!(
        !episode.endpoint.exists(),
        "qualified Stop disposes the accepted owner endpoint"
    );
    assert_eq!(
        bookkeeping(&episode.root()),
        original_bookkeeping,
        "terminal cleanup retains original Start bookkeeping"
    );
    episode.assert_no_replay_or_legacy();
    println!(
        "CURRENT_HSA_REATTACH_BOOKKEEPING_CLOSED {}",
        json!({
            "stop":parse_json_output(&stop),"terminal_intent":terminal,"closeout":closeout,
            "root":episode.root(),"provider_inputs":episode.provider_inputs.len(),"endpoint_absent":!episode.endpoint.exists(),
        })
    );
    episode.explicit_cleanup_complete = true;
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_active_turn_uses_exact_hsa_episode_without_legacy_target() {
    let mut fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    let safe_install_parent =
        PathBuf::from(std::env::var_os("HOME").expect("active HSA Turn test requires HOME"));
    let install_home = tempfile::Builder::new()
        .prefix("sac-active-hsa-turn-install-")
        .tempdir_in(safe_install_parent)
        .expect("create private installed invocation prefix");
    fs::set_permissions(install_home.path(), fs::Permissions::from_mode(0o700))
        .expect("set installed invocation prefix mode");
    fixture.substrate_home = install_home.path().to_path_buf();
    let workspace_init = fixture
        .command_with_installed_invocation_witness()
        .arg("workspace")
        .arg("init")
        .arg(&fixture.workspace_root)
        .arg("--force")
        .output()
        .expect("initialize active HSA Turn workspace");
    assert!(
        workspace_init.status.success(),
        "workspace init through installed invocation witness must succeed: {workspace_init:?}"
    );
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    fs::set_permissions(
        fixture.substrate_home.join("agents"),
        fs::Permissions::from_mode(0o700),
    )
    .expect("set private accepted-home inventory mode");
    for relative in ["config.yaml", "policy.yaml", "agents/codex.yaml"] {
        fs::set_permissions(
            fixture.substrate_home.join(relative),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap_or_else(|_| panic!("set private accepted-home file mode for {relative}"));
    }

    let start_output = fixture
        .command_with_installed_invocation_witness()
        .current_dir(&fixture.workspace_root)
        .args([
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "establish exact active HSA prompt transport",
            "--json",
        ])
        .output()
        .expect("start active HSA Turn fixture");
    assert!(
        start_output.status.success(),
        "setup public Start must durably settle: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start = find_ndjson_record(&start_records, "completed");
    let orchestration_session_id = start["orchestration_session_id"]
        .as_str()
        .expect("Start session id")
        .to_string();

    let reattach_output = fixture
        .command_with_installed_invocation_witness()
        .current_dir(&fixture.workspace_root)
        .args([
            "agent",
            "reattach",
            "--session",
            &orchestration_session_id,
            "--json",
        ])
        .output()
        .expect("reattach active HSA Turn fixture");
    assert!(
        reattach_output.status.success(),
        "public reattach must establish an active HSA episode: {reattach_output:?}"
    );
    let reattach = parse_json_output(&reattach_output);
    let participant_id = reattach["participant_id"]
        .as_str()
        .expect("Attach participant id")
        .to_string();
    assert!(
        !canonical_participant_manifest_path(
            &fixture.substrate_home,
            &orchestration_session_id,
            &participant_id,
        )
        .exists(),
        "active HSA target must have no legacy StateStore authority record"
    );

    let active = fixture.load_hsa_authority(&orchestration_session_id);
    assert_eq!(active["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(
        active["active_authoritative_participant_id"],
        participant_id
    );
    let root_path = fixture
        .substrate_home
        .join("authority-v1/state-root-v1.json");
    let before = fs::read(&root_path).expect("read active authority before Turn");

    let turn_output = fixture
        .command_with_installed_invocation_witness()
        .current_dir(&fixture.workspace_root)
        .args([
            "agent",
            "turn",
            "--session",
            &orchestration_session_id,
            "--backend",
            "cli:codex-host",
            "--prompt",
            "submit through the exact active HSA prompt episode",
            "--json",
        ])
        .output()
        .expect("submit active HSA Turn");
    assert!(
        !turn_output.status.success(),
        "the selected ordinary episode must refuse an unguarded prompt: {turn_output:?}"
    );
    let records = parse_ndjson_output(&turn_output);
    assert_eq!(records.len(), 1, "refusal must precede input acceptance");
    assert_eq!(records[0]["kind"], "failed");
    assert_eq!(records[0]["error_code"], "authority_refused");
    assert_eq!(
        records[0]["message"],
        "selected ordinary private prompt requires guarded current-run submission"
    );
    assert_eq!(
        fs::read(&root_path).expect("read authority after refusal"),
        before
    );
    assert!(
        !fixture.fake_codex_args_path(2).exists(),
        "refusal must precede another provider invocation"
    );
    assert!(
        !canonical_participant_manifest_path(
            &fixture.substrate_home,
            &orchestration_session_id,
            &participant_id,
        )
        .exists(),
        "active HSA Turn must perform no legacy target authority write"
    );

    let root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    for intent in root
        .get("successor_transition_intent_map")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|intents| intents.values())
    {
        let Some(intent_id) = intent.get("intent_id").and_then(Value::as_str) else {
            continue;
        };
        let plan_path = fixture
            .substrate_home
            .join("runtime-control/durable-start/successor-plans")
            .join(format!("{intent_id}.json"));
        for helper_pid in owner_helper_pids_for_plan(&plan_path) {
            terminate_pid(helper_pid);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_fork_allocates_one_hsa_parked_successor_without_legacy_authority() {
    let mut fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    let safe_install_parent =
        PathBuf::from(std::env::var_os("HOME").expect("fork test requires HOME"));
    let install_home = tempfile::Builder::new()
        .prefix("sac-hsa-fork-install-")
        .tempdir_in(safe_install_parent)
        .expect("create private installed invocation prefix");
    fs::set_permissions(install_home.path(), fs::Permissions::from_mode(0o700))
        .expect("set installed invocation prefix mode");
    fixture.substrate_home = install_home.path().to_path_buf();
    let workspace_init = fixture
        .command_with_installed_invocation_witness()
        .arg("workspace")
        .arg("init")
        .arg(&fixture.workspace_root)
        .arg("--force")
        .output()
        .expect("initialize HSA fork workspace");
    assert!(workspace_init.status.success(), "{workspace_init:?}");
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    fs::set_permissions(
        fixture.substrate_home.join("agents"),
        fs::Permissions::from_mode(0o700),
    )
    .expect("set private fork inventory mode");
    for relative in ["config.yaml", "policy.yaml", "agents/codex.yaml"] {
        fs::set_permissions(
            fixture.substrate_home.join(relative),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap_or_else(|_| panic!("set private fork file mode for {relative}"));
    }

    let start_output = fixture
        .command_with_installed_invocation_witness()
        .current_dir(&fixture.workspace_root)
        .args([
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "establish exact fork source authority",
            "--json",
        ])
        .output()
        .expect("run installed-witness fork source Start");
    assert!(
        start_output.status.success(),
        "setup public Start must durably settle: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start = find_ndjson_record(&start_records, "completed");
    let source_session_id = start["orchestration_session_id"]
        .as_str()
        .expect("Start session id")
        .to_string();
    let source_participant_id = start["participant_id"]
        .as_str()
        .expect("Start participant id")
        .to_string();
    let source_before = fixture.load_hsa_authority(&source_session_id);

    let fork_output = fixture
        .command_with_installed_invocation_witness()
        .current_dir(&fixture.workspace_root)
        .args([
            "agent",
            "fork",
            "--session",
            source_session_id.as_str(),
            "--json",
        ])
        .output()
        .expect("run installed-witness public fork");
    assert!(
        fork_output.status.success(),
        "public fork must allocate through HSA: {fork_output:?}"
    );
    let fork = parse_json_output(&fork_output);
    assert_eq!(fork.get("action").and_then(Value::as_str), Some("fork"));
    assert_eq!(
        fork.get("source_orchestration_session_id")
            .and_then(Value::as_str),
        Some(source_session_id.as_str())
    );
    assert_eq!(
        fork.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(fork.get("scope").and_then(Value::as_str), Some("host"));
    assert_eq!(
        fork.get("state").and_then(Value::as_str),
        Some("parked_resumable")
    );
    assert!(fork.get("participant_id").is_none());
    assert_empty_warnings(&fork);

    let target_session_id = fork["orchestration_session_id"]
        .as_str()
        .expect("fork target session id")
        .to_string();
    assert_ne!(target_session_id, source_session_id);
    let target = fixture.load_hsa_authority(&target_session_id);
    let target_participant_id = target
        .get("active_authoritative_participant_id")
        .and_then(Value::as_str)
        .expect("fork target authoritative participant");
    assert_eq!(
        target.get("authority_revision").and_then(Value::as_u64),
        Some(1)
    );
    assert_eq!(
        target
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ParkedResumable")
    );
    assert!(
        target.get("shell_owner_pid").is_none(),
        "HSA successor authority must not encode PID-zero or any process identity: {target}"
    );
    assert!(target
        .get("retained_worker_refs")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty));
    assert!(target
        .get("internal_resume_handle_refs")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty));
    assert_eq!(
        target.get("workspace_binding"),
        source_before.get("workspace_binding")
    );
    assert_eq!(
        target.get("world_binding"),
        source_before.get("world_binding")
    );
    assert_eq!(target.get("origin"), source_before.get("origin"));
    assert_eq!(
        target.get("current_policy_ref"),
        source_before.get("current_policy_ref")
    );
    assert_eq!(
        target.get("current_policy_revision"),
        source_before.get("current_policy_revision")
    );

    let source_lineage = source_before
        .get("authoritative_participant_lineage")
        .and_then(Value::as_array)
        .expect("source authoritative lineage");
    assert_eq!(
        source_lineage.last().and_then(Value::as_str),
        Some(source_participant_id.as_str())
    );
    let target_lineage = target
        .get("authoritative_participant_lineage")
        .and_then(Value::as_array)
        .expect("target authoritative lineage");
    assert_eq!(&target_lineage[..source_lineage.len()], source_lineage);
    assert_eq!(
        target_lineage.last().and_then(Value::as_str),
        Some(target_participant_id)
    );

    let root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    let allocations = root
        .get("fork_successor_allocation_map")
        .and_then(Value::as_object)
        .expect("HSA fork successor allocation map");
    assert_eq!(
        allocations.len(),
        1,
        "public fork must create one allocation"
    );
    let allocation = allocations.values().next().expect("fork allocation record");
    assert_eq!(
        allocation.get("source_authority_before"),
        Some(&source_before)
    );
    assert_eq!(allocation.get("target_authority"), Some(&target));
    assert_eq!(
        allocation.pointer("/request/source_orchestration_session_id"),
        Some(&Value::String(source_session_id.clone()))
    );
    assert_eq!(
        allocation.pointer("/request/target_orchestration_session_id"),
        Some(&Value::String(target_session_id.clone()))
    );
    assert_eq!(
        allocation.pointer("/request/source_authority_precondition/value/authority_revision"),
        source_before.get("authority_revision")
    );
    assert_eq!(
        allocation.pointer("/request/workspace_binding"),
        source_before.get("workspace_binding")
    );
    assert_eq!(
        allocation.pointer("/request/world_binding"),
        source_before.get("world_binding")
    );
    assert_eq!(
        allocation.pointer("/request/resulting_authoritative_lineage"),
        target.get("authoritative_participant_lineage")
    );
    assert_eq!(
        fixture.load_hsa_authority(&source_session_id),
        source_before,
        "fork allocation must not revise or otherwise mutate source authority"
    );

    assert!(
        !canonical_orchestration_session_path(&fixture.substrate_home, &target_session_id).exists(),
        "fork target must not have legacy StateStore session authority"
    );
    assert!(
        !canonical_participant_manifest_path(
            &fixture.substrate_home,
            &target_session_id,
            target_participant_id,
        )
        .exists(),
        "fork target must not have legacy StateStore participant authority"
    );
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_reattach_and_fork_preserve_exact_session_and_lineage_contracts() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(&fixture, "codex", "sess_resume_source", "ash_source", ts);
    write_runtime_participant(
        &fixture,
        "ash_source",
        "codex",
        "sess_resume_source",
        "running",
        false,
        Some("uaa-detached-1"),
        None,
        ts,
    );

    let reattach_output = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        "sess_resume_source",
        "--json",
    ]);
    assert!(
        reattach_output.status.success(),
        "public reattach should succeed for an orphaned authoritative session: {reattach_output:?}"
    );
    let resume_json = parse_json_output(&reattach_output);
    assert_eq!(
        resume_json.get("action").and_then(Value::as_str),
        Some("reattach")
    );
    assert_eq!(
        resume_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some("sess_resume_source")
    );
    assert_eq!(
        resume_json.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(
        resume_json.get("scope").and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        resume_json.get("state").and_then(Value::as_str),
        Some("active")
    );
    assert!(
        resume_json.get("source_orchestration_session_id").is_none(),
        "reattach must stay inside the source orchestration session: {resume_json}"
    );
    assert_empty_warnings(&resume_json);

    let resumed_participant_id = resume_json["participant_id"]
        .as_str()
        .expect("resume participant id")
        .to_string();
    assert_ne!(
        resumed_participant_id, "ash_source",
        "reattach must allocate a successor participant"
    );
    let resumed_participant =
        fixture.load_participant("sess_resume_source", &resumed_participant_id);
    assert_eq!(
        resumed_participant
            .get("resumed_from_participant_id")
            .and_then(Value::as_str),
        Some("ash_source"),
        "reattach successor persistence must retain resumed_from_participant_id lineage"
    );
    let resumed_owner_pid = fixture.load_orchestration_session("sess_resume_source")
        ["shell_owner_pid"]
        .as_u64()
        .expect("resume owner pid") as u32;
    assert!(
        pid_is_alive(resumed_owner_pid),
        "reattach must leave a live owner loop"
    );
    assert!(
        !fixture.fake_codex_stdin_path(1).exists(),
        "reattach must not launch a backend control turn or send any hidden prompt payload"
    );

    fixture.reset_fake_codex_state();
    let fork_output = fixture.run(&["agent", "fork", "--session", "sess_resume_source", "--json"]);
    assert!(
        fork_output.status.success(),
        "public fork should succeed from the active resumed session: {fork_output:?}"
    );
    let fork_json = parse_json_output(&fork_output);
    assert_eq!(
        fork_json.get("action").and_then(Value::as_str),
        Some("fork")
    );
    assert_eq!(
        fork_json
            .get("source_orchestration_session_id")
            .and_then(Value::as_str),
        Some("sess_resume_source")
    );
    assert_eq!(
        fork_json.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(fork_json.get("scope").and_then(Value::as_str), Some("host"));
    assert_eq!(
        fork_json.get("state").and_then(Value::as_str),
        Some("parked_resumable")
    );
    assert!(
        fork_json.get("participant_id").is_none(),
        "fork should return only the successor orchestration session handle: {fork_json}"
    );
    assert_empty_warnings(&fork_json);

    let fork_session_id = fork_json["orchestration_session_id"]
        .as_str()
        .expect("fork session id")
        .to_string();
    assert_ne!(
        fork_session_id, "sess_resume_source",
        "fork must allocate a new orchestration session id"
    );
    let fork_session = fixture.load_orchestration_session(&fork_session_id);
    let fork_participant_id = fork_session["active_session_handle_id"]
        .as_str()
        .expect("fork successor active participant id")
        .to_string();
    let fork_participant = fixture.load_participant(&fork_session_id, &fork_participant_id);
    assert_eq!(
        fork_participant
            .get("resumed_from_participant_id")
            .and_then(Value::as_str),
        Some(resumed_participant_id.as_str()),
        "fork successor persistence must point lineage at the exact live source participant"
    );
    assert!(
        matches!(
            fork_session.get("posture").and_then(Value::as_str),
            Some("parked_resumable")
        ),
        "fork successor must persist detached resumable posture: {fork_session}"
    );
    assert!(
        matches!(
            fork_session.get("shell_owner_pid").and_then(Value::as_u64),
            Some(0)
        ),
        "fork successor allocation should not leave an attached owner loop: {fork_session}"
    );

    terminate_pid(resumed_owner_pid);
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_reattach_uses_persisted_attach_continuity_selector_for_resume_args() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        "sess_resume_contract_args",
        "ash_resume_contract_args",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_resume_contract_args",
        "codex",
        "sess_resume_contract_args",
        "running",
        false,
        Some("uaa-ambient-detached"),
        None,
        ts,
    );

    let output = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        "sess_resume_contract_args",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "public reattach should restore from the persisted attach contract: {output:?}"
    );

    assert!(
        !fixture.fake_codex_args_path(1).exists(),
        "reattach must not launch a backend resume invocation just to restore ownership"
    );
    let participant_id = parse_json_output(&output)["participant_id"]
        .as_str()
        .expect("reattach participant id")
        .to_string();
    let participant = fixture.load_participant("sess_resume_contract_args", &participant_id);
    assert_eq!(
        participant
            .get("internal")
            .and_then(|value| value.get("uaa_session_id"))
            .and_then(Value::as_str),
        Some("uaa-sess_resume_contract_args"),
        "reattach must preserve the persisted attach continuity for later prompt-bearing turns"
    );

    let owner_pid = fixture.load_orchestration_session("sess_resume_contract_args")
        ["shell_owner_pid"]
        .as_u64()
        .expect("reattach owner pid") as u32;
    terminate_pid(owner_pid);
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_reattach_settles_outstanding_auto_attach_claims_and_blocks_duplicate_launches() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    let orchestration_session_id = "sess_resume_auto_attach";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        orchestration_session_id,
        "ash_resume_auto_attach",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_resume_auto_attach",
        "codex",
        orchestration_session_id,
        "running",
        false,
        Some("uaa-ambient-detached"),
        None,
        ts,
    );
    write_obligation_record(
        &fixture,
        ObligationRecordSpec {
            orchestration_session_id,
            obligation_id: "obl_claimed",
            kind: "blocked",
            attach_state: "claimed",
            attach_attempt_count: 1,
            attach_claim_owner: Some("router::local"),
            attach_completion_reason: None,
            ts,
        },
    );
    write_obligation_record(
        &fixture,
        ObligationRecordSpec {
            orchestration_session_id,
            obligation_id: "obl_sibling",
            kind: "follow_up_required",
            attach_state: "eligible",
            attach_attempt_count: 0,
            attach_claim_owner: None,
            attach_completion_reason: None,
            ts,
        },
    );

    let output = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        orchestration_session_id,
        "--json",
    ]);
    assert!(
        output.status.success(),
        "manual reattach should succeed with an outstanding auto-attach claim: {output:?}"
    );

    let claimed = fixture.load_obligation(orchestration_session_id, "obl_claimed");
    assert_eq!(
        claimed.get("attach_state").and_then(Value::as_str),
        Some("satisfied")
    );
    assert_eq!(
        claimed
            .get("attach_completion_reason")
            .and_then(Value::as_str),
        Some("session_attach_restored_by_manual_reattach")
    );
    assert_eq!(
        claimed.get("attach_claim_owner").and_then(Value::as_str),
        Some("router::local")
    );

    let sibling = fixture.load_obligation(orchestration_session_id, "obl_sibling");
    assert_eq!(
        sibling.get("attach_state").and_then(Value::as_str),
        Some("superseded")
    );
    assert_eq!(
        sibling
            .get("attach_completion_reason")
            .and_then(Value::as_str),
        Some("session_attach_restored_by_manual_reattach")
    );

    let duplicate = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        orchestration_session_id,
        "--json",
    ]);
    assert!(
        !duplicate.status.success(),
        "reattach must fail once the same session is already actively attached: {duplicate:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(2).exists(),
        "reattach must not launch a duplicate backend invocation after the same session is already attached"
    );

    let owner_pid = fixture.load_orchestration_session(orchestration_session_id)["shell_owner_pid"]
        .as_u64()
        .expect("reattach owner pid") as u32;
    terminate_pid(owner_pid);
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_reattach_fails_closed_when_persisted_attach_contract_disables_continuity_attach() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    let orchestration_session_id = "sess_resume_disabled_contract";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        orchestration_session_id,
        "ash_resume_disabled_contract",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_resume_disabled_contract",
        "codex",
        orchestration_session_id,
        "running",
        false,
        Some("uaa-ambient-detached"),
        None,
        ts,
    );
    write_obligation_record(
        &fixture,
        ObligationRecordSpec {
            orchestration_session_id,
            obligation_id: "obl_resume_disabled_contract",
            kind: "blocked",
            attach_state: "eligible",
            attach_attempt_count: 0,
            attach_claim_owner: None,
            attach_completion_reason: None,
            ts,
        },
    );

    let mut session = fixture.load_orchestration_session(orchestration_session_id);
    session["host_attach_contract"]["capabilities"] = json!({
        "session_resume": false,
        "session_fork": true,
        "session_stop": true,
        "status_snapshot": true,
        "event_stream": true
    });
    write_json_file(
        &canonical_orchestration_session_path(&fixture.substrate_home, orchestration_session_id),
        &session,
    );

    let output = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        orchestration_session_id,
        "--json",
    ]);
    assert!(
        !output.status.success(),
        "public reattach must fail closed when durable attach truth disables continuity attach: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("durable host attach contract does not allow continuity attach"),
        "reattach denial must explain the persisted attach capability gate: {output:?}"
    );
    assert!(
        !fixture.fake_codex_args_path(1).exists(),
        "reattach denial must fail before launching the backend runtime"
    );
    let obligation =
        fixture.load_obligation(orchestration_session_id, "obl_resume_disabled_contract");
    assert_eq!(
        obligation.get("attach_state").and_then(Value::as_str),
        Some("eligible")
    );
    assert_eq!(
        obligation.get("attach_claim_owner").and_then(Value::as_str),
        None,
        "manual reattach plan-build failure must not leave a durable attach claim behind"
    );
}

#[cfg(target_os = "linux")]
fn host_lane_capture_cli_image(stage: &str) -> Value {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;

    let named_path = PathBuf::from(binary_path());
    let path = fs::canonicalize(&named_path).expect("resolve per-run CLI image");
    let mut file = fs::File::open(&path).expect("open per-run CLI image");
    let before = file.metadata().expect("inspect open CLI image");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .expect("hash per-run CLI image");
    let after = file.metadata().expect("reinspect open CLI image");
    let named = fs::metadata(&path).expect("inspect named CLI image");
    assert!(before.is_file());
    assert_eq!(
        (before.dev(), before.ino(), before.len()),
        (after.dev(), after.ino(), after.len()),
        "open CLI image changed while hashing"
    );
    assert_eq!(
        (before.dev(), before.ino(), before.len()),
        (named.dev(), named.ino(), named.len()),
        "named CLI image changed while hashing"
    );
    assert_eq!(
        fs::canonicalize(&named_path).expect("recheck CLI path"),
        path
    );
    let image = json!({
        "named_path": named_path,
        "path": path,
        "device": before.dev(),
        "inode": before.ino(),
        "length": before.len(),
        "sha256": format!("{:x}", Sha256::digest(&bytes))
    });
    println!("HOST_LANE_CLI_IMAGE {stage} {image}");
    image
}

#[cfg(target_os = "linux")]
fn host_lane_run_witnessed(
    command: &mut assert_cmd::Command,
    expected_image: &Value,
    stage: &str,
) -> std::io::Result<Output> {
    let before = host_lane_capture_cli_image(&format!("{stage}-before"));
    assert_eq!(&before, expected_image, "CLI image changed before {stage}");
    let result = command.output();
    let after = host_lane_capture_cli_image(&format!("{stage}-after"));
    assert_eq!(&after, expected_image, "CLI image changed during {stage}");
    result
}

#[test]
#[serial]
fn public_reattach_fails_closed_for_terminal_session_even_when_continuity_metadata_remains() {
    #[cfg(target_os = "linux")]
    {
        let fixture =
            AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
        ensure_substrate_built();
        let cli_image = host_lane_capture_cli_image("baseline");
        let mut init_command = fixture.command();
        init_command
            .arg("workspace")
            .arg("init")
            .arg(&fixture.workspace_root)
            .arg("--force");
        let init_output = host_lane_run_witnessed(&mut init_command, &cli_image, "workspace-init")
            .expect("run workspace init");
        assert!(
            init_output.status.success(),
            "workspace init should succeed: {init_output:?}"
        );
        fixture.write_runtime_inventory(false);
        admit_controlled_gateway_fixture(&fixture, true);

        let mut start_command = fixture.command();
        start_command
            .current_dir(&fixture.workspace_root)
            .env(
                "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN",
                "host-lane-test-token",
            )
            .env(
                "SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID",
                "host-lane-test-account",
            )
            .args([
                "agent",
                "start",
                "--backend",
                "cli:codex-host",
                "--prompt",
                "establish terminal continuity fixture",
                "--json",
            ]);
        let start_output = host_lane_run_witnessed(&mut start_command, &cli_image, "start")
            .expect("run public Start for terminal continuity fixture");
        if !start_output.status.success() {
            use std::io::Read as _;
            use std::os::unix::fs::OpenOptionsExt as _;

            let io_category = |error: &std::io::Error| match error.kind() {
                std::io::ErrorKind::NotFound => "not_observed",
                std::io::ErrorKind::PermissionDenied => "permission_denied",
                _ => "other_io",
            };
            let marker_path = fixture
                .fake_codex
                .parent()
                .map(|parent| parent.join("fake-codex.count"));
            let (marker, count, errno) = if let Some(path) = marker_path {
                match fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
                    .open(path)
                {
                    Err(error) => (io_category(&error), 0, error.raw_os_error().unwrap_or(-1)),
                    Ok(mut file) => match file.metadata() {
                        Err(error) => (io_category(&error), 0, error.raw_os_error().unwrap_or(-1)),
                        Ok(metadata) if !metadata.is_file() => ("non_regular", 0, -1),
                        Ok(metadata) if metadata.len() == 0 || metadata.len() > 20 => {
                            ("invalid_numeric", 0, -1)
                        }
                        Ok(metadata) => {
                            let mut bytes = [0u8; 20];
                            match file.read(&mut bytes) {
                                Err(error) => {
                                    (io_category(&error), 0, error.raw_os_error().unwrap_or(-1))
                                }
                                Ok(length) if length as u64 != metadata.len() => {
                                    ("invalid_numeric", 0, -1)
                                }
                                Ok(length) => {
                                    let digits = &bytes[..length];
                                    let number = if digits.iter().all(u8::is_ascii_digit) {
                                        std::str::from_utf8(digits)
                                            .ok()
                                            .and_then(|s| s.parse::<u64>().ok())
                                    } else {
                                        None
                                    };
                                    match number {
                                        Some(value) if value > 0 => ("observed_numeric", value, -1),
                                        _ => ("invalid_numeric", 0, -1),
                                    }
                                }
                            }
                        }
                    },
                }
            } else {
                ("fixture_path_unavailable", 0, -1)
            };

            let mut records = Vec::<Value>::new();
            let mut scan_complete = true;
            for (index, line) in start_output
                .stdout
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .enumerate()
            {
                if index >= 1024 || line.len() > 65_536 {
                    scan_complete = false;
                    break;
                }
                match serde_json::from_slice::<Value>(line) {
                    Ok(record) => records.push(record),
                    Err(_) => {
                        scan_complete = false;
                        break;
                    }
                }
            }
            let accepted: Vec<_> = records
                .iter()
                .filter(|record| {
                    record.get("kind").and_then(Value::as_str) == Some("accepted")
                        && record.get("action").and_then(Value::as_str) == Some("start")
                })
                .collect();
            let public_identity = if accepted.len() == 1
                && accepted[0].get("backend_id").and_then(Value::as_str) == Some("cli:codex-host")
                && accepted[0].get("scope").and_then(Value::as_str) == Some("host")
            {
                accepted[0]
                    .get("orchestration_session_id")
                    .and_then(Value::as_str)
                    .zip(accepted[0].get("participant_id").and_then(Value::as_str))
                    .filter(|(session, participant)| !session.is_empty() && !participant.is_empty())
            } else {
                None
            };
            let mut saw_lifecycle = false;
            let mut saw_matched_exchange = false;
            for envelope in &records {
                if envelope.get("kind").and_then(Value::as_str) != Some("event")
                    || envelope.get("event_kind").and_then(Value::as_str) != Some("message")
                {
                    continue;
                }
                let Some(event) = envelope.get("data") else {
                    continue;
                };
                let Some(lifecycle) = event.pointer("/data/uaa_event") else {
                    continue;
                };
                if lifecycle.get("schema").and_then(Value::as_str)
                    != Some("agent_api.turn.lifecycle.v1")
                {
                    continue;
                }
                saw_lifecycle = true;
                let native_id = lifecycle.pointer("/session/id").and_then(Value::as_str);
                let evidence_hash = lifecycle
                    .pointer("/evidence/raw_event_sha256")
                    .and_then(Value::as_str);
                let identity_matches = public_identity.is_some_and(|(session, participant)| {
                    event
                        .get("orchestration_session_id")
                        .and_then(Value::as_str)
                        == Some(session)
                        && event.get("participant_id").and_then(Value::as_str) == Some(participant)
                });
                if identity_matches
                    && lifecycle.get("provider").and_then(Value::as_str) == Some("codex")
                    && lifecycle.pointer("/turn/phase").and_then(Value::as_str)
                        == Some("exchange_opened")
                    && lifecycle
                        .pointer("/evidence/provider_event_kind")
                        .and_then(Value::as_str)
                        == Some("thread.started")
                    && native_id.is_some_and(|id| !id.is_empty())
                    && native_id == lifecycle.pointer("/turn/thread_id").and_then(Value::as_str)
                    && lifecycle
                        .pointer("/turn/turn_id")
                        .and_then(Value::as_str)
                        .is_some()
                    && evidence_hash.is_some_and(|hash| {
                        hash.len() == 64
                            && hash
                                .bytes()
                                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                    })
                {
                    saw_matched_exchange = true;
                }
            }
            let exchange = if !scan_complete {
                "output_unavailable"
            } else if saw_matched_exchange {
                "matching_exchange_shape_delivered"
            } else if saw_lifecycle && public_identity.is_none() {
                "identity_unavailable"
            } else if saw_lifecycle {
                "no_matching_exchange_shape"
            } else {
                "no_lifecycle_observed"
            };
            let failures: Vec<_> = records
                .iter()
                .filter(|record| record.get("kind").and_then(Value::as_str) == Some("failed"))
                .collect();
            let terminal = if !scan_complete {
                "output_unavailable"
            } else if failures.iter().any(|record| record.get("message").and_then(Value::as_str).is_some_and(|message| {
                message.starts_with("failed to register durable public Start continuity:")
                    || message.starts_with("submission_outcome_unknown: authenticated provider acceptance was not durably recorded after the no-replay barrier: failed to register durable public Start continuity:")
            })) {
                "registration_error_string_reported"
            } else if failures.is_empty() {
                "no_failed_envelope_observed"
            } else {
                "other_or_generic_failure"
            };
            let _ = writeln!(
                std::io::stderr().lock(),
                "HSR1_DIAGNOSTIC marker={} count={} errno={} exchange={} terminal={}",
                marker,
                count,
                errno,
                exchange,
                terminal
            );
        }
        assert!(
            start_output.status.success(),
            "public Start must succeed: {start_output:?}"
        );
        let start_records = parse_ndjson_output(&start_output);
        let accepted = find_ndjson_record(&start_records, "accepted");
        assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("host"));
        let completed = find_ndjson_record(&start_records, "completed");
        assert_eq!(
            completed.get("turn_outcome").and_then(Value::as_str),
            Some("success")
        );
        let orchestration_session_id = completed["orchestration_session_id"]
            .as_str()
            .expect("Start session id")
            .to_string();
        let participant_id = completed["participant_id"]
            .as_str()
            .expect("Start participant id")
            .to_string();
        let parked = fixture.load_hsa_authority(&orchestration_session_id);
        assert_eq!(
            parked
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(
            parked
                .get("active_authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id.as_str())
        );
        assert_eq!(
            parked
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable")
        );
        let handle_refs = parked
            .get("internal_resume_handle_refs")
            .and_then(Value::as_array)
            .expect("Start resume handle refs");
        let settled_ref = handle_refs.last().expect("Start settled resume handle");
        let settled_handle = fixture.load_hsa_object(settled_ref);
        assert_eq!(
            settled_handle
                .pointer("/state/kind")
                .and_then(Value::as_str),
            Some("Settled")
        );
        assert_eq!(
            settled_handle
                .get("internal_uaa_session_id")
                .and_then(Value::as_str),
            Some("thread-test")
        );

        let mut stop_command = fixture.command();
        stop_command.current_dir(&fixture.workspace_root).args([
            "agent",
            "stop",
            "--session",
            &orchestration_session_id,
            "--json",
        ]);
        let stop_output = host_lane_run_witnessed(&mut stop_command, &cli_image, "stop")
            .expect("run substrate command");
        assert!(
            stop_output.status.success(),
            "public Stop must succeed: {stop_output:?}"
        );
        let stop = parse_json_output(&stop_output);
        assert_eq!(stop.get("state").and_then(Value::as_str), Some("terminal"));
        let terminal = fixture.load_hsa_authority(&orchestration_session_id);
        assert_eq!(
            terminal
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(
            terminal
                .get("active_authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id.as_str())
        );
        assert_eq!(
            terminal
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("Terminal")
        );
        assert_eq!(
            terminal.get("internal_resume_handle_refs"),
            parked.get("internal_resume_handle_refs")
        );
        assert_eq!(fixture.load_hsa_object(settled_ref), settled_handle);

        let authority_root_path = fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json");
        let root_before = read_json_file(&authority_root_path);
        let successors_before = root_before
            .get("successor_transition_intent_map")
            .and_then(Value::as_object)
            .expect("successor intent map before reattach")
            .clone();
        let count_path = fixture
            .fake_codex
            .parent()
            .expect("fake codex parent")
            .join("fake-codex.count");
        let count_before = fs::read(&count_path).expect("read invocation count before reattach");
        assert_eq!(
            count_before, b"1",
            "Start must be the only provider launch before reattach"
        );
        let args_before =
            fs::read(fixture.fake_codex_args_path(1)).expect("read Start args before reattach");
        assert!(
            !fixture.fake_codex_args_path(2).exists(),
            "no second provider launch before reattach"
        );

        let mut reattach_command = fixture.command();
        reattach_command.current_dir(&fixture.workspace_root).args([
            "agent",
            "reattach",
            "--session",
            &orchestration_session_id,
            "--json",
        ]);
        let output = host_lane_run_witnessed(&mut reattach_command, &cli_image, "reattach")
            .expect("run substrate command");
        assert!(
            !output.status.success(),
            "public reattach must fail closed for terminal public posture even if continuity metadata remains: {output:?}"
        );
        assert_eq!(
            fs::read(&count_path).expect("read invocation count after reattach"),
            count_before,
            "reattach must not launch the backend runtime"
        );
        assert_eq!(
            fs::read(fixture.fake_codex_args_path(1)).expect("read Start args after reattach"),
            args_before,
            "reattach must preserve the existing invocation arguments"
        );
        assert!(
            !fixture.fake_codex_args_path(2).exists(),
            "terminal reattach denial must fail before launching the backend runtime"
        );
        let root_after = read_json_file(&authority_root_path);
        assert_eq!(
            root_after
                .get("successor_transition_intent_map")
                .and_then(Value::as_object),
            Some(&successors_before),
            "terminal reattach must not issue a successor transition"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("session_not_reattachable"),
            "terminal reattach denial must report detached-posture gating: {output:?}"
        );
        assert!(
            stderr.contains("Terminal"),
            "terminal reattach denial must report the resolved non-reattachable posture: {output:?}"
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);

        let ts = "2026-05-05T00:00:00Z";
        let orchestration_session_id = "sess_terminal_continuity";
        write_orchestration_session(
            &fixture,
            "codex",
            orchestration_session_id,
            Some("ash_terminal_continuity"),
            "active",
            None,
            None,
            ts,
        );
        write_runtime_participant(
            &fixture,
            "ash_terminal_continuity",
            "codex",
            orchestration_session_id,
            "running",
            false,
            Some("uaa-ambient-detached"),
            None,
            ts,
        );

        let output = fixture.run(&[
            "agent",
            "reattach",
            "--session",
            orchestration_session_id,
            "--json",
        ]);
        assert!(
            !output.status.success(),
            "public reattach must fail closed for terminal public posture even if continuity metadata remains: {output:?}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("session_not_reattachable"),
            "terminal reattach denial must report detached-posture gating: {output:?}"
        );
        assert!(
            stderr.contains("Terminal"),
            "terminal reattach denial must report the resolved non-reattachable posture: {output:?}"
        );
        assert!(
            !fixture.fake_codex_args_path(1).exists(),
            "terminal reattach denial must fail before launching the backend runtime"
        );
    }
}

#[test]
#[serial]
fn public_fork_and_stop_fail_closed_when_persisted_attach_contract_disables_capabilities() {
    #[cfg(target_os = "linux")]
    {
        let fixture =
            AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);
        admit_controlled_gateway_fixture(&fixture, true);

        let start_output = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--scope",
            "host",
            "--disable-capability",
            "session_fork",
            "--disable-capability",
            "session_stop",
            "--prompt",
            "establish persisted capability restrictions",
            "--json",
        ]);
        assert!(
            start_output.status.success(),
            "setup Start must settle genuine current authority: {start_output:?}"
        );
        let records = parse_ndjson_output(&start_output);
        let start = find_ndjson_record(&records, "completed");
        let session_id = start["orchestration_session_id"]
            .as_str()
            .expect("Start session id");
        let authority = fixture.load_hsa_authority(session_id);
        assert_eq!(
            authority
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable"),
            "capability refusal requires otherwise valid settled authority: {authority}"
        );
        let participant_id = authority["active_authoritative_participant_id"]
            .as_str()
            .expect("current authoritative participant");
        assert_eq!(start["participant_id"].as_str(), Some(participant_id));
        assert_eq!(
            authority["authoritative_participant_lineage"]
                .as_array()
                .and_then(|lineage| lineage.last())
                .and_then(Value::as_str),
            Some(participant_id)
        );
        let handle_ref = authority["internal_resume_handle_refs"]
            .as_array()
            .and_then(|refs| refs.last())
            .expect("settled Start handle");
        let handle = fixture.load_hsa_object(handle_ref);
        assert_eq!(
            handle.pointer("/state/kind").and_then(Value::as_str),
            Some("Settled")
        );
        assert_eq!(
            handle["orchestration_session_id"].as_str(),
            Some(session_id)
        );
        assert_eq!(handle["participant_id"].as_str(), Some(participant_id));
        assert_eq!(
            handle["internal_uaa_session_id"].as_str(),
            Some("thread-test")
        );
        let contract = load_current_hsa_host_attach_contract(&fixture, session_id);
        assert_eq!(
            contract
                .pointer("/capabilities/session_fork")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            contract
                .pointer("/capabilities/session_stop")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            contract
                .pointer("/capabilities/session_resume")
                .and_then(Value::as_bool),
            Some(true)
        );

        let root_path = fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json");
        let root_before = fs::read(&root_path).expect("read HSA before capability denials");
        let count_path = fixture
            .fake_codex
            .parent()
            .expect("fake codex parent")
            .join("fake-codex.count");
        let count_before =
            fs::read(&count_path).expect("read provider count before capability denials");
        assert_eq!(
            count_before, b"1",
            "setup must invoke only the initial provider"
        );
        let args_before =
            fs::read(fixture.fake_codex_args_path(1)).expect("read initial provider arguments");

        for (action, expected_stderr) in [
            ("fork", "durable host attach contract does not allow fork\n"),
            ("stop", "invalid or unauthorized HSA Stop issuance\n"),
        ] {
            let output = fixture.run(&["agent", action, "--session", session_id, "--json"]);
            assert_eq!(
                output.status.code(),
                Some(2),
                "{action} must refuse the persisted capability restriction: {output:?}"
            );
            assert!(
                output.stdout.is_empty(),
                "denied {action} must emit no success output: {output:?}"
            );
            assert_eq!(
                stderr_text(&output),
                expected_stderr,
                "{action} must reach the persisted capability gate: {output:?}"
            );
            assert_eq!(fs::read(&root_path).expect("read HSA after capability denial"), root_before, "denied {action} must preserve authority, session namespace, successor allocations and stop transactions: {output:?}");
            assert_eq!(fixture.load_hsa_authority(session_id), authority);
            assert_eq!(
                load_current_hsa_host_attach_contract(&fixture, session_id),
                contract
            );
            assert_eq!(fixture.load_hsa_object(handle_ref), handle);
            assert_eq!(
                fs::read(&count_path).expect("read provider count after capability denial"),
                count_before,
                "denied {action} must not launch a provider"
            );
            assert_eq!(
                fs::read(fixture.fake_codex_args_path(1))
                    .expect("read initial provider arguments after denial"),
                args_before
            );
            assert!(
                !fixture.fake_codex_args_path(2).exists(),
                "denied {action} must not submit a second provider input"
            );
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);

        let ts = "2026-05-05T00:00:00Z";
        let orchestration_session_id = "sess_capability_gated_public_control";
        write_parked_orchestration_session(
            &fixture,
            "codex",
            orchestration_session_id,
            "ash_capability_gated_source",
            ts,
        );
        write_runtime_participant(
            &fixture,
            "ash_capability_gated_source",
            "codex",
            orchestration_session_id,
            "running",
            false,
            Some("uaa-capability-gated"),
            None,
            ts,
        );

        let mut session = fixture.load_orchestration_session(orchestration_session_id);
        session["host_attach_contract"]["capabilities"] = json!({
            "session_resume": true,
            "session_fork": false,
            "session_stop": false,
            "status_snapshot": true,
            "event_stream": true
        });
        write_json_file(
            &canonical_orchestration_session_path(
                &fixture.substrate_home,
                orchestration_session_id,
            ),
            &session,
        );

        let fork_output = fixture.run(&[
            "agent",
            "fork",
            "--session",
            orchestration_session_id,
            "--json",
        ]);
        assert!(
            !fork_output.status.success(),
            "public fork must fail closed when durable attach truth disables fork: {fork_output:?}"
        );
        let fork_stderr = String::from_utf8_lossy(&fork_output.stderr);
        assert!(
            fork_stderr.contains("durable host attach contract does not allow fork"),
            "fork denial must explain the persisted attach capability gate: {fork_output:?}"
        );

        let stopped_session_id = "sess_capability_gated_public_stop";
        write_parked_orchestration_session(
            &fixture,
            "codex",
            stopped_session_id,
            "ash_capability_gated_stop_source",
            ts,
        );
        write_runtime_participant(
            &fixture,
            "ash_capability_gated_stop_source",
            "codex",
            stopped_session_id,
            "running",
            false,
            Some("uaa-capability-gated-stop"),
            None,
            ts,
        );
        let mut stopped_session = fixture.load_orchestration_session(stopped_session_id);
        stopped_session["host_attach_contract"]["capabilities"] = json!({
            "session_resume": true,
            "session_fork": true,
            "session_stop": false,
            "status_snapshot": true,
            "event_stream": true
        });
        write_json_file(
            &canonical_orchestration_session_path(&fixture.substrate_home, stopped_session_id),
            &stopped_session,
        );

        let stop_output =
            fixture.run(&["agent", "stop", "--session", stopped_session_id, "--json"]);
        assert!(
            !stop_output.status.success(),
            "public stop must fail closed when parked durable attach truth disables stop: {stop_output:?}"
        );
        let stop_stderr = String::from_utf8_lossy(&stop_output.stderr);
        assert!(
            stop_stderr.contains("durable host attach contract does not allow stop"),
            "stop denial must explain the persisted attach capability gate: {stop_output:?}"
        );
    }
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_stop_cleanly_closes_same_durable_session_after_reattach() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(&fixture, "codex", "sess_resume_stop", "ash_source", ts);
    write_runtime_participant(
        &fixture,
        "ash_source",
        "codex",
        "sess_resume_stop",
        "running",
        false,
        Some("uaa-detached-stop-1"),
        None,
        ts,
    );

    let reattach_output = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        "sess_resume_stop",
        "--json",
    ]);
    assert!(
        reattach_output.status.success(),
        "public reattach should succeed for a parked durable session: {reattach_output:?}"
    );
    let reattach_json = parse_json_output(&reattach_output);
    let resumed_participant_id = reattach_json["participant_id"]
        .as_str()
        .expect("reattach participant id")
        .to_string();
    let resumed_owner_pid = wait_for_successor_owner_pid(
        &fixture,
        "sess_resume_stop",
        "ash_source",
        Duration::from_secs(5),
    );
    let reattached_session = wait_for_session_posture(
        &fixture,
        "sess_resume_stop",
        "active_attached",
        Duration::from_secs(5),
    );
    assert_eq!(
        reattached_session
            .get("attached_participant_id")
            .and_then(Value::as_str),
        Some(resumed_participant_id.as_str())
    );
    assert!(pid_is_alive(resumed_owner_pid));
    assert!(
        wait_for_path(
            &stop_transport_path(&fixture, "sess_resume_stop", &resumed_participant_id),
            Duration::from_secs(5),
        ),
        "reattach must materialize the per-session private stop transport before stop is exercised"
    );

    let stop_output = fixture.run(&["agent", "stop", "--session", "sess_resume_stop", "--json"]);
    assert!(
        stop_output.status.success(),
        "public stop should close the same durable session after reattach: {stop_output:?}"
    );
    let stop_json = parse_json_output(&stop_output);
    assert_eq!(
        stop_json.get("action").and_then(Value::as_str),
        Some("stop")
    );
    assert_eq!(
        stop_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some("sess_resume_stop")
    );
    assert_eq!(
        stop_json.get("state").and_then(Value::as_str),
        Some("stopped")
    );

    let stopped_session = fixture.load_orchestration_session("sess_resume_stop");
    assert_eq!(
        stopped_session.get("state").and_then(Value::as_str),
        Some("stopped")
    );
    assert_eq!(
        stopped_session.get("posture").and_then(Value::as_str),
        Some("terminal")
    );
    assert!(stopped_session
        .get("attached_participant_id")
        .is_none_or(Value::is_null));
    assert!(stopped_session
        .get("closed_at")
        .and_then(Value::as_str)
        .is_some());
    assert!(
        wait_for_pid_exit(resumed_owner_pid, Duration::from_secs(5)),
        "reattach stop should leave no live hidden owner-helper"
    );

    let repeated_stop_output =
        fixture.run(&["agent", "stop", "--session", "sess_resume_stop", "--json"]);
    assert_eq!(
        repeated_stop_output.status.code(),
        Some(2),
        "repeated stop must no longer see a routable active parent after terminal convergence: {repeated_stop_output:?}"
    );
    assert!(
        stderr_text(&repeated_stop_output).contains("missing_active_parent"),
        "repeated stop must fail closed as non-active after terminal convergence: {repeated_stop_output:?}"
    );
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_turn_resumes_parked_host_session_and_preserves_exact_session_selector_contracts() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(&fixture, "codex", "sess_turn_parked", "ash_parked", ts);
    write_runtime_participant(
        &fixture,
        "ash_parked",
        "codex",
        "sess_turn_parked",
        "running",
        false,
        Some("uaa-detached-turn"),
        None,
        ts,
    );

    let turn_output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "sess_turn_parked",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "resume parked host turn",
        "--json",
    ]);
    assert!(
        turn_output.status.success(),
        "public turn should resume a parked authoritative session: {turn_output:?}"
    );
    let turn_records = parse_ndjson_output(&turn_output);
    let turn_accepted = find_ndjson_record(&turn_records, "accepted");
    let turn_json = find_ndjson_record(&turn_records, "completed");
    assert_eq!(
        turn_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "parked host turn must still emit acceptance before terminal completion: {turn_records:?}"
    );
    assert_eq!(
        turn_accepted.get("scope").and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        turn_json.get("action").and_then(Value::as_str),
        Some("turn")
    );
    assert_eq!(
        turn_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some("sess_turn_parked")
    );
    assert_eq!(
        turn_json.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(
        turn_json.get("session_posture").and_then(Value::as_str),
        Some("active")
    );
    assert_eq!(
        turn_json.get("state").and_then(Value::as_str),
        Some("active")
    );
    assert!(
        turn_json.get("source_orchestration_session_id").is_none(),
        "parked host turn must stay inside the selected orchestration session: {turn_json}"
    );
    assert_empty_warnings(turn_json);

    let resumed_participant_id = turn_json["participant_id"]
        .as_str()
        .expect("resumed participant id")
        .to_string();
    let resumed_participant = fixture.load_participant("sess_turn_parked", &resumed_participant_id);
    assert_eq!(
        resumed_participant
            .get("resumed_from_participant_id")
            .and_then(Value::as_str),
        Some("ash_parked")
    );
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_turn_uses_persisted_attach_continuity_selector_when_recovering_detached_host_turns() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        "sess_turn_contract_args",
        "ash_turn_contract_args",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_turn_contract_args",
        "codex",
        "sess_turn_contract_args",
        "running",
        false,
        Some("uaa-ambient-turn"),
        None,
        ts,
    );

    let output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "sess_turn_contract_args",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "resume detached host turn via persisted contract",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "detached host turn should recover through the persisted attach contract: {output:?}"
    );

    let args = fixture.read_fake_codex_args(1);
    assert!(
        args.iter().any(|arg| arg == "resume"),
        "detached host turn recovery must use a resume-backed invocation: {args:?}"
    );
    assert!(
        args.iter().any(|arg| arg == "uaa-sess_turn_contract_args"),
        "detached host turn recovery must use the persisted continuity selector: {args:?}"
    );
    assert!(
        !args.iter().any(|arg| arg == "uaa-ambient-turn"),
        "detached host turn recovery must not derive continuity from the detached participant snapshot: {args:?}"
    );
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_turn_semantically_uses_persisted_attach_continuity_when_recovering_detached_host_turns() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_resume_requires_expected_handle,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        "sess_turn_contract_semantic",
        "ash_turn_contract_semantic",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_turn_contract_semantic",
        "codex",
        "sess_turn_contract_semantic",
        "running",
        false,
        Some("uaa-ambient-turn"),
        None,
        ts,
    );

    let output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "sess_turn_contract_semantic",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "tell me what my last message said",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "detached host turn should recover through the persisted continuity handle: {output:?}"
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("just reply OK!"),
        "detached host turn must answer from the persisted session-local continuity, not broader context: {stdout}"
    );
    assert!(
        !stdout.contains("OUTER_CONTEXT"),
        "detached host turn must not answer from broader ambient context: {stdout}"
    );
}

#[test]
#[serial]
#[cfg(not(target_os = "linux"))]
fn public_same_session_parked_status_turn_reattach_and_stop_stay_on_one_orchestration_session_id() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_turn_requires_helper_cancel_after_prompt,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    let orchestration_session_id = "sess_turn_reattach_stop";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        orchestration_session_id,
        "ash_turn_source",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_turn_source",
        "codex",
        orchestration_session_id,
        "running",
        false,
        Some("uaa-turn-reattach-1"),
        None,
        ts,
    );

    let turn_output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        orchestration_session_id,
        "--backend",
        "cli:codex-host",
        "--prompt",
        "resume parked host turn and exit",
        "--json",
    ]);
    assert!(
        turn_output.status.success(),
        "parked turn should succeed before reattach on the same durable session: {turn_output:?}"
    );
    let turn_records = parse_ndjson_output(&turn_output);
    let turn_accepted = find_ndjson_record(&turn_records, "accepted");
    let turn_json = find_ndjson_record(&turn_records, "completed");
    assert_eq!(
        turn_records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "parked same-session turn must stream acceptance before completion: {turn_records:?}"
    );
    assert_eq!(
        turn_records
            .iter()
            .filter(|record| {
                matches!(
                    record.get("kind").and_then(Value::as_str),
                    Some("completed" | "failed")
                )
            })
            .count(),
        1,
        "same-session public turn must emit exactly one terminal envelope after accepted: {turn_records:?}"
    );
    assert_eq!(
        turn_accepted.get("scope").and_then(Value::as_str),
        Some("host")
    );
    assert_eq!(
        turn_json.get("action").and_then(Value::as_str),
        Some("turn")
    );
    assert_eq!(
        turn_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id)
    );
    assert_eq!(
        turn_json.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-host")
    );
    assert_eq!(
        turn_json.get("session_posture").and_then(Value::as_str),
        Some("active")
    );
    assert_eq!(
        turn_json.get("state").and_then(Value::as_str),
        Some("active")
    );
    assert!(
        turn_json.get("source_orchestration_session_id").is_none(),
        "turn must remain on the selected orchestration session id: {turn_json}"
    );
    assert_empty_warnings(turn_json);

    let turned_participant_id = turn_json["participant_id"]
        .as_str()
        .expect("turned participant id")
        .to_string();
    let turned_participant =
        fixture.load_participant(orchestration_session_id, &turned_participant_id);
    assert_eq!(
        turned_participant
            .get("resumed_from_participant_id")
            .and_then(Value::as_str),
        Some("ash_turn_source")
    );

    let reparked_session = wait_for_session_posture(
        &fixture,
        orchestration_session_id,
        "parked_resumable",
        Duration::from_secs(5),
    );
    assert_eq!(
        reparked_session
            .get("active_session_handle_id")
            .and_then(Value::as_str),
        Some(turned_participant_id.as_str())
    );
    assert!(reparked_session
        .get("attached_participant_id")
        .is_none_or(Value::is_null));
    assert_eq!(
        reparked_session
            .get("pending_inbox_count")
            .and_then(Value::as_u64),
        Some(0)
    );
    let reparked_status_output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        reparked_status_output.status.success(),
        "status should reflect detached durable truth immediately after same-session turn repark: {reparked_status_output:?}"
    );
    let reparked_status_json = parse_json_output(&reparked_status_output);
    let reparked_status_row = find_status_session_by_orchestration_session_id(
        status_sessions(&reparked_status_json),
        orchestration_session_id,
    );
    assert_eq!(
        reparked_status_row.get("posture").and_then(Value::as_str),
        Some("parked_resumable")
    );
    assert!(
        reparked_status_row
            .get("attached_participant_id")
            .is_some_and(Value::is_null),
        "status must report the detached parked participant as explicit null after turn: {reparked_status_row}"
    );
    assert_eq!(
        reparked_status_row
            .get("pending_inbox_count")
            .and_then(Value::as_u64),
        Some(0)
    );

    let reattach_output = fixture.run(&[
        "agent",
        "reattach",
        "--session",
        orchestration_session_id,
        "--json",
    ]);
    assert!(
        reattach_output.status.success(),
        "reattach should recover the same durable session after the follow-up turn exits: {reattach_output:?}"
    );
    let reattach_json = parse_json_output(&reattach_output);
    let reattached_participant_id = reattach_json["participant_id"]
        .as_str()
        .expect("reattach participant id")
        .to_string();
    let resumed_owner_pid = wait_for_successor_owner_pid(
        &fixture,
        orchestration_session_id,
        &turned_participant_id,
        Duration::from_secs(5),
    );
    let reattached_session = wait_for_session_posture(
        &fixture,
        orchestration_session_id,
        "active_attached",
        Duration::from_secs(5),
    );
    assert_eq!(
        reattached_session
            .get("attached_participant_id")
            .and_then(Value::as_str),
        Some(reattached_participant_id.as_str())
    );
    assert!(pid_is_alive(resumed_owner_pid));
    assert!(
        wait_for_path(
            &stop_transport_path(
                &fixture,
                orchestration_session_id,
                &reattached_participant_id,
            ),
            Duration::from_secs(5),
        ),
        "reattach must restore the private stop transport before the same-session stop"
    );

    let stop_output = fixture.run(&[
        "agent",
        "stop",
        "--session",
        orchestration_session_id,
        "--json",
    ]);
    assert!(
        stop_output.status.success(),
        "stop should close the same orchestration session after parked turn plus reattach: {stop_output:?}"
    );
    let stop_json = parse_json_output(&stop_output);
    assert_eq!(
        stop_json.get("action").and_then(Value::as_str),
        Some("stop")
    );
    assert_eq!(
        stop_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id)
    );
    assert_eq!(
        stop_json.get("state").and_then(Value::as_str),
        Some("stopped")
    );

    let stopped_session = fixture.load_orchestration_session(orchestration_session_id);
    assert_eq!(
        stopped_session.get("state").and_then(Value::as_str),
        Some("stopped")
    );
    assert_eq!(
        stopped_session.get("posture").and_then(Value::as_str),
        Some("terminal")
    );
    assert!(
        wait_for_pid_exit(resumed_owner_pid, Duration::from_secs(5)),
        "same-session stop should leave no live reattached owner helper"
    );
}

#[test]
#[serial]
fn public_start_split_bootstrap_retry_timeout_emits_single_terminal_failure() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_clean_bootstrap_then_prompt_resume,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from clean bootstrap",
        "--json",
    ]);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            start_output.status.code(),
            Some(2),
            "registered but unsettled split bootstrap Start must fail closed: {start_output:?}"
        );
        assert_eq!(
            stderr_text(&start_output),
            "owner_unreachable: durable Start remains in progress; the real prompt was not replayed\n",
            "incomplete split bootstrap must retain the exact no-replay failure: {start_output:?}"
        );
        let records = parse_ndjson_output(&start_output);
        assert_eq!(
            records
                .first()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("accepted"),
            "incomplete split bootstrap must preserve accepted before failure: {records:?}"
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| record.get("kind").and_then(Value::as_str) == Some("accepted"))
                .count(),
            1,
            "split bootstrap must emit exactly one accepted envelope: {records:?}"
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| matches!(
                    record.get("kind").and_then(Value::as_str),
                    Some("completed" | "failed")
                ))
                .count(),
            1,
            "split bootstrap must emit exactly one terminal envelope: {records:?}"
        );
        assert!(
            records.iter().all(|record| !matches!(
                record.get("kind").and_then(Value::as_str),
                Some("completed" | "summary")
            )),
            "unsettled Start must not report successful completion: {records:?}"
        );
        let accepted = find_ndjson_record(&records, "accepted");
        assert_eq!(
            accepted.get("action").and_then(Value::as_str),
            Some("start"),
            "{accepted}"
        );
        assert_eq!(
            accepted.get("backend_id").and_then(Value::as_str),
            Some("cli:codex-host"),
            "{accepted}"
        );
        assert_eq!(
            accepted.get("scope").and_then(Value::as_str),
            Some("host"),
            "{accepted}"
        );
        let failed = find_ndjson_record(&records, "failed");
        assert_eq!(
            failed.get("terminal").and_then(Value::as_bool),
            Some(true),
            "{failed}"
        );
        assert_eq!(
            failed.get("stage").and_then(Value::as_str),
            Some("runtime"),
            "{failed}"
        );
        assert_eq!(
            failed.get("error_code").and_then(Value::as_str),
            Some("owner_unreachable"),
            "{failed}"
        );
        assert_eq!(
            failed.get("message").and_then(Value::as_str),
            Some("startup prompt stream ended before terminal completion"),
            "{failed}"
        );
        let session_id = accepted
            .get("orchestration_session_id")
            .and_then(Value::as_str)
            .expect("accepted session id");
        let participant_id = accepted
            .get("participant_id")
            .and_then(Value::as_str)
            .expect("accepted participant id");
        let root = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        assert_eq!(
            root.get("schema_version").and_then(Value::as_u64),
            Some(3),
            "{root}"
        );
        let transactions = root
            .get("start_transaction_map")
            .and_then(Value::as_object)
            .expect("durable Start transactions");
        assert_eq!(
            transactions.len(),
            1,
            "split bootstrap must have one durable Start transaction: {root}"
        );
        let transaction = transactions
            .values()
            .next()
            .expect("sole Start transaction");
        assert_eq!(
            transaction
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(session_id),
            "{transaction}"
        );
        assert_eq!(
            transaction
                .get("authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id),
            "{transaction}"
        );
        assert_eq!(
            transaction.get("public_backend_id"),
            accepted.get("backend_id"),
            "{transaction}"
        );
        assert_eq!(
            transaction.get("public_scope"),
            accepted.get("scope"),
            "{transaction}"
        );
        assert_eq!(
            transaction.pointer("/state/kind").and_then(Value::as_str),
            Some("ContinuationRegistered"),
            "incomplete split bootstrap must stop after registration: {transaction}"
        );
        let authority = fixture.load_hsa_authority(session_id);
        assert_eq!(
            authority
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(session_id),
            "{authority}"
        );
        assert_eq!(
            authority
                .get("active_authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id),
            "{authority}"
        );
        // EOF cannot settle the real inaugural turn or establish successful resumability.
        assert_eq!(authority.pointer("/lifecycle_posture/kind").and_then(Value::as_str), Some("ActiveAttached"), "registration must preserve authority until exact settlement: {authority}; transaction: {transaction}");
        let handles = authority
            .get("internal_resume_handle_refs")
            .and_then(Value::as_array)
            .expect("HSA continuation refs");
        assert_eq!(
            handles.len(),
            1,
            "unsettled split bootstrap must retain exactly its registered handle: {authority}"
        );
        assert_eq!(transaction.pointer("/state/value/registration_ref"), handles.first(), "registration must reference the exact HSA handle: {transaction}; authority: {authority}");
        assert_eq!(
            authority.get("authority_revision"),
            transaction.pointer("/state/value/authority_revision_after"),
            "registration revision must join HSA: {transaction}; authority: {authority}"
        );
        let registered = fixture.load_hsa_object(&handles[0]);
        assert_eq!(
            registered.pointer("/state/kind").and_then(Value::as_str),
            Some("Registered"),
            "{registered}"
        );
        assert_eq!(
            registered
                .get("internal_uaa_session_id")
                .and_then(Value::as_str),
            Some("thread-test"),
            "{registered}"
        );
        assert_eq!(
            registered.get("participant_id").and_then(Value::as_str),
            Some(participant_id),
            "{registered}"
        );
        for field in [
            "authority_store_id",
            "orchestration_session_id",
            "backend_id",
            "protocol",
            "start_intent_id",
            "start_application_result_ref",
            "start_run_id",
        ] {
            assert!(
                transaction.get(field).is_some(),
                "Start transaction must bind {field}: {transaction}"
            );
            assert_eq!(registered.get(field), transaction.get(field), "registered continuation must join exact Start {field}: {registered}; transaction: {transaction}");
        }
        assert_eq!(
            registered.get("authority_revision_after"),
            authority.get("authority_revision"),
            "registered object revision must match HSA: {registered}; authority: {authority}"
        );
        assert!(
            !canonical_orchestration_session_path(&fixture.substrate_home, session_id).exists(),
            "incomplete HSA Start must not create a legacy successful/resumable snapshot"
        );
        assert_eq!(
            fs::read_to_string(fixture.fake_codex.with_extension("count"))
                .expect("split bootstrap invocation count"),
            "1",
            "incomplete real Start must not launch a hidden bootstrap or provider retry"
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(
            start_output.status.code(),
            Some(1),
            "split bootstrap start must surface the accepted-then-terminal failure contract when readiness reconciliation times out: {start_output:?}"
        );
        let records = parse_ndjson_output(&start_output);
        assert_eq!(
            records
                .first()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("accepted"),
            "split bootstrap retry timeout must preserve the accepted envelope before terminal failure: {records:?}"
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| {
                    matches!(
                        record.get("kind").and_then(Value::as_str),
                        Some("completed" | "failed")
                    )
                })
                .count(),
            1,
            "split bootstrap retry timeout must emit exactly one terminal envelope after accepted: {records:?}"
        );
        let failed = find_ndjson_record(&records, "failed");
        assert_eq!(failed.get("terminal").and_then(Value::as_bool), Some(true));
        assert_eq!(failed.get("stage").and_then(Value::as_str), Some("runtime"));
        assert!(
            failed
                .get("error_code")
                .and_then(Value::as_str)
                .is_some_and(|code| code == "owner_unreachable"),
            "split bootstrap retry timeout must keep the startup-stream owner_unreachable classifier: {failed}"
        );
        assert!(
            failed
                .get("message")
                .and_then(Value::as_str)
                .is_some_and(|message| {
                    message.contains("startup prompt stream ended before terminal completion")
                }),
            "split bootstrap retry timeout must explain the terminalized startup prompt stream failure: {failed}"
        );
        assert!(
            records
                .iter()
                .all(|record| record.get("kind").and_then(Value::as_str) != Some("completed")),
            "split bootstrap retry timeout must not also emit completed: {records:?}"
        );
        let orchestration_session_id = records
            .iter()
            .find_map(|record| {
                record
                    .get("orchestration_session_id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .expect("split bootstrap accepted session id");
        let reconciled_session = wait_for_session_posture(
            &fixture,
            &orchestration_session_id,
            "parked_resumable",
            Duration::from_secs(5),
        );
        assert_eq!(
            reconciled_session.get("state").and_then(Value::as_str),
            Some("active"),
            "readiness timeout must reconcile the failed start onto detached live session truth"
        );
        assert_ne!(
            reconciled_session.get("posture").and_then(Value::as_str),
            Some("active_attached"),
            "failed start must not leave behind stale active_attached posture"
        );
        assert_eq!(
            reconciled_session
                .pointer("/startup_prompt/state")
                .and_then(Value::as_str),
            Some("failed"),
            "readiness-timeout fallback failure must terminalize startup prompt tracking"
        );
        assert_eq!(
            reconciled_session
                .pointer("/startup_prompt/participant_id")
                .and_then(Value::as_str),
            reconciled_session
                .get("active_session_handle_id")
                .and_then(Value::as_str),
            "terminalized startup prompt must remain pinned to the failed authoritative participant"
        );
        assert!(
            reconciled_session
                .get("attached_participant_id")
                .is_none_or(Value::is_null),
            "readiness-timeout reconciliation must clear attached ownership once the helper detaches: {reconciled_session}"
        );
        let stderr = stderr_text(&start_output);
        assert!(
            stderr.contains("startup prompt stream ended before terminal completion"),
            "split bootstrap retry timeout stderr should match the terminal failed envelope message: {start_output:?}"
        );
    }
}

#[test]
#[serial]
fn public_start_fails_closed_when_bootstrap_detaches_before_startup_stabilizes() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_exit_after_bootstrap_frames,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from unstable bootstrap",
        "--json",
    ]);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            start_output.status.code(),
            Some(2),
            "registered but unsettled Start must fail closed: {start_output:?}"
        );
        assert_eq!(
            stderr_text(&start_output),
            "owner_unreachable: durable Start remains in progress; the real prompt was not replayed\n"
        );
        let records = parse_ndjson_output(&start_output);
        assert_eq!(
            records
                .first()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("accepted")
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| record.get("kind").and_then(Value::as_str) == Some("accepted"))
                .count(),
            1
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| matches!(
                    record.get("kind").and_then(Value::as_str),
                    Some("completed" | "failed")
                ))
                .count(),
            1
        );
        assert!(
            records.iter().all(|record| !matches!(
                record.get("kind").and_then(Value::as_str),
                Some("completed" | "summary")
            )),
            "unsettled Start must not report successful completion: {records:?}"
        );
        let accepted = find_ndjson_record(&records, "accepted");
        assert_eq!(
            accepted.get("action").and_then(Value::as_str),
            Some("start")
        );
        assert_eq!(
            accepted.get("backend_id").and_then(Value::as_str),
            Some("cli:codex-host")
        );
        assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("host"));
        let failed = find_ndjson_record(&records, "failed");
        assert_eq!(failed.get("terminal").and_then(Value::as_bool), Some(true));
        assert_eq!(failed.get("stage").and_then(Value::as_str), Some("runtime"));
        assert_eq!(
            failed.get("error_code").and_then(Value::as_str),
            Some("owner_unreachable")
        );
        assert_eq!(
            failed.get("message").and_then(Value::as_str),
            Some("startup prompt stream ended before terminal completion")
        );

        let session_id = accepted
            .get("orchestration_session_id")
            .and_then(Value::as_str)
            .expect("accepted session id");
        let participant_id = accepted
            .get("participant_id")
            .and_then(Value::as_str)
            .expect("accepted participant id");
        let root = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        assert_eq!(root.get("schema_version").and_then(Value::as_u64), Some(3));
        let transactions = root
            .get("start_transaction_map")
            .and_then(Value::as_object)
            .expect("durable Start transactions");
        assert_eq!(transactions.len(), 1);
        let transaction = transactions
            .values()
            .next()
            .expect("sole Start transaction");
        assert_eq!(
            transaction
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(session_id)
        );
        assert_eq!(
            transaction
                .get("authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id)
        );
        assert_eq!(
            transaction.get("public_backend_id"),
            accepted.get("backend_id")
        );
        assert_eq!(transaction.get("public_scope"), accepted.get("scope"));
        assert_eq!(
            transaction.pointer("/state/kind").and_then(Value::as_str),
            Some("ContinuationRegistered")
        );
        let authority = fixture.load_hsa_authority(session_id);
        assert_eq!(
            authority
                .get("orchestration_session_id")
                .and_then(Value::as_str),
            Some(session_id)
        );
        assert_eq!(
            authority
                .get("active_authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id)
        );
        // Registration preserves authority; EOF cannot settle Start or prove clean detachment.
        assert_eq!(
            authority
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ActiveAttached")
        );
        let handles = authority
            .get("internal_resume_handle_refs")
            .and_then(Value::as_array)
            .expect("HSA continuation refs");
        assert_eq!(
            handles.len(),
            1,
            "unsettled Start must retain only its registered continuation"
        );
        assert_eq!(
            transaction.pointer("/state/value/registration_ref"),
            handles.first()
        );
        assert_eq!(
            authority.get("authority_revision"),
            transaction.pointer("/state/value/authority_revision_after")
        );
        let registered = fixture.load_hsa_object(&handles[0]);
        assert_eq!(
            registered.pointer("/state/kind").and_then(Value::as_str),
            Some("Registered")
        );
        assert_eq!(
            registered
                .get("internal_uaa_session_id")
                .and_then(Value::as_str),
            Some("thread-test")
        );
        assert_eq!(
            registered.get("participant_id").and_then(Value::as_str),
            Some(participant_id)
        );
        for field in [
            "authority_store_id",
            "orchestration_session_id",
            "backend_id",
            "protocol",
            "start_intent_id",
            "start_application_result_ref",
            "start_run_id",
        ] {
            assert_eq!(
                registered.get(field),
                transaction.get(field),
                "registered continuation must join the exact Start {field}"
            );
        }
        assert_eq!(
            registered.get("authority_revision_after"),
            authority.get("authority_revision")
        );
        assert!(
            !canonical_orchestration_session_path(&fixture.substrate_home, session_id).exists(),
            "HSA-managed Start must not create legacy StateStore authority"
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(
            start_output.status.code(),
            Some(1),
            "bootstrap-only startup must fail closed instead of surfacing a resumable session: {start_output:?}"
        );
        let records = parse_ndjson_output(&start_output);
        assert_eq!(
            records
                .first()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("accepted"),
            "bootstrap-only startup must still surface the accepted envelope before terminal failure: {records:?}"
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| {
                    matches!(
                        record.get("kind").and_then(Value::as_str),
                        Some("completed" | "failed")
                    )
                })
                .count(),
            1,
            "bootstrap-only startup must emit exactly one terminal envelope: {records:?}"
        );
        assert!(
            records
                .iter()
                .all(|record| record.get("kind").and_then(Value::as_str) != Some("completed")),
            "bootstrap-only startup must not emit a completed envelope: {records:?}"
        );
        let failed = find_ndjson_record(&records, "failed");
        assert_eq!(failed.get("terminal").and_then(Value::as_bool), Some(true));
        assert_eq!(failed.get("stage").and_then(Value::as_str), Some("runtime"));
        assert!(
            failed
                .get("message")
                .and_then(Value::as_str)
                .is_some_and(|message| {
                    message.contains("failed to establish attached control ownership")
                        || message.contains("ended before ownership could be established")
                        || message
                            .contains("startup prompt stream ended before terminal completion")
                }),
            "bootstrap-only startup failure must explain the unstable ownership boundary: {failed}"
        );

        let orchestration_session_id = records
            .iter()
            .find_map(|record| {
                record
                    .get("orchestration_session_id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .expect("bootstrap-only accepted session id");
        let persisted_session = fixture.load_orchestration_session(&orchestration_session_id);
        assert_eq!(
            persisted_session.get("state").and_then(Value::as_str),
            Some("active")
        );
        assert_eq!(
            persisted_session.get("posture").and_then(Value::as_str),
            Some("parked_resumable")
        );
        assert_eq!(
            persisted_session
                .pointer("/startup_prompt/state")
                .and_then(Value::as_str),
            Some("failed")
        );
        assert!(
            persisted_session
                .get("attached_participant_id")
                .is_none_or(Value::is_null),
            "failed bootstrap must not leave stale attached ownership behind: {persisted_session}"
        );

        let stderr = stderr_text(&start_output);
        assert!(
            stderr.contains("failed to establish attached control ownership")
                || stderr.contains("ended before ownership could be established")
                || stderr.contains("startup prompt stream ended before terminal completion"),
            "bootstrap-only startup stderr should explain the unstable ownership boundary: {start_output:?}"
        );
    }
}

#[cfg(target_os = "linux")]
fn write_case8_fake_with_exit_observer(dir: &Path) -> PathBuf {
    let path = write_fake_codex_script_exit_after_startup_prompt(dir);
    let script = fs::read_to_string(&path).expect("read original case8 fake");
    let terminal = "  printf '{\"type\":\"turn.completed\",\"thread_id\":\"thread-test\",\"turn_id\":\"turn-1\"}\\r\\n'\n";
    assert_eq!(script.matches(terminal).count(), 1);
    let observe = "  printf '%s %s\\n' \"$$\" \"$PPID\" > \"$SCRIPT_DIR/case8-owner-ready\"\n  IFS= read -r _ < \"$SCRIPT_DIR/case8-owner-release\"\n";
    fs::write(
        &path,
        script.replacen(terminal, &format!("{observe}{terminal}"), 1),
    )
    .expect("write case8 observer handshake");
    path
}

// Observe the same actor-owned CLI path around Start; this does not make exec atomic.
#[cfg(target_os = "linux")]
fn case8_capture_cli_image(stage: &str) -> Value {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;

    let path = fs::canonicalize(binary_path()).expect("resolve own per-run CLI image");
    let mut file = fs::File::open(&path).expect("open own per-run CLI image");
    let before = file.metadata().expect("inspect open CLI image");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .expect("hash own per-run CLI image");
    let after = file.metadata().expect("reinspect open CLI image");
    let named = fs::metadata(&path).expect("inspect named CLI image");
    assert!(before.is_file());
    assert_eq!(
        (before.dev(), before.ino(), before.len()),
        (after.dev(), after.ino(), after.len())
    );
    assert_eq!(
        (before.dev(), before.ino(), before.len()),
        (named.dev(), named.ino(), named.len())
    );
    let image = json!({"path": path, "device": before.dev(), "inode": before.ino(), "uid": before.uid(), "length": before.len(), "sha256": format!("{:x}", Sha256::digest(&bytes))});
    println!("CASE8_CLI_IMAGE {stage} {image}");
    image
}

#[cfg(target_os = "linux")]
fn case8_start_with_observed_owner_exit(fixture: &AgentControlFixture) -> Output {
    use std::io::Read as _;
    use std::os::fd::{AsFd as _, AsRawFd as _, FromRawFd as _, OwnedFd};

    ensure_substrate_built();
    let dir = fixture.fake_codex.parent().expect("fake directory");
    let ready_path = dir.join("case8-owner-ready");
    let release_path = dir.join("case8-owner-release");
    for path in [&ready_path, &release_path] {
        nix::unistd::mkfifo(
            path,
            nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
        )
        .expect("create case8 observer FIFO");
    }
    let mut ready = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(ready_path)
        .expect("open ready FIFO");
    let mut release = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(release_path)
        .expect("open release FIFO");
    let image_before = case8_capture_cli_image("before");
    let child = std::process::Command::new(binary_path())
        .env("TMPDIR", support::common::shared_tmpdir())
        .env_remove("SHIM_ORIGINAL_PATH")
        .env_remove("SUBSTRATE_WORLD")
        .env_remove("SUBSTRATE_WORLD_ENABLED")
        .env_remove("SUBSTRATE_WORLD_ID")
        .env("SUBSTRATE_OVERRIDE_WORLD", "disabled")
        .env("HOME", &fixture.home)
        .env("USERPROFILE", &fixture.home)
        .env("SUBSTRATE_HOME", &fixture.substrate_home)
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            &fixture.fake_world_deps_bin,
        )
        .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
        .env("SHIM_TRACE_LOG", fixture.trace_path())
        .arg("--install-prefix")
        .arg(&fixture.substrate_home)
        .current_dir(&fixture.workspace_root)
        .args([
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "hello from parked start",
            "--json",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn original case8 Start");
    let mut ready_poll = [nix::poll::PollFd::new(
        ready.as_fd(),
        nix::poll::PollFlags::POLLIN,
    )];
    assert_eq!(
        nix::poll::poll(&mut ready_poll, 30_000_u16).expect("wait for exact fake handshake"),
        1
    );
    let mut bytes = [0_u8; 32];
    let n = ready.read(&mut bytes).expect("read helper parent PID");
    let handshake = std::str::from_utf8(&bytes[..n]).expect("PID bytes");
    let pids: Vec<i32> = handshake
        .split_whitespace()
        .map(|s| s.parse().expect("PID"))
        .collect();
    assert_eq!(pids.len(), 2, "fake and helper PIDs required");
    let (fake_pid, pid) = (pids[0], pids[1]);
    // Pin the handshake's helper before reading any identity attributes.
    let descriptor = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    assert!(
        descriptor >= 0,
        "pidfd_open failed: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: a successful pidfd_open returns a new owned descriptor.
    let pidfd = unsafe { OwnedFd::from_raw_fd(descriptor as i32) };
    let mut live_poll = [nix::poll::PollFd::new(
        pidfd.as_fd(),
        nix::poll::PollFlags::POLLIN,
    )];
    assert_eq!(
        nix::poll::poll(&mut live_poll, 0_u8).expect("check live helper"),
        0
    );
    let fake_stat =
        fs::read_to_string(format!("/proc/{fake_pid}/stat")).expect("read live fake stat");
    let fake_tail = fake_stat.rsplit_once(')').expect("fake stat comm").1;
    let fake_parent: i32 = fake_tail
        .split_whitespace()
        .nth(1)
        .expect("fake parent")
        .parse()
        .expect("parent PID");
    let fake_cmd = fs::read(format!("/proc/{fake_pid}/cmdline")).expect("read live fake command");
    let fake_path = fixture.fake_codex.to_str().expect("fake path UTF-8");
    assert!(
        case8_matches_fake_identity(fake_parent, pid, &fake_cmd, fake_path.as_bytes()),
        "the live exact fake must remain the pinned helper's child"
    );
    assert!(
        !case8_matches_fake_identity(fake_parent, pid + 1, &fake_cmd, fake_path.as_bytes()),
        "wrong helper identity must be rejected"
    );
    assert!(
        !case8_matches_fake_identity(fake_parent, pid, &fake_cmd, b"/not-the-fixture/fake"),
        "wrong fake identity must be rejected"
    );
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let cmdline = fs::read(proc_dir.join("cmdline")).expect("read live helper command");
    assert!(cmdline
        .split(|byte| *byte == 0)
        .any(|arg| arg == b"__owner-helper"));
    assert_eq!(
        fs::read_link(proc_dir.join("exe")).expect("read live helper executable"),
        fs::canonicalize(binary_path()).expect("canonical CLI")
    );
    let environment = fs::read(proc_dir.join("environ")).expect("read live helper environment");
    let expected_home = format!("SUBSTRATE_HOME={}", fixture.substrate_home.display());
    assert!(environment
        .split(|byte| *byte == 0)
        .any(|entry| entry == expected_home.as_bytes()));
    let root = read_json_file(
        &fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json"),
    );
    let sessions = root["session_namespace_map"]
        .as_object()
        .expect("live fixture sessions");
    assert_eq!(
        sessions.len(),
        1,
        "the observed helper must have one exact fixture session"
    );
    let (observed_session, observed_record) = sessions.iter().next().expect("live fixture session");
    assert_eq!(observed_record["kind"].as_str(), Some("Authority"));
    let observed_participant = observed_record
        .pointer("/value/active_authoritative_participant_id")
        .and_then(Value::as_str)
        .expect("live fixture participant")
        .to_owned();
    let observed_session = observed_session.to_owned();
    assert_eq!(
        nix::poll::poll(&mut live_poll, 0_u8).expect("recheck live helper"),
        0
    );
    let fake_stat_after =
        fs::read_to_string(format!("/proc/{fake_pid}/stat")).expect("recheck live fake");
    let parent_after: i32 = fake_stat_after
        .rsplit_once(')')
        .expect("fake stat comm")
        .1
        .split_whitespace()
        .nth(1)
        .expect("fake parent")
        .parse()
        .expect("parent PID");
    assert_eq!(
        parent_after, pid,
        "fake must remain a child through identity validation"
    );
    writeln!(release, "release").expect("release original terminal frame");
    let output = child.wait_with_output().expect("wait for original Start");
    let mut exit_poll = [nix::poll::PollFd::new(
        pidfd.as_fd(),
        nix::poll::PollFlags::POLLIN,
    )];
    assert_eq!(
        nix::poll::poll(&mut exit_poll, 30_000_u16).expect("wait for owned helper exit"),
        1,
        "exact owner helper did not exit"
    );
    assert!(
        exit_poll[0]
            .revents()
            .is_some_and(|events| events.contains(nix::poll::PollFlags::POLLIN)),
        "pidfd must report the exact helper's exit"
    );
    let (wait_pid, wait_code, wait_status) =
        case8_wait_pidfd(pidfd.as_raw_fd()).expect("wait for adopted exact helper by pidfd");
    assert_eq!(wait_pid, pid, "waited helper must match pinned identity");
    assert!(
        case8_successful_exit(wait_code, wait_status),
        "helper closeout failed: code={wait_code} status={wait_status}"
    );
    let image_after = case8_capture_cli_image("after");
    assert_eq!(
        image_before, image_after,
        "actor-owned CLI image changed across Start and helper closeout"
    );
    assert!(
        output.status.success(),
        "observed case8 Start must succeed: {output:?}"
    );
    let records = parse_ndjson_output(&output);
    let completed = find_ndjson_record(&records, "completed");
    assert_eq!(
        completed["orchestration_session_id"].as_str(),
        Some(observed_session.as_str())
    );
    assert_eq!(
        completed["participant_id"].as_str(),
        Some(observed_participant.as_str())
    );
    eprintln!(
        "CASE8_OWNER_EXIT pid={pid} exact_fixture_home={} session={observed_session} participant={observed_participant} observed_with=pidfd wait_code={wait_code} wait_status={wait_status}",
        fixture.substrate_home.display(),
    );
    output
}

#[cfg(target_os = "linux")]
fn case8_matches_fake_identity(
    parent: i32,
    helper: i32,
    cmdline: &[u8],
    expected_fake: &[u8],
) -> bool {
    parent == helper && cmdline.split(|b| *b == 0).any(|arg| arg == expected_fake)
}

#[cfg(target_os = "linux")]
fn case8_wait_pidfd(fd: i32) -> std::io::Result<(i32, i32, i32)> {
    // SAFETY: waitid initializes siginfo for the exact pidfd and WEXITED event.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::waitid(libc::P_PIDFD, fd as libc::id_t, &mut info, libc::WEXITED) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a successful WEXITED wait initialized the child status fields.
    Ok((unsafe { info.si_pid() }, info.si_code, unsafe {
        info.si_status()
    }))
}

#[cfg(target_os = "linux")]
fn case8_successful_exit(code: i32, status: i32) -> bool {
    code == libc::CLD_EXITED && status == 0
}

#[cfg(target_os = "linux")]
#[test]
fn case8_wait_status_rejects_nonzero_and_reaped_child() {
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "exit 7"])
        .spawn()
        .expect("spawn owned child");
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id(), 0) };
    assert!(fd >= 0, "pidfd_open: {}", std::io::Error::last_os_error());
    // SAFETY: pidfd_open produced a fresh descriptor.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let (pid, code, status) = case8_wait_pidfd(fd.as_raw_fd()).expect("wait owned child");
    assert_eq!(pid, child.id() as i32);
    assert_eq!((code, status), (libc::CLD_EXITED, 7));
    assert!(!case8_successful_exit(code, status));
    assert!(!case8_successful_exit(libc::CLD_KILLED, 0));
    assert_eq!(
        case8_wait_pidfd(fd.as_raw_fd())
            .expect_err("reaped child must fail")
            .raw_os_error(),
        Some(libc::ECHILD)
    );
    assert_eq!(
        child
            .wait()
            .expect_err("reaped child handle must fail")
            .raw_os_error(),
        Some(libc::ECHILD)
    );
}

#[cfg(target_os = "linux")]
fn case8_owner_readback(fixture: &AgentControlFixture, session: &str, participant: &str) -> Value {
    case8_run_handoff(
        fixture,
        session,
        participant,
        "case8_exact_fixture_materialized_readback",
        "CASE8_OWNER_READBACK=",
        None,
    )
}

#[cfg(target_os = "linux")]
fn case8_run_handoff(
    fixture: &AgentControlFixture,
    session: &str,
    participant: &str,
    test_name: &str,
    marker: &str,
    operation: Option<&str>,
) -> Value {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    let build = std::process::Command::new("cargo")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "test",
            "-p",
            "shell",
            "--lib",
            "--no-run",
            "--locked",
            "--offline",
            "--message-format=json",
        ])
        .output()
        .expect("build same-crate readback test");
    assert!(build.status.success(), "readback build failed: {build:?}");
    let executable = String::from_utf8(build.stdout)
        .expect("cargo JSON output")
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|message| {
            (message["reason"] == "compiler-artifact"
                && message["target"]["kind"]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|kind| kind == "lib"))
                && message["profile"]["test"] == true)
                .then(|| message["executable"].as_str().map(str::to_owned))
                .flatten()
        })
        .expect("same-crate test executable");
    let binary_hash = format!(
        "{:x}",
        Sha256::digest(fs::read(&executable).expect("read test executable"))
    );
    let full_test_name = format!(
        "execution::agent_runtime::obligation_ledger::direct_host_inbox::tests::{test_name}"
    );
    let (mut sender, receiver) = UnixStream::pair().expect("create case8 handoff pair");
    let request = json!({"home": fixture.substrate_home, "session": session, "participant": participant, "operation": operation});
    let bytes = serde_json::to_vec(&request).expect("encode exact readback identity");
    assert!((1..=8192).contains(&bytes.len()));
    let header = (bytes.len() as u32).to_be_bytes();
    sender
        .write_all(&header[..1])
        .expect("send first frame fragment");
    let input: OwnedFd = receiver.into();
    let mut child = std::process::Command::new(&executable)
        .args([
            full_test_name.as_str(),
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .stdin(Stdio::from(input))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn exact readback test");
    let mut stdout = std::io::BufReader::new(child.stdout.take().expect("readback stdout"));
    let mut prefix = String::new();
    loop {
        let mut line = String::new();
        assert!(
            stdout
                .read_line(&mut line)
                .expect("read frame acknowledgement")
                > 0,
            "readback closed before frame acknowledgement"
        );
        let ready = line.contains("CASE8_FRAME_FIRST_BYTE");
        prefix.push_str(&line);
        if ready {
            break;
        }
    }
    sender
        .write_all(&header[1..])
        .expect("send remaining frame header");
    let midpoint = bytes.len() / 2;
    sender
        .write_all(&bytes[..midpoint])
        .expect("send first request fragment");
    sender
        .write_all(&bytes[midpoint..])
        .expect("send remaining request fragment");
    let mut rest = String::new();
    stdout
        .read_to_string(&mut rest)
        .expect("read completed handoff output");
    let output = child.wait_with_output().expect("wait for readback");
    drop(sender);
    assert!(output.status.success(), "owner readback failed: {output:?}");
    assert_eq!(
        binary_hash,
        format!(
            "{:x}",
            Sha256::digest(fs::read(&executable).expect("reread test executable"))
        )
    );
    let stdout = format!("{prefix}{rest}");
    let json = stdout
        .lines()
        .find_map(|line| line.split_once(marker).map(|(_, value)| value))
        .expect("exact owner readback marker");
    let result: Value = serde_json::from_str(json).expect("owner readback JSON");
    eprintln!(
        "CASE8_HANDOFF test={test_name} executable={} sha256={binary_hash} result={result}",
        fs::canonicalize(&executable)
            .expect("readback executable realpath")
            .display()
    );
    result
}

#[test]
#[serial]
fn public_start_persists_detached_session_when_hidden_owner_helper_exits() {
    #[cfg(target_os = "linux")]
    {
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "case8_isolated_start_closeout_witness",
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .expect("run isolated case8 witness");
        assert!(
            output.status.success(),
            "isolated witness failed: {output:?}"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            stdout.matches("CASE8_ISOLATED_WITNESS_COMPLETED").count(),
            1,
            "exact witness must complete once: {output:?}"
        );
        print!("{}", stdout);
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
    }
    #[cfg(not(target_os = "linux"))]
    case8_assert_original_start();
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "run only as an isolated exact libtest subprocess"]
fn case8_isolated_start_closeout_witness() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(
        args,
        [
            "case8_isolated_start_closeout_witness",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1"
        ]
    );
    // SAFETY: this isolated process owns its descendants; no primary libtest process is changed.
    assert_eq!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) },
        0,
        "set subreaper: {}",
        std::io::Error::last_os_error()
    );
    case8_assert_original_start();
    println!("CASE8_ISOLATED_WITNESS_COMPLETED");
}

fn case8_assert_original_start() {
    #[cfg(not(target_os = "linux"))]
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_exit_after_startup_prompt);
    #[cfg(target_os = "linux")]
    let fixture = AgentControlFixture::new_with_fake_codex(write_case8_fake_with_exit_observer);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    #[cfg(target_os = "linux")]
    let start_output = case8_start_with_observed_owner_exit(&fixture);
    #[cfg(not(target_os = "linux"))]
    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from parked start",
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "public start should succeed even if the helper exits immediately after the startup prompt: {start_output:?}"
    );
    let start_records = parse_ndjson_output(&start_output);
    let start_json = find_ndjson_record(&start_records, "completed");
    assert_empty_warnings(start_json);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(start_json["state"].as_str(), Some("active"));
        assert_eq!(
            start_json["session_posture"].as_str(),
            Some("detached_reattachable")
        );
    }

    let orchestration_session_id = start_json["orchestration_session_id"]
        .as_str()
        .expect("start session id")
        .to_string();
    let participant_id = start_json["participant_id"]
        .as_str()
        .expect("start participant id")
        .to_string();

    #[cfg(target_os = "linux")]
    {
        let read = case8_owner_readback(&fixture, &orchestration_session_id, &participant_id);
        assert_eq!(
            read["session"].as_str(),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(read["participant"].as_str(), Some(participant_id.as_str()));
        assert_eq!(
            read["materialized_pending_local_attention"].as_u64(),
            Some(0)
        );
        let authority = fixture.load_hsa_authority(&orchestration_session_id);
        assert_eq!(
            authority
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable")
        );
        assert_eq!(
            authority["active_authoritative_participant_id"].as_str(),
            Some(participant_id.as_str())
        );
        assert_eq!(
            authority["authority_revision"].as_u64(),
            read["authority_revision"].as_u64()
        );
        let handles = authority["internal_resume_handle_refs"]
            .as_array()
            .expect("resume handles");
        let handle_ref = handles.last().expect("settled handle");
        assert_eq!(
            handle_ref, &read["settlement_ref"],
            "the current handle must be the exact delivered Start settlement"
        );
        use sha2::{Digest as _, Sha256};
        let version = handle_ref["schema_version"]
            .as_u64()
            .expect("handle version");
        let id = handle_ref["ref_id"].as_str().expect("handle id");
        let bytes = fs::read(fixture.substrate_home.join(format!(
            "authority-v1/objects/resume-handle/v{version}/{id}.obj"
        )))
        .expect("read settled handle");
        assert_eq!(
            Some(format!("{:x}", Sha256::digest(&bytes)).as_str()),
            handle_ref
                .pointer("/commitment/value/digest_hex")
                .and_then(Value::as_str)
        );
        let handle = fixture.load_hsa_object(handle_ref);
        assert_eq!(
            handle.pointer("/state/kind").and_then(Value::as_str),
            Some("Settled")
        );
        assert_eq!(
            handle["orchestration_session_id"].as_str(),
            Some(orchestration_session_id.as_str())
        );
        assert_eq!(
            handle["participant_id"].as_str(),
            Some(participant_id.as_str())
        );
        assert_eq!(
            handle["internal_uaa_session_id"].as_str(),
            Some("thread-test")
        );
        assert!(
            !fixture.fake_codex_args_path(2).exists(),
            "Start must execute only once"
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        let persisted_session = fixture.load_orchestration_session(&orchestration_session_id);
        assert_eq!(
            persisted_session.get("state").and_then(Value::as_str),
            Some("active")
        );
        assert_eq!(
            persisted_session.get("posture").and_then(Value::as_str),
            Some("parked_resumable"),
            "stored session must already be detached-normalized before any later reattach"
        );
        assert_eq!(
            persisted_session
                .get("active_session_handle_id")
                .and_then(Value::as_str),
            Some(participant_id.as_str())
        );
        assert!(persisted_session
            .get("attached_participant_id")
            .is_none_or(Value::is_null));
        assert_eq!(
            persisted_session
                .get("pending_inbox_count")
                .and_then(Value::as_u64),
            Some(0)
        );
        assert_eq!(
            persisted_session
                .get("shell_owner_pid")
                .and_then(Value::as_u64),
            Some(0),
            "detached normalization must clear the dead helper pid from persisted session truth"
        );
        assert!(persisted_session
            .get("closed_at")
            .is_none_or(Value::is_null));

        let persisted_participant =
            fixture.load_participant(&orchestration_session_id, &participant_id);
        assert_eq!(
            persisted_participant
                .pointer("/internal/uaa_session_id")
                .and_then(Value::as_str),
            Some("thread-test"),
            "detached normalization must preserve the durable internal.uaa_session_id"
        );
        assert_eq!(
            persisted_participant
                .pointer("/internal/shell_owner_pid")
                .and_then(Value::as_u64),
            Some(0),
            "detached normalization must clear the dead helper pid from participant truth"
        );
        assert_eq!(
            persisted_participant
                .pointer("/internal/attached_client_present")
                .and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            persisted_participant
                .pointer("/internal/resume_eligible")
                .and_then(Value::as_bool),
            Some(true)
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn detached_pending_inbox_normalizes_to_awaiting_attention() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    // Reuse the existing unit-owned source publisher. It accepts identities,
    // creates its own home, and authenticates the real Start and successor.
    let build = std::process::Command::new("cargo")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "test",
            "-p",
            "shell",
            "--lib",
            "--no-run",
            "--locked",
            "--offline",
            "--message-format=json",
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "existing source publisher build: {build:?}"
    );
    println!(
        "CURRENT_DIRECT_HOST_INBOX_UNIT_BUILD {}",
        json!({"status":build.status.code(),"stderr":stderr_text(&build)})
    );
    let executable = String::from_utf8(build.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|message| {
            (message["reason"] == "compiler-artifact"
                && message["target"]["kind"]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|kind| kind == "lib"))
                && message["profile"]["test"] == true)
                .then(|| message["executable"].as_str().map(str::to_owned))
                .flatten()
        })
        .expect("existing same-crate test executable");
    use sha2::{Digest as _, Sha256};
    let executable_hash = format!("{:x}", Sha256::digest(fs::read(&executable).unwrap()));
    let mut fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    // Leave only the publisher-owned home eligible for bootstrap discovery.
    fs::rename(
        &fixture.substrate_home,
        fixture.substrate_home.with_file_name("unused"),
    )
    .expect("retire unused fixture home");
    let (mut sender, receiver) = UnixStream::pair().unwrap();
    let trigger = b"case8-owned-producer-v1";
    let header = (trigger.len() as u32).to_be_bytes();
    sender.write_all(&header[..1]).unwrap();
    let input: OwnedFd = receiver.into();
    let mut writer = std::process::Command::new(&executable)
        .args(["execution::agent_runtime::obligation_ledger::direct_host_inbox::tests::case8_owned_materialized_producer", "--exact", "--nocapture", "--test-threads=1"])
        .stdin(Stdio::from(input)).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().unwrap();
    let stdout = writer.stdout.take().unwrap();
    let stderr = writer.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let stdout_reader = thread::spawn(move || {
        let mut all = String::new();
        for line in std::io::BufReader::new(stdout).lines() {
            let line = line.unwrap();
            all.push_str(&line);
            all.push('\n');
            let _ = tx.send(line);
        }
        all
    });
    let stderr_reader = thread::spawn(move || {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::BufReader::new(stderr), &mut text).unwrap();
        text
    });
    let marker = |key: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let line = rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|error| panic!("owned publisher omitted {key}: {error}"));
            if let Some((_, value)) = line.split_once(key) {
                break value.to_string();
            }
        }
    };
    let mut session = None::<String>;
    let observation = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        marker("CASE8_FRAME_FIRST_BYTE");
        sender.write_all(&header[1..]).unwrap();
        sender.write_all(trigger).unwrap();
        let owned_home = PathBuf::from(marker("CASE8_OWN_HOME="));
        assert_eq!(fs::canonicalize(&owned_home).unwrap(), owned_home);
        assert_eq!(owned_home.file_name().unwrap(), "s");
        assert_eq!(
            owned_home.parent().unwrap().parent().unwrap(),
            Path::new(&std::env::var_os("XDG_RUNTIME_DIR").unwrap())
        );
        assert_eq!(fs::metadata(&owned_home).unwrap().uid(), unsafe {
            libc::geteuid()
        });
        fixture.substrate_home = owned_home;
        fs::create_dir_all(fixture.substrate_home.join("shims")).unwrap();
        fs::write(fixture.trace_path(), "").unwrap();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);
        admit_controlled_gateway_fixture(&fixture, true);
        let initial_prompt = "create genuine detached Host inbox source";
        let start = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            initial_prompt,
            "--json",
        ]);
        assert!(
            start.status.success(),
            "genuine publisher-home Start: {start:?}"
        );
        let records = parse_ndjson_output(&start);
        let completed = find_ndjson_record(&records, "completed");
        let id = completed["orchestration_session_id"]
            .as_str()
            .unwrap()
            .to_string();
        session = Some(id.clone());
        let original_participant = completed["participant_id"].as_str().unwrap().to_string();
        let parked = fixture.load_hsa_authority(&id);
        assert_eq!(parked["lifecycle_posture"]["kind"], "ParkedResumable");
        assert_eq!(
            parked["active_authoritative_participant_id"],
            original_participant
        );
        assert!(parked["world_binding"].is_null());
        let root_path = fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json");
        let before_arrival = fs::read(&root_path).unwrap();
        writeln!(
            sender,
            "{}",
            json!({"session":id,"participant":original_participant})
        )
        .unwrap();
        let receipt: Value = serde_json::from_str(&marker("CASE8_OWN_RECEIPT=")).unwrap();
        assert_eq!(
            fs::read(&root_path).unwrap(),
            before_arrival,
            "arrival cannot grant HSA posture authority"
        );
        let followup_prompt = "settle genuine pending local attention without replay";
        let turn = fixture.run(&[
            "agent",
            "turn",
            "--session",
            &id,
            "--backend",
            "cli:codex-host",
            "--prompt",
            followup_prompt,
            "--json",
        ]);
        println!(
            "CURRENT_DIRECT_HOST_INBOX_TURN {}",
            json!({"start":records,"receipt":receipt,"turn_status":turn.status.code(),"turn_stdout":String::from_utf8_lossy(&turn.stdout),"turn_stderr":stderr_text(&turn)})
        );
        assert!(turn.status.success(), "genuine attention Resume: {turn:?}");
        let turn_records = parse_ndjson_output(&turn);
        let turn_completed = find_ndjson_record(&turn_records, "completed");
        assert_eq!(turn_completed["orchestration_session_id"], id);
        assert_eq!(turn_completed["turn_outcome"], "success");
        let attention = fixture.load_hsa_authority(&id);
        assert_eq!(attention["lifecycle_posture"]["kind"], "AwaitingAttention");
        let participant = attention["active_authoritative_participant_id"]
            .as_str()
            .unwrap();
        assert_ne!(participant, original_participant);
        assert_eq!(turn_completed["participant_id"], participant);
        assert_eq!(
            attention["authoritative_participant_lineage"],
            json!([original_participant, participant])
        );
        assert!(!attention["internal_resume_handle_refs"]
            .as_array()
            .unwrap()
            .is_empty());
        let source_objects = attention["internal_resume_handle_refs"].as_array().unwrap().iter()
            .map(|reference| json!({"reference":reference,"object":fixture.load_hsa_object(reference)})).collect::<Vec<_>>();
        let before_reads = fs::read(&root_path).unwrap();
        let before_state = case8_fixture_bytes(&fixture);
        let provider_inputs = (1..=2)
            .map(|n| {
                (
                    fs::read(fixture.fake_codex_args_path(n)).unwrap(),
                    fs::read(fixture.fake_codex_stdin_path(n)).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        let start_input = fixture.read_fake_codex_stdin(1);
        let resume_input = fixture.read_fake_codex_stdin(2);
        assert_eq!(start_input.matches(initial_prompt).count(), 1);
        assert_eq!(resume_input.matches(followup_prompt).count(), 1);
        assert!(!start_input.contains(followup_prompt));
        assert!(!resume_input.contains(initial_prompt));
        let mut status_reads = Vec::new();
        for _ in 0..2 {
            let output = fixture.run(&["agent", "status", "--json"]);
            assert!(
                output.status.success(),
                "current attention status: {output:?}"
            );
            let status = parse_json_output(&output);
            println!("CURRENT_DIRECT_HOST_INBOX_STATUS {}", status);
            status_reads.push(status);
            assert_eq!(case8_fixture_bytes(&fixture), before_state);
        }

        let conflicting_root = fixture.substrate_home.join("obligation-ledger");
        fs::create_dir(&conflicting_root).unwrap();
        let conflicting_session = conflicting_root.join(&id);
        fs::create_dir(&conflicting_session).unwrap();
        let refused = fixture.run(&["agent", "status", "--json"]);
        fs::remove_dir(&conflicting_session).unwrap();
        fs::remove_dir(&conflicting_root).unwrap();
        assert!(
            !refused.status.success(),
            "mixed authority must be refused: {refused:?}"
        );
        assert!(
            refused.stdout.is_empty(),
            "mixed authority must not emit a status report"
        );
        assert_eq!(case8_fixture_bytes(&fixture), before_state);
        assert_eq!(
            fs::read(&root_path).unwrap(),
            before_reads,
            "status must not change HSA authority"
        );
        for (invocation, (args, stdin)) in (1..=2).zip(&provider_inputs) {
            assert_eq!(
                fs::read(fixture.fake_codex_args_path(invocation)).unwrap(),
                *args
            );
            assert_eq!(
                fs::read(fixture.fake_codex_stdin_path(invocation)).unwrap(),
                *stdin
            );
        }
        assert_eq!(
            fs::read_to_string(
                fixture
                    .fake_codex
                    .parent()
                    .unwrap()
                    .join("fake-codex.count")
            )
            .unwrap(),
            "2"
        );
        assert!(!fixture.fake_codex_args_path(3).exists());
        assert!(!canonical_orchestration_session_path(&fixture.substrate_home, &id).exists());
        let root: Value = serde_json::from_slice(&before_reads).unwrap();
        // The existing owner independently checks the materialized source and
        // exact settled current successor, then retires its own temporary home.
        writeln!(
            sender,
            "{}",
            json!({"session":id,"participant":participant})
        )
        .unwrap();
        let owner: Value = serde_json::from_str(&marker("CASE8_OWN_RESULT=")).unwrap();
        assert_eq!(owner["materialized_pending_local_attention"], 1);
        assert_eq!(owner["session"], id);
        assert_eq!(owner["participant"], participant);
        let proof = json!({"start":records,"parked":parked,"receipt":receipt,"turn":turn_records,"authority":attention,"root":root,"source_objects":source_objects,"status_reads":status_reads,"owner_materialized_result":owner,"provider_inputs":provider_inputs,"explicit_provider_input_count":2,"publisher_executable":executable,"publisher_sha256":executable_hash});
        println!("CURRENT_DIRECT_HOST_INBOX_ATTENTION {}", proof);
        proof
    }));
    if observation.is_err() {
        if let Some(id) = &session {
            let cleanup = fixture.run(&["agent", "stop", "--session", id, "--json"]);
            eprintln!("CURRENT_DIRECT_HOST_INBOX_FAILURE_STOP {cleanup:?}");
        }
    }
    drop(sender);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut forced = false;
    let status = loop {
        if let Some(status) = writer.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            forced = true;
            writer
                .kill()
                .expect("terminate only directly owned publisher fallback");
            break writer.wait().unwrap();
        }
        thread::sleep(Duration::from_millis(20));
    };
    let _ = writer.wait().unwrap();
    let stdout = stdout_reader.join().unwrap();
    let stderr = stderr_reader.join().unwrap();
    println!(
        "CURRENT_DIRECT_HOST_INBOX_OWNER_CLOSEOUT {}",
        json!({"status":status.code(),"forced_owned_child_cleanup":forced,"stdout":stdout,"stderr":stderr})
    );
    let proof = match observation {
        Ok(proof) => proof,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    assert!(
        status.success() && !forced,
        "owned source publisher normal closeout: {stdout}\n{stderr}"
    );
    assert!(
        !fixture.substrate_home.exists(),
        "publisher must retire its own home"
    );
    assert_eq!(
        executable_hash,
        format!("{:x}", Sha256::digest(fs::read(&executable).unwrap()))
    );
    assert_eq!(
        fs::read_to_string(
            fixture
                .fake_codex
                .parent()
                .unwrap()
                .join("fake-codex.count")
        )
        .unwrap(),
        "2"
    );
    assert!(!fixture.fake_codex_args_path(3).exists());
    assert_eq!(proof["explicit_provider_input_count"], 2);
    let session = &proof["owner_materialized_result"]["session"];
    let participant = &proof["owner_materialized_result"]["participant"];
    for status in proof["status_reads"].as_array().unwrap() {
        let rows = status_sessions(status)
            .iter()
            .filter(|row| {
                row["orchestration_session_id"] == *session && row["participant_id"] == *participant
            })
            .collect::<Vec<_>>();
        assert_eq!(
            rows.len(),
            1,
            "one exact current participant projection: {status}"
        );
        let row = rows[0];
        assert_eq!(row["source_kind"], "live_runtime");
        assert_eq!(row["posture"], "awaiting_attention");
        assert_eq!(row["pending_inbox_count"], 1);
        assert!(row["attached_participant_id"].is_null());
        assert_eq!(row["backend_id"], "cli:codex-host");
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
#[serial]
fn detached_pending_inbox_normalizes_to_awaiting_attention() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    let orchestration_session_id = "sess_attention".to_string();
    let original_participant_id = "ash_attention".to_string();
    write_parked_orchestration_session(
        &fixture,
        "codex",
        &orchestration_session_id,
        &original_participant_id,
        ts,
    );
    write_runtime_participant(
        &fixture,
        &original_participant_id,
        "codex",
        &orchestration_session_id,
        "running",
        false,
        Some("uaa-attention-1"),
        None,
        ts,
    );

    let parked_session = wait_for_session_posture(
        &fixture,
        &orchestration_session_id,
        "parked_resumable",
        Duration::from_secs(5),
    );
    let parked_handle_id = parked_session
        .get("active_session_handle_id")
        .and_then(Value::as_str)
        .expect("parked authoritative handle id")
        .to_string();
    assert_eq!(parked_handle_id, original_participant_id);
    assert!(parked_session
        .get("attached_participant_id")
        .is_none_or(Value::is_null));

    persist_runtime_alert_for_substrate_home(
        &fixture.substrate_home,
        &orchestration_session_id,
        "item_attention",
        Some("attention needed for item_attention".to_string()),
    );
    let attention_session = wait_for_session_posture(
        &fixture,
        &orchestration_session_id,
        "awaiting_attention",
        Duration::from_secs(5),
    );
    assert_eq!(
        attention_session
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id.as_str())
    );
    assert_eq!(
        attention_session.get("state").and_then(Value::as_str),
        Some("active")
    );
    assert_eq!(
        attention_session.get("posture").and_then(Value::as_str),
        Some("awaiting_attention")
    );
    assert!(attention_session
        .get("attached_participant_id")
        .is_none_or(Value::is_null));
    assert_eq!(
        attention_session
            .get("active_session_handle_id")
            .and_then(Value::as_str),
        Some(parked_handle_id.as_str())
    );
    assert_eq!(
        attention_session
            .get("pending_inbox_count")
            .and_then(Value::as_u64),
        Some(1)
    );
    let detached_participant = wait_for_detached_resume_eligible_participant(
        &fixture,
        &orchestration_session_id,
        &original_participant_id,
        Duration::from_secs(5),
    );
    assert_eq!(
        detached_participant
            .pointer("/internal/resume_eligible")
            .and_then(Value::as_bool),
        Some(true),
        "detached awaiting-attention normalization must keep the authoritative host participant resumable"
    );
    assert_eq!(
        detached_participant
            .pointer("/internal/attached_client_present")
            .and_then(Value::as_bool),
        Some(false),
        "detached awaiting-attention normalization must keep the authoritative host participant detached"
    );

    let status_output = fixture.run(&["agent", "status", "--json"]);
    assert!(
        status_output.status.success(),
        "status must keep awaiting-attention durable rows visible after detached normalization: {status_output:?}"
    );
    let status_json = parse_json_output(&status_output);
    let attention_status_row = find_status_session_by_orchestration_session_id(
        status_sessions(&status_json),
        &orchestration_session_id,
    );
    assert_eq!(
        attention_status_row
            .get("source_kind")
            .and_then(Value::as_str),
        Some("live_runtime")
    );
    assert_eq!(
        attention_status_row.get("posture").and_then(Value::as_str),
        Some("awaiting_attention")
    );
    assert!(
        attention_status_row
            .get("attached_participant_id")
            .is_some_and(Value::is_null),
        "awaiting-attention rows must preserve detached ownership as explicit null: {attention_status_row}"
    );
    assert_eq!(
        attention_status_row
            .get("pending_inbox_count")
            .and_then(Value::as_u64),
        Some(1)
    );
}

#[cfg(target_os = "linux")]
fn case8_fixture_bytes(fixture: &AgentControlFixture) -> BTreeMap<PathBuf, String> {
    use sha2::{Digest as _, Sha256};
    let mut result = BTreeMap::new();
    let mut pending = vec![
        fixture.substrate_home.join("authority-v1"),
        fixture.substrate_home.join("direct-host-inbox-ledger-v1"),
        fixture.substrate_home.join("host_inbox"),
    ];
    while let Some(path) = pending.pop() {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                result.insert(
                    path.strip_prefix(&fixture.substrate_home)
                        .expect("fixture path")
                        .to_owned(),
                    "absent".to_string(),
                );
                continue;
            }
            Err(error) => panic!("inspect fixture state: {error}"),
        };
        let value = if metadata.file_type().is_symlink() {
            format!(
                "link:{}",
                fs::read_link(&path).expect("read link").display()
            )
        } else if metadata.is_dir() {
            pending.extend(
                fs::read_dir(&path)
                    .expect("read fixture directory")
                    .map(|entry| entry.expect("fixture entry").path()),
            );
            "directory".to_string()
        } else {
            format!(
                "{:x}",
                Sha256::digest(fs::read(&path).expect("read fixture file"))
            )
        };
        result.insert(
            path.strip_prefix(&fixture.substrate_home)
                .expect("fixture path")
                .to_owned(),
            format!(
                "{value}:{}:{}:{:o}",
                metadata.uid(),
                metadata.gid(),
                metadata.mode()
            ),
        );
    }
    result
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn case8_other_fixture_write_request_is_refused() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "separate case8 refusal fixture",
        "--json",
    ]);
    assert!(
        output.status.success(),
        "separate fixture Start: {output:?}"
    );
    let records = parse_ndjson_output(&output);
    let completed = find_ndjson_record(&records, "completed");
    let session = completed["orchestration_session_id"]
        .as_str()
        .expect("session");
    let participant = completed["participant_id"].as_str().expect("participant");
    let current = case8_owner_readback(&fixture, session, participant);
    assert_eq!(
        current["materialized_pending_local_attention"].as_u64(),
        Some(0)
    );
    let before = case8_fixture_bytes(&fixture);
    let rejected = case8_run_handoff(
        &fixture,
        session,
        participant,
        "case8_exact_fixture_materialized_readback",
        "CASE8_WRITE_REJECTED=",
        Some("publish"),
    );
    assert_eq!(rejected["refused"].as_bool(), Some(true));
    assert_eq!(
        case8_fixture_bytes(&fixture),
        before,
        "write refusal must leave the other fixture untouched"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn case8_owned_nonempty_pending_count() {
    use sha2::{Digest as _, Sha256};
    fn read_marker(reader: &mut impl BufRead, marker: &str) -> String {
        loop {
            let mut line = String::new();
            assert!(
                reader.read_line(&mut line).expect("read owner fixture") > 0,
                "fixture ended before {marker}"
            );
            if let Some((_, value)) = line.split_once(marker) {
                return value.trim().to_owned();
            }
        }
    }
    let build = std::process::Command::new("cargo")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "test",
            "-p",
            "shell",
            "--lib",
            "--no-run",
            "--locked",
            "--offline",
            "--message-format=json",
        ])
        .output()
        .expect("build same-crate owned fixture");
    assert!(build.status.success(), "owned fixture build: {build:?}");
    let executable = String::from_utf8(build.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|m| {
            (m["reason"] == "compiler-artifact"
                && m["target"]["kind"]
                    .as_array()
                    .is_some_and(|k| k.iter().any(|v| v == "lib"))
                && m["profile"]["test"] == true)
                .then(|| m["executable"].as_str().map(str::to_owned))
                .flatten()
        })
        .expect("owned fixture executable");
    let digest = format!("{:x}", Sha256::digest(fs::read(&executable).unwrap()));
    let mut child = std::process::Command::new(&executable).args([
        "execution::agent_runtime::obligation_ledger::direct_host_inbox::tests::case8_owned_materialized_producer",
        "--exact", "--nocapture", "--test-threads=1"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("spawn owned fixture");
    let mut input = child.stdin.take().unwrap();
    let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
    let trigger = b"case8-owned-producer-v1";
    let header = (trigger.len() as u32).to_be_bytes();
    input.write_all(&header[..1]).unwrap();
    input.flush().unwrap();
    read_marker(&mut output, "CASE8_FRAME_FIRST_BYTE");
    input.write_all(&header[1..]).unwrap();
    input.write_all(trigger).unwrap();
    input.flush().unwrap();
    let owned_home = PathBuf::from(read_marker(&mut output, "CASE8_OWN_HOME="));
    let mut fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    // The fixture's unused home is task-created. Keep it outside the private
    // supervisor's `s` discovery before selecting the producer-owned home.
    fs::rename(
        &fixture.substrate_home,
        fixture.substrate_home.with_file_name("unused"),
    )
    .expect("retire unused fixture home");
    fixture.substrate_home = owned_home;
    fs::create_dir_all(fixture.substrate_home.join("shims")).unwrap();
    fs::write(fixture.substrate_home.join("trace.jsonl"), "").unwrap();
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let start = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "case8 owned start",
        "--json",
    ]);
    assert!(start.status.success(), "actual owned Start: {start:?}");
    let records = parse_ndjson_output(&start);
    let completed = find_ndjson_record(&records, "completed");
    let session = completed["orchestration_session_id"]
        .as_str()
        .expect("session");
    let participant = completed["participant_id"].as_str().expect("participant");
    writeln!(
        input,
        "{}",
        json!({"session": session, "participant": participant})
    )
    .unwrap();
    input.flush().unwrap();
    let receipt: Value =
        serde_json::from_str(&read_marker(&mut output, "CASE8_OWN_RECEIPT=")).unwrap();
    let turn = fixture.run(&[
        "agent",
        "turn",
        "--session",
        session,
        "--backend",
        "cli:codex-host",
        "--prompt",
        "case8 owned turn",
        "--json",
    ]);
    assert!(turn.status.success(), "actual owned Turn: {turn:?}");
    let turn_records = parse_ndjson_output(&turn);
    let turn_completed = find_ndjson_record(&turn_records, "completed");
    assert_eq!(
        turn_completed["orchestration_session_id"].as_str(),
        Some(session)
    );
    let current = fixture.load_hsa_authority(session);
    let successor = current["active_authoritative_participant_id"]
        .as_str()
        .expect("current participant");
    writeln!(
        input,
        "{}",
        json!({"session": session, "participant": successor})
    )
    .unwrap();
    input.flush().unwrap();
    let result: Value =
        serde_json::from_str(&read_marker(&mut output, "CASE8_OWN_RESULT=")).unwrap();
    drop(input);
    let status = child.wait().expect("owned fixture exit");
    assert!(status.success(), "owned fixture failed: {status}");
    assert_eq!(result["materialized_pending_local_attention"], 1);
    assert_eq!(result["session"], session);
    assert_eq!(result["participant"], successor);
    assert_eq!(
        digest,
        format!("{:x}", Sha256::digest(fs::read(&executable).unwrap()))
    );
    eprintln!("CASE8_OWNED_PROOF executable={} sha256={digest} start={start:?} turn={turn:?} receipt={receipt} result={result}", executable);
}

#[test]
#[serial]
fn public_start_reports_runtime_start_failed_for_missing_bootstrap_handle() {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_without_session_handle);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from broken bootstrap",
        "--json",
    ]);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            start_output.status.code(),
            Some(1),
            "missing authenticated acceptance must fail closed after submission: {start_output:?}"
        );
        assert!(
            start_output.stderr.is_empty(),
            "failure after accepted must use the public NDJSON envelope: {start_output:?}"
        );
        let records = parse_ndjson_output(&start_output);
        for kind in ["accepted", "failed"] {
            assert_eq!(
                records
                    .iter()
                    .filter(|record| record.get("kind").and_then(Value::as_str) == Some(kind))
                    .count(),
                1,
                "broken bootstrap must produce exactly one {kind} envelope: {records:?}"
            );
        }
        let accepted = find_ndjson_record(&records, "accepted");
        assert_eq!(records.first(), Some(accepted));
        assert_eq!(
            accepted.get("action").and_then(Value::as_str),
            Some("start")
        );
        assert_eq!(
            accepted.get("backend_id").and_then(Value::as_str),
            Some("cli:codex-host")
        );
        assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("host"));
        let session = accepted
            .get("orchestration_session_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .expect("accepted Start must identify the orchestration session");
        let participant = accepted
            .get("participant_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .expect("accepted Start must identify its participant");
        assert!(
            records.iter().any(|record| {
                record.pointer("/data/data/code").and_then(Value::as_str)
                    == Some("agent_wrapper_error")
                    && record
                        .pointer("/data/orchestration_session_id")
                        .and_then(Value::as_str)
                        == Some(session)
                    && record
                        .pointer("/data/participant_id")
                        .and_then(Value::as_str)
                        == Some(participant)
                    && record.pointer("/data/backend_id").and_then(Value::as_str)
                        == Some("cli:codex-host")
            }),
            "the wrapper failure must belong to the accepted Start: {records:?}"
        );
        let failed = find_ndjson_record(&records, "failed");
        assert_eq!(records.last(), Some(failed));
        assert_eq!(failed.get("terminal").and_then(Value::as_bool), Some(true));
        assert_eq!(failed.get("stage").and_then(Value::as_str), Some("runtime"));
        assert_eq!(
            failed.get("error_code").and_then(Value::as_str),
            Some("submission_outcome_unknown")
        );
        assert_eq!(
            failed.get("message").and_then(Value::as_str),
            Some("submission_outcome_unknown: authenticated provider acceptance was not durably recorded after the no-replay barrier: attached control turn ended before ownership could be established"),
            "broken bootstrap must identify missing authenticated acceptance and ownership"
        );
        assert!(
            records.iter().all(|record| {
                record.get("kind").and_then(Value::as_str) != Some("completed")
                    && record.get("summary").is_none()
            }),
            "broken bootstrap must not report completed or a success summary: {records:?}"
        );
    }
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(
            start_output.status.code(),
            Some(2),
            "broken bootstrap must fail closed instead of reporting a successful parked session: {start_output:?}"
        );
        assert!(
            start_output.stdout.is_empty(),
            "broken bootstrap must not emit public prompt envelopes when startup ownership never becomes authoritative: {start_output:?}"
        );
        let stderr = stderr_text(&start_output);
        assert!(
            stderr.contains("runtime_start_failed"),
            "broken bootstrap must keep the runtime_start_failed taxonomy: {start_output:?}"
        );
        assert!(
            stderr.contains("failed to establish attached control ownership")
                || stderr.contains("timed out waiting for authoritative owner-helper readiness")
                || stderr.contains("missing an active participant")
                || stderr.contains("owner_unreachable"),
            "broken bootstrap failure should explain the missing ownership/bootstrap continuity: {start_output:?}"
        );
    }
}

#[test]
#[serial]
fn public_start_survives_slow_startup_prompt_completion_after_bootstrap_readiness() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_with_slow_startup_prompt_completion,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);

    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "hello from slow startup prompt",
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "slow startup prompt completion must not trip the helper readiness timeout once bootstrap continuity is established: {start_output:?}"
    );
    let records = parse_ndjson_output(&start_output);
    assert_eq!(
        records
            .iter()
            .filter(|record| record.get("kind").and_then(Value::as_str) == Some("accepted"))
            .count(),
        1,
        "slow startup prompt completion must still emit exactly one accepted envelope: {records:?}"
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| {
                matches!(
                    record.get("kind").and_then(Value::as_str),
                    Some("completed" | "failed")
                )
            })
            .count(),
        1,
        "slow startup prompt completion must still emit exactly one terminal envelope: {records:?}"
    );
    let completed = find_ndjson_record(&records, "completed");
    let orchestration_session_id = completed["orchestration_session_id"]
        .as_str()
        .expect("slow start session id");
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            completed.get("turn_outcome").and_then(Value::as_str),
            Some("success")
        );
        assert_eq!(
            completed.get("state").and_then(Value::as_str),
            Some("active")
        );
        assert_eq!(
            completed.get("session_posture").and_then(Value::as_str),
            Some("detached_reattachable")
        );
        let participant_id = completed["participant_id"]
            .as_str()
            .expect("slow start participant id");
        let authority = fixture.load_hsa_authority(orchestration_session_id);
        assert_eq!(
            authority
                .get("active_authoritative_participant_id")
                .and_then(Value::as_str),
            Some(participant_id)
        );
        assert_eq!(
            authority
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable"),
            "slow startup prompt completion must durably park the HSA session"
        );
        let handle_refs = authority
            .get("internal_resume_handle_refs")
            .and_then(Value::as_array)
            .expect("slow start resume handle refs");
        assert_eq!(
            handle_refs.len(),
            2,
            "slow startup must durably register and settle its inaugural turn"
        );
        let registered_handle = fixture.load_hsa_object(&handle_refs[0]);
        let settled_handle = fixture.load_hsa_object(&handle_refs[1]);
        assert_eq!(
            registered_handle
                .pointer("/state/kind")
                .and_then(Value::as_str),
            Some("Registered")
        );
        assert_eq!(
            settled_handle
                .pointer("/state/kind")
                .and_then(Value::as_str),
            Some("Settled")
        );
        assert_eq!(
            settled_handle.pointer("/state/value/registered_resume_handle_ref"),
            Some(&handle_refs[0])
        );
        assert_eq!(
            settled_handle
                .pointer("/state/value/completion_kind/kind")
                .and_then(Value::as_str),
            Some("ResumableClean"),
            "slow startup prompt completion must durably settle cleanly"
        );
        for handle in [&registered_handle, &settled_handle] {
            assert_eq!(
                handle
                    .get("orchestration_session_id")
                    .and_then(Value::as_str),
                Some(orchestration_session_id)
            );
            assert_eq!(
                handle.get("participant_id").and_then(Value::as_str),
                Some(participant_id)
            );
            assert_eq!(
                handle.get("backend_id").and_then(Value::as_str),
                Some("cli:codex-host")
            );
            assert_eq!(
                handle
                    .get("internal_uaa_session_id")
                    .and_then(Value::as_str),
                Some("thread-test")
            );
        }
        assert!(
            !canonical_orchestration_session_path(
                &fixture.substrate_home,
                orchestration_session_id
            )
            .exists(),
            "authority-managed slow Start must not create legacy StateStore authority"
        );
    }
    #[cfg(not(target_os = "linux"))]
    {
        let persisted_session = fixture.load_orchestration_session(orchestration_session_id);
        assert_eq!(
            persisted_session
                .pointer("/startup_prompt/state")
                .and_then(Value::as_str),
            Some("completed"),
            "slow startup prompt completion must persist completed startup prompt state"
        );
        assert_eq!(
            persisted_session.get("state").and_then(Value::as_str),
            Some("active"),
            "slow startup prompt completion must still produce a live durable session"
        );
        assert_eq!(
            persisted_session.get("posture").and_then(Value::as_str),
            Some("parked_resumable"),
            "slow startup prompt completion must still return a parked host session"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_turn_emits_explicit_failed_after_accepted_owner_drop() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    const START: &str = "establish ordinary Host authority for owned loss";
    const RESUME: &str = "hold the accepted provider while its owner is lost";
    let fixture = AgentControlFixture::new_with_fake_codex(|dir| {
        let path = write_fake_codex_script_with_held_stop_transport_turn(dir);
        let body = fs::read_to_string(&path).unwrap();
        let held = "while :; do sleep 1; done\n";
        assert_eq!(body.matches(held).count(), 1);
        fs::write(
            &path,
            body.replacen(
                held,
                concat!(
                    "touch \"$SCRIPT_DIR/owned-loss.ready\"\n",
                    "attempts=0\n",
                    "while [ ! -f \"$SCRIPT_DIR/owned-loss.release\" ]; do\n",
                    "  [ \"$attempts\" -lt 1200 ] || exit 74\n",
                    "  attempts=$((attempts + 1))\n",
                    "  sleep 0.05\n",
                    "done\n",
                    "touch \"$SCRIPT_DIR/owned-loss.released\"\n",
                ),
                1,
            ),
        )
        .unwrap();
        path
    });
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let start = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        START,
        "--json",
    ]);
    assert!(start.status.success(), "genuine ordinary Start: {start:?}");
    let start_records = parse_ndjson_output(&start);
    let start_record = find_ndjson_record(&start_records, "completed");
    let session = start_record["orchestration_session_id"].as_str().unwrap();
    let parked = fixture.load_hsa_authority(session);
    assert_eq!(parked["lifecycle_posture"]["kind"], "ParkedResumable");
    assert!(parked["world_binding"].is_null());

    let build = std::process::Command::new("cargo")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "test",
            "-p",
            "shell",
            "--lib",
            "--no-run",
            "--locked",
            "--offline",
            "--message-format=json",
        ])
        .output()
        .expect("build same-crate launcher witness");
    assert!(build.status.success(), "launcher witness build: {build:?}");
    println!(
        "CURRENT_OWNER_LOSS_WITNESS_BUILD {}",
        json!({"stderr":stderr_text(&build)})
    );
    let executable = String::from_utf8(build.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|artifact| {
            (artifact["reason"] == "compiler-artifact"
                && artifact["target"]["name"] == "substrate_shell"
                && artifact["profile"]["test"] == true)
                .then(|| artifact["executable"].as_str().map(str::to_owned))
                .flatten()
        })
        .expect("same-crate witness executable");

    let dir = fixture.fake_codex.parent().unwrap();
    let ready = dir.join("owned-loss.ready");
    let release = dir.join("owned-loss.release");
    let released = dir.join("owned-loss.released");
    let root_path = fixture
        .substrate_home
        .join("authority-v1/state-root-v1.json");
    let (mut trigger, witness_input) = UnixStream::pair().unwrap();
    let witness_input: OwnedFd = witness_input.into();
    let mut turn = std::process::Command::new(&executable)
        .args([
            "execution::agent_runtime::control::tests::test_ordinary_public_turn_with_owned_helper",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .current_dir(&fixture.workspace_root)
        .env("HOME", &fixture.home)
        .env("USERPROFILE", &fixture.home)
        .env("SUBSTRATE_HOME", &fixture.substrate_home)
        .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
        .env("SHIM_TRACE_LOG", fixture.trace_path())
        .env("SUBSTRATE_TEST_OWNER_LOSS_PREFIX", &fixture.substrate_home)
        .env("SUBSTRATE_TEST_OWNER_LOSS_EXECUTABLE", binary_path())
        .env("SUBSTRATE_TEST_OWNER_LOSS_SESSION", session)
        .env("SUBSTRATE_TEST_OWNER_LOSS_PROMPT", RESUME)
        .stdin(Stdio::from(witness_input))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn exact CLI witness");
    let stdout = turn.stdout.take().unwrap();
    let mut stderr = turn.stderr.take().unwrap();
    let (send, receive) = mpsc::channel();
    let output_reader = thread::spawn(move || {
        let mut output = Vec::new();
        for line in std::io::BufReader::new(stdout).lines() {
            let line = line.unwrap();
            if line.starts_with('{') {
                let record = serde_json::from_str::<Value>(&line).expect("public record");
                let _ = send.send(record);
            }
            output.push(line);
        }
        output
    });
    let error_reader = thread::spawn(move || {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut stderr, &mut text).unwrap();
        text
    });

    let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let accepted = receive
            .recv_timeout(Duration::from_secs(20))
            .expect("public acceptance");
        assert_eq!(accepted["kind"], "accepted");
        assert_eq!(accepted["action"], "turn");
        assert_eq!(accepted["orchestration_session_id"], session);
        assert_eq!(accepted["backend_id"], "cli:codex-host");
        assert_eq!(accepted["scope"], "host");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready.exists() {
            assert!(
                Instant::now() < deadline,
                "provider did not reach its nonterminal barrier"
            );
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!release.exists() && !released.exists());
        let before = fs::read(&root_path).unwrap();
        let root: Value = serde_json::from_slice(&before).unwrap();
        let authority = &root["session_namespace_map"][session]["value"];
        assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
        assert_eq!(
            authority["active_authoritative_participant_id"],
            accepted["participant_id"]
        );
        let matching = root["successor_transition_intent_map"]
            .as_object()
            .unwrap()
            .values()
            .filter(|intent| {
                intent["orchestration_session_id"] == session
                    && intent["mode"]["kind"] == "ResumeOneTurn"
            })
            .collect::<Vec<_>>();
        let [intent] = matching.as_slice() else {
            panic!("expected one exact Resume intent")
        };
        assert_eq!(
            intent["target_authoritative_participant_id"],
            accepted["participant_id"]
        );
        assert_eq!(intent["state"]["kind"], "Applied");
        assert_eq!(intent["state"]["value"]["post_turn"]["kind"], "Pending");
        assert_eq!(
            intent["state"]["value"]["authority_revision_after"],
            authority["authority_revision"]
        );
        assert_eq!(
            intent["state"]["value"]["authority_record_commitment"],
            current_hsa_stop_authority_commitment(authority)
        );
        assert_eq!(intent["input_handoff"]["kind"], "Accepted");
        assert_eq!(intent["input_handoff"]["value"]["run_id"], intent["run_id"]);
        assert_eq!(
            intent["input_handoff"]["value"]["input_ref"],
            intent["transition_input_ref"]
        );
        let start_input = fixture.read_fake_codex_stdin(1);
        let turn_input = fixture.read_fake_codex_stdin(2);
        assert_eq!(start_input.matches(START).count(), 1);
        assert_eq!(turn_input.matches(RESUME).count(), 1);
        assert!(!start_input.contains(RESUME) && !turn_input.contains(START));

        trigger
            .write_all(b"!")
            .expect("release only the owned helper fault");
        let mut remaining = Vec::new();
        let terminal_deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let item = receive
                .recv_timeout(terminal_deadline.saturating_duration_since(Instant::now()))
                .expect("bounded public terminal failure");
            let failed = item["kind"] == "failed";
            remaining.push(item);
            if failed {
                break;
            }
        }
        let failure = remaining.last().unwrap();
        assert_eq!(failure["error_code"], "owner_unreachable");
        assert_eq!(failure["stage"], "bridge");
        assert_eq!(
            failure["message"],
            "owner_unreachable: startup prompt stream ended after accepting the request"
        );
        assert_eq!(failure["terminal"], true);
        assert_eq!(fs::read(&root_path).unwrap(), before);
        assert!(
            !released.exists(),
            "provider release must follow public failure"
        );
        (accepted, remaining, before, start_input, turn_input)
    }));
    drop(trigger);

    let deadline = Instant::now() + Duration::from_secs(35);
    let mut forced_cleanup = false;
    let witness_status = loop {
        if let Some(status) = turn.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            forced_cleanup = true;
            let _ = turn.kill();
            break turn.wait().unwrap();
        }
        thread::sleep(Duration::from_millis(20));
    };
    fs::write(&release, b"release fixture provider").unwrap();
    let stdout = output_reader.join().unwrap();
    let stderr = error_reader.join().unwrap();
    println!(
        "CURRENT_OWNER_LOSS_WITNESS_CLOSEOUT {}",
        json!({
            "status":witness_status.code(),"forced_cleanup":forced_cleanup,"stdout":stdout,"stderr":stderr
        })
    );
    let (accepted, envelopes, before, start_input, turn_input) = match observed {
        Ok(proof) => proof,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    assert!(witness_status.success() && !forced_cleanup);
    assert!(stderr.contains("OWNED_RESUME_HELPER_REAPED"));
    assert!(stderr.contains("OWNED_PUBLIC_TURN_EXIT=1"));
    let all = stdout
        .iter()
        .filter(|line| line.starts_with('{'))
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(all.first(), Some(&accepted));
    assert_eq!(&all[1..], envelopes);
    assert_eq!(
        all.iter()
            .filter(|record| record["kind"] == "accepted")
            .count(),
        1
    );
    assert_eq!(
        all.iter()
            .filter(|record| record["kind"] == "failed")
            .count(),
        1
    );
    assert!(all.iter().all(|record| record["kind"] != "completed"));
    let deadline = Instant::now() + Duration::from_secs(4);
    while !released.exists() {
        assert!(
            Instant::now() < deadline,
            "provider did not survive independently to fixture release"
        );
        thread::sleep(Duration::from_millis(20));
    }

    let retry = fixture.run(&[
        "agent",
        "turn",
        "--session",
        session,
        "--backend",
        "cli:codex-host",
        "--prompt",
        RESUME,
        "--json",
    ]);
    assert_eq!(
        retry.status.code(),
        Some(2),
        "accepted exact retry must refuse: {retry:?}"
    );
    assert!(
        stderr_text(&retry).contains("submission_outcome_unknown"),
        "{retry:?}"
    );
    assert_eq!(fs::read(&root_path).unwrap(), before);
    assert_eq!(fixture.read_fake_codex_stdin(1), start_input);
    assert_eq!(fixture.read_fake_codex_stdin(2), turn_input);
    assert_eq!(
        fs::read_to_string(dir.join("fake-codex.count")).unwrap(),
        "2"
    );
    assert!(!fixture.fake_codex_args_path(3).exists());
    println!(
        "CURRENT_OWNER_LOSS_CAUSAL_PROOF {}",
        json!({
            "accepted":accepted,"envelopes":all,"root":serde_json::from_slice::<Value>(&before).unwrap(),
            "owned_helper_reaped":true,"provider_ack_after_failure":true,"explicit_provider_count":2,
            "retry_exit":retry.status.code(),"retry_stderr":stderr_text(&retry)
        })
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
#[serial]
fn public_turn_emits_explicit_failed_after_accepted_owner_drop() {
    let fixture = AgentControlFixture::new_with_fake_codex(
        write_fake_codex_script_with_delayed_prompt_completion,
    );
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);

    let ts = "2026-05-05T00:00:00Z";
    write_parked_orchestration_session(
        &fixture,
        "codex",
        "sess_late_drop",
        "ash_late_drop_source",
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_late_drop_source",
        "codex",
        "sess_late_drop",
        "running",
        false,
        Some("uaa-late-drop-1"),
        None,
        ts,
    );

    let mut child = fixture.spawn(&[
        "agent",
        "turn",
        "--session",
        "sess_late_drop",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "force late owner loss",
        "--json",
    ]);
    let stdout = child.stdout.take().expect("stdout pipe");
    let mut reader = std::io::BufReader::new(stdout);
    let mut line = String::new();
    let mut records = Vec::new();
    let mut killed_owner = false;
    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line).expect("read stdout line");
        if bytes_read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record: Value = serde_json::from_str(trimmed).expect("stdout should be valid NDJSON");
        if !killed_owner && record.get("kind").and_then(Value::as_str) == Some("accepted") {
            let owner_pid = wait_for_successor_owner_pid(
                &fixture,
                "sess_late_drop",
                "ash_late_drop_source",
                Duration::from_secs(5),
            );
            terminate_pid(owner_pid);
            killed_owner = true;
        }
        records.push(record);
    }

    let status = child.wait().expect("wait for child");
    let stderr = {
        let mut stderr = String::new();
        let mut handle = child.stderr.take().expect("stderr pipe");
        std::io::Read::read_to_string(&mut handle, &mut stderr).expect("read stderr");
        stderr
    };

    assert_eq!(
        status.code(),
        Some(1),
        "owner loss after accepted must fail the public turn command: {records:?}\nstderr={stderr}"
    );
    assert_eq!(
        records
            .first()
            .and_then(|record| record.get("kind"))
            .and_then(Value::as_str),
        Some("accepted"),
        "the late-drop prompt path must emit accepted before the owner is terminated: {records:?}"
    );
    let failed = find_ndjson_record(&records, "failed");
    assert_eq!(failed.get("terminal").and_then(Value::as_bool), Some(true));
    assert_eq!(
        failed.get("error_code").and_then(Value::as_str),
        Some("owner_unreachable")
    );
    assert!(
        records
            .iter()
            .all(|record| record.get("kind").and_then(Value::as_str) != Some("completed")),
        "owner drop after accepted must not silently produce completed: {records:?}"
    );
}

#[test]
#[serial]
fn public_control_rejects_non_orchestration_session_selectors() {
    #[cfg(target_os = "linux")]
    {
        let fixture = AgentControlFixture::new_with_fake_codex(|dir| {
            let path = write_fake_codex_script_with_finite_start(dir);
            let source = fs::read_to_string(&path).expect("read selected fake codex");
            let terminal = r#"printf '{"type":"turn.completed","thread_id":"thread-test","turn_id":"turn-%s"}\r\n' "$count""#;
            assert_eq!(source.matches(terminal).count(), 1);
            let mismatched_terminal =
                terminal.replace(r#""turn_id":"turn-%s""#, r#""turn_id":"unbound-turn-%s""#);
            fs::write(&path, source.replacen(terminal, &mismatched_terminal, 1))
                .expect("withhold exact resumed terminal evidence");
            path
        });
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);
        admit_controlled_gateway_fixture(&fixture, true);

        let start_output = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "selector lineage start",
            "--json",
        ]);
        assert!(
            start_output.status.success(),
            "setup Start must establish current authority: {start_output:?}"
        );
        let start_records = parse_ndjson_output(&start_output);
        let start = find_ndjson_record(&start_records, "completed");
        let session_id = start["orchestration_session_id"]
            .as_str()
            .expect("Start session id");
        let settled_start = fixture.load_hsa_authority(session_id);
        assert_eq!(
            settled_start
                .pointer("/lifecycle_posture/kind")
                .and_then(Value::as_str),
            Some("ParkedResumable"),
            "Start must settle real authority: {settled_start}"
        );
        let previous_participant = settled_start["active_authoritative_participant_id"]
            .as_str()
            .expect("Start participant");
        let handle_ref = settled_start["internal_resume_handle_refs"]
            .as_array()
            .and_then(|refs| refs.last())
            .expect("settled Start handle");
        let handle = fixture.load_hsa_object(handle_ref);
        assert_eq!(
            handle.pointer("/state/kind").and_then(Value::as_str),
            Some("Settled"),
            "exact Start continuation must be settled: {handle}"
        );
        assert_eq!(
            handle["orchestration_session_id"].as_str(),
            Some(session_id)
        );
        assert_eq!(
            handle["participant_id"].as_str(),
            Some(previous_participant)
        );
        let native_session_id = handle["internal_uaa_session_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .expect("stored native continuation");

        let resume_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            session_id,
            "--backend",
            "cli:codex-host",
            "--prompt",
            "selector lineage successor",
            "--json",
        ]);
        assert!(
            !resume_output.status.success(),
            "uncorrelated terminal must not settle ResumeOneTurn: {resume_output:?}"
        );
        let resume_records = parse_ndjson_output(&resume_output);
        assert_eq!(
            resume_records
                .first()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("accepted"),
            "ResumeOneTurn must accept the exact input: {resume_output:?}"
        );
        assert_eq!(
            resume_records
                .last()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("failed"),
            "uncorrelated terminal must fail closed: {resume_output:?}"
        );
        let authority = fixture.load_hsa_authority(session_id);
        assert_eq!(authority.pointer("/lifecycle_posture/kind").and_then(Value::as_str), Some("ActiveAttached"), "accepted unresolved successor must remain active: {authority}; output: {resume_output:?}");
        let current_participant = authority["active_authoritative_participant_id"]
            .as_str()
            .expect("current successor participant");
        assert_ne!(
            current_participant, previous_participant,
            "ResumeOneTurn must produce distinct current/historical identities: {authority}"
        );
        let lineage = authority["authoritative_participant_lineage"]
            .as_array()
            .expect("current HSA lineage");
        assert!(
            lineage
                .iter()
                .any(|id| id.as_str() == Some(current_participant))
                && lineage
                    .iter()
                    .any(|id| id.as_str() == Some(previous_participant)),
            "both tested participants must belong to the current HSA lineage: {authority}"
        );
        let root_path = fixture
            .substrate_home
            .join("authority-v1/state-root-v1.json");
        let root = read_json_file(&root_path);
        let successors = root["successor_transition_intent_map"]
            .as_object()
            .expect("HSA successors");
        let resumes = successors
            .values()
            .filter(|intent| {
                intent.pointer("/mode/kind").and_then(Value::as_str) == Some("ResumeOneTurn")
            })
            .collect::<Vec<_>>();
        assert_eq!(resumes.len(), 1, "one exact ResumeOneTurn: {root}");
        let resume = resumes[0];
        assert_eq!(
            resume["orchestration_session_id"].as_str(),
            Some(session_id)
        );
        assert_eq!(
            resume["target_authoritative_participant_id"].as_str(),
            Some(current_participant)
        );
        assert_eq!(resume.get("resume_handle_ref"), Some(handle_ref));
        assert_eq!(
            resume
                .pointer("/input_handoff/kind")
                .and_then(Value::as_str),
            Some("Accepted")
        );
        assert_eq!(
            resume
                .pointer("/state/value/post_turn/kind")
                .and_then(Value::as_str),
            Some("Pending")
        );
        let provider_args = fixture.read_fake_codex_args(2);
        assert!(provider_args.iter().any(|arg| arg == "resume") && provider_args.iter().any(|arg| arg == native_session_id), "successor must consume the exact stored native continuation: {provider_args:?}; {handle}");
        assert!(
            !fixture.fake_codex_args_path(3).exists(),
            "setup must submit exactly two provider inputs"
        );
        let root_before_denials =
            fs::read(&root_path).expect("read current HSA before selector denials");
        let namespace = root["session_namespace_map"]
            .as_object()
            .expect("current canonical namespace");
        assert_eq!(
            namespace
                .get(session_id)
                .and_then(|record| record.get("value")),
            Some(&authority)
        );
        for (identity_kind, selector) in [
            ("current participant", current_participant),
            ("historical participant", previous_participant),
            ("native session", native_session_id),
        ] {
            assert_ne!(
                selector, session_id,
                "{identity_kind} must differ from its canonical session: {authority}; {handle}"
            );
            assert!(
                !namespace.contains_key(selector),
                "{identity_kind} must have no canonical namespace entry: {root}"
            );
            for action in ["reattach", "turn"] {
                let mut args = vec!["agent", action, "--session", selector, "--json"];
                if action == "turn" {
                    args.extend([
                        "--backend",
                        "cli:codex-host",
                        "--prompt",
                        "rejected selector",
                    ]);
                }
                let output = fixture.run(&args);
                // Current HSA exact lookup rejects subordinate identities before provider handoff.
                // Reattach maps this refusal to a user error; Turn propagates it directly.
                let (exit_code, expected_stderr) = if action == "reattach" {
                    (2, "owner_unreachable: exact session namespace record is not current durable authority\n")
                } else {
                    (
                        1,
                        "exact session namespace record is not current durable authority\n",
                    )
                };
                assert_eq!(output.status.code(), Some(exit_code), "{action} must reject known {identity_kind} {selector} for canonical session {session_id}: {output:?}; authority: {authority}; handle: {handle}");
                assert!(
                    output.stdout.is_empty(),
                    "denied {action} must emit no acceptance for {identity_kind}: {output:?}"
                );
                assert_eq!(stderr_text(&output), expected_stderr, "{action} must reach exact missing-canonical-session refusal for known {identity_kind} {selector}: {output:?}; authority: {authority}; handle: {handle}");
                assert_eq!(fs::read(&root_path).expect("read HSA after selector denial"), root_before_denials, "denied {action} for {identity_kind} must not mutate semantic authority or lineage: {output:?}");
                assert!(!fixture.fake_codex_args_path(3).exists(), "denied {action} for {identity_kind} must not submit a third provider input: {output:?}");
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);

        let ts = "2026-05-05T00:00:00Z";
        write_parked_orchestration_session(&fixture, "codex", "sess_selector", "ash_live", ts);
        write_runtime_participant(
            &fixture,
            "ash_live",
            "codex",
            "sess_selector",
            "running",
            false,
            Some("uaa-live-1"),
            None,
            ts,
        );
        write_runtime_participant(
            &fixture,
            "ash_previous",
            "codex",
            "sess_selector",
            "invalidated",
            false,
            Some("uaa-old-1"),
            Some("ash_older"),
            ts,
        );

        let active_handle_output =
            fixture.run(&["agent", "reattach", "--session", "ash_live", "--json"]);
        assert_eq!(
            active_handle_output.status.code(),
            Some(2),
            "active participant selectors must fail closed: {active_handle_output:?}"
        );
        assert!(
            stderr_text(&active_handle_output).contains("matched active_session_handle_id"),
            "public control must explain active_session_handle_id rejection: {active_handle_output:?}"
        );

        let participant_output =
            fixture.run(&["agent", "reattach", "--session", "ash_previous", "--json"]);
        assert_eq!(
            participant_output.status.code(),
            Some(2),
            "non-canonical participant selectors must fail closed: {participant_output:?}"
        );
        assert!(
            stderr_text(&participant_output).contains("matched participant_id/session_handle_id"),
            "public control must explain participant/session-handle rejection: {participant_output:?}"
        );

        let internal_output =
            fixture.run(&["agent", "reattach", "--session", "uaa-live-1", "--json"]);
        assert_eq!(
            internal_output.status.code(),
            Some(2),
            "internal uaa session ids must fail closed as public selectors: {internal_output:?}"
        );
        assert!(
            stderr_text(&internal_output).contains("matched internal.uaa_session_id"),
            "public control must explain internal.uaa_session_id rejection: {internal_output:?}"
        );

        let turn_selector_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "ash_live",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            turn_selector_output.status.code(),
            Some(2),
            "public turn must reject non-canonical active handle selectors: {turn_selector_output:?}"
        );
        assert!(
            stderr_text(&turn_selector_output).contains("matched active_session_handle_id"),
            "public turn must explain active_session_handle_id rejection: {turn_selector_output:?}"
        );

        let turn_participant_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "ash_previous",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            turn_participant_output.status.code(),
            Some(2),
            "public turn must reject participant/session-handle selectors: {turn_participant_output:?}"
        );
        assert!(
            stderr_text(&turn_participant_output).contains("matched participant_id/session_handle_id"),
            "public turn must explain participant/session-handle rejection: {turn_participant_output:?}"
        );

        let turn_internal_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "uaa-live-1",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            turn_internal_output.status.code(),
            Some(2),
            "public turn must reject internal uaa session selectors: {turn_internal_output:?}"
        );
        assert!(
            stderr_text(&turn_internal_output).contains("matched internal.uaa_session_id"),
            "public turn must explain internal uaa selector rejection: {turn_internal_output:?}"
        );
    }
}

#[test]
#[serial]
fn public_help_text_keeps_exact_session_and_backend_selector_contract() {
    let fixture = AgentControlFixture::new();

    let turn_help = fixture.run(&["agent", "turn", "--help"]);
    assert!(
        turn_help.status.success(),
        "agent turn --help must succeed: {turn_help:?}"
    );
    let turn_stdout = String::from_utf8_lossy(&turn_help.stdout);
    assert!(
        turn_stdout.contains("exact backend"),
        "turn help must keep the exact-backend contract explicit: {turn_stdout}"
    );
    assert!(
        turn_stdout.contains("--session <ORCHESTRATION_SESSION_ID>"),
        "turn help must keep the exact orchestration-session selector explicit: {turn_stdout}"
    );
    assert!(
        turn_stdout.contains("--backend <BACKEND_ID>"),
        "turn help must keep the exact backend selector explicit: {turn_stdout}"
    );
    assert!(
        !turn_stdout.contains("participant_id")
            && !turn_stdout.contains("session_handle_id")
            && !turn_stdout.contains("active_session_handle_id")
            && !turn_stdout.contains("internal.uaa_session_id"),
        "turn help must not advertise noncanonical public selectors: {turn_stdout}"
    );

    let reattach_help = fixture.run(&["agent", "reattach", "--help"]);
    assert!(
        reattach_help.status.success(),
        "agent reattach --help must succeed: {reattach_help:?}"
    );
    let reattach_stdout = String::from_utf8_lossy(&reattach_help.stdout);
    assert!(
        reattach_stdout.contains("exact orchestration session"),
        "reattach help must keep the exact orchestration-session contract explicit: {reattach_stdout}"
    );
    assert!(
        reattach_stdout.contains("--session <ORCHESTRATION_SESSION_ID>"),
        "reattach help must keep the exact orchestration-session selector explicit: {reattach_stdout}"
    );
    assert!(
        !reattach_stdout.contains("participant_id")
            && !reattach_stdout.contains("session_handle_id")
            && !reattach_stdout.contains("active_session_handle_id")
            && !reattach_stdout.contains("internal.uaa_session_id"),
        "reattach help must not advertise noncanonical public selectors: {reattach_stdout}"
    );
}

#[test]
#[serial]
fn public_turn_fail_closed_taxonomy_is_explicit_for_missing_backend_unknown_session_and_parent_slot_errors(
) {
    #[cfg(target_os = "linux")]
    assert_linux_public_turn_refusal(LinuxPublicTurnRefusal::EmptyBackend);
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(true);

        let ts = "2026-05-05T00:00:00Z";
        write_active_orchestration_session(&fixture, "codex", "sess_host_only", "ash_live", ts);
        write_runtime_participant(
            &fixture,
            "ash_live",
            "codex",
            "sess_host_only",
            "running",
            true,
            Some("uaa-live-1"),
            None,
            ts,
        );

        let missing_backend_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "sess_host_only",
            "--backend",
            "",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            missing_backend_output.status.code(),
            Some(2),
            "public turn must fail closed when --backend is missing: {missing_backend_output:?}"
        );
        assert!(
            stderr_text(&missing_backend_output).contains("missing_backend"),
            "missing backend must stay classified explicitly: {missing_backend_output:?}"
        );

        let unknown_session_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "sess_missing",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            unknown_session_output.status.code(),
            Some(2),
            "unknown orchestration sessions must fail closed: {unknown_session_output:?}"
        );
        assert!(
            stderr_text(&unknown_session_output).contains("unknown_session"),
            "unknown orchestration sessions must keep the frozen classifier: {unknown_session_output:?}"
        );

        write_orchestration_session(
            &fixture,
            "codex",
            "sess_stopped",
            Some("ash_stopped"),
            "stopped",
            None,
            None,
            ts,
        );
        write_runtime_participant(
            &fixture,
            "ash_stopped",
            "codex",
            "sess_stopped",
            "running",
            true,
            Some("uaa-live-stopped"),
            None,
            ts,
        );
        let missing_parent_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "sess_stopped",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            missing_parent_output.status.code(),
            Some(2),
            "inactive parents must fail closed for follow-up turns: {missing_parent_output:?}"
        );
        assert!(
            stderr_text(&missing_parent_output).contains("missing_active_parent"),
            "inactive parents must keep the missing_active_parent classifier: {missing_parent_output:?}"
        );

        let backend_not_in_session_output = fixture.run(&[
            "agent",
            "turn",
            "--session",
            "sess_host_only",
            "--backend",
            "cli:claude_code-world",
            "--prompt",
            "next",
            "--json",
        ]);
        assert_eq!(
            backend_not_in_session_output.status.code(),
            Some(2),
            "public turn must fail closed when the backend is not present in the orchestration session: {backend_not_in_session_output:?}"
        );
        assert!(
            stderr_text(&backend_not_in_session_output).contains("backend_not_in_session"),
            "backend-not-in-session must keep the frozen classifier: {backend_not_in_session_output:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug)]
enum LinuxPublicTurnRefusal {
    EmptyBackend,
    UnknownSession,
    TerminalParent,
    BackendSlotMismatch,
}

#[cfg(target_os = "linux")]
fn assert_linux_public_turn_refusal(refusal: LinuxPublicTurnRefusal) {
    let fixture =
        AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
    fixture.init_workspace();
    fixture.write_runtime_inventory(true);
    admit_controlled_gateway_fixture(&fixture, true);
    let start_output = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--scope",
        "host",
        "--prompt",
        "establish current Turn taxonomy",
        "--json",
    ]);
    assert!(
        start_output.status.success(),
        "{refusal:?} setup Start must settle: {start_output:?}"
    );
    let records = parse_ndjson_output(&start_output);
    let start = find_ndjson_record(&records, "completed");
    let session_id = start["orchestration_session_id"]
        .as_str()
        .expect("Start session");
    let started_authority = fixture.load_hsa_authority(session_id);
    assert_eq!(
        started_authority
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some("ParkedResumable")
    );
    let participant_id = started_authority["active_authoritative_participant_id"]
        .as_str()
        .expect("authoritative participant");
    assert_eq!(start["participant_id"].as_str(), Some(participant_id));
    assert_eq!(
        started_authority["authoritative_participant_lineage"]
            .as_array()
            .and_then(|lineage| lineage.last())
            .and_then(Value::as_str),
        Some(participant_id)
    );
    let handle_ref = started_authority["internal_resume_handle_refs"]
        .as_array()
        .and_then(|refs| refs.last())
        .expect("settled Start handle");
    let handle = fixture.load_hsa_object(handle_ref);
    assert_eq!(
        handle.pointer("/state/kind").and_then(Value::as_str),
        Some("Settled")
    );
    assert_eq!(
        handle["orchestration_session_id"].as_str(),
        Some(session_id)
    );
    assert_eq!(handle["participant_id"].as_str(), Some(participant_id));
    assert_eq!(
        handle["internal_uaa_session_id"].as_str(),
        Some("thread-test")
    );

    let terminal_parent = matches!(refusal, LinuxPublicTurnRefusal::TerminalParent);
    if terminal_parent {
        let stop_output = fixture.run(&["agent", "stop", "--session", session_id, "--json"]);
        assert!(
            stop_output.status.success(),
            "genuine Stop must complete before terminal-parent Turn: {stop_output:?}"
        );
    }
    let authority = fixture.load_hsa_authority(session_id);
    assert_eq!(
        authority
            .pointer("/lifecycle_posture/kind")
            .and_then(Value::as_str),
        Some(if terminal_parent {
            "Terminal"
        } else {
            "ParkedResumable"
        })
    );
    let root_path = fixture
        .substrate_home
        .join("authority-v1/state-root-v1.json");
    let root_before = fs::read(&root_path).expect("read HSA before rejected Turn");
    let root: Value = serde_json::from_slice(&root_before).expect("parse current HSA root");
    assert!(!root["session_namespace_map"]
        .as_object()
        .expect("session namespace")
        .contains_key("sess_missing"));
    let count_path = fixture
        .fake_codex
        .parent()
        .expect("fake codex parent")
        .join("fake-codex.count");
    let count_before = fs::read(&count_path).expect("read setup provider count");
    assert_eq!(
        count_before, b"1",
        "only the deliberate setup Start may submit provider input"
    );
    let args_before =
        fs::read(fixture.fake_codex_args_path(1)).expect("read initial provider args");
    let claude_count_path = fixture
        .fake_claude
        .parent()
        .expect("fake Claude parent")
        .join("fake-claude.count");
    assert!(
        !claude_count_path.exists(),
        "setup must not invoke the other backend"
    );
    let (selected_session, backend, expected_exit, expected_stderr) = match refusal {
        LinuxPublicTurnRefusal::EmptyBackend => (session_id, "", 2, format!("backend_not_in_session: orchestration session {session_id} has no exact backend slot for \n")),
        LinuxPublicTurnRefusal::UnknownSession => ("sess_missing", "cli:codex-host", 1, "exact session namespace record is not current durable authority\n".to_string()),
        LinuxPublicTurnRefusal::TerminalParent => (session_id, "cli:codex-host", 2, format!("owner_unreachable: orchestration session {session_id} backend cli:codex-host is terminal and cannot accept follow-up turns\n")),
        LinuxPublicTurnRefusal::BackendSlotMismatch => (session_id, "cli:claude_code-world", 2, format!("backend_not_in_session: orchestration session {session_id} has no exact backend slot for cli:claude_code-world\n")),
    };
    let output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        selected_session,
        "--backend",
        backend,
        "--prompt",
        "next",
        "--json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "{refusal:?} must refuse the exact invalid selection: {output:?}"
    );
    assert!(
        output.stdout.is_empty(),
        "{refusal:?} must emit no success output: {output:?}"
    );
    assert_eq!(
        stderr_text(&output),
        expected_stderr,
        "{refusal:?} must classify the intended boundary: {output:?}"
    );
    assert_eq!(
        fs::read(&root_path).expect("read HSA after rejected Turn"),
        root_before,
        "{refusal:?} must preserve durable authority: {output:?}"
    );
    assert_eq!(fixture.load_hsa_authority(session_id), authority);
    assert_eq!(fixture.load_hsa_object(handle_ref), handle);
    assert_eq!(
        fs::read(&count_path).expect("read provider count after rejected Turn"),
        count_before
    );
    assert_eq!(
        fs::read(fixture.fake_codex_args_path(1))
            .expect("read initial provider args after rejected Turn"),
        args_before
    );
    assert!(
        !fixture.fake_codex_args_path(2).exists(),
        "{refusal:?} must submit no additional provider input: {output:?}"
    );
    assert!(
        !claude_count_path.exists(),
        "{refusal:?} must not invoke a substituted backend"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_turn_rejects_unknown_hsa_session_without_provider_submission() {
    assert_linux_public_turn_refusal(LinuxPublicTurnRefusal::UnknownSession);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_turn_rejects_terminal_hsa_parent_without_provider_submission() {
    assert_linux_public_turn_refusal(LinuxPublicTurnRefusal::TerminalParent);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_turn_rejects_backend_slot_mismatch_without_provider_submission() {
    assert_linux_public_turn_refusal(LinuxPublicTurnRefusal::BackendSlotMismatch);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
#[ignore = "historical unbound fixture; Linux taxonomy runs through the authenticated Milestone 1 actor"]
fn legacy_unbound_world_turn_refusal_taxonomy() {
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory(true);

    let ts = "2026-05-05T00:00:00Z";

    write_orchestration_session(
        &fixture,
        "codex",
        "sess_world_stale",
        Some("ash_owner_stale"),
        "active",
        Some("world-17"),
        Some(2),
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_owner_stale",
        "codex",
        "sess_world_stale",
        "running",
        true,
        Some("uaa-owner-1"),
        None,
        ts,
    );
    write_world_member_participant(
        &fixture,
        "ash_member_stale",
        "claude_code",
        "sess_world_stale",
        "ash_stale_owner",
        "world-17",
        2,
        "ready",
        true,
        Some("uaa-member-stale"),
        ts,
    );

    let stale_linkage_output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "sess_world_stale",
        "--backend",
        "cli:claude_code-world",
        "--prompt",
        "next",
        "--json",
    ]);
    assert_eq!(
        stale_linkage_output.status.code(),
        Some(2),
        "world follow-up must fail closed when retained linkage drifts: {stale_linkage_output:?}"
    );
    assert!(
        stderr_text(&stale_linkage_output).contains("stale_linkage"),
        "world linkage drift must keep the stale_linkage classifier: {stale_linkage_output:?}"
    );

    write_orchestration_session(
        &fixture,
        "codex",
        "sess_world_ambiguous",
        Some("ash_owner_ambiguous"),
        "active",
        Some("world-18"),
        Some(3),
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_owner_ambiguous",
        "codex",
        "sess_world_ambiguous",
        "running",
        true,
        Some("uaa-owner-2"),
        None,
        ts,
    );
    write_world_member_participant(
        &fixture,
        "ash_member_a",
        "claude_code",
        "sess_world_ambiguous",
        "ash_owner_ambiguous",
        "world-18",
        3,
        "ready",
        true,
        Some("uaa-member-a"),
        ts,
    );
    write_world_member_participant(
        &fixture,
        "ash_member_b",
        "claude_code",
        "sess_world_ambiguous",
        "ash_owner_ambiguous",
        "world-18",
        3,
        "ready",
        true,
        Some("uaa-member-b"),
        ts,
    );

    let ambiguous_output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "sess_world_ambiguous",
        "--backend",
        "cli:claude_code-world",
        "--prompt",
        "next",
        "--json",
    ]);
    assert_eq!(
        ambiguous_output.status.code(),
        Some(2),
        "world follow-up must fail closed when multiple authoritative slots match the same backend: {ambiguous_output:?}"
    );
    assert!(
        stderr_text(&ambiguous_output).contains("ambiguous_backend_slot"),
        "ambiguous world member slots must keep the frozen classifier: {ambiguous_output:?}"
    );

    write_parked_world_orchestration_session(
        &fixture,
        "codex",
        "sess_world_detached",
        "ash_owner_detached",
        "world-19",
        4,
        ts,
    );
    write_runtime_participant(
        &fixture,
        "ash_owner_detached",
        "codex",
        "sess_world_detached",
        "running",
        false,
        Some("uaa-owner-3"),
        None,
        ts,
    );
    write_world_member_participant(
        &fixture,
        "ash_member_detached",
        "claude_code",
        "sess_world_detached",
        "ash_owner_detached",
        "world-19",
        4,
        "ready",
        false,
        Some("uaa-member-detached"),
        ts,
    );

    let detached_world_output = fixture.run(&[
        "agent",
        "turn",
        "--session",
        "sess_world_detached",
        "--backend",
        "cli:claude_code-world",
        "--prompt",
        "next",
        "--json",
    ]);
    assert_eq!(
        detached_world_output.status.code(),
        Some(2),
        "detached world follow-up must fail closed until the parent owner is reattached: {detached_world_output:?}"
    );
    let detached_world_stderr = stderr_text(&detached_world_output);
    assert!(
        detached_world_stderr.contains("unsupported_platform_or_posture"),
        "detached world follow-up must keep the detached-world posture classifier: {detached_world_output:?}"
    );
    assert!(
        detached_world_stderr.contains("substrate agent reattach --session sess_world_detached"),
        "detached world rejection must direct callers through reattach before world follow-up resumes: {detached_world_output:?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn world_member_bootstrap_fails_closed_with_remediation_when_codex_world_keeps_host_binary_truth() {
    let fixture = AgentControlFixture::new_with_fake_codex(|dir| {
        let path = write_fake_codex_script_with_finite_start(dir);
        let source = fs::read_to_string(&path).unwrap();
        let terminal = source
            .lines()
            .find(|line| line.contains(r#""type":"turn.completed""#))
            .unwrap();
        assert_eq!(source.matches(terminal).count(), 1);
        // The native Host owns this real Start. Ask through its actual Toolbox
        // only after HSA registers its continuation, before native completion.
        let probe = r#"set -e
python3 - <<'PY'
import json, os, pathlib, socket, time
root_path = pathlib.Path(os.environ['SUBSTRATE_HOME']) / 'authority-v1/state-root-v1.json'
endpoint = os.environ['SUBSTRATE_AGENT_TOOLBOX_ENDPOINT']
assert endpoint.startswith('unix://')
deadline = time.monotonic() + 20
while True:
    before = root_path.read_bytes()
    root = json.loads(before)
    transactions = list(root['start_transaction_map'].values())
    if len(transactions) == 1 and transactions[0]['state']['kind'] == 'ContinuationRegistered':
        break
    assert time.monotonic() < deadline, 'genuine continuation registration did not arrive'
    time.sleep(0.02)
session = transactions[0]['orchestration_session_id']
authority = root['session_namespace_map'][session]['value']
assert authority['lifecycle_posture']['kind'] == 'ActiveAttached'
request = {'version': 1, 'tool_name': 'spawn_world_worker',
           'tool_call_id': 'current-world-host-binary-refusal',
           'arguments': {'target_backend_id': 'cli:codex-world',
                         'payload': {'prompt': 'must refuse host-local member binary before bootstrap'}}}
with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
    client.settimeout(20)
    client.connect(endpoint.removeprefix('unix://'))
    client.sendall((json.dumps(request, separators=(',', ':')) + '\n').encode())
    stream = client.makefile('r', encoding='utf-8')
    events = []
    while True:
        line = stream.readline()
        assert line, 'Toolbox closed without terminal response'
        response = json.loads(line)
        if response.get('frame_kind') == 'event':
            events.append(response)
            continue
        break
after = root_path.read_bytes()
proof = {'session': session, 'endpoint': endpoint, 'request': request, 'events': events,
         'response': response, 'before': root, 'after': json.loads(after), 'root_bytes_equal': before == after}
(pathlib.Path('__SCRIPT_DIR__') / 'world-bootstrap-refusal.json').write_text(json.dumps(proof))
PY
"#.replace("__SCRIPT_DIR__", &dir.display().to_string());
        fs::write(
            &path,
            source.replacen(terminal, &format!("{probe}{terminal}"), 1),
        )
        .unwrap();
        path
    });
    fixture.init_workspace();
    fixture.write_runtime_inventory_with_explicit_member_binary("codex-world", &fixture.fake_codex);
    admit_controlled_gateway_fixture(&fixture, true);
    let socket_path = fixture.fake_codex.parent().unwrap().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &socket_path,
        StreamBehavior::Normal,
        vec![],
    );
    let records = server.records();
    let prompt = "genuine World parent for member runtime refusal";
    let output = fixture
        .command()
        .current_dir(&fixture.workspace_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args([
            "agent",
            "start",
            "--backend",
            "cli:codex-world",
            "--scope",
            "world",
            "--prompt",
            prompt,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "finite genuine Start must close normally: {output:?}"
    );
    let proof = read_json_file(
        &fixture
            .fake_codex
            .parent()
            .unwrap()
            .join("world-bootstrap-refusal.json"),
    );
    println!("CURRENT_WORLD_BOOTSTRAP_REFUSAL {}", proof);
    let native_env = fixture.read_fake_codex_env(1);
    assert_eq!(
        native_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        native_env
            .get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT")
            .map(String::as_str),
        proof["endpoint"].as_str()
    );
    assert_eq!(proof["request"]["tool_name"], "spawn_world_worker");
    assert_eq!(
        proof["response"]["ok"], false,
        "specific member bootstrap must be refused: {proof}"
    );
    let diagnostic = proof["response"].to_string();
    for required in [
        "not runtime-realizable in world scope",
        CODEX_WORLD_GUEST_ENTRYPOINT,
        "substrate world deps current sync",
        "host-local truth",
    ] {
        assert!(
            diagnostic.contains(required),
            "missing current runtime remediation {required}: {diagnostic}"
        );
    }
    assert_eq!(
        proof["root_bytes_equal"], true,
        "descriptor refusal must precede authority member admission: {proof}"
    );
    assert_eq!(proof["before"], proof["after"]);
    let session = proof["session"].as_str().unwrap();
    let authority = &proof["before"]["session_namespace_map"][session]["value"];
    assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(
        authority["world_binding"],
        json!({"world_id":"wld_stub_0001","world_generation":0})
    );
    assert_eq!(authority["retained_worker_refs"], json!([]));
    let ndjson = parse_ndjson_output(&output);
    let accepted = find_ndjson_record(&ndjson, "accepted");
    let completed = find_ndjson_record(&ndjson, "completed");
    assert_eq!(accepted["orchestration_session_id"], session);
    assert_eq!(
        accepted["participant_id"],
        authority["active_authoritative_participant_id"]
    );
    assert_eq!(completed["orchestration_session_id"], session);
    assert_eq!(completed["participant_id"], accepted["participant_id"]);
    assert_eq!(completed["turn_outcome"], "success");
    let contract = load_current_hsa_host_attach_contract(&fixture, session);
    assert_eq!(contract["backend_id"], "cli:codex-host");
    let settled = fixture.load_hsa_authority(session);
    assert_eq!(settled["lifecycle_posture"]["kind"], "ParkedResumable");
    assert_eq!(settled["world_binding"], authority["world_binding"]);
    assert_eq!(settled["retained_worker_refs"], json!([]));
    assert_eq!(
        settled["authoritative_participant_lineage"],
        json!([accepted["participant_id"]])
    );
    assert!(fixture.read_fake_codex_stdin(1).contains(prompt));
    assert_eq!(
        fs::read_to_string(
            fixture
                .fake_codex
                .parent()
                .unwrap()
                .join("fake-codex.count")
        )
        .unwrap(),
        "1"
    );
    assert!(!fixture.fake_codex_args_path(2).exists());
    assert!(!canonical_orchestration_session_path(&fixture.substrate_home, session).exists());
    let guard = records.lock().unwrap();
    assert_eq!(guard.persistent_start_sessions.len(), 1);
    let shared = guard.persistent_start_sessions[0]
        .shared_world
        .as_ref()
        .unwrap();
    assert_eq!(shared.orchestration_session_id, session);
    assert!(
        guard.member_dispatch_requests.is_empty()
            && guard.member_turn_submit_requests.is_empty()
            && guard.execute_cancel_requests.is_empty()
            && guard.persistent_execs.is_empty()
    );
    println!(
        "CURRENT_WORLD_BOOTSTRAP_CLOSEOUT {}",
        json!({"accepted":accepted,"completed":completed,"settled":settled,"contract":contract,"shared_world_request":shared,"provider_input_count":1})
    );
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
#[ignore = "historical unbound protocol fixture; Packet 4 uses the authenticated Milestone 1 libtest"]
fn legacy_unbound_world_turn_smoke() {
    // Packet 4 proof is intentionally mixed REPL/private + public:
    // the REPL path creates the exact retained world member first, then the
    // public control surface follows up on that same retained participant.
    // This is not proof of pure public root
    // `substrate agent start --backend cli:codex-world --scope world` ->
    // public `substrate agent turn --backend cli:codex-world`.
    // SPEC-30 keeps that root-start path host-first without eager world-member
    // slot allocation at start return, and
    // `public_root_start_world_scope_starts_attached_host_session_with_world_binding_truth`
    // remains the authority for that boundary.
    let fixture = AgentControlFixture::new();
    fixture.init_workspace();
    fixture.write_runtime_inventory_with_member_backend_and_world_dispatch(
        Some("codex-world"),
        true,
        &["spawn_world_worker", "continue_world_worker"],
        &["retained"],
        &["cli:codex-world"],
    );

    let socket_home = tempfile::Builder::new()
        .prefix("sac-world-submit-")
        .tempdir_in("/tmp")
        .expect("socket tempdir");
    let socket_path = socket_home.path().join("world.sock");
    let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
        &socket_path,
        StreamBehavior::Normal,
        vec![MemberDispatchStreamScript::ReadyAndExit {
            session_handle_id: "session-public-world-turn".to_string(),
            exit_code: 0,
        }],
    );
    let records = server.records();
    let mut repl = PtyRepl::spawn_with_world_socket(&fixture, &socket_path);
    repl.wait_for_output("Substrate v", Duration::from_secs(6))
        .expect("banner");
    repl.wait_for_output("substrate>", Duration::from_secs(2))
        .expect("prompt");

    let host_runtime_launch_offset = repl_output_len(&repl);
    repl.send_line("::cli:codex-host start retained host runtime");
    let (orchestration_session_id, owner_participant_id) = wait_for_shell_owned_session_ready(
        &fixture,
        &repl,
        host_runtime_launch_offset,
        Duration::from_secs(5),
    );

    // `ReadyAndExit` is the Packet 4 bootstrap model here: the private REPL
    // turn surfaces the retained participant plus resumable session handle and
    // then exits cleanly, so later proof must come from typed submit follow-up
    // rather than a still-live bootstrap process.
    repl.send_line("::cli:codex-world member targeted first turn");
    wait_for_min_member_dispatch_requests(&records, 1, Duration::from_secs(5));
    let parked_members = wait_for_bootstrap_exited_parked_world_member_count(
        &fixture,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );

    let owner_pid = fixture.load_orchestration_session(&orchestration_session_id)["shell_owner_pid"]
        .as_u64()
        .expect("owner pid") as u32;
    let member = &parked_members[0];
    let member_participant_id = member
        .get("participant_id")
        .and_then(Value::as_str)
        .expect("member participant_id")
        .to_string();
    wait_for_private_prompt_transport_path(
        &fixture.substrate_home,
        &orchestration_session_id,
        &member_participant_id,
        Duration::from_secs(5),
    );
    let member_orchestrator_participant_id = member
        .get("orchestrator_participant_id")
        .and_then(Value::as_str)
        .expect("member orchestrator_participant_id")
        .to_string();
    assert_eq!(
        member_orchestrator_participant_id, owner_participant_id,
        "the retained world member must stay linked to the exact authoritative owner participant"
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

    let turn_output = fixture
        .command()
        .current_dir(&fixture.workspace_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .args([
            "agent",
            "turn",
            "--session",
            &orchestration_session_id,
            "--backend",
            "cli:codex-world",
            "--prompt",
            "continue in world",
            "--json",
        ])
        .output()
        .expect("run public world turn");
    assert!(
        turn_output.status.success(),
        "public world turn should succeed on Linux: {turn_output:?}"
    );
    let turn_records = parse_ndjson_output(&turn_output);
    let turn_json = find_ndjson_record(&turn_records, "completed");
    assert_eq!(
        turn_json.get("action").and_then(Value::as_str),
        Some("turn")
    );
    assert_eq!(
        turn_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id.as_str())
    );
    assert_eq!(
        turn_json.get("backend_id").and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        turn_json.get("turn_outcome").and_then(Value::as_str),
        Some("success")
    );
    assert_eq!(
        turn_json.get("session_posture").and_then(Value::as_str),
        Some("active")
    );

    wait_for_min_member_turn_submit_requests(&records, 1, Duration::from_secs(5));
    let parked_members = wait_for_bootstrap_exited_parked_world_member_count(
        &fixture,
        &orchestration_session_id,
        1,
        Duration::from_secs(5),
    );
    assert_eq!(
        parked_members[0].get("agent_id").and_then(Value::as_str),
        Some("codex-world")
    );
    assert_eq!(
        parked_members[0].get("backend_id").and_then(Value::as_str),
        Some("cli:codex-world")
    );
    assert_eq!(
        parked_members[0]
            .pointer("/internal/resolved_agent_kind")
            .and_then(Value::as_str),
        Some("codex"),
        "world member persistence must keep canonical runtime-family spelling separate from alias identity"
    );
    assert_eq!(
        parked_members[0]
            .pointer("/internal/uaa_session_id")
            .and_then(Value::as_str),
        Some("session-public-world-turn"),
        "public routing must retain the surfaced session handle after the mixed REPL/private bootstrap turn exits cleanly"
    );

    let guard = records.lock().expect("lock world-service records");
    assert_eq!(
        guard.member_turn_submit_requests.len(),
        1,
        "public world follow-up must submit exactly one typed member turn request: {guard:#?}"
    );
    assert!(
        guard.execute_cancel_requests.is_empty(),
        "bootstrap-exit follow-up proof must not rely on a held-open member runtime being cancelled later: {guard:#?}"
    );
    let submit = &guard.member_turn_submit_requests[0];
    assert_eq!(submit.orchestration_session_id, orchestration_session_id);
    assert_eq!(submit.participant_id, member_participant_id);
    assert_eq!(submit.orchestrator_participant_id, owner_participant_id);
    assert_eq!(submit.backend_id, "cli:codex-world");
    assert_eq!(submit.world_id, world_id);
    assert_eq!(submit.world_generation, world_generation);
    assert_eq!(submit.prompt, "continue in world");
    drop(guard);

    assert!(
        String::from_utf8_lossy(&turn_output.stdout)
            .contains("__MEMBER_TURN_SUBMIT_STUB__ continue in world"),
        "public world follow-up must surface typed submit output: {turn_output:?}"
    );

    repl.send_line("exit");
    let (_code, _out) = repl.shutdown_graceful(Duration::from_secs(3));
    terminate_pid(owner_pid);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_world_retained_cancelled_snapshot_preserves_explicit_terminal_truth() {
    let fixture = AgentControlFixture::new_selected();
    fixture.init_workspace_selected();
    fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));

    let ts = "2026-06-02T00:00:00Z";
    write_orchestration_session(
        &fixture,
        "codex",
        "sess_world_cancelled",
        Some("orch_world_cancelled"),
        "invalidated",
        Some("world-17"),
        Some(2),
        ts,
    );
    write_runtime_participant(
        &fixture,
        "orch_world_cancelled",
        "codex",
        "sess_world_cancelled",
        "invalidated",
        false,
        Some("uaa-world-cancelled-parent"),
        None,
        ts,
    );
    write_world_member_participant(
        &fixture,
        "ash_world_cancelled",
        "codex-world",
        "sess_world_cancelled",
        "orch_world_cancelled",
        "world-17",
        2,
        "invalidated",
        false,
        Some("uaa-world-cancelled-member"),
        ts,
    );

    let session_path =
        canonical_orchestration_session_path(&fixture.substrate_home, "sess_world_cancelled");
    let mut session = read_json_file(&session_path);
    session["invalidation_reason"] = json!("cancelled");
    write_json_file(&session_path, &session);

    let member_path = canonical_participant_manifest_path(
        &fixture.substrate_home,
        "sess_world_cancelled",
        "ash_world_cancelled",
    );
    let mut member = read_json_file(&member_path);
    member["internal"]["latest_run_id"] = Value::Null;
    member["internal"]["terminal_observed_at"] = json!(ts);
    member["internal"]["termination_reason"] = json!("cancelled");
    write_json_file(&member_path, &member);

    let snapshot = session_state_snapshot(&fixture);
    let snapshot_row = snapshot
        .iter()
        .find(|row| {
            row.get("orchestration_session_id").and_then(Value::as_str)
                == Some("sess_world_cancelled")
        })
        .expect("cancelled world session snapshot row");
    assert_eq!(
        snapshot_row.get("state").and_then(Value::as_str),
        Some("invalidated")
    );
    assert_eq!(
        snapshot_row.get("posture").and_then(Value::as_str),
        Some("terminal")
    );
    assert_eq!(
        snapshot_row
            .get("active_participant_state")
            .and_then(Value::as_str),
        Some("invalidated")
    );

    let persisted_session = fixture.load_orchestration_session("sess_world_cancelled");
    assert_eq!(
        persisted_session
            .get("invalidation_reason")
            .and_then(Value::as_str),
        Some("cancelled")
    );
    assert_eq!(
        persisted_session.get("world_id").and_then(Value::as_str),
        Some("world-17")
    );
    assert_eq!(
        persisted_session
            .get("world_generation")
            .and_then(Value::as_u64),
        Some(2)
    );

    let persisted_member = fixture.load_participant("sess_world_cancelled", "ash_world_cancelled");
    assert_eq!(
        persisted_member.get("state").and_then(Value::as_str),
        Some("invalidated")
    );
    assert_eq!(
        persisted_member
            .pointer("/internal/termination_reason")
            .and_then(Value::as_str),
        Some("cancelled")
    );
    assert_eq!(
        persisted_member
            .pointer("/internal/terminal_observed_at")
            .and_then(Value::as_str),
        Some(ts)
    );
    assert_eq!(
        persisted_member.get("world_id").and_then(Value::as_str),
        Some("world-17")
    );
    assert_eq!(
        persisted_member
            .get("world_generation")
            .and_then(Value::as_u64),
        Some(2)
    );
}

#[test]
#[serial]
fn public_root_start_world_scope_starts_attached_host_session_with_world_binding_truth() {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::{FileTypeExt as _, OpenOptionsExt as _};
        let fixture = AgentControlFixture::new_with_fake_codex(|dir| {
            let path = write_fake_codex_script_with_finite_start(dir);
            let source = fs::read_to_string(&path).unwrap();
            let terminal = source
                .lines()
                .find(|line| line.contains(r#""type":"turn.completed""#))
                .unwrap();
            assert_eq!(source.matches(terminal).count(), 1);
            // Observe the real accepted Start before its native terminal fact.
            // A finite fallback also drains the fixture if its observer fails.
            let wait = format!("  attempts=0\n  while [ ! -f '{}' ]; do\n    attempts=$((attempts + 1))\n    [ \"$attempts\" -le 1500 ] || exit 74\n    sleep 0.02\n  done\n", dir.join("world-start.release").display());
            fs::write(
                &path,
                source.replacen(terminal, &format!("{wait}{terminal}"), 1),
            )
            .unwrap();
            path
        });
        fixture.init_workspace();
        fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));
        admit_controlled_gateway_fixture(&fixture, true);
        let socket_path = fixture.fake_codex.parent().unwrap().join("world.sock");
        let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
            &socket_path,
            StreamBehavior::Normal,
            vec![],
        );
        let service_records = server.records();
        let prompt = "observe genuine active World Start ownership";
        // Same invocation settings as the maintained fixture driver, with this
        // exact controlled service socket and a directly owned public Child.
        let mut child = std::process::Command::new(binary_path())
            .arg("--install-prefix")
            .arg(&fixture.substrate_home)
            .env("HOME", &fixture.home)
            .env("USERPROFILE", &fixture.home)
            .env("SUBSTRATE_HOME", &fixture.substrate_home)
            .env(
                "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
                &fixture.fake_world_deps_bin,
            )
            .env("SUBSTRATE_MANAGER_MANIFEST", manager_manifest_path())
            .env("SHIM_TRACE_LOG", fixture.trace_path())
            .env("TMPDIR", support::common::shared_tmpdir())
            .env_remove("SHIM_ORIGINAL_PATH")
            .env_remove("SUBSTRATE_WORLD")
            .env_remove("SUBSTRATE_WORLD_ENABLED")
            .env_remove("SUBSTRATE_WORLD_ID")
            .env("SUBSTRATE_OVERRIDE_WORLD", "disabled")
            .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
            .current_dir(&fixture.workspace_root)
            .args([
                "agent",
                "start",
                "--backend",
                "cli:codex-world",
                "--scope",
                "world",
                "--prompt",
                prompt,
                "--json",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel();
        let stdout_reader = thread::spawn(move || {
            let mut records = Vec::new();
            for line in std::io::BufReader::new(stdout).lines() {
                let line = line.unwrap();
                if line.trim().is_empty() {
                    continue;
                }
                let record: Value = serde_json::from_str(line.trim()).unwrap();
                records.push(record.clone());
                let _ = tx.send(record);
            }
            records
        });
        let stderr_reader = thread::spawn(move || {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::BufReader::new(stderr), &mut text).unwrap();
            text
        });
        let observation = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let accepted = rx
                .recv_timeout(Duration::from_secs(15))
                .expect("accepted before native completion");
            assert_eq!(accepted["kind"], "accepted");
            assert_eq!(accepted["backend_id"], "cli:codex-world");
            assert_eq!(accepted["scope"], "world");
            let session = accepted["orchestration_session_id"].as_str().unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let active = loop {
                let root = read_json_file(
                    &fixture
                        .substrate_home
                        .join("authority-v1/state-root-v1.json"),
                );
                assert_eq!(root["schema_version"], 3);
                let entry = &root["session_namespace_map"][session];
                if entry["kind"] == "Authority"
                    && entry["value"]["lifecycle_posture"]["kind"] == "ActiveAttached"
                    && fixture.fake_codex_stdin_path(1).exists()
                    && fixture.read_fake_codex_stdin(1).contains(prompt)
                {
                    break entry["value"].clone();
                }
                assert!(
                    child.try_wait().unwrap().is_none(),
                    "Start exited before active observation"
                );
                assert!(
                    Instant::now() < deadline,
                    "active HSA and real native input must be observed: {root}"
                );
                thread::sleep(Duration::from_millis(20));
            };
            assert!(
                child.try_wait().unwrap().is_none(),
                "Start must still await native completion"
            );
            assert_eq!(active["lifecycle_posture"]["kind"], "ActiveAttached");
            assert_eq!(
                active["active_authoritative_participant_id"],
                accepted["participant_id"]
            );
            assert_eq!(
                active["world_binding"],
                json!({"world_id":"wld_stub_0001","world_generation":0})
            );
            assert_eq!(
                active["authoritative_participant_lineage"],
                json!([accepted["participant_id"]])
            );
            assert_eq!(active["retained_worker_refs"], json!([]));
            let contract = load_current_hsa_host_attach_contract(&fixture, session);
            assert_eq!(contract["backend_id"], "cli:codex-host");
            assert_eq!(contract["execution_scope"]["kind"], "Host");
            let env = fixture.read_fake_codex_env(1);
            assert_eq!(
                env.get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT_BOUND")
                    .map(String::as_str),
                Some("1")
            );
            let endpoint = env.get("SUBSTRATE_AGENT_TOOLBOX_ENDPOINT").unwrap();
            let toolbox = endpoint.strip_prefix("unix://").unwrap();
            assert!(fs::metadata(toolbox).unwrap().file_type().is_socket());
            let initial_args = fixture.read_fake_codex_args(1);
            assert!(initial_args.iter().any(|arg| arg == "exec"));
            assert!(!initial_args.iter().any(|arg| arg == "resume"));
            let provider_args = fs::read(fixture.fake_codex_args_path(1)).unwrap();
            let provider_stdin = fs::read(fixture.fake_codex_stdin_path(1)).unwrap();
            assert!(!fixture.fake_codex_args_path(2).exists());
            assert!(
                !canonical_orchestration_session_path(&fixture.substrate_home, session).exists()
            );
            let guard = service_records.lock().unwrap();
            assert_eq!(guard.persistent_start_sessions.len(), 1);
            let shared = guard.persistent_start_sessions[0]
                .shared_world
                .as_ref()
                .unwrap();
            assert_eq!(shared.orchestration_session_id, session);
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
            let proof = json!({"accepted":accepted,"authority":active,"contract":contract,
                "native_toolbox_endpoint":endpoint,"shared_world_request":shared,
                "provider_args":provider_args,"provider_stdin":provider_stdin,"provider_input_count":1});
            println!("CURRENT_HSA_WORLD_START_ACTIVE {}", proof);
            proof
        }));
        // Always release and reap our command before propagating an observation
        // assertion. Only this directly owned Child is eligible for fallback kill.
        let release = fixture
            .fake_codex
            .parent()
            .unwrap()
            .join("world-start.release");
        let released = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&release)
            .map(drop);
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut forced = false;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                forced = true;
                child
                    .kill()
                    .expect("terminate only owned public Child fallback");
                break child.wait().unwrap();
            }
            thread::sleep(Duration::from_millis(20));
        };
        let _ = child.wait().unwrap();
        let records = stdout_reader.join().unwrap();
        let stderr = stderr_reader.join().unwrap();
        println!(
            "CURRENT_HSA_WORLD_START_CLOSEOUT {}",
            json!({"records":records,"stderr":stderr,
            "status":status.code(),"forced_owned_child_cleanup":forced,"released":released.is_ok()})
        );
        let observed = match observation {
            Ok(proof) => proof,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        assert!(
            released.is_ok() && !forced && status.success(),
            "normal finite closeout: {records:?}\n{stderr}"
        );
        let session = observed["accepted"]["orchestration_session_id"]
            .as_str()
            .unwrap();
        let completed = find_ndjson_record(&records, "completed");
        assert_eq!(records.first(), Some(&observed["accepted"]));
        assert_eq!(records.last(), Some(completed));
        assert_eq!(completed["backend_id"], "cli:codex-world");
        assert_eq!(completed["orchestration_session_id"], session);
        assert_eq!(
            completed["participant_id"],
            observed["accepted"]["participant_id"]
        );
        assert_eq!(completed["turn_outcome"], "success");
        let settled = fixture.load_hsa_authority(session);
        assert_eq!(settled["lifecycle_posture"]["kind"], "ParkedResumable");
        assert_eq!(
            settled["world_binding"],
            observed["authority"]["world_binding"]
        );
        assert_eq!(
            settled["active_authoritative_participant_id"],
            observed["accepted"]["participant_id"]
        );
        let objects = settled["internal_resume_handle_refs"].as_array().unwrap().iter()
            .map(|reference| json!({"reference":reference,"object":fixture.load_hsa_object(reference)}))
            .collect::<Vec<_>>();
        println!(
            "CURRENT_HSA_WORLD_START_CONTINUATIONS {}",
            json!({"authority":settled,"objects":objects})
        );
        // World settlement is V3; retain its World source and selected roles.
        // The nested V2 continuation supplies shared exchange data only.
        let world_objects = objects
            .iter()
            .filter(|entry| entry["reference"]["schema_version"] == 3)
            .collect::<Vec<_>>();
        assert_eq!(world_objects.len(), 1);
        let reference = &world_objects[0]["reference"];
        let world = &world_objects[0]["object"];
        assert_eq!(world["schema_version"], 3);
        assert_eq!(world["continuation"]["schema_version"], 2);
        assert_eq!(world["continuation"]["state"]["kind"], "Settled");
        assert_eq!(
            world["continuation"]["internal_uaa_session_id"],
            "thread-test"
        );
        assert_eq!(world["continuation"]["orchestration_session_id"], session);
        assert_eq!(
            world["continuation"]["participant_id"],
            observed["accepted"]["participant_id"]
        );
        assert_eq!(world["world_binding"], settled["world_binding"]);
        assert_eq!(world["native_selection"]["backend_id"], "cli:codex-host");
        assert_eq!(
            world["requested_selection"]["backend_id"],
            "cli:codex-world"
        );
        assert_eq!(
            world["work_attention_cut"]["orchestration_session_id"],
            session
        );
        assert_eq!(
            world["work_attention_cut"]["world_binding"],
            settled["world_binding"]
        );
        assert_eq!(
            world["work_attention_cut"]["authority_store_id"],
            settled["workspace_binding"]["authority_store_id"]
        );
        let bytes = fs::read(
            fixture
                .substrate_home
                .join("authority-v1/objects/resume-handle/v3")
                .join(format!("{}.obj", reference["ref_id"].as_str().unwrap())),
        )
        .unwrap();
        use sha2::Digest as _;
        assert_eq!(
            format!("{:x}", sha2::Sha256::digest(&bytes)),
            reference["commitment"]["value"]["digest_hex"]
        );
        assert_eq!(
            json!(fs::read(fixture.fake_codex_args_path(1)).unwrap()),
            observed["provider_args"]
        );
        assert_eq!(
            json!(fs::read(fixture.fake_codex_stdin_path(1)).unwrap()),
            observed["provider_stdin"]
        );
        assert_eq!(
            fs::read_to_string(
                fixture
                    .fake_codex
                    .parent()
                    .unwrap()
                    .join("fake-codex.count")
            )
            .unwrap(),
            "1"
        );
        assert!(!fixture.fake_codex_args_path(2).exists());
        assert!(!canonical_orchestration_session_path(&fixture.substrate_home, session).exists());
        assert_eq!(
            settled["authoritative_participant_lineage"],
            json!([observed["accepted"]["participant_id"]])
        );
        assert_eq!(settled["retained_worker_refs"], json!([]));
        // The native Host and requested World slots are both valid. An
        // unrelated backend must fail before either provider gets input.
        let before_refusal = fs::read(
            fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        )
        .unwrap();
        let refusal = fixture
            .command()
            .current_dir(&fixture.workspace_root)
            .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
            .args([
                "agent",
                "turn",
                "--session",
                session,
                "--backend",
                "cli:claude_code-world",
                "--prompt",
                "reject unrelated backend",
                "--json",
            ])
            .output()
            .unwrap();
        assert_eq!(
            refusal.status.code(),
            Some(2),
            "wrong public slot: {refusal:?}"
        );
        assert!(refusal.stdout.is_empty());
        let refusal_stderr = stderr_text(&refusal);
        assert!(
            refusal_stderr.starts_with("backend_not_in_session:"),
            "{refusal_stderr}"
        );
        assert_eq!(
            fs::read(
                fixture
                    .substrate_home
                    .join("authority-v1/state-root-v1.json")
            )
            .unwrap(),
            before_refusal
        );
        assert_eq!(
            fs::read_to_string(
                fixture
                    .fake_codex
                    .parent()
                    .unwrap()
                    .join("fake-codex.count")
            )
            .unwrap(),
            "1"
        );
        assert_eq!(
            json!(fs::read(fixture.fake_codex_args_path(1)).unwrap()),
            observed["provider_args"]
        );
        assert_eq!(
            json!(fs::read(fixture.fake_codex_stdin_path(1)).unwrap()),
            observed["provider_stdin"]
        );
        assert!(!fixture.fake_codex_args_path(2).exists());
        let guard = service_records.lock().unwrap();
        assert_eq!(guard.persistent_start_sessions.len(), 1);
        assert!(
            guard.member_dispatch_requests.is_empty()
                && guard.member_turn_submit_requests.is_empty()
                && guard.execute_cancel_requests.is_empty()
                && guard.persistent_execs.is_empty()
        );
        drop(guard);
        println!(
            "CURRENT_HSA_WORLD_START_SLOT_REFUSAL {}",
            json!({"status":refusal.status.code(),
            "stderr":refusal_stderr,"authority_unchanged":true,"provider_input_count":1})
        );
        println!(
            "CURRENT_HSA_WORLD_START_SETTLED {}",
            json!({"authority":settled,
            "settled_handle":world,"resume_handle_ref":reference,"provider_input_count":1,"active_observation":observed})
        );

        let follow_up = fixture
            .command()
            .current_dir(&fixture.workspace_root)
            .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
            .args([
                "agent",
                "turn",
                "--session",
                session,
                "--backend",
                "cli:codex-host",
                "--prompt",
                "resume the native Host",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(
            follow_up.status.success(),
            "native Host Turn: {follow_up:?}"
        );
        let frames = parse_ndjson_output(&follow_up);
        let after = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        let successors = after["successor_transition_intent_map"]
            .as_object()
            .unwrap();
        let [resume] = &successors
            .values()
            .filter(|intent| {
                intent["orchestration_session_id"] == session
                    && intent["mode"]["kind"] == "ResumeOneTurn"
            })
            .collect::<Vec<_>>()[..]
        else {
            panic!("expected one World-bound native Host Resume");
        };
        assert_eq!(&resume["resume_handle_ref"], reference);
        assert_eq!(
            resume["source_authoritative_participant_id"],
            observed["accepted"]["participant_id"]
        );
        assert_eq!(resume["state"]["value"]["post_turn"]["kind"], "Applied");
        for kind in ["accepted", "completed"] {
            let frame = find_ndjson_record(&frames, kind);
            assert_eq!(frame["orchestration_session_id"], session);
            assert_eq!(frame["backend_id"], "cli:codex-host");
            assert_eq!(
                frame["participant_id"],
                resume["target_authoritative_participant_id"]
            );
        }
        assert!(fixture.fake_codex_args_path(2).exists());
        assert!(!fixture.fake_codex_args_path(3).exists());
        let guard = service_records.lock().unwrap();
        assert!(guard.member_dispatch_requests.is_empty());
        assert!(guard.member_turn_submit_requests.is_empty());
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));

        #[cfg(target_os = "linux")]
        let output = {
            let socket_home = tempfile::Builder::new()
                .prefix("sac-world-start-")
                .tempdir_in("/tmp")
                .expect("socket tempdir");
            let socket_path = socket_home.path().join("world.sock");
            let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
                &socket_path,
                StreamBehavior::Normal,
                vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                    session_handle_id: "session-public-world-start".to_string(),
                    exit_code_on_cancel: 130,
                }],
            );
            let records = server.records();
            let output = fixture
                .command()
                .current_dir(&fixture.workspace_root)
                .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
                .args([
                    "agent",
                    "start",
                    "--backend",
                    "cli:codex-world",
                    "--scope",
                    "world",
                    "--prompt",
                    "hello",
                    "--json",
                ])
                .output()
                .expect("run public world start");
            let guard = records.lock().expect("lock world-service records");
            assert_eq!(
                guard.persistent_start_sessions.len(),
                1,
                "world-scoped root start must open exactly one shared-world session: {guard:#?}"
            );
            assert_eq!(
            guard.member_dispatch_requests.len(),
            0,
            "world-scoped root start must not create a first world-member conversation: {guard:#?}"
        );
            assert_eq!(
            guard.execute_cancel_requests.len(),
            0,
            "world-scoped root start must not bootstrap and cancel a temporary world member: {guard:#?}"
        );
            drop(guard);
            output
        };

        #[cfg(not(target_os = "linux"))]
        let output = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-world",
            "--scope",
            "world",
            "--prompt",
            "hello",
            "--json",
        ]);
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(
                output.status.code(),
                Some(2),
                "non-Linux world-scoped root start must fail closed: {output:?}"
            );
            let stderr = stderr_text(&output);
            assert!(
                stderr.contains("unsupported_platform_or_posture"),
                "non-Linux world-scoped root start must keep the frozen classifier: {stderr}"
            );
            assert!(
                stderr.contains("supported on Linux only"),
                "non-Linux world-scoped root start must explain the Linux-first rollout: {stderr}"
            );
            return;
        }

        #[cfg(target_os = "linux")]
        {
            assert!(
            output.status.success(),
            "world-scoped root start must succeed through the host-first startup path: {output:?}"
        );
            let start_records = parse_ndjson_output(&output);
            let start_accepted = find_ndjson_record(&start_records, "accepted");
            let start_json = find_ndjson_record(&start_records, "completed");
            assert_eq!(
            start_records
                .first()
                .and_then(|record| record.get("kind"))
                .and_then(Value::as_str),
            Some("accepted"),
            "world-scoped root start must stream acceptance before completion: {start_records:?}"
        );
            assert_eq!(
                start_accepted.get("backend_id").and_then(Value::as_str),
                Some("cli:codex-world")
            );
            assert_eq!(
                start_accepted.get("scope").and_then(Value::as_str),
                Some("world")
            );
            assert_eq!(
                start_json.get("action").and_then(Value::as_str),
                Some("start")
            );
            assert_eq!(
                start_json.get("backend_id").and_then(Value::as_str),
                Some("cli:codex-world")
            );
            assert_eq!(
                start_json.get("turn_outcome").and_then(Value::as_str),
                Some("success")
            );
            assert_eq!(
                start_json.get("session_posture").and_then(Value::as_str),
                Some("active")
            );
            assert_eq!(
                start_json.get("state").and_then(Value::as_str),
                Some("active")
            );
            assert_empty_warnings(start_json);

            let orchestration_session_id = start_json["orchestration_session_id"]
                .as_str()
                .expect("start session id");
            let participant_id = start_json["participant_id"]
                .as_str()
                .expect("start participant id");
            let persisted_session = fixture.load_orchestration_session(orchestration_session_id);
            assert_eq!(
                persisted_session.get("state").and_then(Value::as_str),
                Some("active")
            );
            assert_eq!(
                persisted_session.get("posture").and_then(Value::as_str),
                Some("active_attached")
            );
            assert_eq!(
                persisted_session
                    .get("active_session_handle_id")
                    .and_then(Value::as_str),
                Some(participant_id)
            );
            assert_eq!(
                persisted_session
                    .get("attached_participant_id")
                    .and_then(Value::as_str),
                Some(participant_id)
            );
            assert!(
                persisted_session
                    .get("shell_owner_pid")
                    .and_then(Value::as_u64)
                    .is_some_and(|pid| pid > 0),
                "world-scoped root start must persist a live host owner pid: {persisted_session}"
            );
            assert_eq!(
                persisted_session
                    .pointer("/host_attach_contract/execution_scope")
                    .and_then(Value::as_str),
                Some("host")
            );
            assert_eq!(
                persisted_session
                    .pointer(
                        "/host_attach_contract/attach_launch_knobs/host_execution_client_start"
                    )
                    .and_then(Value::as_str),
                Some("start_now")
            );
            assert_eq!(
                persisted_session
                    .pointer("/host_attach_contract/continuity_uaa_session_id")
                    .and_then(Value::as_str),
                Some("thread-test")
            );
            assert_eq!(
                persisted_session
                    .pointer("/startup_prompt/state")
                    .and_then(Value::as_str),
                Some("completed")
            );
            assert_eq!(
            persisted_session.get("world_id").and_then(Value::as_str),
            Some("wld_stub_0001"),
            "linux world-scoped root start must persist the authoritative world_id from the shared-world launch seam"
        );
            assert_eq!(
            persisted_session.get("world_generation").and_then(Value::as_u64),
            Some(0),
            "linux world-scoped root start must persist the authoritative world_generation from the shared-world launch seam"
        );
            let participant_files = {
                let participants_dir = fixture
                    .substrate_home
                    .join("run/agent-hub/sessions")
                    .join(orchestration_session_id)
                    .join("participants");
                fs::read_dir(&participants_dir)
                    .ok()
                    .map(|entries| {
                        entries
                            .filter_map(Result::ok)
                            .filter(|entry| {
                                entry.path().extension().and_then(|value| value.to_str())
                                    == Some("json")
                            })
                            .count()
                    })
                    .unwrap_or(0)
            };
            assert_eq!(
            participant_files, 1,
            "linux world-scoped root start must persist exactly one host orchestrator participant"
        );
            let participants =
                session_participant_manifests(&fixture.substrate_home, orchestration_session_id);
            assert_eq!(
                participants.len(),
                1,
                "expected exactly one persisted host orchestrator manifest"
            );
            let participant = &participants[0];
            assert_eq!(
                participant.get("role").and_then(Value::as_str),
                Some("orchestrator")
            );
            assert_eq!(
                participant
                    .pointer("/execution/scope")
                    .and_then(Value::as_str),
                Some("host")
            );
            assert_eq!(
                participant.get("backend_id").and_then(Value::as_str),
                Some("cli:codex-host")
            );
            assert_ne!(
                participant.get("state").and_then(Value::as_str),
                Some("stopped"),
                "host-first root start must leave the retained orchestrator live"
            );
            assert_eq!(
                participant
                    .pointer("/internal/uaa_session_id")
                    .and_then(Value::as_str),
                Some("thread-test")
            );
            let start_args = fixture.read_fake_codex_args(1);
            assert!(
            start_args.iter().any(|arg| arg == "exec"),
            "world-scoped root start must still launch the host orchestrator through exec: {start_args:?}"
        );
            assert!(
            !start_args.iter().any(|arg| arg == "resume"),
            "world-scoped root start must not resume a pre-existing host session: {start_args:?}"
        );
            let start_stdin = fixture.read_fake_codex_stdin(1);
            assert!(
            start_stdin.contains("hello"),
            "the inaugural prompt must ride the host orchestrator startup exec stdin payload: {start_stdin:?}"
        );
            let turn_output = fixture
                .command()
                .current_dir(&fixture.workspace_root)
                .args([
                    "agent",
                    "turn",
                    "--session",
                    orchestration_session_id,
                    "--backend",
                    "cli:codex-world",
                    "--prompt",
                    "next",
                    "--json",
                ])
                .output()
                .expect("run pre-attach public world turn");
            assert_eq!(
            turn_output.status.code(),
            Some(2),
            "world follow-up must fail closed until the host allocates a world backend slot: {turn_output:?}"
        );
            let turn_stderr = stderr_text(&turn_output);
            assert!(
                turn_stderr.contains("backend_not_in_session"),
                "world follow-up must fail because no world member slot exists yet: {turn_stderr}"
            );
            assert!(
            !turn_stderr.contains("born_unattached"),
            "host-first world start must not report the old born_unattached posture: {turn_stderr}"
        );
        }
    }
}

#[test]
#[serial]
fn public_root_start_world_scope_reports_requested_backend_and_scope() {
    #[cfg(target_os = "linux")]
    {
        let fixture =
            AgentControlFixture::new_with_fake_codex(write_fake_codex_script_with_finite_start);
        fixture.init_workspace();
        fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));
        admit_controlled_gateway_fixture(&fixture, true);
        let socket_path = fixture.fake_codex.parent().unwrap().join("world.sock");
        let server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
            &socket_path,
            StreamBehavior::Normal,
            vec![],
        );
        let service_records = server.records();
        let prompt = "genuine World Start public identity";
        let output = fixture
            .command()
            .current_dir(&fixture.workspace_root)
            .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
            .args([
                "agent",
                "start",
                "--backend",
                "cli:codex-world",
                "--scope",
                "world",
                "--prompt",
                prompt,
                "--json",
            ])
            .output()
            .expect("run genuine World Start with controlled service");
        assert!(output.status.success(), "current World Start: {output:?}");
        let records = parse_ndjson_output(&output);
        println!("CURRENT_HSA_WORLD_START_RECORDS {}", json!(records));
        let accepted = find_ndjson_record(&records, "accepted");
        let completed = find_ndjson_record(&records, "completed");
        assert_eq!(records.first(), Some(accepted));
        assert_eq!(records.last(), Some(completed));
        assert_eq!(accepted["backend_id"], "cli:codex-world");
        assert_eq!(accepted["scope"], "world");
        assert_eq!(completed["backend_id"], "cli:codex-world");
        assert_eq!(completed["action"], "start");
        assert_eq!(completed["turn_outcome"], "success");
        assert!(completed.get("source_orchestration_session_id").is_none());
        let session = completed["orchestration_session_id"].as_str().unwrap();
        assert_eq!(accepted["orchestration_session_id"], session);
        assert_eq!(accepted["participant_id"], completed["participant_id"]);
        let authority = fixture.load_hsa_authority(session);
        assert_eq!(authority["lifecycle_posture"]["kind"], "ParkedResumable");
        assert_eq!(
            authority["active_authoritative_participant_id"],
            completed["participant_id"]
        );
        assert_eq!(
            authority["world_binding"],
            json!({"world_id":"wld_stub_0001","world_generation":0})
        );
        let contract = load_current_hsa_host_attach_contract(&fixture, session);
        assert_eq!(
            contract.pointer("/attach_launch_knobs/requested_execution_scope/kind"),
            Some(&json!("Host"))
        );
        assert!(fixture
            .read_fake_codex_args(1)
            .iter()
            .any(|arg| arg == "exec"));
        assert!(fixture.read_fake_codex_stdin(1).contains(prompt));
        assert_eq!(
            fs::read_to_string(
                fixture
                    .fake_codex
                    .parent()
                    .unwrap()
                    .join("fake-codex.count")
            )
            .unwrap(),
            "1"
        );
        assert!(!fixture.fake_codex_args_path(2).exists());
        assert!(!canonical_orchestration_session_path(&fixture.substrate_home, session).exists());
        let service = {
            let guard = service_records.lock().unwrap();
            assert_eq!(guard.persistent_start_sessions.len(), 1);
            assert!(guard.member_dispatch_requests.is_empty());
            assert!(guard.member_turn_submit_requests.is_empty());
            assert!(guard.execute_cancel_requests.is_empty());
            assert!(guard.persistent_execs.is_empty());
            let shared = guard.persistent_start_sessions[0]
                .shared_world
                .as_ref()
                .unwrap();
            assert_eq!(shared.orchestration_session_id, session);
            assert!(matches!(
                shared.action,
                transport_api_types::SharedWorldOwnerAction::AttachOrCreate
            ));
            json!({"shared_world_request": shared, "persistent_start_sessions": 1,
                "member_dispatch_requests":0, "member_turn_submit_requests":0,
                "execute_cancel_requests":0, "persistent_execs":0})
        };
        println!(
            "CURRENT_HSA_WORLD_START_PROOF {}",
            json!({
                "records": records, "authority": authority, "contract": contract,
                "provider_input_count":1, "controlled_service": service,
            })
        );
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));

        #[cfg(target_os = "linux")]
        let output = {
            let socket_home = tempfile::Builder::new()
                .prefix("sac-world-start-shape-")
                .tempdir_in("/tmp")
                .expect("socket tempdir");
            let socket_path = socket_home.path().join("world.sock");
            let _server = ReplWorldAgentStub::start_with_member_dispatch_scripts(
                &socket_path,
                StreamBehavior::Normal,
                vec![MemberDispatchStreamScript::ReadyAndHoldUntilCancel {
                    session_handle_id: "session-public-world-start-shape".to_string(),
                    exit_code_on_cancel: 130,
                }],
            );
            fixture
                .command()
                .current_dir(&fixture.workspace_root)
                .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
                .args([
                    "agent",
                    "start",
                    "--backend",
                    "cli:codex-world",
                    "--scope",
                    "world",
                    "--prompt",
                    "hello",
                    "--json",
                ])
                .output()
                .expect("run public world start")
        };

        #[cfg(not(target_os = "linux"))]
        let output = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-world",
            "--scope",
            "world",
            "--prompt",
            "hello",
            "--json",
        ]);
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(
                output.status.code(),
                Some(2),
                "non-Linux world-scoped root start must fail closed: {output:?}"
            );
            return;
        }

        #[cfg(target_os = "linux")]
        {
            assert!(
                output.status.success(),
                "world-scoped root start must succeed once the public seam is wired: {output:?}"
            );
            let records = parse_ndjson_output(&output);
            let accepted = find_ndjson_record(&records, "accepted");
            let start_json = find_ndjson_record(&records, "completed");
            assert!(
                start_json.get("source_orchestration_session_id").is_none(),
                "new world-root births must not advertise a source session: {start_json}"
            );
            assert_eq!(
                start_json.get("action").and_then(Value::as_str),
                Some("start")
            );
            assert_eq!(
                start_json.get("backend_id").and_then(Value::as_str),
                Some("cli:codex-world")
            );
            assert_eq!(accepted.get("scope").and_then(Value::as_str), Some("world"));
            assert_eq!(
                start_json.get("state").and_then(Value::as_str),
                Some("active")
            );
        }
    }
}

#[test]
#[serial]
fn public_command_mode_remains_shell_wrap_not_agent_prompt() {
    let fixture = AgentControlFixture::new_selected();
    fixture.init_workspace_selected();
    fs::write(
        fixture.workspace_root.join(".substrate/workspace.yaml"),
        "world:\n  enabled: false\n",
    )
    .expect("disable world in workspace config");
    fixture.write_runtime_inventory(false);
    fs::write(
        fixture.workspace_root.join(".substrate-profile"),
        "id: test-policy\nname: Test Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: false\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\n",
    )
    .expect("write host-only profile");
    fs::write(
        fixture.substrate_home.join("policy.yaml"),
        "id: test-global-policy\nname: Test Global Policy\nworld_fs:\n  host_visible: true\n  fail_closed:\n    routing: false\n  write:\n    enabled: true\nnet_allowed: []\ncmd_allowed: []\ncmd_denied: []\ncmd_isolated: []\nrequire_approval: false\nallow_shell_operators: true\nlimits:\n  max_memory_mb: null\n  max_cpu_percent: null\n  max_runtime_ms: null\n  max_egress_bytes: null\nmetadata: {}\nagents:\n  allowed_backends:\n    - cli:codex-host\n",
    )
    .expect("write host-only policy");

    let output = fixture
        .selected_command()
        .current_dir(&fixture.workspace_root)
        .args(["-c", "printf shell-wrap"])
        .output()
        .expect("run substrate command");
    assert!(
        output.status.success(),
        "substrate -c must remain ordinary shell wrap mode: {output:?}"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "shell-wrap");
    assert!(
        !stderr_text(&output).contains("missing_prompt_source"),
        "substrate -c must not be reinterpreted as an agent prompt surface: {output:?}"
    );
}

#[test]
#[serial]
fn public_stop_reaches_repl_owned_sessions_through_the_same_private_owner_plane() {
    #[cfg(target_os = "linux")]
    let fixture = AgentControlFixture::new_with_fake_codex(|dir| write_repl_stop_codex(dir, false));
    #[cfg(not(target_os = "linux"))]
    let fixture = AgentControlFixture::new();
    assert_public_stop_reaches_repl(&fixture, false);
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn public_stop_cleans_up_the_live_repl_follow_up() {
    let fixture = AgentControlFixture::new_with_fake_codex(|dir| write_repl_stop_codex(dir, true));
    assert_public_stop_reaches_repl(&fixture, true);
}

#[cfg(target_os = "linux")]
fn write_codex_with_startup_diagnostic(dir: &Path) -> PathBuf {
    let path = write_fake_codex_script_with_finite_start(dir);
    let body = fs::read_to_string(&path).unwrap();
    let warning = include_str!("fixtures/codex_0156_fallback.jsonl")
        .lines()
        .nth(1)
        .unwrap();
    let marker = r#"printf '{"type":"turn.started""#;
    assert_eq!(body.matches(marker).count(), 2);
    fs::write(
        &path,
        body.replace(marker, &format!("printf '%s\\n' '{warning}'\n{marker}")),
    )
    .unwrap();
    path
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_headless_codex_startup_diagnostic_cannot_settle_a_turn() {
    let fixture = AgentControlFixture::new_with_fake_codex(|dir| {
        let path = write_fake_codex_script_with_indeterminate_start_handoff(dir);
        let prefix = include_str!("fixtures/codex_0156_fallback.jsonl")
            .lines()
            .take(2)
            .collect::<Vec<_>>()
            .join("\n");
        let body = fs::read_to_string(&path).unwrap();
        let script = body.strip_suffix("exit 17\n").unwrap();
        // The process exits successfully after the warning, without any turn.
        fs::write(&path, format!("{script}cat <<'JSONL'\n{prefix}\nJSONL\n")).unwrap();
        path
    });
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let args = [
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "uncertain",
        "--json",
    ];
    let output = fixture.run(&args);
    assert!(!output.status.success(), "{output:?}");
    let records = parse_ndjson_output(&output);
    assert_eq!(records[0]["kind"], "accepted");
    assert!(String::from_utf8_lossy(&output.stdout)
        .contains(codex::ThreadEvent::MODEL_METADATA_FALLBACK_NOTICE));
    let failed = find_ndjson_record(&records, "failed");
    assert_eq!(failed["error_code"], "owner_unreachable", "{records:?}");
    assert_eq!(
        failed["message"],
        "startup prompt stream ended before terminal completion"
    );
    assert!(records.iter().all(|record| record["kind"] != "completed"));

    // The thread was registered before EOF. An exact retry joins the
    // unresolved Start and must not reach a second native submission.
    let retry = fixture.run(&args);
    assert_eq!(retry.status.code(), Some(2), "{retry:?}");
    assert!(retry.stdout.is_empty());
    assert_eq!(
        stderr_text(&retry),
        "owner_unreachable: durable Start remains in progress; the real prompt was not replayed\n"
    );
    assert!(!fixture.fake_codex_args_path(2).exists());
    assert!(fixture.fake_codex_args_path(1).exists());
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn test_headless_codex_startup_diagnostic() {
    let fixture = AgentControlFixture::new_with_fake_codex(write_codex_with_startup_diagnostic);
    fixture.init_workspace();
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(&fixture, true);
    let start = fixture.run(&[
        "agent",
        "start",
        "--backend",
        "cli:codex-host",
        "--prompt",
        "first",
        "--json",
    ]);
    assert!(start.status.success(), "{start:?}");
    let records = parse_ndjson_output(&start);
    let session = find_ndjson_record(&records, "completed")["orchestration_session_id"]
        .as_str()
        .unwrap();
    let turn = fixture.run(&[
        "agent",
        "turn",
        "--session",
        session,
        "--backend",
        "cli:codex-host",
        "--prompt",
        "next",
        "--json",
    ]);
    assert!(turn.status.success(), "{turn:?}");
    let resumed = parse_ndjson_output(&turn);
    find_ndjson_record(&resumed, "completed");
    for output in [&start, &turn] {
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            text.matches(codex::ThreadEvent::MODEL_METADATA_FALLBACK_NOTICE)
                .count(),
            1,
            "{text}"
        );
        assert!(
            !text.contains("agent_wrapper_error") && !text.contains("item_0"),
            "{text}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[serial]
fn repl_exit_commits_stop_after_a_completed_host_follow_up() {
    let fixture = AgentControlFixture::new_with_fake_codex(write_codex_with_startup_diagnostic);
    fixture.init_workspace();
    fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));
    admit_controlled_gateway_fixture(&fixture, true);
    let mut repl = PtyRepl::spawn(&fixture);
    repl.wait_for_output("substrate>", Duration::from_secs(10))
        .expect("initial prompt");
    repl.send_line("::cli:codex-host start retained host runtime");
    let root_path = fixture
        .substrate_home
        .join("authority-v1/state-root-v1.json");
    let deadline = Instant::now() + Duration::from_secs(25);
    let session = loop {
        if root_path.exists() {
            let root = read_json_file(&root_path);
            if let Some((id, _)) = root["attached_repl_turns"].as_object().and_then(|turns| {
                turns
                    .iter()
                    .find(|(_, turn)| turn["inaugural_terminal"]["exit_code"] == 0)
            }) {
                break id.clone();
            }
        }
        assert!(Instant::now() < deadline, "inaugural turn did not settle");
        thread::sleep(Duration::from_millis(25));
    };
    repl.send_line("::cli:codex-host complete one follow-up");
    repl.wait_for_output("targeted follow-up turn completed", Duration::from_secs(25))
        .expect("follow-up completion");
    let before = fixture.load_hsa_authority(&session);
    assert_eq!(before["lifecycle_posture"]["kind"], "ActiveAttached");
    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(20));
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&output));
    let output = String::from_utf8_lossy(&output);
    // Attached follow-ups render only event.text. The diagnostic must never
    // become a second answer or duplicate the initial status line.
    assert_eq!(
        output
            .matches(codex::ThreadEvent::MODEL_METADATA_FALLBACK_NOTICE)
            .count(),
        1,
        "{output}"
    );
    assert_eq!(
        output.matches("follow-up prompt success").count(),
        1,
        "{output}"
    );
    assert!(
        !output.contains("Codex event error") && !output.contains("item_0"),
        "{output}"
    );
    let after = fixture.load_hsa_authority(&session);
    assert_eq!(after["lifecycle_posture"]["kind"], "Terminal");
    let root = read_json_file(&root_path);
    let stops = root["stop_transaction_map"].as_object().unwrap();
    assert_eq!(stops.len(), 1);
    let stop = stops.values().next().unwrap();
    assert_eq!(stop["orchestration_session_id"], session);
    assert_eq!(stop["state"]["kind"], "Completed");
    assert_eq!(
        stop["state"]["value"]["delivery_accepted_by_participant_id"],
        before["active_authoritative_participant_id"]
    );
}

#[cfg(target_os = "linux")]
fn write_repl_stop_codex(dir: &Path, follow_up: bool) -> PathBuf {
    let path = if follow_up {
        write_fake_codex_script_with_finite_start(dir)
    } else {
        write_fake_codex_script(dir)
    };
    let mut script = fs::read_to_string(&path).expect("read existing Codex fixture");
    let stdin = "cat > \"$SCRIPT_DIR/fake-codex-$count.stdin\"";
    assert_eq!(script.matches(stdin).count(), 1);
    script = script.replace(
        stdin,
        &format!("printf '%s' \"$$\" > \"$SCRIPT_DIR/fake-codex-$count.pid\"\n{stdin}"),
    );
    if follow_up {
        let start = script
            .find("\nprintf '{\"type\":\"thread.resumed\"")
            .unwrap();
        let reply = script[start..]
            .find("\nprintf '{\"type\":\"item.completed\"")
            .unwrap();
        script.truncate(start + reply);
        script.push_str("\ntrap 'exit 0' INT TERM\nwhile :; do sleep 1; done\n");
    }
    fs::write(&path, script).expect("write observable Codex fixture");
    path
}

fn assert_public_stop_reaches_repl(fixture: &AgentControlFixture, _follow_up: bool) {
    #[cfg(target_os = "linux")]
    fixture.init_workspace();
    #[cfg(target_os = "linux")]
    fixture.write_runtime_inventory_with_member_backend(Some("codex-world"));
    #[cfg(not(target_os = "linux"))]
    fixture.write_runtime_inventory(false);
    admit_controlled_gateway_fixture(fixture, true);

    let mut repl = PtyRepl::spawn(fixture);
    repl.wait_for_output("Substrate v", Duration::from_secs(2))
        .expect("repl banner");
    repl.wait_for_output("substrate>", Duration::from_secs(10))
        .unwrap_or_else(|| {
            let output = repl.output.lock().expect("REPL output");
            panic!("no initial prompt: {}", String::from_utf8_lossy(&output));
        });
    repl.send_line("::cli:codex-host start retained host runtime");
    repl.wait_for_output(
        "shell-owned orchestrator session is ready via retained attached control ownership",
        Duration::from_secs(20),
    )
    .unwrap_or_else(|| {
        let output = repl.output.lock().expect("REPL output");
        panic!(
            "runtime did not become ready: {}",
            String::from_utf8_lossy(&output)
        );
    });
    #[cfg(target_os = "linux")]
    let (orchestration_session_id, participant_id, endpoint) = {
        let root = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        let sessions = root["session_namespace_map"]
            .as_object()
            .expect("HSA sessions");
        assert_eq!(sessions.len(), 1, "one authority-managed REPL session");
        let (session, entry) = sessions.iter().next().unwrap();
        assert_eq!(entry["kind"], "Authority");
        let authority = &entry["value"];
        assert_eq!(authority["orchestration_session_id"], *session);
        assert_eq!(authority["lifecycle_posture"]["kind"], "ActiveAttached");
        let participant = authority["active_authoritative_participant_id"]
            .as_str()
            .expect("exact REPL owner");
        // The live REPL binds its socket at Start. Its passive registrations
        // can advance the delivery revision before the prompt becomes ready.
        let intent = authority["origin"]["value"]["intent_id"]
            .as_str()
            .expect("Start identity");
        let start = &root["transition_intent_map"][intent];
        assert_eq!(start["orchestration_session_id"], *session);
        assert_eq!(start["target_authoritative_participant_id"], participant);
        assert_eq!(start["state"]["kind"], "Applied");
        let applied = &start["state"]["value"];
        assert_eq!(applied["active_authoritative_participant_id"], participant);
        let mut address = authority.clone();
        address["authority_revision"] = applied["authority_revision_after"].clone();
        (
            session.clone(),
            participant.to_owned(),
            current_hsa_stop_endpoint(fixture, &address),
        )
    };
    #[cfg(not(target_os = "linux"))]
    let (orchestration_session_id, endpoint) = {
        let (session, participant) =
            wait_for_single_active_session(fixture, Duration::from_secs(5));
        let endpoint = stop_transport_path(&fixture, &session, &participant);
        (session, endpoint)
    };
    assert!(
        wait_for_path(&endpoint, Duration::from_secs(5)),
        "REPL-owned sessions must publish the exact private Stop endpoint: {endpoint:?}"
    );
    #[cfg(target_os = "linux")]
    let process = {
        if _follow_up {
            let root_path = fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json");
            let deadline = Instant::now() + Duration::from_secs(20);
            while read_json_file(&root_path)["attached_repl_turns"][&orchestration_session_id]
                .is_null()
            {
                assert!(
                    Instant::now() < deadline,
                    "inaugural REPL attempt did not settle"
                );
                thread::sleep(Duration::from_millis(25));
            }
            repl.send_line("::cli:codex-host hold the current native follow-up");
        }
        let attempt = if _follow_up { 2 } else { 1 };
        let native = fixture
            .fake_codex
            .parent()
            .unwrap()
            .join(format!("fake-codex-{attempt}.pid"));
        assert!(
            wait_for_path(&native, Duration::from_secs(30)),
            "native attempt was never launched"
        );
        let pid = fs::read_to_string(native).unwrap().parse::<u32>().unwrap();
        assert!(
            pid_is_alive(pid),
            "the exact native attempt must still be live"
        );
        pid
    };
    let stop_output = fixture.run(&[
        "agent",
        "stop",
        "--session",
        &orchestration_session_id,
        "--json",
    ]);
    assert!(
        stop_output.status.success(),
        "public Stop across the authenticated REPL endpoint: {stop_output:?}; REPL: {}",
        String::from_utf8_lossy(&repl.output.lock().expect("REPL output"))
    );
    let stop_json = parse_json_output(&stop_output);
    assert_eq!(
        stop_json.get("action").and_then(Value::as_str),
        Some("stop")
    );
    assert_eq!(
        stop_json
            .get("orchestration_session_id")
            .and_then(Value::as_str),
        Some(orchestration_session_id.as_str())
    );
    #[cfg(target_os = "linux")]
    {
        assert!(
            wait_for_pid_exit(process, Duration::from_secs(5)),
            "claimed Terminal before the exact native attempt stopped"
        );
        assert_eq!(stop_json["participant_id"], participant_id);
        assert_eq!(stop_json["state"], "terminal");
        let terminal = fixture.load_hsa_authority(&orchestration_session_id);
        assert_eq!(terminal["lifecycle_posture"]["kind"], "Terminal");
        let root = read_json_file(
            &fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        );
        let stops = root["stop_transaction_map"]
            .as_object()
            .expect("HSA Stop transactions");
        assert_eq!(stops.len(), 1);
        let stop = stops.values().next().unwrap();
        assert_eq!(stop["orchestration_session_id"], orchestration_session_id);
        assert_eq!(stop["authoritative_participant_id"], participant_id);
        assert_eq!(stop["state"]["kind"], "Completed");
        assert_eq!(
            stop["state"]["value"]["delivery_accepted_by_participant_id"],
            participant_id
        );
    }
    #[cfg(not(target_os = "linux"))]
    assert_eq!(
        fixture
            .load_orchestration_session(&orchestration_session_id)
            .get("state")
            .and_then(Value::as_str),
        Some("stopped"),
        "REPL-owned public stop must drive the same authoritative terminal session state"
    );

    repl.send_line("exit");
    let (code, output) = repl.shutdown_graceful(Duration::from_secs(5));
    assert_eq!(
        code,
        0,
        "repl should still exit cleanly after public stop:\n{}",
        String::from_utf8_lossy(&output)
    );
}

#[cfg(target_os = "linux")]
fn current_hsa_stop_commitment(value: &Value) -> Value {
    use sha2::{Digest as _, Sha256};

    // CanonicalJsonV1 sorts object keys and uses only lowercase Unicode escapes
    // for control characters. These contract projections contain no floats.
    fn canonical(value: &Value) -> String {
        match value {
            Value::Object(object) => {
                let sorted = object.iter().collect::<BTreeMap<_, _>>();
                format!(
                    "{{{}}}",
                    sorted
                        .into_iter()
                        .map(|(key, value)| format!(
                            "{}:{}",
                            canonical(&json!(key)),
                            canonical(value)
                        ))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }
            Value::Array(values) => format!(
                "[{}]",
                values.iter().map(canonical).collect::<Vec<_>>().join(",")
            ),
            Value::String(string) => {
                let mut encoded = String::from("\"");
                for character in string.chars() {
                    match character {
                        '"' => encoded.push_str("\\\""),
                        '\\' => encoded.push_str("\\\\"),
                        character if character <= '\u{1f}' => {
                            encoded.push_str(&format!("\\u00{:02x}", character as u32));
                        }
                        character => encoded.push(character),
                    }
                }
                encoded.push('"');
                encoded
            }
            _ => serde_json::to_string(value).expect("encode integral canonical projection"),
        }
    }
    json!({"kind": "CanonicalSha256", "value": {"digest_hex": format!("{:x}", Sha256::digest(canonical(value).as_bytes()))}})
}

#[cfg(target_os = "linux")]
fn current_hsa_stop_authority_commitment(authority: &Value) -> Value {
    let fields = [
        "schema_version",
        "orchestration_session_id",
        "shell_trace_session_id",
        "authority_revision",
        "origin",
        "authoritative_participant_lineage",
        "active_authoritative_participant_id",
        "workspace_binding",
        "world_binding",
        "host_attach_contract_ref",
        "retained_worker_refs",
        "internal_resume_handle_refs",
        "lifecycle_posture",
        "current_policy_ref",
        "current_policy_revision",
    ];
    let projection = fields
        .into_iter()
        .map(|key| {
            (
                key.to_string(),
                authority
                    .get(key)
                    .expect("declared authority hash field")
                    .clone(),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    current_hsa_stop_commitment(&Value::Object(projection))
}

#[cfg(target_os = "linux")]
fn current_hsa_stop_endpoint(fixture: &AgentControlFixture, authority: &Value) -> PathBuf {
    use sha2::{Digest as _, Sha256};

    fn digest(domain: &str, parts: &[&[u8]]) -> String {
        let mut hash = Sha256::new();
        hash.update(domain.as_bytes());
        for part in parts {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        format!("{:x}", hash.finalize())
    }
    let store = authority["workspace_binding"]["authority_store_id"]
        .as_str()
        .expect("store id");
    let session = authority["orchestration_session_id"]
        .as_str()
        .expect("session id");
    let participant = authority["active_authoritative_participant_id"]
        .as_str()
        .expect("active participant");
    let episode = format!(
        "hee_{}",
        &digest(
            "substrate.host-execution-episode.identity.v1",
            &[
                store.as_bytes(),
                session.as_bytes(),
                participant.as_bytes(),
                b"synthetic-or-recovered",
                format!("durable-private-owner:{participant}").as_bytes()
            ],
        )[..32]
    );
    let home = fixture.substrate_home.as_os_str().as_encoded_bytes();
    let uid = unsafe { libc::geteuid() };
    let uid_bytes = uid.to_be_bytes();
    let namespace = digest(
        "substrate.host-execution-episode.private-store-path.v1",
        &[home, &uid_bytes, store.as_bytes()],
    );
    let revision = authority["authority_revision"]
        .as_u64()
        .expect("authority revision")
        .to_be_bytes();
    let endpoint = digest(
        "substrate.host-execution-episode.private-endpoint-path.v1",
        &[
            home,
            &uid_bytes,
            store.as_bytes(),
            session.as_bytes(),
            participant.as_bytes(),
            episode.as_bytes(),
            &revision,
            b"stop",
            b"stop",
        ],
    );
    let name = format!("{}.stop.sock", &endpoint[..32]);
    let preferred = fixture
        .substrate_home
        .join("run/host-episodes")
        .join(format!("u{uid}"))
        .join(&namespace[..16])
        .join("stop")
        .join(&name);
    if preferred.as_os_str().len() <= PRIVATE_STOP_UNIX_PATH_MAX {
        preferred
    } else {
        PathBuf::from(format!("/tmp/substrate-host-episodes-u{uid}"))
            .join(&namespace[..16])
            .join("stop")
            .join(name)
    }
}

#[cfg(target_os = "linux")]
fn current_hsa_stop_request(intent: &Value) -> Value {
    json!({"version": 2, "action": "stop", "hsa_stop": {
        "schema_version": 1,
        "authority_store_id": intent["authority_store_id"],
        "bootstrap_home": intent["bootstrap_home"],
        "orchestration_session_id": intent["orchestration_session_id"],
        "intent_id": intent["intent_id"], "request_id": intent["request_id"],
        "payload_commitment": intent["payload_commitment"],
        "authority_revision": intent["authority_before"]["authority_revision"],
        "authority_record_commitment": intent["authority_record_commitment_before"],
        "authoritative_participant_id": intent["authoritative_participant_id"],
    }})
}

#[cfg(target_os = "linux")]
fn write_fake_codex_script_with_held_stop_transport_turn(dir: &Path) -> PathBuf {
    // Reuse the existing active-Stop protocol fixture, adding input evidence and
    // a finite first turn. Only the deliberate second provider input stays held.
    let path = write_fake_codex_script_with_active_reattach_for_stop(dir);
    let source = fs::read_to_string(&path).expect("read active Stop fixture");
    assert_eq!(source.matches("cat >/dev/null\n").count(), 1);
    assert_eq!(source.matches("\nelse\n").count(), 1);
    // The reader treats the final stdin path as proof the entire input is available.
    let recording = format!(
        r#"SCRIPT_DIR='{}'
printf '%s\n' "$@" > "$SCRIPT_DIR/fake-codex-$count.args"
input="$SCRIPT_DIR/fake-codex-$count.stdin"
cat > "$input.tmp"
mv "$input.tmp" "$input"
"#,
        dir.display(),
    );
    fs::write(
        &path,
        source
            .replacen("fake-codex-active-hsa-stop.count", "fake-codex.count", 1)
            .replacen("cat >/dev/null\n", &recording, 1)
            .replacen("\nelse\n", "\n  exit 0\nelse\n", 1),
    )
    .expect("write finite Start and held Stop Turn fixture");
    path
}

#[cfg(target_os = "linux")]
struct CurrentHsaStopEpisode {
    fixture: AgentControlFixture,
    session: String,
    active: Value,
    active_root_revision: u64,
    endpoint: PathBuf,
    original_identity: (u64, u64),
    backup: Option<PathBuf>,
    injected_identity: Option<(u64, u64)>,
    explicit_cleanup_complete: bool,
    provider_inputs: Vec<(Vec<u8>, Vec<u8>)>,
    turn: Option<Child>,
}

#[cfg(target_os = "linux")]
impl CurrentHsaStopEpisode {
    fn new() -> Self {
        let fixture = AgentControlFixture::new_with_fake_codex(
            write_fake_codex_script_with_held_stop_transport_turn,
        );
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);
        admit_controlled_gateway_fixture(&fixture, true);
        let start = fixture.run(&[
            "agent",
            "start",
            "--backend",
            "cli:codex-host",
            "--prompt",
            "establish current HSA Stop transport",
            "--json",
        ]);
        assert!(start.status.success(), "genuine finite Start: {start:?}");
        let records = parse_ndjson_output(&start);
        let completed = find_ndjson_record(&records, "completed");
        let session = completed["orchestration_session_id"]
            .as_str()
            .expect("Start session")
            .to_string();
        let parked = fixture.load_hsa_authority(&session);
        assert_eq!(parked["lifecycle_posture"]["kind"], "ParkedResumable");
        let provider_inputs = vec![(
            fs::read(fixture.fake_codex_args_path(1)).unwrap(),
            fs::read(fixture.fake_codex_stdin_path(1)).unwrap(),
        )];
        let mut episode = Self {
            fixture,
            session,
            active: Value::Null,
            active_root_revision: 0,
            endpoint: PathBuf::new(),
            original_identity: (0, 0),
            backup: None,
            injected_identity: None,
            explicit_cleanup_complete: false,
            provider_inputs,
            turn: None,
        };
        episode.turn = Some(episode.fixture.spawn(&[
            "agent",
            "turn",
            "--session",
            &episode.session,
            "--backend",
            "cli:codex-host",
            "--prompt",
            "hold this accepted Turn until exact Stop",
            "--json",
        ]));
        // Input acceptance can precede native launch while the authenticated
        // gateway settles. Wait for the provider files as well as the HSA cut.
        let deadline = Instant::now() + Duration::from_secs(30);
        let (root, intent) = loop {
            episode.active = episode.fixture.load_hsa_authority(&episode.session);
            let root = episode.root();
            let intent = root["successor_transition_intent_map"]
                .as_object()
                .expect("successor map")
                .values()
                .find(|intent| intent["mode"]["kind"] == "ResumeOneTurn");
            if let Some(intent) = intent {
                if episode.active["lifecycle_posture"]["kind"] == "ActiveAttached"
                    && intent["state"]["kind"] == "Applied"
                    && intent["state"]["value"]["startup_ownership"]["kind"] == "NotApplicable"
                    && intent["state"]["value"]["post_turn"]["kind"] == "Pending"
                    && intent["input_handoff"]["kind"] == "Accepted"
                    && episode.fixture.fake_codex_args_path(2).exists()
                    && episode.fixture.fake_codex_stdin_path(2).exists()
                {
                    let intent = intent.clone();
                    break (root, intent);
                }
            }
            assert!(
                episode.turn.as_mut().unwrap().try_wait().unwrap().is_none(),
                "ordinary held Turn exited before current HSA/input acceptance"
            );
            assert!(
                Instant::now() < deadline,
                "held Turn did not establish exact ActiveAttached: {root}"
            );
            thread::sleep(Duration::from_millis(25));
        };
        episode.provider_inputs.push((
            fs::read(episode.fixture.fake_codex_args_path(2)).unwrap(),
            fs::read(episode.fixture.fake_codex_stdin_path(2)).unwrap(),
        ));
        episode.active_root_revision = root["root_revision"]
            .as_u64()
            .expect("active root revision");
        assert_eq!(
            episode.active["authority_revision"].as_u64(),
            Some(parked["authority_revision"].as_u64().unwrap() + 1)
        );
        assert_eq!(
            episode.active["active_authoritative_participant_id"],
            intent["target_authoritative_participant_id"]
        );
        assert_eq!(
            episode.active["authoritative_participant_lineage"]
                .as_array()
                .unwrap()
                .last(),
            Some(&intent["target_authoritative_participant_id"])
        );
        assert_eq!(intent["input_handoff"]["value"]["run_id"], intent["run_id"]);
        assert_eq!(
            intent["input_handoff"]["value"]["input_ref"],
            intent["transition_input_ref"]
        );
        assert_eq!(
            intent["state"]["value"]["authority_revision_after"],
            episode.active["authority_revision"]
        );
        assert_eq!(
            intent["state"]["value"]["authority_record_commitment"],
            current_hsa_stop_authority_commitment(&episode.active)
        );
        let contract = load_current_hsa_host_attach_contract(&episode.fixture, &episode.session);
        assert_eq!(contract["backend_id"], "cli:codex-host");
        assert_eq!(contract["descriptor_ref"], intent["descriptor_ref"]);
        assert_eq!(
            episode.active["workspace_binding"],
            intent["workspace_binding"]
        );
        assert_eq!(
            episode.active["host_attach_contract_ref"],
            intent["host_attach_contract_ref"]
        );
        // Ordinary ResumeOneTurn owns its actor through the exact accepted input;
        // the separate startup-ownership protocol applies only to Attach.
        assert_eq!(
            intent["state"]["value"]["startup_ownership"]["kind"],
            "NotApplicable"
        );
        assert_eq!(
            intent["state"]["value"]["post_turn"]["value"]["expected_run_id"],
            intent["run_id"]
        );
        assert_eq!(
            intent["state"]["value"]["post_turn"]["value"]["expected_authority_revision"],
            episode.active["authority_revision"]
        );
        let input_ref = &intent["input_handoff"]["value"]["acceptance_ref"];
        assert_eq!(input_ref["object_kind"]["kind"], "InputAcceptance");
        let input = read_json_file(&episode.fixture.substrate_home.join(format!(
            "authority-v1/objects/input-acceptance/v1/{}.obj",
            input_ref["ref_id"].as_str().expect("input acceptance ref"),
        )));
        assert_eq!(current_hsa_stop_commitment(&input), input_ref["commitment"]);
        assert_eq!(input["intent_id"], intent["intent_id"]);
        assert_eq!(input["run_id"], intent["run_id"]);
        assert_eq!(input["input_ref"], intent["transition_input_ref"]);
        assert_eq!(
            input["accepting_participant_id"],
            episode.active["active_authoritative_participant_id"]
        );
        episode.endpoint = current_hsa_stop_endpoint(&episode.fixture, &episode.active);
        assert!(
            wait_for_path(&episode.endpoint, Duration::from_secs(10)),
            "exact HSA-bound endpoint {}",
            episode.endpoint.display()
        );
        use std::os::unix::fs::FileTypeExt as _;
        let metadata = fs::symlink_metadata(&episode.endpoint).expect("owned HSA Stop socket");
        assert!(metadata.file_type().is_socket());
        assert_eq!(metadata.uid(), unsafe { libc::geteuid() });
        assert_eq!(metadata.mode() & 0o777, 0o600);
        episode.original_identity = (metadata.dev(), metadata.ino());
        println!(
            "CURRENT_HSA_STOP_ACTIVE {}",
            json!({
                "authority": episode.active, "successor": intent,
                "startup_ownership": intent["state"]["value"]["startup_ownership"], "input_acceptance": input,
                "endpoint": episode.endpoint, "endpoint_uid": metadata.uid(),
                "endpoint_mode": metadata.mode() & 0o777,
                "endpoint_device": metadata.dev(), "endpoint_inode": metadata.ino(),
                "provider_inputs": 2,
            })
        );

        episode.assert_no_replay_or_legacy();
        episode
    }

    fn root(&self) -> Value {
        read_json_file(
            &self
                .fixture
                .substrate_home
                .join("authority-v1/state-root-v1.json"),
        )
    }

    fn intent(&self) -> Value {
        let root = self.root();
        let transactions = root["stop_transaction_map"].as_object().expect("Stop map");
        assert_eq!(transactions.len(), 1, "one Stop intent for this fixture");
        let (key, intent) = transactions.iter().next().unwrap();
        assert_eq!(Some(key.as_str()), intent["intent_id"].as_str());
        assert_eq!(intent["orchestration_session_id"], self.session);
        assert_eq!(intent["authority_before"], self.active);
        assert_eq!(
            intent["expected_root_revision"].as_u64(),
            Some(self.active_root_revision)
        );
        assert_eq!(
            intent["authoritative_lineage_commitment_before"],
            current_hsa_stop_commitment(&json!({
                "schema_version": 1, "orchestration_session_id": self.session,
                "participant_ids": self.active["authoritative_participant_lineage"],
            }))
        );

        assert_eq!(
            intent["authoritative_participant_id"],
            self.active["active_authoritative_participant_id"]
        );
        assert_eq!(intent["authority_store_id"], root["authority_store_id"]);
        assert_eq!(intent["bootstrap_home"], root["bootstrap_home"]);
        assert_eq!(
            intent["authority_record_commitment_before"],
            current_hsa_stop_authority_commitment(&self.active)
        );
        let payload = json!({
            "schema_version": 1, "intent_id": intent["intent_id"], "request_id": intent["request_id"],
            "authority_store_id": intent["authority_store_id"], "bootstrap_home": intent["bootstrap_home"],
            "orchestration_session_id": intent["orchestration_session_id"], "shell_trace_session_id": intent["shell_trace_session_id"],
            "caller": intent["caller"], "authority_revision": self.active["authority_revision"],
            "authority_record_commitment": intent["authority_record_commitment_before"],
            "authoritative_lineage_commitment": intent["authoritative_lineage_commitment_before"],
            "authoritative_participant_id": intent["authoritative_participant_id"],
            "authoritative_lineage": self.active["authoritative_participant_lineage"],
            "lifecycle_posture": self.active["lifecycle_posture"], "issued_at": intent["issued_at"],
        });
        assert_eq!(
            intent["payload_commitment"],
            current_hsa_stop_commitment(&payload)
        );
        assert!(intent["intent_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty()));
        assert!(intent["request_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty()));
        intent.clone()
    }

    fn replace_endpoint(&mut self) -> UnixListener {
        let backup = self.endpoint.with_extension("saved");
        assert!(!backup.exists());
        let metadata = fs::symlink_metadata(&self.endpoint).unwrap();
        assert_eq!((metadata.dev(), metadata.ino()), self.original_identity);
        fs::rename(&self.endpoint, &backup).expect("retain genuine owned Stop endpoint");
        self.backup = Some(backup);
        let listener =
            UnixListener::bind(&self.endpoint).expect("bind exact test-local Stop fault");
        fs::set_permissions(&self.endpoint, fs::Permissions::from_mode(0o600)).unwrap();
        let metadata = fs::symlink_metadata(&self.endpoint).unwrap();
        self.injected_identity = Some((metadata.dev(), metadata.ino()));
        assert_eq!(
            self.fixture.load_hsa_authority(&self.session),
            self.active,
            "endpoint fault cannot mutate authority"
        );
        listener
    }

    fn restore_endpoint(&mut self) -> std::io::Result<()> {
        if let Some(backup) = self.backup.as_ref() {
            if let Ok(metadata) = fs::symlink_metadata(&self.endpoint) {
                if Some((metadata.dev(), metadata.ino())) != self.injected_identity {
                    return Err(std::io::Error::other(
                        "competing endpoint replaced test fault",
                    ));
                }
                fs::remove_file(&self.endpoint)?;
            }
            let metadata = fs::symlink_metadata(backup)?;
            if (metadata.dev(), metadata.ino()) != self.original_identity {
                return Err(std::io::Error::other("genuine endpoint identity changed"));
            }
            fs::rename(backup, &self.endpoint)?;
            self.backup = None;
            self.injected_identity = None;
        }
        Ok(())
    }

    fn assert_terminal(&self) -> Value {
        let intent = self.intent();
        assert_eq!(intent["state"]["kind"], "Completed");
        let state = &intent["state"]["value"];
        let id = intent["intent_id"].as_str().unwrap();
        assert_eq!(state["delivery_acceptance_id"], format!("{id}:delivery"));
        assert_eq!(
            state["delivery_accepted_by_participant_id"],
            intent["authoritative_participant_id"]
        );
        assert!(state["delivery_accepted_at"].is_string());
        assert_eq!(state["result_id"], format!("{id}:result"));
        let terminal = self.fixture.load_hsa_authority(&self.session);
        assert_eq!(terminal["lifecycle_posture"]["kind"], "Terminal");
        assert_eq!(
            terminal["authority_revision"].as_u64(),
            Some(self.active["authority_revision"].as_u64().unwrap() + 1)
        );
        assert_eq!(
            state["authority_revision_after"],
            terminal["authority_revision"]
        );
        assert_eq!(
            state["authority_record_commitment_after"],
            current_hsa_stop_authority_commitment(&terminal)
        );
        let result = json!({
            "schema_version": 1, "result_id": state["result_id"], "intent_id": intent["intent_id"],
            "request_id": intent["request_id"], "payload_commitment": intent["payload_commitment"],
            "authority_store_id": intent["authority_store_id"], "orchestration_session_id": self.session,
            "authoritative_participant_id": intent["authoritative_participant_id"],
            "delivery_acceptance_id": state["delivery_acceptance_id"],
            "authority_revision_before": self.active["authority_revision"],
            "authority_record_commitment_before": intent["authority_record_commitment_before"],
            "authority_revision_after": state["authority_revision_after"],
            "authority_record_commitment_after": state["authority_record_commitment_after"],
            "resulting_posture": {"kind": "Terminal"}, "completed_at": state["completed_at"],
        });
        assert_eq!(
            state["result_commitment"],
            current_hsa_stop_commitment(&result)
        );
        println!(
            "CURRENT_HSA_STOP_TERMINAL {}",
            json!({"intent": intent, "authority": terminal})
        );
        self.assert_no_replay_or_legacy();
        intent
    }

    fn assert_no_replay_or_legacy(&self) {
        let expected = self.provider_inputs.len();
        assert!(matches!(expected, 1 | 2), "explicit setup provider budget");
        assert_eq!(
            fs::read_to_string(
                self.fixture
                    .fake_codex
                    .parent()
                    .unwrap()
                    .join("fake-codex.count")
            )
            .unwrap(),
            expected.to_string()
        );
        for (index, (args, stdin)) in self.provider_inputs.iter().enumerate() {
            let invocation = (index + 1) as u32;
            assert_eq!(
                &fs::read(self.fixture.fake_codex_args_path(invocation)).unwrap(),
                args
            );
            assert_eq!(
                &fs::read(self.fixture.fake_codex_stdin_path(invocation)).unwrap(),
                stdin
            );
        }
        assert!(!self
            .fixture
            .fake_codex_args_path((expected + 1) as u32)
            .exists());
        assert!(!self
            .fixture
            .fake_codex_stdin_path((expected + 1) as u32)
            .exists());
        assert!(
            !canonical_orchestration_session_path(&self.fixture.substrate_home, &self.session)
                .exists()
        );
        if let Some(lineage) = self.active["authoritative_participant_lineage"].as_array() {
            for participant in lineage {
                assert!(!canonical_participant_manifest_path(
                    &self.fixture.substrate_home,
                    &self.session,
                    participant.as_str().unwrap()
                )
                .exists());
            }
        }
    }

    fn reap_turn(&mut self) {
        let Some(mut child) = self.turn.take() else {
            return;
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(25));
        }
        if child.try_wait().unwrap().is_none() {
            let _ = child.kill();
            let _ = child.wait();
            panic!("owned Turn child survived exact Stop cleanup");
        }
        let output = child
            .wait_with_output()
            .expect("collect stopped ordinary Turn");
        assert!(
            !output.status.success(),
            "held provider must not complete after Stop: {output:?}"
        );
        let records = parse_ndjson_output(&output);
        assert_eq!(
            records.first().and_then(|record| record["kind"].as_str()),
            Some("accepted")
        );
        assert!(
            !records.iter().any(|record| record["kind"] == "completed"),
            "Stop cannot fabricate provider completion: {records:?}"
        );
    }

    fn close_owner(&mut self) -> std::io::Result<Option<Value>> {
        use std::os::unix::net::UnixStream;
        self.restore_endpoint()?;
        if self.endpoint.as_os_str().is_empty() || !self.endpoint.exists() {
            return Ok(None);
        }
        let root = self.root();
        let intent = root["stop_transaction_map"]
            .as_object()
            .and_then(|map| {
                map.values()
                    .find(|intent| intent["orchestration_session_id"] == self.session)
            })
            .ok_or_else(|| std::io::Error::other("cleanup requires genuine issued Stop"))?;
        let mut stream = UnixStream::connect(&self.endpoint)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        writeln!(stream, "{}", current_hsa_stop_request(intent))?;
        let mut line = String::new();
        std::io::BufReader::new(stream).read_line(&mut line)?;
        let response = serde_json::from_str(&line)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.endpoint.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(25));
        }
        if self.endpoint.exists() {
            return Err(std::io::Error::other(
                "owned Stop episode endpoint survived exact cleanup",
            ));
        }
        Ok(Some(response))
    }
}

#[cfg(target_os = "linux")]
impl Drop for CurrentHsaStopEpisode {
    fn drop(&mut self) {
        if thread::panicking() {
            self.fixture._temp.disable_cleanup(true);
            // The maintained runtime preserves target/tests-tmp before retiring caches.
            let evidence = support::common::shared_tmpdir()
                .join(format!("hsa-stop-failure-{}.json", self.session));
            let _ = fs::write(evidence, self.root().to_string());
        }
        if self.explicit_cleanup_complete {
            return;
        }
        let _ = self.restore_endpoint();
        let _ = self
            .fixture
            .run(&["agent", "stop", "--session", &self.session, "--json"]);
        let _ = self.close_owner();
        if let Some(mut child) = self.turn.take() {
            let deadline = Instant::now() + Duration::from_secs(10);
            while child.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(25));
            }
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}

#[cfg(target_os = "linux")]
fn capture_current_hsa_stop_ack_only(listener: UnixListener) -> thread::JoinHandle<Value> {
    listener.set_nonblocking(true).unwrap();
    thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(error) => panic!("bounded ACK-only Stop accept: {error}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let request = serde_json::from_str(&line).expect("real v2 Stop request");
        stream
            .write_all(b"{\"version\":1,\"outcome\":\"accepted\"}\n")
            .unwrap();
        request
    })
}

#[test]
#[serial]
fn public_stop_fails_closed_without_same_episode_terminal_proof_even_if_later_state_reads_stopped()
{
    // Current HSA requires the exact durable closeout; an ACK is delivery only.
    #[cfg(target_os = "linux")]
    {
        let mut episode = CurrentHsaStopEpisode::new();
        let listener = episode.replace_endpoint();
        let ack = capture_current_hsa_stop_ack_only(listener);
        let failed =
            episode
                .fixture
                .run(&["agent", "stop", "--session", &episode.session, "--json"]);
        let captured = ack.join().expect("join bounded ACK-only Stop listener");
        assert_eq!(
            failed.status.code(),
            Some(2),
            "ACK without terminal proof must fail: {failed:?}"
        );
        assert!(stderr_text(&failed).contains(&format!("owner_unreachable: timed out waiting for authenticated HSA Stop closeout for orchestration session {}", episode.session)), "current HSA closeout failure: {failed:?}");
        let issued = episode.intent();
        assert_eq!(captured, current_hsa_stop_request(&issued));
        assert_eq!(issued["state"]["kind"], "Issued");
        assert!(issued["state"].get("value").is_none());
        assert_eq!(
            episode.fixture.load_hsa_authority(&episode.session),
            episode.active
        );
        episode.assert_no_replay_or_legacy();
        episode
            .restore_endpoint()
            .expect("restore genuine Stop owner for exact retry");
        let retry =
            episode
                .fixture
                .run(&["agent", "stop", "--session", &episode.session, "--json"]);
        assert!(
            retry.status.success(),
            "restored owner must close the same Stop: {retry:?}"
        );
        assert_eq!(parse_json_output(&retry)["state"], "terminal");
        let completed = episode.assert_terminal();
        assert_eq!(
            current_hsa_stop_request(&completed),
            captured,
            "retry must reuse every original delivery identity field"
        );
        let _ = episode
            .close_owner()
            .expect("reap exact restored Stop endpoint");
        episode.reap_turn();
        let status = episode.fixture.run(&["agent", "status", "--json"]);
        assert!(status.status.success(), "later status: {status:?}");
        let status_json = parse_json_output(&status);
        let row = find_status_session_by_orchestration_session_id(
            status_sessions(&status_json),
            &episode.session,
        );
        assert_eq!(row["source_kind"], "trace_fallback");
        assert!(
            row["posture"].is_null(),
            "trace-only Status cannot manufacture authority: {row}"
        );
        assert_eq!(
            episode.fixture.load_hsa_authority(&episode.session)["lifecycle_posture"]["kind"],
            "Terminal"
        );
        assert_eq!(
            failed.status.code(),
            Some(2),
            "later Terminal must not rewrite earlier failed Output"
        );
        assert_eq!(episode.intent(), completed);
        episode.assert_no_replay_or_legacy();
        episode.explicit_cleanup_complete = true;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);

        let orchestration_session_id = "sess_public_stop_missing_terminal_proof";
        let participant_id = "ash_public_stop_missing_terminal_proof";
        let ts = "2026-07-03T00:00:00Z";

        write_orchestration_session(
            &fixture,
            "codex",
            orchestration_session_id,
            Some(participant_id),
            "active",
            None,
            None,
            ts,
        );
        write_runtime_participant(
            &fixture,
            participant_id,
            "codex",
            orchestration_session_id,
            "running",
            true,
            Some("uaa-public-stop-missing-terminal-proof"),
            None,
            ts,
        );

        let transport_path =
            stop_transport_path(&fixture, orchestration_session_id, participant_id);
        let _ = fs::remove_file(&transport_path);
        assert!(
            !transport_path.exists(),
            "missing-terminal-proof fixture must not expose a private stop transport"
        );

        let stop_output = fixture.run(&[
            "agent",
            "stop",
            "--session",
            orchestration_session_id,
            "--json",
        ]);
        assert_eq!(
        stop_output.status.code(),
        Some(2),
        "public stop must fail closed when the same stop episode cannot return terminal proof: {stop_output:?}"
    );
        let stop_stderr = stderr_text(&stop_output);
        assert!(
        stop_stderr.contains(
            "owner_unreachable: missing_transport: failed to connect to private stop transport",
        ),
        "public stop missing-transport failures must preserve the existing caller-visible shape: {stop_output:?}"
    );
        assert!(
        stop_stderr.contains("No such file or directory"),
        "public stop missing-transport failures must preserve the missing transport detail on the public surface: {stop_output:?}"
    );
        assert!(
        !stop_stderr.contains("Connection refused")
            && !stop_stderr.contains("timed out waiting for orchestration session")
            && !stop_stderr.contains("caller_not_authoritative"),
        "public stop missing-transport failures must stay textually distinct from recovery timeouts and stale-authority rejections: {stop_output:?}"
    );

        write_orchestration_session(
            &fixture,
            "codex",
            orchestration_session_id,
            Some(participant_id),
            "stopped",
            None,
            None,
            "2026-07-03T00:01:00Z",
        );
        let status_output = fixture.run(&["agent", "status", "--json"]);
        assert!(
        status_output.status.success(),
        "later public status should remain readable after the failed stop episode: {status_output:?}"
    );
        let status_json = parse_json_output(&status_output);
        let status_row = find_status_session_by_orchestration_session_id(
            status_sessions(&status_json),
            orchestration_session_id,
        );
        assert_eq!(
            status_row.get("posture").and_then(Value::as_str),
            Some("terminal"),
            "later public status may surface a terminal view after the earlier failed stop episode"
        );
        assert!(
        status_row
            .get("attached_participant_id")
            .is_some_and(Value::is_null),
        "later public status should expose the detached terminal view through the real public read surface: {status_row}"
    );
        assert_eq!(
        stop_output.status.code(),
        Some(2),
        "later public status must not retroactively convert the earlier public stop result into success"
    );
    }
}

#[cfg(unix)]
#[test]
#[serial]
fn public_stop_refused_transport_stays_on_existing_connect_failure_surface() {
    // Historical identity retained: current HSA recovers an exact refused episode.
    #[cfg(target_os = "linux")]
    {
        let mut episode = CurrentHsaStopEpisode::new();
        let stale = episode.replace_endpoint();
        drop(stale);
        let refused = std::os::unix::net::UnixStream::connect(&episode.endpoint)
            .expect_err("present injected socket must refuse connection");
        assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
        let stop = episode
            .fixture
            .run(&["agent", "stop", "--session", &episode.session, "--json"]);
        assert!(
            stop.status.success(),
            "current HSA exact recovery: {stop:?}"
        );
        let output = parse_json_output(&stop);
        assert_eq!(output["state"], "terminal");
        assert_eq!(output["orchestration_session_id"], episode.session);
        assert_eq!(
            output["participant_id"],
            episode.active["active_authoritative_participant_id"]
        );
        let completed = episode.assert_terminal();
        let response = episode
            .close_owner()
            .expect("restore and close genuine recovered Stop owner");
        if let Some(response) = response {
            assert_eq!(
                response,
                json!({"version": 1, "outcome": "already_terminal"})
            );
        }
        assert!(
            !episode.endpoint.exists(),
            "exact owned endpoint must disappear after cleanup"
        );
        episode.reap_turn();
        let retry =
            episode
                .fixture
                .run(&["agent", "stop", "--session", &episode.session, "--json"]);
        assert!(retry.status.success(), "terminal Stop retry: {retry:?}");
        let status = episode.fixture.run(&["agent", "status", "--json"]);
        assert!(
            status.status.success(),
            "terminal public status: {status:?}"
        );
        let status_json = parse_json_output(&status);
        let row = find_status_session_by_orchestration_session_id(
            status_sessions(&status_json),
            &episode.session,
        );
        assert_eq!(row["source_kind"], "trace_fallback");
        assert!(
            row["posture"].is_null(),
            "trace-only Status cannot manufacture authority: {row}"
        );
        assert_eq!(
            episode.fixture.load_hsa_authority(&episode.session)["lifecycle_posture"]["kind"],
            "Terminal"
        );
        assert_eq!(
            episode.intent(),
            completed,
            "retry/status/cleanup must retain one exact result"
        );
        episode.assert_no_replay_or_legacy();
        episode.explicit_cleanup_complete = true;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);

        let orchestration_session_id = "sess_public_stop_refused_transport";
        let participant_id = "ash_public_stop_refused_transport";
        let ts = "2026-07-03T00:00:00Z";

        write_orchestration_session(
            &fixture,
            "codex",
            orchestration_session_id,
            Some(participant_id),
            "active",
            None,
            None,
            ts,
        );
        write_runtime_participant(
            &fixture,
            participant_id,
            "codex",
            orchestration_session_id,
            "running",
            true,
            Some("uaa-public-stop-refused-transport"),
            None,
            ts,
        );

        let transport_path =
            stop_transport_path(&fixture, orchestration_session_id, participant_id);
        if let Some(parent) = transport_path.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|_| {
                panic!(
                    "create refused-transport stop fixture parent {}",
                    parent.display()
                )
            });
        }
        let _ = fs::remove_file(&transport_path);
        let stale_listener = UnixListener::bind(&transport_path).unwrap_or_else(|_| {
            panic!(
                "bind refused-transport stop fixture {}",
                transport_path.display()
            )
        });
        drop(stale_listener);
        assert!(
            transport_path.exists(),
            "refused-transport fixture must leave a stale private stop socket path behind"
        );

        let stop_output = fixture.run(&[
            "agent",
            "stop",
            "--session",
            orchestration_session_id,
            "--json",
        ]);
        assert_eq!(
        stop_output.status.code(),
        Some(2),
        "public stop must fail closed when the private stop transport path exists but has no live listener: {stop_output:?}"
    );
        let stop_stderr = stderr_text(&stop_output);
        assert!(
        stop_stderr.contains(
            "owner_unreachable: refused_transport: failed to connect to private stop transport",
        ),
        "public stop refused-transport failures must preserve the caller-visible connect-failure wording floor: {stop_output:?}"
    );
        assert!(
        stop_stderr.contains("Connection refused"),
        "public stop refused-transport failures must preserve the refused transport detail on the public surface: {stop_output:?}"
    );
        assert!(
        !stop_stderr.contains("No such file or directory"),
        "public stop refused-transport failures must stay textually distinct from missing transport: {stop_output:?}"
    );
        assert!(
        transport_path.exists(),
        "public stop refused-transport coverage must exercise a present stale socket path instead of the missing-transport fixture: {stop_output:?}"
    );
    }
}

#[test]
#[serial]
fn public_stop_timeout_wording_stays_distinct_from_missing_transport_and_stale_authority() {
    #[cfg(target_os = "linux")]
    {
        let mut episode = CurrentHsaStopEpisode::new();
        let listener = capture_current_hsa_stop_ack_only(episode.replace_endpoint());
        let output =
            episode
                .fixture
                .run(&["agent", "stop", "--session", &episode.session, "--json"]);
        let request = listener
            .join()
            .expect("join bounded ACK-only Stop listener");

        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let stderr = stderr_text(&output);
        assert!(
            stderr.contains(&format!(
                "owner_unreachable: timed out waiting for authenticated HSA Stop closeout for orchestration session {}",
                episode.session
            )),
            "ACK without terminal evidence must time out at closeout: {output:?}"
        );
        for unavailable in [
            "failed to connect to private stop transport",
            "recovery_failed",
            "stale_transport",
            "caller_not_authoritative",
        ] {
            assert!(!stderr.contains(unavailable), "{output:?}");
        }
        let issued = episode.intent();
        assert_eq!(request, current_hsa_stop_request(&issued));
        assert_eq!(issued["state"]["kind"], "Issued");
        assert_eq!(
            episode.fixture.load_hsa_authority(&episode.session),
            episode.active
        );

        episode
            .restore_endpoint()
            .expect("restore the exact Stop owner");
        let retry =
            episode
                .fixture
                .run(&["agent", "stop", "--session", &episode.session, "--json"]);
        assert!(
            retry.status.success(),
            "restore and close the held Turn: {retry:?}"
        );
        assert_eq!(
            current_hsa_stop_request(&episode.assert_terminal()),
            request
        );
        episode.reap_turn();
        episode.explicit_cleanup_complete = true;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixture = AgentControlFixture::new();
        fixture.init_workspace();
        fixture.write_runtime_inventory(false);

        let orchestration_session_id = "sess_public_stop_timeout_distinction";
        let participant_id = "ash_public_stop_timeout_distinction";
        let ts = "2026-07-03T00:00:00Z";

        write_orchestration_session(
            &fixture,
            "codex",
            orchestration_session_id,
            Some(participant_id),
            "active",
            None,
            None,
            ts,
        );
        write_runtime_participant(
            &fixture,
            participant_id,
            "codex",
            orchestration_session_id,
            "running",
            true,
            Some("uaa-public-stop-timeout-distinction"),
            None,
            ts,
        );

        let transport_path =
            stop_transport_path(&fixture, orchestration_session_id, participant_id);
        let stop_transport = spawn_private_stop_transport_once(&transport_path, "accepted");

        let stop_output = fixture.run(&[
            "agent",
            "stop",
            "--session",
            orchestration_session_id,
            "--json",
        ]);
        stop_transport
            .join()
            .expect("join timeout-distinction stop transport fixture");

        assert_eq!(
            stop_output.status.code(),
            Some(2),
            "public stop must fail closed when delivery succeeds but same-episode terminal proof never arrives: {stop_output:?}"
        );
        let stop_stderr = stderr_text(&stop_output);
        assert!(
            stop_stderr.contains(
                format!(
                    "owner_unreachable: recovery_failed: timed out waiting for orchestration session {} to reach a terminal state",
                    orchestration_session_id
                )
                .as_str()
            ),
            "public stop timeout failures must preserve the recovery-failed wording floor: {stop_output:?}"
        );
        assert!(
            !stop_stderr.contains("failed to connect to private stop transport"),
            "public stop timeout failures must stay textually distinct from missing transport: {stop_output:?}"
        );
        assert!(
            !stop_stderr.contains("caller_not_authoritative"),
            "public stop timeout failures must stay textually distinct from stale-authority rejections: {stop_output:?}"
        );

        let persisted_session = fixture.load_orchestration_session(orchestration_session_id);
        assert_eq!(
            persisted_session.get("state").and_then(Value::as_str),
            Some("active"),
            "timeout-distinction stop fixture must not fabricate terminal session state"
        );
    }
}
