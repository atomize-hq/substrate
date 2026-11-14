#![cfg(unix)]

mod support;

#[cfg(target_os = "linux")]
use support::substrate_command_for_secure_home;
use support::ShellEnvFixture;
#[cfg(not(target_os = "linux"))]
use support::{substrate_command_for_home, AgentSocket, SocketResponse};

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "linux"))]
use tempfile::Builder;

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write file");
}

fn normalize_stdout(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .replace("\r\n", "\n")
        .trim()
        .to_string()
}

fn assert_contains(haystack: &str, needle: &str) {
    assert!(
        haystack.contains(needle),
        "expected output to contain {needle:?}, output={haystack:?}"
    );
}

fn assert_contains_case_insensitive(haystack: &str, needle: &str) {
    let lower = haystack.to_lowercase();
    assert!(
        lower.contains(&needle.to_lowercase()),
        "expected output to contain {needle:?} (case-insensitive), output={haystack:?}"
    );
}

#[cfg(not(target_os = "linux"))]
fn assert_before(haystack: &str, a: &str, b: &str) {
    let pos_a = haystack.find(a).unwrap_or_else(|| {
        panic!("expected output to contain {a:?}, output={haystack:?}");
    });
    let pos_b = haystack.find(b).unwrap_or_else(|| {
        panic!("expected output to contain {b:?}, output={haystack:?}");
    });
    assert!(
        pos_a < pos_b,
        "expected {a:?} to appear before {b:?}, output={haystack:?}"
    );
}

fn global_config_path(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join(".substrate/config.yaml")
}

fn global_deps_dir(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join(".substrate/deps")
}

fn workspace_root(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join("ws")
}

#[cfg(not(target_os = "linux"))]
fn workspace_config_path(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".substrate/workspace.yaml")
}

#[cfg(not(target_os = "linux"))]
fn fake_world_bin_dir(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join("fake-world-bin")
}

#[cfg(not(target_os = "linux"))]
fn install_fake_apt_probe_tools(fixture: &ShellEnvFixture) {
    let bin_dir = fake_world_bin_dir(fixture);
    fs::create_dir_all(&bin_dir).expect("create fake world bin");
    write_file(
        &bin_dir.join("dpkg-query"),
        r#"#!/bin/sh
set -eu
pkg=""
for arg in "$@"; do
  pkg="$arg"
done
case "$pkg" in
  nodejs)
    printf 'install ok installed 20.0.0-1\n'
    ;;
  npm)
    printf 'install ok installed 10.0.0-1\n'
    ;;
  *)
    exit 1
    ;;
esac
"#,
    );
    let mut perms = fs::metadata(bin_dir.join("dpkg-query"))
        .expect("metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(bin_dir.join("dpkg-query"), perms).expect("chmod");
}

#[cfg(not(target_os = "linux"))]
fn install_fake_pacman_probe_tools(fixture: &ShellEnvFixture) {
    let bin_dir = fake_world_bin_dir(fixture);
    fs::create_dir_all(&bin_dir).expect("create fake world bin");
    write_file(
        &bin_dir.join("pacman"),
        r#"#!/bin/sh
set -eu
cmd="${1:-}"
pkg="${2:-}"
case "$cmd" in
  -Q)
    case "$pkg" in
      alpm|curl)
        exit 0
        ;;
      *)
        exit 1
        ;;
    esac
    ;;
  *)
    exit 1
    ;;
esac
"#,
    );
    let mut perms = fs::metadata(bin_dir.join("pacman"))
        .expect("metadata")
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(bin_dir.join("pacman"), perms).expect("chmod");
}

#[cfg(not(target_os = "linux"))]
fn start_world_socket_host_execute(prefix: &str) -> (tempfile::TempDir, PathBuf, AgentSocket) {
    let sock_tmp = Builder::new()
        .prefix(prefix)
        .tempdir_in("/tmp")
        .expect("socket tempdir");
    let socket_path = sock_tmp.path().join("world.sock");
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::CapabilitiesAndHostExecute { scopes: vec![] },
    );
    (sock_tmp, socket_path, socket)
}

#[cfg(not(target_os = "linux"))]
fn seed_global_inventory(fixture: &ShellEnvFixture) {
    write_file(
        &global_deps_dir(fixture).join("packages/node.yaml"),
        r#"version: 1
name: node
description: node via apt
runnable: true
entrypoints: ["node"]
install:
  method: apt
  apt:
    - name: nodejs
probe:
  command: "node --version"
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("packages/npm.yaml"),
        r#"version: 1
name: npm
description: npm via apt
runnable: true
entrypoints: ["npm", "npx"]
install:
  method: apt
  apt:
    - name: npm
probe:
  command: "npm --version && npx --version"
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("packages/bun.yaml"),
        r#"version: 1
name: bun
description: bun via script
runnable: true
entrypoints: ["bun"]
install:
  method: script
  script_path: ../scripts/bun.sh
probe:
  command: "bun --version"
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("scripts/bun.sh"),
        r#"#!/usr/bin/env bash
set -euo pipefail
echo "bun stub"
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("bundles/node-runtime.yaml"),
        r#"version: 1
name: node-runtime
description: node + npm
packages: ["node", "npm"]
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("packages/pacman-tool.yaml"),
        r#"version: 1
name: pacman-tool
description: pacman-backed system package prerequisite
runnable: false
install:
  method: pacman
  pacman:
    - curl
    - alpm
"#,
    );
}

