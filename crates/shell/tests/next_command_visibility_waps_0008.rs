#![cfg(all(unix, target_os = "linux"))]

mod support;

use support::{AgentSocket, ShellEnvFixture, SocketResponse};

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::{Builder, TempDir};

struct Waps0008Fixture {
    shell: ShellEnvFixture,
    _socket_dir: TempDir,
    project_dir: PathBuf,
    socket_path: PathBuf,
}

impl Waps0008Fixture {
    fn new() -> Self {
        let shell = ShellEnvFixture::new_secure();
        let socket_dir = Builder::new()
            .prefix("substrate-waps-0008-sock-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")
            .expect("failed to create socket tempdir");
        let socket_path = socket_dir.path().join("substrate.sock");
        let project_dir = shell.home().join("project");
        fs::create_dir_all(&project_dir).expect("failed to create project dir");

        let workspace_substrate_dir = project_dir.join(".substrate");
        fs::create_dir_all(&workspace_substrate_dir)
            .expect("failed to create workspace .substrate");

        Self {
            shell,
            _socket_dir: socket_dir,
            project_dir,
            socket_path,
        }
    }

    fn substrate_home(&self) -> PathBuf {
        self.shell.home().join(".substrate")
    }

    fn workspace_config_path(&self) -> PathBuf {
        self.project_dir.join(".substrate").join("workspace.yaml")
    }

    fn workspace_policy_path(&self) -> PathBuf {
        self.project_dir.join(".substrate").join("policy.yaml")
    }

    fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    fn write_global_config_patch(&self, contents: &str) {
        let substrate_home = self.substrate_home();
        fs::create_dir_all(&substrate_home).expect("failed to create SUBSTRATE_HOME");
        fs::write(substrate_home.join("config.yaml"), contents).expect("write config.yaml");
    }

    fn write_workspace_config_patch(&self, contents: &str) {
        fs::write(self.workspace_config_path(), contents).expect("write workspace.yaml");
    }

    fn write_workspace_policy_patch(&self, contents: &str) {
        fs::write(self.workspace_policy_path(), contents).expect("write workspace policy.yaml");
    }

    fn spawn_pipe_shell(&self, trace_log: &Path) -> PipeShell {
        support::ensure_substrate_built();

        let stdout = tempfile::tempfile().expect("create stdout capture");
        let stderr = tempfile::tempfile().expect("create stderr capture");
        let mut cmd = Command::new(support::binary_path());
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::from(
                stdout.try_clone().expect("clone stdout capture"),
            ))
            .stderr(Stdio::from(
                stderr.try_clone().expect("clone stderr capture"),
            ))
            .current_dir(&self.project_dir)
            .env("TMPDIR", support::common::shared_tmpdir())
            .env("HOME", self.shell.home())
            .env("USERPROFILE", self.shell.home())
            .env("SHELL", "/bin/bash")
            .env("SUBSTRATE_HOME", self.substrate_home())
            .env("SHIM_TRACE_LOG", trace_log)
            .env("SUBSTRATE_WORLD_SOCKET", self.socket_path())
            .env_remove("SUBSTRATE_FORCE_PTY")
            .env_remove("SUBSTRATE_WORLD")
            .env_remove("SUBSTRATE_WORLD_ENABLED")
            .env_remove("SUBSTRATE_WORLD_ID")
            .env("SUBSTRATE_OVERRIDE_WORLD", "enabled")
            .env_remove("SUBSTRATE_NO_SHIMS")
            .env_remove("SUBSTRATE_SHIM_PATH")
            .env_remove("SUBSTRATE_SHIM_ORIGINAL_PATH")
            .env_remove("SUBSTRATE_SHIM_DEPLOY_DIR")
            .env_remove("SHIM_ORIGINAL_PATH")
            .env_remove("PATH_BEFORE_SUBSTRATE_SHIM")
            .arg("--install-prefix")
            .arg(self.substrate_home())
            .arg("--shim-skip");

        PipeShell {
            child: Some(cmd.spawn().expect("spawn substrate pipe shell")),
            stdout,
            stderr,
        }
    }
}

// Own the child through every assertion and fixture write, including unwinding. File-backed
// captures cannot fill a pipe or require a reader thread to join after a descendant inherits it.
struct PipeShell {
    child: Option<Child>,
    stdout: fs::File,
    stderr: fs::File,
}

impl PipeShell {
    fn output(&mut self, status: Option<ExitStatus>) -> String {
        fn read_capture(file: &mut fs::File) -> String {
            let mut bytes = Vec::new();
            match file
                .seek(SeekFrom::Start(0))
                .and_then(|_| file.read_to_end(&mut bytes))
            {
                Ok(_) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(error) => format!("<failed to read capture: {error}>"),
            }
        }
        let status = status.map_or_else(|| "unavailable".to_string(), |status| status.to_string());
        format!(
            "status={status}, stdout={:?}, stderr={:?}",
            read_capture(&mut self.stdout),
            read_capture(&mut self.stderr)
        )
    }

