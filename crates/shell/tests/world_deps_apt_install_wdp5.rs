#![cfg(unix)]

mod support;
#[path = "support/world_deps.rs"]
mod world_deps_fixture;

use support::{
    write_world_deps_fixture_file as write_file, AgentSocket, ShellEnvFixture, SocketResponse,
};

use predicates::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use world_deps_fixture::command as substrate_command_for_secure_home;

fn workspace_root(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join("ws")
}

fn global_config_path(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join(".substrate/config.yaml")
}

fn workspace_config_path(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".substrate/workspace.yaml")
}

fn global_deps_dir(fixture: &ShellEnvFixture) -> PathBuf {
    fixture.home().join(".substrate/deps")
}

fn write_global_config_builtins_disabled(fixture: &ShellEnvFixture, enabled_yaml: &str) {
    write_file(
        &global_config_path(fixture),
        &format!("world:\n  deps:\n    builtins: disabled\n    enabled: {enabled_yaml}\n"),
    );
}

fn write_workspace_config(workspace_root: &Path, enabled_yaml: &str) {
    write_file(
        &workspace_config_path(workspace_root),
        &format!("world:\n  deps:\n    enabled: {enabled_yaml}\n"),
    );
}

fn seed_inventory_for_apt_and_script(fixture: &ShellEnvFixture, script_token: &str) {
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
  command: "true"
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("packages/hello.yaml"),
        r#"version: 1
name: hello
description: hello via script
runnable: true
entrypoints: ["hello"]
install:
  method: script
  script_path: ../scripts/hello.sh
probe:
  command: "true"
"#,
    );

    write_file(
        &global_deps_dir(fixture).join("scripts/hello.sh"),
        &format!(
            r#"#!/bin/sh
set -eu
echo "{script_token}"
"#,
            script_token = script_token
        ),
    );
}

fn seed_two_script_packages_for_ordering(
    fixture: &ShellEnvFixture,
    first: (&str, &str),
    second: (&str, &str),
) {
    let (first_name, first_token) = first;
    let (second_name, second_token) = second;

    for (name, token) in [(first_name, first_token), (second_name, second_token)] {
        write_file(
            &global_deps_dir(fixture).join(format!("packages/{name}.yaml")),
            &format!(
                r#"version: 1
name: {name}
description: {name} via script
runnable: true
entrypoints: ["{name}"]
install:
  method: script
  script_path: ../scripts/{name}.sh
probe:
  command: "true"
"#,
            ),
        );
        write_file(
            &global_deps_dir(fixture).join(format!("scripts/{name}.sh")),
            &format!(
                r#"#!/bin/sh
set -eu
echo "{token}"
"#,
            ),
        );
    }
}

