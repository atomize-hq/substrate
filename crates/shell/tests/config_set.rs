#![cfg(unix)]

mod common;

use assert_cmd::Command;
use common::substrate_shell_driver;
use serde_json::Value as JsonValue;
use serde_yaml::Value as YamlValue;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tempfile::{Builder, TempDir};

struct ConfigSetFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
    workspace_root: PathBuf,
}

impl ConfigSetFixture {
    fn new() -> Self {
        let safe_parent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
            })
            .expect("secure config fixture requires XDG_RUNTIME_DIR or HOME");
        let temp = Builder::new()
            .prefix("substrate-config-set-")
            .tempdir_in(safe_parent)
            .expect("failed to allocate secure integration test temp dir");
        let home = temp.path().join("home");
        fs::create_dir_all(&home).expect("failed to create HOME fixture");
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700))
            .expect("failed to secure HOME fixture");
        let substrate_home = temp.path().join("substrate-home");
        fs::create_dir_all(&substrate_home).expect("failed to create SUBSTRATE_HOME fixture");
        fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
            .expect("failed to secure SUBSTRATE_HOME fixture");
        let workspace_root = temp.path().join("workspace");
        fs::create_dir_all(&workspace_root).expect("failed to create workspace root");
        Self {
            _temp: temp,
            home,
            substrate_home,
            workspace_root,
        }
    }

    fn command(&self) -> Command {
        let mut cmd = substrate_shell_driver();
        cmd.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env_remove("SUBSTRATE_ANCHOR_MODE")
            .env_remove("SUBSTRATE_ANCHOR_PATH")
            .env_remove("SUBSTRATE_CAGED")
            .env_remove("SUBSTRATE_POLICY_MODE")
            .arg("--install-prefix")
            .arg(&self.substrate_home);
        cmd
    }

    fn workspace_config_path(&self) -> PathBuf {
        self.workspace_root
            .join(".substrate")
            .join("workspace.yaml")
    }

    fn global_config_path(&self) -> PathBuf {
        self.substrate_home.join("config.yaml")
    }

    fn global_policy_path(&self) -> PathBuf {
        self.substrate_home.join("policy.yaml")
    }

    fn init_workspace(&self) {
        let output = self
            .command()
            .arg("workspace")
            .arg("init")
            .arg(&self.workspace_root)
            .output()
            .expect("failed to run workspace init");
        assert!(
            output.status.success(),
            "workspace init should succeed: {output:?}"
        );
        assert!(
            self.workspace_config_path().exists(),
            "workspace init should create workspace.yaml"
        );
    }

    fn read_workspace_yaml(&self) -> YamlValue {
        let raw = fs::read_to_string(self.workspace_config_path()).expect("read workspace.yaml");
        serde_yaml::from_str(&raw).expect("workspace.yaml YAML parse")
    }

    fn read_global_yaml(&self) -> YamlValue {
        let raw = fs::read_to_string(self.global_config_path()).expect("read config.yaml");
        serde_yaml::from_str(&raw).expect("config.yaml YAML parse")
    }

    fn set_json(&self, cwd: &Path, updates: &[&str]) -> std::process::Output {
        let mut cmd = self.command();
        cmd.current_dir(cwd);
        cmd.arg("config").arg("set").arg("--json");
        for update in updates {
            cmd.arg(update);
        }
        cmd.output().expect("failed to run config set --json")
    }

    fn workspace_reset(&self, cwd: &Path, keys: &[&str]) -> std::process::Output {
        let mut cmd = self.command();
        cmd.current_dir(cwd);
        cmd.arg("config").arg("workspace").arg("reset");
        for key in keys {
            cmd.arg(key);
        }
        cmd.output().expect("failed to run config workspace reset")
    }

    fn global_set_json(&self, cwd: &Path, updates: &[&str]) -> std::process::Output {
        let mut cmd = self.command();
        cmd.current_dir(cwd);
        cmd.arg("config").arg("global").arg("set").arg("--json");
        for update in updates {
            cmd.arg(update);
        }
        cmd.output()
            .expect("failed to run config global set --json")
    }

    fn global_reset(&self, cwd: &Path, keys: &[&str]) -> std::process::Output {
        let mut cmd = self.command();
        cmd.current_dir(cwd);
        cmd.arg("config").arg("global").arg("reset");
        for key in keys {
            cmd.arg(key);
        }
        cmd.output().expect("failed to run config global reset")
    }

    fn write_global_policy_patch(&self, contents: &str) {
        fs::write(self.global_policy_path(), contents).expect("failed to write policy.yaml");
    }
}

