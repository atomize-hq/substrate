#![cfg(unix)]

mod common;

use assert_cmd::Command;
use common::substrate_shell_driver;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tempfile::{Builder, TempDir};

struct AgentsValidateFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
    workspace_root: PathBuf,
}

impl AgentsValidateFixture {
    fn new() -> Self {
        let safe_parent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
            })
            .expect("secure agents fixture requires XDG_RUNTIME_DIR or HOME");
        let temp = Builder::new()
            .prefix("substrate-agents-validate-")
            .tempdir_in(safe_parent)
            .expect("failed to allocate integration test temp dir");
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

    fn write_global_policy_patch(&self, contents: &str) {
        fs::write(self.substrate_home.join("policy.yaml"), contents)
            .expect("failed to write policy.yaml");
    }

    fn write_agent_file(&self, file_name: &str, contents: &str) {
        let agents_dir = self.substrate_home.join("agents");
        fs::create_dir_all(&agents_dir).expect("failed to create agents directory");
        fs::write(agents_dir.join(file_name), contents).expect("failed to write agent file");
    }

    fn validate(&self) -> std::process::Output {
        self.command()
            .current_dir(&self.workspace_root)
            .arg("agents")
            .arg("validate")
            .output()
            .expect("failed to run agents validate")
    }
}

fn valid_cli_agent_file(
    agent_id: &str,
    runtime_family: Option<&str>,
    policy_overlay: Option<&str>,
) -> String {
    let overlay = policy_overlay.unwrap_or("");
    let family = runtime_family.unwrap_or("codex");
    format!(
        "version: 3\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: true\n  protocol: substrate.agent.session\n  placements:\n    world:\n      enabled: true\n      cli:\n        binary: codex\n        mode: persistent\n        runtime_family: {family}\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n      selection: {{harness: {family}, provider: test, connection_profile: \"global:test\", model: test-model}}\n{}",
        if overlay.is_empty() {
            String::new()
        } else {
            format!("policy_overlay:\n{overlay}")
        }
    )
}

fn valid_cli_agent_file_v3(agent_id: &str) -> String {
    valid_cli_agent_file_v3_with_enabled_placements(agent_id, true, false)
}

fn valid_cli_agent_file_v3_with_enabled_placements(
    agent_id: &str,
    host_enabled: bool,
    world_enabled: bool,
) -> String {
    valid_cli_agent_file_v3_with_top_level_state(agent_id, true, host_enabled, world_enabled)
}

fn valid_cli_agent_file_v3_with_top_level_state(
    agent_id: &str,
    top_level_enabled: bool,
    host_enabled: bool,
    world_enabled: bool,
) -> String {
    format!(
        "version: 3\nid: {agent_id}\nconfig:\n  kind: cli\n  enabled: {top_level_enabled}\n  protocol: substrate.agent.session\n  placements:\n    host:\n      enabled: {host_enabled}\n      cli:\n        binary: codex\n        mode: persistent\n        runtime_family: codex\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: true\n      selection: {{harness: codex, provider: test, connection_profile: \"global:test\", model: test-model}}\n    world:\n      enabled: {world_enabled}\n      cli:\n        binary: codex\n        mode: persistent\n        runtime_family: codex\n      capabilities:\n        session_start: true\n        session_resume: true\n        session_fork: true\n        session_stop: true\n        status_snapshot: true\n        event_stream: true\n        llm: true\n      selection: {{harness: codex, provider: test, connection_profile: \"global:test\", model: test-model}}\n"
    )
}