fn seed_manual_package(fixture: &ShellEnvFixture) {
    write_file(
        &global_deps_dir(fixture).join("packages/asdf-node.yaml"),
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
}

fn start_world_socket_execute_record(
    prefix: &str,
    stdout: &str,
    stderr: &str,
    exit: i32,
) -> (
    tempfile::TempDir,
    PathBuf,
    AgentSocket,
    Arc<Mutex<Vec<serde_json::Value>>>,
) {
    let records: Arc<Mutex<Vec<serde_json::Value>>> = Arc::new(Mutex::new(Vec::new()));
    let (sock_tmp, socket_path, socket) = world_deps_fixture::start_socket(
        prefix,
        SocketResponse::CapabilitiesAndExecuteRecord {
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
            exit,
            scopes: vec![],
            records: records.clone(),
        },
    );

    (sock_tmp, socket_path, socket, records)
}

fn recorded_cmds(records: &Arc<Mutex<Vec<serde_json::Value>>>) -> Vec<String> {
    records
        .lock()
        .expect("lock records")
        .iter()
        .filter_map(|value| value.get("cmd")?.as_str().map(|s| s.to_string()))
        .collect()
}

fn first_index_containing(cmds: &[String], needle: &str) -> Option<usize> {
    cmds.iter().position(|cmd| cmd.contains(needle))
}

#[test]
fn test_current_install_manual_exits_4_and_does_not_call_world_service() {
    if world_deps_fixture::run_in_private_world(stringify!(
        test_current_install_manual_exits_4_and_does_not_call_world_service
    )) {
        return;
    }
    let fixture = ShellEnvFixture::new_secure();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(ws_root.join(".substrate")).expect("create workspace .substrate");

    seed_manual_package(&fixture);
    write_global_config_builtins_disabled(&fixture, "[]");
    write_workspace_config(&ws_root, "[]");

    let (_sock_tmp, socket_path, _socket, records) =
        start_world_socket_execute_record("substrate-wdp5-manual-", "", "", 0);

    substrate_command_for_secure_home(&fixture)
        .current_dir(&ws_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .args(["world", "deps", "current", "install", "asdf-node"])
        .assert()
        .code(4)
        .stderr(predicate::str::contains("MANUAL (blocked):"))
        .stderr(predicate::str::contains("MANUAL_TOKEN"));

    let cmds = recorded_cmds(&records);
    assert!(
        cmds.is_empty(),
        "expected no /v1/execute requests when manual items are blocked; cmds={cmds:?}"
    );
}

#[test]
fn test_current_list_available_ignores_legacy_world_deps_paths() {
    if world_deps_fixture::run_in_private_world(stringify!(
        test_current_list_available_ignores_legacy_world_deps_paths
    )) {
        return;
    }
    let fixture = ShellEnvFixture::new_secure();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(ws_root.join(".substrate")).expect("create workspace .substrate");

    seed_inventory_for_apt_and_script(&fixture, "SCRIPT_TOKEN_IGNORED");
    write_global_config_builtins_disabled(&fixture, "[]");
    write_workspace_config(&ws_root, "[]");

    // Seed legacy paths with intentionally invalid YAML: current inventory/enabled resolution
    // must not be influenced by these legacy files.
    write_file(
        &fixture.home().join(".substrate/manager_hooks.local.yaml"),
        "!!! not yaml\n",
    );
    write_file(
        &fixture.home().join(".substrate/world-deps.local.yaml"),
        "!!! not yaml\n",
    );
    write_file(
        &ws_root.join(".substrate/world-deps.selection.yaml"),
        "!!! not yaml\n",
    );
    write_file(&ws_root.join("config/manager_hooks.yaml"), "!!! not yaml\n");
    write_file(
        &ws_root.join("scripts/substrate/world-deps.yaml"),
        "!!! not yaml\n",
    );

    let out = substrate_command_for_secure_home(&fixture)
        .current_dir(&ws_root)
        .env(
            "SUBSTRATE_MANAGER_MANIFEST",
            ws_root.join("config/manager_hooks.yaml"),
        )
        .env(
            "SUBSTRATE_WORLD_DEPS_MANIFEST",
            ws_root.join("scripts/substrate/world-deps.yaml"),
        )
        .args(["world", "deps", "current", "list", "available", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let value: serde_json::Value = serde_json::from_slice(&out).expect("stdout JSON");
    let items = value["items"].as_array().cloned().unwrap_or_default();
    assert!(
        items
            .iter()
            .any(|it| it["kind"] == "package" && it["name"] == "node"),
        "expected current available to include seeded inventory package 'node'; items={items:?}"
    );
    assert!(
        items
            .iter()
            .any(|it| it["kind"] == "package" && it["name"] == "hello"),
        "expected current available to include seeded inventory package 'hello'; items={items:?}"
    );
}

#[test]
fn test_current_install_probes_apt_before_scripts_and_does_not_mutate_enabled_patches() {
    if world_deps_fixture::run_in_private_world(stringify!(
        test_current_install_probes_apt_before_scripts_and_does_not_mutate_enabled_patches
    )) {
        return;
    }
    let fixture = ShellEnvFixture::new_secure();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(ws_root.join(".substrate")).expect("create workspace .substrate");

    let script_token = "SCRIPT_TOKEN_WDP5_INSTALL";
    seed_inventory_for_apt_and_script(&fixture, script_token);
    write_global_config_builtins_disabled(&fixture, "[]");
    write_workspace_config(&ws_root, "[]");

    let global_before = fs::read_to_string(global_config_path(&fixture)).expect("read config.yaml");
    let workspace_before =
        fs::read_to_string(workspace_config_path(&ws_root)).expect("read workspace.yaml");

    let (_sock_tmp, socket_path, _socket, records) = start_world_socket_execute_record(
        "substrate-wdp5-install-",
        "__SUBSTRATE_WDAP1__ nodejs 1 20.19.4\n",
        "",
        0,
    );

    substrate_command_for_secure_home(&fixture)
        .current_dir(&ws_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .args(["world", "deps", "current", "install", "node", "hello"])
        .assert()
        .success();

    let global_after = fs::read_to_string(global_config_path(&fixture)).expect("read config.yaml");
    let workspace_after =
        fs::read_to_string(workspace_config_path(&ws_root)).expect("read workspace.yaml");
    assert_eq!(
        global_before, global_after,
        "current install must not modify global enabled patch"
    );
    assert_eq!(
        workspace_before, workspace_after,
        "current install must not modify workspace enabled patch"
    );

    let cmds = recorded_cmds(&records);
    let probe_idx = first_index_containing(&cmds, "dpkg-query");
    let script_idx = first_index_containing(&cmds, script_token);

    assert!(
        probe_idx.is_some(),
        "expected a dpkg-query probe to be sent to world-service; cmds={cmds:?}"
    );
    assert!(
        script_idx.is_some(),
        "expected script install command to include token {script_token:?}; cmds={cmds:?}"
    );
    assert!(
        probe_idx.unwrap() < script_idx.unwrap(),
        "expected apt probe before script execution; cmds={cmds:?}"
    );
    assert!(
        cmds.iter().all(|cmd| !cmd.contains("apt-get")),
        "expected no apt-get execution at runtime; cmds={cmds:?}"
    );
}

#[test]
fn test_current_sync_applies_effective_enabled_set_and_does_not_mutate_patches() {
    if world_deps_fixture::run_in_private_world(stringify!(
        test_current_sync_applies_effective_enabled_set_and_does_not_mutate_patches
    )) {
        return;
    }
    let fixture = ShellEnvFixture::new_secure();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(ws_root.join(".substrate")).expect("create workspace .substrate");

    let script_token = "SCRIPT_TOKEN_WDP5_SYNC";
    seed_inventory_for_apt_and_script(&fixture, script_token);
    write_global_config_builtins_disabled(&fixture, "[\"node\"]");
    write_workspace_config(&ws_root, "[\"hello\"]");

    let global_before = fs::read_to_string(global_config_path(&fixture)).expect("read config.yaml");
    let workspace_before =
        fs::read_to_string(workspace_config_path(&ws_root)).expect("read workspace.yaml");

    let (_sock_tmp, socket_path, _socket, records) = start_world_socket_execute_record(
        "substrate-wdp5-sync-",
        "__SUBSTRATE_WDAP1__ nodejs 1 20.19.4\n",
        "",
        0,
    );

    substrate_command_for_secure_home(&fixture)
        .current_dir(&ws_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .args(["world", "deps", "current", "sync"])
        .assert()
        .success();

    let global_after = fs::read_to_string(global_config_path(&fixture)).expect("read config.yaml");
    let workspace_after =
        fs::read_to_string(workspace_config_path(&ws_root)).expect("read workspace.yaml");
    assert_eq!(
        global_before, global_after,
        "current sync must not modify global enabled patch"
    );
    assert_eq!(
        workspace_before, workspace_after,
        "current sync must not modify workspace enabled patch"
    );

    let cmds = recorded_cmds(&records);
    assert!(
        first_index_containing(&cmds, "dpkg-query").is_some(),
        "expected a dpkg-query probe during sync; cmds={cmds:?}"
    );
    assert!(
        first_index_containing(&cmds, script_token).is_some(),
        "expected script execution during sync; cmds={cmds:?}"
    );
    assert!(
        cmds.iter().all(|cmd| !cmd.contains("apt-get")),
        "expected no apt-get execution during sync; cmds={cmds:?}"
    );
}

#[test]
fn test_current_install_unsatisfied_apt_exits_4_with_provisioning_remediation() {
    if world_deps_fixture::run_in_private_world(stringify!(
        test_current_install_unsatisfied_apt_exits_4_with_provisioning_remediation
    )) {
        return;
    }
    let fixture = ShellEnvFixture::new_secure();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(ws_root.join(".substrate")).expect("create workspace .substrate");

    let script_token = "SCRIPT_TOKEN_UNUSED";
    seed_inventory_for_apt_and_script(&fixture, script_token);
    write_global_config_builtins_disabled(&fixture, "[]");
    write_workspace_config(&ws_root, "[]");

    let (_sock_tmp, socket_path, _socket, records) = start_world_socket_execute_record(
        "substrate-wdp5-unsatisfied-",
        "__SUBSTRATE_WDAP1__ nodejs 0 -\n",
        "",
        0,
    );

    substrate_command_for_secure_home(&fixture)
        .current_dir(&ws_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .args(["world", "deps", "current", "install", "node", "hello"])
        .assert()
        .code(4)
        .stderr(predicate::str::contains(
            "substrate world enable --provision-deps",
        ))
        .stderr(predicate::str::contains(
            "Substrate will not mutate the host OS",
        ));

    let cmds = recorded_cmds(&records);
    assert!(
        first_index_containing(&cmds, "dpkg-query").is_some(),
        "expected a dpkg-query probe before fail-early; cmds={cmds:?}"
    );
    assert!(
        cmds.iter().all(|cmd| !cmd.contains("apt-get")),
        "expected no apt-get execution at runtime; cmds={cmds:?}"
    );
    assert!(
        first_index_containing(&cmds, script_token).is_none(),
        "expected fail-early before script installs; cmds={cmds:?}"
    );
}

#[test]
fn test_current_sync_preserves_enabled_order_for_script_packages() {
    if world_deps_fixture::run_in_private_world(stringify!(
        test_current_sync_preserves_enabled_order_for_script_packages
    )) {
        return;
    }
    let fixture = ShellEnvFixture::new_secure();
    let ws_root = workspace_root(&fixture);
    fs::create_dir_all(ws_root.join(".substrate")).expect("create workspace .substrate");

    let token_first = "SCRIPT_TOKEN_FIRST";
    let token_second = "SCRIPT_TOKEN_SECOND";
    seed_two_script_packages_for_ordering(
        &fixture,
        ("first", token_first),
        ("second", token_second),
    );
    write_global_config_builtins_disabled(&fixture, "[\"first\", \"second\"]");
    write_workspace_config(&ws_root, "[]");

    let (_sock_tmp, socket_path, _socket, records) =
        start_world_socket_execute_record("substrate-wdp5-script-order-", "", "", 0);

    substrate_command_for_secure_home(&fixture)
        .current_dir(&ws_root)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .args(["world", "deps", "current", "sync"])
        .assert()
        .success();

    let cmds = recorded_cmds(&records);
    let first_idx = first_index_containing(&cmds, token_first);
    let second_idx = first_index_containing(&cmds, token_second);
    assert!(
        first_idx.is_some() && second_idx.is_some(),
        "expected both script tokens to appear in execute cmd payloads; cmds={cmds:?}"
    );
    assert!(
        first_idx.unwrap() < second_idx.unwrap(),
        "expected script installs to preserve enabled order (first before second); cmds={cmds:?}"
    );
}