fn write_global_config_builtins_disabled(fixture: &ShellEnvFixture, extra_yaml: &str) {
    write_file(
        &global_config_path(fixture),
        &format!(
            "world:\n  deps:\n    builtins: disabled\n{extra_yaml}",
            extra_yaml = extra_yaml
        ),
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn test_current_install_dry_run_prints_deterministic_plan_and_orders_apt_before_scripts() {
    let fixture = ShellEnvFixture::new();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(&ws_root).expect("create ws root");

    seed_global_inventory(&fixture);
    install_fake_apt_probe_tools(&fixture);
    install_fake_pacman_probe_tools(&fixture);
    write_global_config_builtins_disabled(&fixture, "    enabled: []\n");

    let (_sock_tmp, socket_path, _socket) =
        start_world_socket_host_execute("substrate-wdp3-install-dry-run-");
    let host_path = std::env::var("PATH").unwrap_or_default();
    let test_path = format!("{}:{host_path}", fake_world_bin_dir(&fixture).display());

    let mut cmd1 = substrate_command_for_home(&fixture);
    cmd1.current_dir(&ws_root)
        .env("PATH", &test_path)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            fake_world_bin_dir(&fixture),
        )
        .args([
            "world",
            "deps",
            "current",
            "install",
            "node-runtime",
            "pacman-tool",
            "bun",
            "--dry-run",
        ]);
    let out1 = cmd1.output().expect("run substrate");
    assert!(
        out1.status.success(),
        "expected exit 0, status={:?}\nstdout={}\nstderr={}",
        out1.status.code(),
        normalize_stdout(&out1.stdout),
        normalize_stdout(&out1.stderr)
    );
    let stdout1 = normalize_stdout(&out1.stdout);

    assert_contains_case_insensitive(&stdout1, "apt");
    assert_contains_case_insensitive(&stdout1, "pacman");
    assert_contains_case_insensitive(&stdout1, "script");
    assert_contains(&stdout1, "nodejs");
    assert_contains(&stdout1, "alpm");
    assert_contains(&stdout1, "npm");
    assert_contains(&stdout1, "bun");
    assert_contains(&stdout1, "curl");
    assert_before(&stdout1, "nodejs", "alpm");
    assert_before(&stdout1, "alpm", "curl");
    assert_before(&stdout1, "curl", "bun");

    let mut cmd2 = substrate_command_for_home(&fixture);
    cmd2.current_dir(&ws_root)
        .env("PATH", &test_path)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            fake_world_bin_dir(&fixture),
        )
        .args([
            "world",
            "deps",
            "current",
            "install",
            "node-runtime",
            "pacman-tool",
            "bun",
            "--dry-run",
        ]);
    let out2 = cmd2.output().expect("run substrate (second time)");
    assert!(
        out2.status.success(),
        "expected exit 0 (second run), status={:?}\nstdout={}\nstderr={}",
        out2.status.code(),
        normalize_stdout(&out2.stdout),
        normalize_stdout(&out2.stderr)
    );
    let stdout2 = normalize_stdout(&out2.stdout);
    assert_eq!(
        stdout1, stdout2,
        "expected deterministic dry-run stdout; first={stdout1:?} second={stdout2:?}"
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn test_current_sync_dry_run_prints_plan_for_effective_enabled_set() {
    let fixture = ShellEnvFixture::new();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(&ws_root).expect("create ws root");

    seed_global_inventory(&fixture);
    install_fake_apt_probe_tools(&fixture);
    write_global_config_builtins_disabled(
        &fixture,
        "    enabled: [\"node-runtime\", \"bun\", \"bun\"]\n",
    );
    write_file(
        &workspace_config_path(&ws_root),
        "world:\n  deps:\n    enabled: [\"node-runtime\", \"node\"]\n",
    );

    let global_before = fs::read_to_string(global_config_path(&fixture)).expect("read config.yaml");
    let workspace_before =
        fs::read_to_string(workspace_config_path(&ws_root)).expect("read workspace.yaml");

    let (_sock_tmp, socket_path, _socket) =
        start_world_socket_host_execute("substrate-wdp3-sync-dry-run-");
    let host_path = std::env::var("PATH").unwrap_or_default();
    let test_path = format!("{}:{host_path}", fake_world_bin_dir(&fixture).display());

    let mut cmd1 = substrate_command_for_home(&fixture);
    cmd1.current_dir(&ws_root)
        .env("PATH", &test_path)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            fake_world_bin_dir(&fixture),
        )
        .args(["world", "deps", "current", "sync", "--dry-run"]);
    let out1 = cmd1.output().expect("run substrate");
    assert!(
        out1.status.success(),
        "expected exit 0, status={:?}\nstdout={}\nstderr={}",
        out1.status.code(),
        normalize_stdout(&out1.stdout),
        normalize_stdout(&out1.stderr)
    );
    let stdout1 = normalize_stdout(&out1.stdout);
    assert_contains_case_insensitive(&stdout1, "apt");
    assert_contains_case_insensitive(&stdout1, "script");
    assert_contains(&stdout1, "nodejs");
    assert_contains(&stdout1, "npm");
    assert_contains(&stdout1, "bun");
    assert_before(&stdout1, "nodejs", "bun");

    let global_after = fs::read_to_string(global_config_path(&fixture)).expect("read config.yaml");
    let workspace_after =
        fs::read_to_string(workspace_config_path(&ws_root)).expect("read workspace.yaml");
    assert_eq!(
        global_before, global_after,
        "dry-run must not modify global enabled patch"
    );
    assert_eq!(
        workspace_before, workspace_after,
        "dry-run must not modify workspace enabled patch"
    );

    let mut cmd2 = substrate_command_for_home(&fixture);
    cmd2.current_dir(&ws_root)
        .env("PATH", &test_path)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env(
            "SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR",
            fake_world_bin_dir(&fixture),
        )
        .args(["world", "deps", "current", "sync", "--dry-run"]);
    let out2 = cmd2.output().expect("run substrate (second time)");
    assert!(
        out2.status.success(),
        "expected exit 0 (second run), status={:?}\nstdout={}\nstderr={}",
        out2.status.code(),
        normalize_stdout(&out2.stdout),
        normalize_stdout(&out2.stderr)
    );
    let stdout2 = normalize_stdout(&out2.stdout);
    assert_eq!(
        stdout1, stdout2,
        "expected deterministic dry-run stdout; first={stdout1:?} second={stdout2:?}"
    );
}

#[test]
fn test_current_install_dry_run_surfaces_manual_items_as_blocked() {
    #[cfg(target_os = "linux")]
    let fixture = ShellEnvFixture::new_secure();
    #[cfg(not(target_os = "linux"))]
    let fixture = ShellEnvFixture::new();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(&ws_root).expect("create ws root");

    #[cfg(not(target_os = "linux"))]
    seed_global_inventory(&fixture);
    write_file(
        &global_deps_dir(&fixture).join("packages/asdf-node.yaml"),
        r#"version: 1
name: asdf-node
description: manual node install
runnable: true
entrypoints: ["node", "npm", "npx"]
install:
  method: manual
  manual_instructions: |
    MANUAL_TOKEN: install node via asdf inside the world
probe:
  command: "command -v node >/dev/null 2>&1"
"#,
    );
    write_global_config_builtins_disabled(&fixture, "    enabled: []\n");

    #[cfg(target_os = "linux")]
    let configs_before = {
        let workspace_config = ws_root.join(".substrate/workspace.yaml");
        write_file(&workspace_config, "world:\n  deps:\n    enabled: []\n");
        [global_config_path(&fixture), workspace_config].map(|path| {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
                .expect("secure authenticated fixture config");
            let contents = fs::read(&path).expect("read dry-run fixture config");
            (path, contents)
        })
    };
    #[cfg(target_os = "linux")]
    let mut cmd = substrate_command_for_secure_home(&fixture);
    #[cfg(not(target_os = "linux"))]
    let mut cmd = {
        let mut cmd = substrate_command_for_home(&fixture);
        cmd.env("SUBSTRATE_WORLD_SOCKET", ws_root.join("missing.sock"))
            .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual");
        cmd
    };
    cmd.current_dir(&ws_root).args([
        "world",
        "deps",
        "current",
        "install",
        "asdf-node",
        "--dry-run",
    ]);
    let out = cmd.output().expect("run substrate");
    assert!(
        out.status.success(),
        "expected exit 0, status={:?}\nstdout={}\nstderr={}",
        out.status.code(),
        normalize_stdout(&out.stdout),
        normalize_stdout(&out.stderr)
    );
    let stdout = normalize_stdout(&out.stdout);
    assert_contains(&stdout, "asdf-node");
    assert_contains_case_insensitive(&stdout, "manual");
    assert_contains(&stdout, "MANUAL_TOKEN");
    assert_contains_case_insensitive(&stdout, "blocked");
    #[cfg(target_os = "linux")]
    assert_eq!(
        stdout,
        concat!(
            "World deps plan (dry-run)\n",
            "APT: -\nPACMAN: -\nSCRIPT: -\n",
            "MANUAL (blocked):\n",
            "  - asdf-node\n",
            "      MANUAL_TOKEN: install node via asdf inside the world",
        ),
    );
    #[cfg(target_os = "linux")]
    for (path, before) in configs_before {
        assert_eq!(
            fs::read(&path).expect("read dry-run fixture config"),
            before
        );
    }
}