    fn stop(&mut self) -> String {
        let Some(mut child) = self.child.take() else {
            return "child already reaped".into();
        };
        drop(child.stdin.take());
        let mut errors = Vec::new();
        match child.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) => {
                if let Err(error) = child.kill() {
                    errors.push(format!("kill: {error}"));
                }
            }
            Err(error) => {
                errors.push(format!("try_wait: {error}"));
                if let Err(error) = child.kill() {
                    errors.push(format!("kill: {error}"));
                }
            }
        }
        let status = match child.wait() {
            Ok(status) => Some(status),
            Err(error) => {
                errors.push(format!("wait: {error}"));
                None
            }
        };
        format!("{}; cleanup errors: {errors:?}", self.output(status))
    }

    fn fail(
        &mut self,
        stage: &str,
        records: &Arc<Mutex<Vec<serde_json::Value>>>,
        detail: &str,
    ) -> ! {
        let count = records.lock().map(|guard| guard.len()).unwrap_or(0);
        let output = self.stop();
        panic!("{stage}: {detail}; recorded execute requests: {count}; {output}");
    }

    fn send(&mut self, command: &str, records: &Arc<Mutex<Vec<serde_json::Value>>>) {
        let stdin = self
            .child
            .as_mut()
            .expect("child already reaped")
            .stdin
            .as_mut()
            .expect("child stdin");
        let result = stdin
            .write_all(format!("{command}\n").as_bytes())
            .and_then(|_| stdin.flush());
        if let Err(error) = result {
            self.fail(command, records, &format!("write/flush failed: {error}"));
        }
    }

    fn close(&mut self, records: &Arc<Mutex<Vec<serde_json::Value>>>) {
        drop(
            self.child
                .as_mut()
                .expect("child already reaped")
                .stdin
                .take(),
        );
        let start = Instant::now();
        loop {
            match self
                .child
                .as_mut()
                .expect("child already reaped")
                .try_wait()
            {
                Ok(Some(status)) => {
                    self.child
                        .take()
                        .expect("child already reaped")
                        .wait()
                        .expect("reap substrate");
                    let output = self.output(Some(status));
                    assert!(
                        status.success(),
                        "substrate pipe shell failed on close: {output}"
                    );
                    return;
                }
                Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(None) => self.fail("close", records, "timed out waiting for child exit"),
                Err(error) => self.fail("close", records, &format!("try_wait failed: {error}")),
            }
        }
    }
}

impl Drop for PipeShell {
    fn drop(&mut self) {
        if self.child.is_some() {
            eprintln!("substrate child cleanup during unwind: {}", self.stop());
        }
    }
}

fn wait_for_records(
    child: &mut PipeShell,
    records: &Arc<Mutex<Vec<serde_json::Value>>>,
    expected: usize,
    timeout: Duration,
) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        let len = records.lock().map(|guard| guard.len()).unwrap_or(0);
        if len >= expected {
            return;
        }
        match child
            .child
            .as_mut()
            .expect("child already reaped")
            .try_wait()
        {
            Ok(Some(_)) => child.fail(
                "request wait",
                records,
                &format!("child exited before request {expected}"),
            ),
            Ok(None) => {}
            Err(error) => child.fail(
                "request wait",
                records,
                &format!("try_wait failed: {error}"),
            ),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.fail(
        "request wait",
        records,
        &format!("timed out waiting for {expected} recorded execute requests"),
    );
}