#[test]
fn agents_validate_accepts_valid_inventory_and_restrictive_world_fs_overlay() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    let world_root = fixture._temp.path().join("world-root");
    fs::create_dir(&world_root).expect("create custom World root");
    let allowed = world_root.join("allowed");
    fs::create_dir(&allowed).expect("create allowed directory");
    fixture.write_global_policy_patch(
        r#"
world_fs:
  host_visible: false
  read:
    allow_list: ["."]
"#,
    );
    fs::set_permissions(
        fixture.substrate_home.join("policy.yaml"),
        fs::Permissions::from_mode(0o600),
    )
    .expect("secure policy fixture");
    fixture.write_agent_file(
        "codex.yaml",
        &valid_cli_agent_file(
            "codex",
            Some("codex"),
            Some("  world_fs:\n    read:\n      allow_list:\n        - \"allowed\"\n"),
        ),
    );
    for root in [
        &fixture.workspace_root,
        &fixture.substrate_home,
        &fixture.substrate_home.join("agents"),
    ] {
        std::os::unix::fs::symlink(fixture._temp.path(), root.join("allowed"))
            .expect("create test-owned escape symlink");
    }

    let output = fixture
        .command()
        .current_dir(&fixture.workspace_root)
        .arg("--anchor-mode")
        .arg("custom")
        .arg("--anchor-path")
        .arg(&world_root)
        .args(["agents", "validate"])
        .output()
        .expect("run agents validate");
    assert!(
        output.status.success(),
        "valid inventory and restrictive world_fs overlay should succeed: {output:?}"
    );
}

#[test]
fn agents_validate_accepts_supported_cli_runtime_family_values() {
    for (agent_id, runtime_family) in [("codex", "codex"), ("claude_code", "claude_code")] {
        let fixture = AgentsValidateFixture::new();
        fixture.init_workspace();
        fixture.write_agent_file(
            &format!("{agent_id}.yaml"),
            &valid_cli_agent_file(agent_id, Some(runtime_family), None),
        );

        let output = fixture.validate();
        assert!(
            output.status.success(),
            "supported runtime_family '{runtime_family}' should validate: {output:?}"
        );
    }
}

#[test]
fn agents_validate_rejects_unknown_keys_with_exit_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "bad_unknown.yaml",
        &valid_cli_agent_file("bad_unknown", Some("codex"), None).replacen(
            "config:\n",
            "unknown_key: true\nconfig:\n",
            1,
        ),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "unknown key should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("bad_unknown.yaml") && stderr.contains("unknown_key"),
        "stderr should mention the file path and unknown key\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_rejects_protocol_with_leading_or_trailing_whitespace() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "bad_protocol.yaml",
        &valid_cli_agent_file("bad_protocol", Some("codex"), None).replace(
            "protocol: substrate.agent.session",
            "protocol: \" substrate.agent.session \"",
        ),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "whitespace-padded protocol should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("bad_protocol.yaml")
            && stderr.contains("config.protocol must not include leading or trailing whitespace"),
        "stderr should mention protocol whitespace rejection\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_rejects_invalid_dotted_protocol_with_exit_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "bad_protocol.yaml",
        &valid_cli_agent_file("bad_protocol", Some("codex"), None).replace(
            "protocol: substrate.agent.session",
            "protocol: \"uaa agent session\"",
        ),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid dotted protocol should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("bad_protocol.yaml")
            && stderr.contains("config.protocol 'uaa agent session' must be a lowercase dotted id"),
        "stderr should mention dotted-id validation\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_accepts_version_3_placement_inventory() {
    for (host_enabled, world_enabled) in [(true, false), (false, true)] {
        let fixture = AgentsValidateFixture::new();
        fixture.init_workspace();
        let contents = if host_enabled && !world_enabled {
            valid_cli_agent_file_v3("codex")
        } else {
            valid_cli_agent_file_v3_with_enabled_placements("codex", host_enabled, world_enabled)
        };
        fixture.write_agent_file("codex.yaml", &contents);

        let output = fixture.validate();
        assert!(
            output.status.success(),
            "single-placement version 3 inventory should validate: {output:?}"
        );
    }
}

