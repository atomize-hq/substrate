#![cfg(unix)]

mod common;

use assert_cmd::Command;
use common::substrate_shell_driver;
use serde_json::Value as JsonValue;
use serde_yaml::Value as YamlValue;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tempfile::{Builder, TempDir};

struct GlobalConfigFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
}

impl GlobalConfigFixture {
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
            .prefix("substrate-config-global-")
            .tempdir_in(safe_parent)
            .expect("failed to allocate secure config fixture");
        let home = temp.path().join("home");
        fs::create_dir_all(&home).expect("failed to create HOME fixture");
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700))
            .expect("failed to secure HOME fixture");
        let substrate_home = temp.path().join("substrate-home");
        fs::create_dir_all(&substrate_home).expect("failed to create SUBSTRATE_HOME fixture");
        fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
            .expect("failed to secure SUBSTRATE_HOME fixture");
        Self {
            _temp: temp,
            home,
            substrate_home,
        }
    }

    fn command(&self) -> Command {
        let mut cmd = substrate_shell_driver();
        cmd.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .arg("--install-prefix")
            .arg(&self.substrate_home);
        cmd
    }

    fn config_path(&self) -> PathBuf {
        self.substrate_home.join("config.yaml")
    }

    fn write_raw_config(&self, contents: &str) {
        fs::write(self.config_path(), contents).expect("failed to seed config.yaml");
    }

    fn read_raw_config(&self) -> String {
        fs::read_to_string(self.config_path()).expect("read config.yaml")
    }

    fn global_init(&self, force: bool) -> std::process::Output {
        let mut cmd = self.command();
        cmd.arg("config").arg("global").arg("init");
        if force {
            cmd.arg("--force");
        }
        cmd.output().expect("failed to run config global init")
    }

    fn global_show_json(&self) -> JsonValue {
        let mut cmd = self.command();
        let output = cmd
            .arg("config")
            .arg("global")
            .arg("show")
            .arg("--json")
            .output()
            .expect("failed to run config global show --json");
        assert!(
            output.status.success(),
            "config global show should succeed: {output:?}"
        );
        serde_json::from_slice(&output.stdout).expect("global show JSON should parse")
    }
}

#[test]
fn config_global_show_prints_empty_patch_when_missing() {
    let fixture = GlobalConfigFixture::new();
    assert!(
        !fixture.config_path().exists(),
        "precondition: config missing"
    );

    let json = fixture.global_show_json();
    let patch = json
        .as_object()
        .expect("config global show --json should return a JSON object");
    assert!(patch.is_empty(), "expected empty patch JSON, got: {json}");
}

#[test]
fn config_global_init_writes_empty_patch_yaml() {
    let fixture = GlobalConfigFixture::new();
    let output = fixture.global_init(false);
    assert!(
        output.status.success(),
        "config global init should succeed: {output:?}"
    );
    assert!(
        fixture.config_path().exists(),
        "config global init should create {}",
        fixture.config_path().display()
    );

    let raw = fixture.read_raw_config();
    assert!(
        raw.starts_with("# Substrate config patch (sparse overrides; scope=global)."),
        "expected patch header, got:\n{raw}"
    );

    let yaml: YamlValue = serde_yaml::from_str(&raw).expect("config.yaml should parse as YAML");
    let root = yaml.as_mapping().expect("yaml root mapping");
    assert!(
        root.is_empty(),
        "expected empty patch mapping, got: {yaml:?}"
    );
}

#[test]
fn config_global_init_does_not_overwrite_without_force() {
    let fixture = GlobalConfigFixture::new();
    fixture.write_raw_config(
        "world:\n  enabled: false\n  anchor_mode: follow-cwd\n  anchor_path: /tmp/example\n  caged: false\npolicy:\n  mode: disabled\nsync:\n  auto_sync: true\n  direction: both\n  conflict_policy: abort\n  exclude: [\"user\"]\n",
    );
    let before = fixture.read_raw_config();

    let output = fixture.global_init(false);
    assert!(
        output.status.success(),
        "config global init should succeed (no overwrite): {output:?}"
    );
    let after = fixture.read_raw_config();
    assert_eq!(before, after, "init without --force must not overwrite");
}

#[test]
fn config_global_set_creates_file_and_applies_updates() {
    let fixture = GlobalConfigFixture::new();
    assert!(
        !fixture.config_path().exists(),
        "precondition: config missing"
    );

    let mut cmd = fixture.command();
    let output = cmd
        .arg("config")
        .arg("global")
        .arg("set")
        .arg("--json")
        .arg("world.enabled=false")
        .arg("policy.mode=enforce")
        .arg("sync.exclude=[\"a\",\"b\"]")
        .output()
        .expect("failed to run config global set");

    assert!(
        output.status.success(),
        "config global set should succeed: {output:?}"
    );
    assert!(
        fixture.config_path().exists(),
        "global set should create config"
    );

    let json: JsonValue = serde_json::from_slice(&output.stdout).expect("set output JSON parse");
    assert_eq!(
        json.pointer("/world/enabled").and_then(|v| v.as_bool()),
        Some(false)
    );
    assert_eq!(
        json.pointer("/policy/mode").and_then(|v| v.as_str()),
        Some("enforce")
    );
    assert_eq!(
        json.pointer("/sync/exclude")
            .and_then(|v| v.as_array())
            .and_then(|v| v.iter().map(|x| x.as_str()).collect::<Option<Vec<_>>>()),
        Some(vec![".git/**", ".substrate/**", "a", "b"])
    );
}

#[test]
fn config_global_set_rejects_unknown_keys_without_writing() {
    let fixture = GlobalConfigFixture::new();
    assert!(
        !fixture.config_path().exists(),
        "precondition: config missing"
    );

    let output = fixture
        .command()
        .arg("config")
        .arg("global")
        .arg("set")
        .arg("nope.key=true")
        .output()
        .expect("failed to run config global set");

    assert_eq!(
        output.status.code(),
        Some(2),
        "unknown key must return exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unsupported config key 'nope.key'"),
        "expected unknown config key diagnostic, got: {stderr}"
    );
    assert!(
        !fixture.config_path().exists(),
        "global set must not create config.yaml on error"
    );
}

#[test]
fn config_global_init_force_overwrites_existing_config() {
    let fixture = GlobalConfigFixture::new();
    fixture.write_raw_config(
        "world:\n  enabled: false\n  anchor_mode: custom\n  anchor_path: /tmp/custom\n  caged: false\npolicy:\n  mode: disabled\nsync:\n  auto_sync: true\n  direction: both\n  conflict_policy: abort\n  exclude: [\"user\"]\n",
    );

    let output = fixture.global_init(true);
    assert!(
        output.status.success(),
        "config global init --force should succeed: {output:?}"
    );

    let json = fixture.global_show_json();
    let patch = json
        .as_object()
        .expect("config global show --json should return a JSON object");
    assert!(patch.is_empty(), "expected empty patch JSON, got: {json}");
}