#[test]
fn waps_0008_policy_patch_edits_visible_to_next_command() {
    let fixture = Waps0008Fixture::new();

    // Workspace marker file + initial config. Keep policy.mode non-disabled so policy resolution
    // always runs before sending a world-service request.
    fixture.write_workspace_config_patch("{}\n");
    fixture.write_global_config_patch(
        "world:\n  enabled: true\n  anchor_mode: follow-cwd\n  anchor_path: \"\"\n  caged: false\n\npolicy:\n  mode: observe\n\nsync:\n  auto_sync: false\n  direction: from_world\n  conflict_policy: prefer_host\n  exclude: []\n",
    );

    // Start with a writable world_fs policy so the snapshot is `writable`.
    fixture.write_workspace_policy_patch(
        "world_fs:\n  host_visible: true\n  fail_closed:\n    routing: false\n  write:\n    enabled: true\n",
    );

    let records: Arc<Mutex<Vec<serde_json::Value>>> = Arc::new(Mutex::new(Vec::new()));
    let _socket = AgentSocket::start(
        fixture.socket_path(),
        SocketResponse::CapabilitiesAndHostExecuteRecord {
            scopes: vec![],
            records: records.clone(),
        },
    );

    let trace_log = fixture.shell.home().join(".substrate/trace.jsonl");
    let mut child = fixture.spawn_pipe_shell(&trace_log);
    child.send("echo first", &records);
    wait_for_records(&mut child, &records, 1, Duration::from_secs(5));

    // Flip to read_only + require_world. Change file size to guarantee cache invalidation even if
    // filesystem mtime is coarse.
    fixture.write_workspace_policy_patch(
        "world_fs:\n  host_visible: true\n  write:\n    enabled: false\n  fail_closed:\n    routing: true\n\nmetadata:\n  test_marker: waps-0008\n",
    );

    child.send("echo second", &records);
    wait_for_records(&mut child, &records, 2, Duration::from_secs(5));

    child.close(&records);

    let records = records.lock().expect("records lock");
    assert_eq!(
        records.len(),
        2,
        "expected exactly two world-service execute requests"
    );
    assert_eq!(
        records[0].get("cmd").and_then(|v| v.as_str()),
        Some("echo first")
    );
    assert_eq!(
        records[1].get("cmd").and_then(|v| v.as_str()),
        Some("echo second")
    );
    let write_enabled_1 = records[0]
        .pointer("/policy_snapshot/world_fs/write/enabled")
        .and_then(|v| v.as_bool());
    let write_enabled_2 = records[1]
        .pointer("/policy_snapshot/world_fs/write/enabled")
        .and_then(|v| v.as_bool());
    assert_eq!(
        write_enabled_1,
        Some(true),
        "first command should use write.enabled=true snapshot"
    );
    assert_eq!(
        write_enabled_2,
        Some(false),
        "second command should reflect edited policy patch"
    );
}

#[test]
fn waps_0008_config_edits_visible_to_next_command() {
    let fixture = Waps0008Fixture::new();

    // Start with observe mode from global config; workspace patch is empty.
    fixture.write_workspace_config_patch("{}\n");
    fixture.write_global_config_patch(
        "world:\n  enabled: true\n  anchor_mode: follow-cwd\n  anchor_path: \"\"\n  caged: false\n\npolicy:\n  mode: observe\n\nsync:\n  auto_sync: false\n  direction: from_world\n  conflict_policy: prefer_host\n  exclude: []\n",
    );
    fixture.write_workspace_policy_patch(
        "world_fs:\n  host_visible: true\n  fail_closed:\n    routing: false\n  write:\n    enabled: true\n",
    );

    let records: Arc<Mutex<Vec<serde_json::Value>>> = Arc::new(Mutex::new(Vec::new()));
    let _socket = AgentSocket::start(
        fixture.socket_path(),
        SocketResponse::CapabilitiesAndHostExecuteRecord {
            scopes: vec![],
            records: records.clone(),
        },
    );

    let trace_log = fixture.shell.home().join(".substrate/trace.jsonl");
    let mut child = fixture.spawn_pipe_shell(&trace_log);
    child.send("echo first", &records);
    wait_for_records(&mut child, &records, 1, Duration::from_secs(5));

    // Edit both config.yaml and workspace.yaml; workspace patch should take precedence.
    fixture.write_global_config_patch(
        "world:\n  enabled: true\n  anchor_mode: follow-cwd\n  anchor_path: \"\"\n  caged: false\n\npolicy:\n  mode: disabled\n\nsync:\n  auto_sync: false\n  direction: from_world\n  conflict_policy: prefer_host\n  exclude: []\n\n# waps-0008-global\n",
    );
    fixture.write_workspace_config_patch("policy:\n  mode: enforce\n\n# waps-0008-workspace\n");

    child.send("echo second", &records);
    wait_for_records(&mut child, &records, 2, Duration::from_secs(5));

    child.close(&records);

    let records = records.lock().expect("records lock");
    assert_eq!(
        records.len(),
        2,
        "expected exactly two world-service execute requests"
    );
    assert_eq!(
        records[0].get("cmd").and_then(|v| v.as_str()),
        Some("echo first")
    );
    assert_eq!(
        records[1].get("cmd").and_then(|v| v.as_str()),
        Some("echo second")
    );

    let mode_1 = records[0]
        .pointer("/env/SUBSTRATE_POLICY_MODE")
        .and_then(|v| v.as_str())
        .unwrap_or("<missing>");
    let mode_2 = records[1]
        .pointer("/env/SUBSTRATE_POLICY_MODE")
        .and_then(|v| v.as_str())
        .unwrap_or("<missing>");

    assert_eq!(
        mode_1, "observe",
        "first command should use policy.mode=observe from config.yaml"
    );
    assert_eq!(
        mode_2, "enforce",
        "second command should reflect edited config.yaml + workspace.yaml"
    );
}