#[test]
fn agents_validate_rejects_version_3_inventory_without_enabled_placements() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "codex.yaml",
        &valid_cli_agent_file_v3_with_enabled_placements("codex", false, false),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "version 3 inventory without enabled placements should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("codex.yaml")
            && stderr.contains("must enable at least one placement"),
        "stderr should explain why all-disabled placement inventories are rejected\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_accepts_top_level_disabled_version_3_inventory_without_enabled_placements() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "codex.yaml",
        &valid_cli_agent_file_v3_with_top_level_state("codex", false, false, false),
    );

    let output = fixture.validate();
    assert!(
        output.status.success(),
        "top-level disabled version 3 inventory should preserve disabled semantics: {output:?}"
    );
}

#[test]
fn agents_validate_accepts_multi_enabled_version_3_inventory_after_packet_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "codex.yaml",
        &valid_cli_agent_file_v3_with_enabled_placements("codex", true, true),
    );

    let output = fixture.validate();
    assert!(
        output.status.success(),
        "multi-enabled version 3 inventory should validate after Packet 2: {output:?}"
    );
}

#[test]
fn agents_validate_rejects_invalid_cli_runtime_family_with_exit_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "bad_runtime_family.yaml",
        &valid_cli_agent_file("bad_runtime_family", Some("codex"), None)
            .replace("runtime_family: codex", "runtime_family: codex_world"),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid runtime_family should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("bad_runtime_family.yaml")
            && stderr.contains("runtime_family")
            && stderr.contains("unknown variant"),
        "stderr should mention runtime_family enum validation\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_rejects_unknown_version_3_placement_with_exit_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "bad_placement.yaml",
        &valid_cli_agent_file("bad_placement", Some("codex"), None)
            .replace("    world:\n", "    moon:\n"),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "unknown placement should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("bad_placement.yaml")
            && stderr.contains("placements")
            && stderr.contains("moon"),
        "stderr should mention the unknown placement key\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_rejects_filename_id_mismatch_with_exit_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    fixture.write_agent_file(
        "mismatch.yaml",
        &valid_cli_agent_file("other", Some("codex"), None),
    );

    let output = fixture.validate();
    assert_eq!(
        output.status.code(),
        Some(2),
        "id mismatch should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("mismatch.yaml")
            && stderr.contains("id 'other' must match filename 'mismatch.yaml'"),
        "stderr should mention the file path and id mismatch\nstderr: {stderr}"
    );
}

#[test]
fn agents_validate_rejects_world_fs_broadening_with_exit_2() {
    let fixture = AgentsValidateFixture::new();
    fixture.init_workspace();
    let world_root = fixture._temp.path().join("world-root");
    fs::create_dir(&world_root).expect("create custom World root");
    fs::create_dir(world_root.join("allowed")).expect("create base allowed directory");
    fs::create_dir(world_root.join("sibling")).expect("create broader sibling directory");
    fixture.write_global_policy_patch(
        r#"
world_fs:
  host_visible: false
  read:
    allow_list: ["allowed"]
"#,
    );
    fs::set_permissions(
        fixture.substrate_home.join("policy.yaml"),
        fs::Permissions::from_mode(0o600),
    )
    .expect("secure policy fixture");
    fixture.write_agent_file(
        "broaden.yaml",
        &valid_cli_agent_file(
            "broaden",
            Some("codex"),
            Some("  world_fs:\n    read:\n      allow_list:\n        - \"sibling\"\n"),
        ),
    );

    let output = fixture
        .command()
        .current_dir(&fixture.workspace_root)
        .arg("--anchor-mode")
        .arg("custom")
        .arg("--anchor-path")
        .arg(&world_root)
        .args(["agents", "validate"])
        .output()
        .expect("run agents validate");
    assert_eq!(
        output.status.code(),
        Some(2),
        "world_fs broadening should exit 2: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("broaden.yaml")
            && stderr.contains("policy_overlay.world_fs.read.allow_list")
            && stderr.contains("broadens beyond the effective base policy"),
        "stderr should mention the file path and the world_fs broadening reason\nstderr: {stderr}"
    );
}