#[test]
fn config_set_requires_workspace() {
    let fixture = ConfigSetFixture::new();
    let cwd = fixture._temp.path().join("not-a-workspace");
    fs::create_dir_all(&cwd).expect("create cwd");

    let output = fixture.set_json(&cwd, &["world.enabled=false"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "missing workspace should exit 2: {output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("substrate: not in a workspace; run `substrate workspace init`"),
        "missing workspace diagnostic expected: {output:?}"
    );
}

#[test]
fn config_set_updates_workspace_and_prints_effective_config() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.set_json(
        &fixture.workspace_root,
        &[
            "world.enabled=false",
            "world.anchor_mode=custom",
            "world.anchor_path=/tmp/custom-anchor",
            "policy.mode=enforce",
            "sync.exclude=[\"user\"]",
        ],
    );
    assert!(
        output.status.success(),
        "config set should succeed: {output:?}"
    );
    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("effective JSON parse");

    assert_eq!(
        json.pointer("/world/enabled").and_then(|v| v.as_bool()),
        Some(false)
    );
    assert_eq!(
        json.pointer("/world/anchor_mode").and_then(|v| v.as_str()),
        Some("custom")
    );
    assert_eq!(
        json.pointer("/world/anchor_path").and_then(|v| v.as_str()),
        Some("/tmp/custom-anchor")
    );
    assert_eq!(
        json.pointer("/policy/mode").and_then(|v| v.as_str()),
        Some("enforce")
    );

    let exclude = json
        .pointer("/sync/exclude")
        .and_then(|v| v.as_array())
        .expect("sync.exclude array");
    let items = exclude
        .iter()
        .map(|v| v.as_str())
        .collect::<Option<Vec<_>>>()
        .expect("sync.exclude string array");
    assert_eq!(&items[..2], [".git/**", ".substrate/**"]);
    assert!(
        !items.contains(&".substrate-git/**"),
        "legacy .substrate-git exclude must be removed: {items:?}"
    );
    assert!(items.contains(&"user"));

    // The on-disk workspace.yaml stores only the user-provided excludes.
    let yaml = fixture.read_workspace_yaml();
    let root = yaml.as_mapping().expect("workspace.yaml root mapping");
    let sync = root
        .get(YamlValue::String("sync".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("sync mapping");
    let stored = sync
        .get(YamlValue::String("exclude".to_string()))
        .and_then(|v| v.as_sequence())
        .expect("stored sync.exclude sequence");
    let stored_items = stored
        .iter()
        .map(|v| v.as_str())
        .collect::<Option<Vec<_>>>()
        .expect("stored exclude strings");
    assert_eq!(stored_items, vec!["user"]);
}

#[test]
fn config_set_supports_list_append_and_remove() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    let init = fixture.set_json(&fixture.workspace_root, &["sync.exclude=[\"a\",\"b\"]"]);
    assert!(init.status.success(), "precondition set should succeed");

    let output = fixture.set_json(
        &fixture.workspace_root,
        &["sync.exclude+=c", "sync.exclude-=a"],
    );
    assert!(output.status.success(), "append/remove should succeed");

    let yaml = fixture.read_workspace_yaml();
    let root = yaml.as_mapping().expect("workspace.yaml root mapping");
    let sync = root
        .get(YamlValue::String("sync".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("sync mapping");
    let stored = sync
        .get(YamlValue::String("exclude".to_string()))
        .and_then(|v| v.as_sequence())
        .expect("stored sync.exclude sequence");
    let stored_items = stored
        .iter()
        .map(|v| v.as_str())
        .collect::<Option<Vec<_>>>()
        .expect("stored exclude strings");
    assert_eq!(stored_items, vec!["b", "c"]);
}

#[test]
fn config_set_rejects_unknown_key_without_mutation() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    let before = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");

    let output = fixture.set_json(&fixture.workspace_root, &["nope.key=true"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "unknown key should exit 2: {output:?}"
    );

    let after = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");
    assert_eq!(before, after, "workspace.yaml must not change on error");
}

#[test]
fn config_set_workspace_accepts_new_llm_and_agents_keys() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.set_json(
        &fixture.workspace_root,
        &[
            "llm.enabled=true",
            "llm.gateway.enabled=true",
            "llm.gateway.mode=in_world",
            "llm.routing.default_backend=cli:codex-host",
            "agents.enabled=true",
            "agents.defaults.execution.scope=host",
            "agents.defaults.cli.mode=per_request",
            "agents.hub.orchestrator_agent_id=orchestrator-main",
            "agents.hub.world_restart.on_drift=fail_closed",
            "agents.toolbox.enabled=true",
            "agents.toolbox.bind.transport=tcp",
        ],
    );
    assert!(
        output.status.success(),
        "config set should succeed for new llm/agents keys: {output:?}"
    );

    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("effective JSON parse");
    assert_eq!(
        json.pointer("/llm/enabled").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        json.pointer("/llm/gateway/enabled")
            .and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        json.pointer("/llm/gateway/mode").and_then(|v| v.as_str()),
        Some("in_world")
    );
    assert_eq!(
        json.pointer("/llm/routing/default_backend")
            .and_then(|v| v.as_str()),
        Some("cli:codex-host")
    );
    assert_eq!(
        json.pointer("/agents/enabled").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        json.pointer("/agents/defaults/execution/scope")
            .and_then(|v| v.as_str()),
        Some("host")
    );
    assert_eq!(
        json.pointer("/agents/defaults/cli/mode")
            .and_then(|v| v.as_str()),
        Some("per_request")
    );
    assert_eq!(
        json.pointer("/agents/hub/orchestrator_agent_id")
            .and_then(|v| v.as_str()),
        Some("orchestrator-main")
    );
    assert_eq!(
        json.pointer("/agents/hub/world_restart/on_drift")
            .and_then(|v| v.as_str()),
        Some("fail_closed")
    );
    assert_eq!(
        json.pointer("/agents/toolbox/enabled")
            .and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        json.pointer("/agents/toolbox/bind/transport")
            .and_then(|v| v.as_str()),
        Some("tcp")
    );

    let yaml = fixture.read_workspace_yaml();
    let root = yaml.as_mapping().expect("workspace.yaml root mapping");
    assert!(
        root.contains_key(YamlValue::String("llm".to_string())),
        "workspace patch should include llm section: {yaml:?}"
    );
    assert!(
        root.contains_key(YamlValue::String("agents".to_string())),
        "workspace patch should include agents section: {yaml:?}"
    );
}

#[test]
fn config_global_set_accepts_new_llm_and_agents_keys() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.global_set_json(
        &fixture.workspace_root,
        &[
            "llm.enabled=true",
            "llm.gateway.enabled=true",
            "llm.gateway.mode=in_world",
            "llm.routing.default_backend=api:openai",
            "agents.enabled=true",
            "agents.defaults.execution.scope=world",
            "agents.defaults.cli.mode=persistent",
        ],
    );
    assert!(
        output.status.success(),
        "config global set should accept new llm/agents keys: {output:?}"
    );

    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("effective JSON parse");
    assert_eq!(
        json.pointer("/llm/routing/default_backend")
            .and_then(|v| v.as_str()),
        Some("api:openai")
    );
    assert_eq!(
        json.pointer("/agents/defaults/execution/scope")
            .and_then(|v| v.as_str()),
        Some("world")
    );
    assert_eq!(
        json.pointer("/agents/defaults/cli/mode")
            .and_then(|v| v.as_str()),
        Some("persistent")
    );

    let yaml = fixture.read_global_yaml();
    let root = yaml.as_mapping().expect("config.yaml root mapping");
    assert!(
        root.contains_key(YamlValue::String("llm".to_string())),
        "global patch should include llm section: {yaml:?}"
    );
    assert!(
        root.contains_key(YamlValue::String("agents".to_string())),
        "global patch should include agents section: {yaml:?}"
    );
}

#[test]
fn config_set_accepts_boolean_synonyms() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.set_json(&fixture.workspace_root, &["world.enabled=off"]);
    assert!(output.status.success(), "boolean synonym should succeed");

    let yaml = fixture.read_workspace_yaml();
    let root = yaml.as_mapping().expect("workspace.yaml root mapping");
    let world = root
        .get(YamlValue::String("world".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("world mapping");
    assert_eq!(
        world
            .get(YamlValue::String("enabled".to_string()))
            .and_then(|v| v.as_bool()),
        Some(false)
    );
}

#[test]
fn config_set_rejects_invalid_new_key_values_without_mutation() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    let before = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");

    let output = fixture.set_json(&fixture.workspace_root, &["llm.gateway.mode=invalid"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid llm.gateway.mode should exit 2: {output:?}"
    );

    let after = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");
    assert_eq!(before, after, "workspace.yaml must not change on error");
}

#[test]
fn config_set_rejects_malformed_llm_default_backend_id_without_mutation() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    let before = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");

    let output = fixture.set_json(
        &fixture.workspace_root,
        &["llm.routing.default_backend=CLI:Codex"],
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid llm.routing.default_backend should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("llm.routing.default_backend"),
        "stderr should mention invalid backend id key\nstderr: {stderr}"
    );

    let after = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");
    assert_eq!(before, after, "workspace.yaml must not change on error");
}

#[test]
fn config_set_rejects_invalid_list_literal_without_mutation() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    let before = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");

    let output = fixture.set_json(&fixture.workspace_root, &["sync.exclude=not-a-list"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid list literal should exit 2: {output:?}"
    );

    let after = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");
    assert_eq!(before, after, "workspace.yaml must not change on error");
}

#[test]
fn config_set_rejects_host_only_gateway_when_effective_policy_requires_fail_closed_routing() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    fixture.write_global_policy_patch(
        r#"
llm:
  fail_closed:
    routing: true
"#,
    );

    let output = fixture.global_set_json(&fixture.workspace_root, &["llm.gateway.mode=host_only"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "host_only gateway should be rejected when llm.fail_closed.routing=true: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("llm.gateway.mode=host_only")
            && stderr.contains("llm.fail_closed.routing=false"),
        "stderr should mention fail-closed policy constraint\nstderr: {stderr}"
    );
}

#[test]
fn config_set_updates_world_net_filter_and_supports_reset() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.set_json(&fixture.workspace_root, &["world.net.filter=true"]);
    assert!(
        output.status.success(),
        "config set should succeed: {output:?}"
    );

    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("effective JSON parse");
    assert_eq!(
        json.pointer("/world/net/filter").and_then(|v| v.as_bool()),
        Some(true)
    );

    let yaml = fixture.read_workspace_yaml();
    let root = yaml.as_mapping().expect("workspace.yaml root mapping");
    let world = root
        .get(YamlValue::String("world".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("world mapping");
    let net = world
        .get(YamlValue::String("net".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("world.net mapping");
    assert_eq!(
        net.get(YamlValue::String("filter".to_string()))
            .and_then(|v| v.as_bool()),
        Some(true)
    );

    let reset = fixture.workspace_reset(&fixture.workspace_root, &["world.net.filter"]);
    assert!(
        reset.status.success(),
        "workspace reset should succeed: {reset:?}"
    );

    let after = fixture.read_workspace_yaml();
    let removed = match after
        .as_mapping()
        .expect("workspace.yaml root mapping")
        .get(YamlValue::String("world".to_string()))
    {
        None => true,
        Some(world) => match world
            .as_mapping()
            .and_then(|mapping| mapping.get(YamlValue::String("net".to_string())))
        {
            None => true,
            Some(net) => net
                .as_mapping()
                .and_then(|mapping| mapping.get(YamlValue::String("filter".to_string())))
                .is_none(),
        },
    };
    assert!(
        removed,
        "expected world.net.filter removed from workspace patch, got: {after:?}"
    );
}

#[test]
fn config_set_rejects_invalid_world_net_filter_boolean_without_mutation() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();
    let before = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");

    let output = fixture.set_json(&fixture.workspace_root, &["world.net.filter=maybe"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid boolean should exit 2: {output:?}"
    );

    let after = fs::read_to_string(fixture.workspace_config_path()).expect("read workspace.yaml");
    assert_eq!(before, after, "workspace.yaml must not change on error");
}

#[test]
fn config_global_set_and_reset_support_world_net_filter() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.global_set_json(&fixture.workspace_root, &["world.net.filter=true"]);
    assert!(
        output.status.success(),
        "config global set should succeed: {output:?}"
    );

    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("effective JSON parse");
    assert_eq!(
        json.pointer("/world/net/filter").and_then(|v| v.as_bool()),
        Some(true)
    );

    let yaml = fixture.read_global_yaml();
    let root = yaml.as_mapping().expect("config.yaml root mapping");
    let world = root
        .get(YamlValue::String("world".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("world mapping");
    let net = world
        .get(YamlValue::String("net".to_string()))
        .and_then(|v| v.as_mapping())
        .expect("world.net mapping");
    assert_eq!(
        net.get(YamlValue::String("filter".to_string()))
            .and_then(|v| v.as_bool()),
        Some(true)
    );

    let reset = fixture.global_reset(&fixture.workspace_root, &["world.net.filter"]);
    assert!(
        reset.status.success(),
        "config global reset should succeed: {reset:?}"
    );

    let after = fixture.read_global_yaml();
    let removed = match after
        .as_mapping()
        .expect("config.yaml root mapping")
        .get(YamlValue::String("world".to_string()))
    {
        None => true,
        Some(world) => match world
            .as_mapping()
            .and_then(|mapping| mapping.get(YamlValue::String("net".to_string())))
        {
            None => true,
            Some(net) => net
                .as_mapping()
                .and_then(|mapping| mapping.get(YamlValue::String("filter".to_string())))
                .is_none(),
        },
    };
    assert!(
        removed,
        "expected world.net.filter removed from global patch, got: {after:?}"
    );
}

#[test]
fn protected_excludes_are_always_present_in_effective_config() {
    let fixture = ConfigSetFixture::new();
    fixture.init_workspace();

    let output = fixture.set_json(
        &fixture.workspace_root,
        &[
            "sync.exclude=[\".git/**\",\"user\"]",
            "sync.exclude-=.git/**",
        ],
    );
    assert!(output.status.success(), "config set should succeed");

    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("effective JSON parse");
    let exclude = json
        .pointer("/sync/exclude")
        .and_then(|v| v.as_array())
        .expect("sync.exclude array");
    let items = exclude
        .iter()
        .map(|v| v.as_str())
        .collect::<Option<Vec<_>>>()
        .expect("sync.exclude string array");
    assert_eq!(
        &items[..2],
        [".git/**", ".substrate/**"],
        "protected excludes must always be present"
    );
    assert!(
        !items.contains(&".substrate-git/**"),
        "legacy .substrate-git exclude must be removed: {items:?}"
    );
    assert!(items.contains(&"user"));
}
