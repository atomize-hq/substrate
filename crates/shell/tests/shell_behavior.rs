#![cfg(unix)]

mod support;

use predicates::prelude::*;
use std::fs;
use std::path::PathBuf;
#[cfg(not(target_os = "macos"))]
use std::process::{Command as StdCommand, Stdio};
#[cfg(all(not(target_os = "macos"), not(target_os = "linux")))]
use std::time::Duration;
use substrate_shell::needs_shell;
#[cfg(not(target_os = "macos"))]
use support::{binary_path, ensure_substrate_built};
use support::{get_substrate_binary, ShellEnvFixture};

fn setup_isolated_home(fixture: &ShellEnvFixture) -> PathBuf {
    let home = fixture.home().to_path_buf();
    let substrate_home = home.join(".substrate");
    fs::create_dir_all(substrate_home.join("shims")).expect("create shims directory");
    fs::write(
        substrate_home.join("config.yaml"),
        "world:\n  enabled: true\n  anchor_mode: workspace\n  anchor_path: \"\"\n  caged: true\n\npolicy:\n  mode: observe\n\nsync:\n  auto_sync: false\n  direction: from_world\n  conflict_policy: prefer_host\n  exclude: []\n",
    )
    .expect("write default config");
    home
}

#[test]
fn test_builtin_cd_side_effects() {
    let fixture = ShellEnvFixture::new_secure();
    let home = setup_isolated_home(&fixture);
    let temp = home.parent().unwrap();
    let target_dir = temp.join("test_dir");
    fs::create_dir(&target_dir).unwrap();

    let canonical_dir = target_dir.canonicalize().unwrap();
    let script = format!("cd {} && pwd", canonical_dir.display());

    get_substrate_binary()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("SUBSTRATE_CAGED", "0")
        .arg("--uncaged")
        .arg("-c")
        .arg(&script)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            canonical_dir.to_string_lossy().to_string(),
        ));
}

#[test]
fn test_ci_flag_strict_mode_ordering() {
    let fixture = ShellEnvFixture::new_secure();
    let home = setup_isolated_home(&fixture);
    let temp = home.parent().unwrap();
    let log_file = temp.join("trace.jsonl");

    get_substrate_binary()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .arg("--no-world")
        .arg("--shell")
        .arg("/bin/bash")
        .arg("--ci")
        .arg("-c")
        .arg("echo $UNDEFINED_VAR")
        .env_remove("UNDEFINED_VAR")
        .assert()
        .failure()
        .stderr(predicate::str::contains("UNDEFINED_VAR: unbound variable"));

    get_substrate_binary()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .arg("--no-world")
        .arg("--shell")
        .arg("/bin/bash")
        .arg("-c")
        .arg("echo $UNDEFINED_VAR")
        .env_remove("UNDEFINED_VAR")
        .assert()
        .success();
}

#[test]
fn test_script_mode_single_process() {
    let fixture = ShellEnvFixture::new_secure();
    let home = setup_isolated_home(&fixture);
    let temp = home.parent().unwrap();
    let script_file = temp.join("test.sh");

    fs::write(&script_file, "cd /tmp\npwd\nexport FOO=bar\necho $FOO").unwrap();

    get_substrate_binary()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .arg("-f")
        .arg(&script_file)
        .assert()
        .success()
        .stdout(predicate::str::contains("/tmp"))
        .stdout(predicate::str::contains("bar"));
}

#[test]
fn test_needs_shell_redirections() {
    assert!(needs_shell("echo hi 2>&1"));
    assert!(needs_shell("echo hi 1>/dev/null"));
    assert!(needs_shell("cat file 2>/dev/null"));
    assert!(needs_shell("cmd 1>&2"));
    assert!(needs_shell("echo test &>/dev/null"));

    assert!(!needs_shell("echo hello world"));
    assert!(!needs_shell("git status"));
}

#[test]
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "linux")))]
fn test_sigterm_exit_code() {
    use std::thread;

    ensure_substrate_built();
    let fixture = ShellEnvFixture::new_secure();
    let home = setup_isolated_home(&fixture);
    let substrate_bin = std::path::PathBuf::from(binary_path());

    let mut child = StdCommand::new(substrate_bin)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .arg("--no-world")
        .arg("-c")
        .arg("sleep 5")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    thread::sleep(Duration::from_millis(200));

    use nix::sys::signal::{kill, Signal};
    use nix::unistd::Pid;
    kill(Pid::from_raw(child.id() as i32), Signal::SIGTERM).unwrap();

    let status = child.wait().unwrap();
    let code = status.code();
    if let Some(code) = code {
        assert!(
            code == 143 || code == 0,
            "expected SIGTERM exit (143) or graceful shutdown (0), got {}",
            code
        );
    } else {
        use std::os::unix::process::ExitStatusExt;
        let signal = status.signal().unwrap_or_default();
        assert_eq!(
            signal,
            Signal::SIGTERM as i32,
            "expected SIGTERM signal ({}) but got {}",
            Signal::SIGTERM as i32,
            signal
        );
    }
}

#[cfg(target_os = "linux")]
mod signal_custody {
    use super::*;
    use nix::sys::signal::{kill, Signal};
    use nix::unistd::Pid;
    use std::io;
    use std::process::{Child, ExitStatus};
    use std::thread;
    use std::time::{Duration, Instant};

    // This module runs only in a fresh copy of this test binary. Its process is
    // the subreaper, so no other libtest case's children enter this custody set.
    struct Custody;

    impl Custody {
        fn new() -> Self {
            // SAFETY: PR_SET_CHILD_SUBREAPER takes an integer flag and no pointers.
            assert_eq!(
                unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) },
                0
            );
            Self
        }

        fn children(&self) -> io::Result<Vec<i32>> {
            let mut children = Vec::new();
            for task in fs::read_dir("/proc/self/task")? {
                let path = task?.path().join("children");
                match fs::read_to_string(path) {
                    Ok(value) => children.extend(
                        value
                            .split_whitespace()
                            .filter_map(|p| p.parse::<i32>().ok()),
                    ),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                }
            }
            children.sort_unstable();
            children.dedup();
            Ok(children)
        }

        fn cleanup(&self) -> Result<Vec<(i32, i32)>, String> {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut reaped = Vec::new();
            loop {
                // Only this single-purpose process waits for its children. A PID
                // read here remains reserved until this loop itself reaps it.
                for pid in self.children().map_err(|error| error.to_string())? {
                    match kill(Pid::from_raw(pid), Signal::SIGKILL) {
                        Ok(()) | Err(nix::errno::Errno::ESRCH) => {}
                        Err(error) => return Err(format!("kill child {pid}: {error}")),
                    }
                }
                let mut status = 0;
                // SAFETY: status points to writable storage; -1 means any child.
                let result = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
                if result > 0 {
                    reaped.push((result, status));
                    continue;
                }
                if result < 0 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() == Some(libc::ECHILD) {
                        return Ok(reaped);
                    }
                    if error.raw_os_error() != Some(libc::EINTR) {
                        return Err(format!("waitpid: {error}"));
                    }
                }
                if Instant::now() >= deadline {
                    return Err("timed out reaping child processes".into());
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Drop for Custody {
        fn drop(&mut self) {
            if let Err(error) = self.cleanup() {
                eprintln!("signal fixture cleanup failed: {error}");
            }
        }
    }

    fn descendants(parent: i32) -> io::Result<Vec<i32>> {
        let mut pending = vec![parent];
        let mut found = Vec::new();
        while let Some(pid) = pending.pop() {
            let tasks = match fs::read_dir(format!("/proc/{pid}/task")) {
                Ok(tasks) => tasks,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            for task in tasks {
                match fs::read_to_string(task?.path().join("children")) {
                    Ok(value) => {
                        for child in value
                            .split_whitespace()
                            .filter_map(|p| p.parse::<i32>().ok())
                        {
                            if !found.contains(&child) {
                                found.push(child);
                                pending.push(child);
                            }
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(found)
    }

    fn is_live(pid: i32) -> bool {
        fs::read_to_string(format!("/proc/{pid}/status"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.strip_prefix("State:"))
            .filter_map(|state| state.split_whitespace().next())
            .any(|state| !matches!(state, "Z" | "X" | "x"))
    }

    fn wait(child: &mut Child, deadline: Instant) -> ExitStatus {
        loop {
            if let Some(status) = child.try_wait().expect("wait for substrate") {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "substrate did not exit before deadline"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn spawn(
        home: &std::path::Path,
        command: &str,
        stdout: &std::path::Path,
        stderr: &std::path::Path,
    ) -> Child {
        StdCommand::new(binary_path())
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("SUBSTRATE_HOME", home.join(".substrate"))
            .env_remove("SUBSTRATE_TEST_SIGNAL_CUSTODY_WORKER")
            .arg("--install-prefix")
            .arg(home.join(".substrate"))
            .arg("--no-world")
            .arg("-c")
            .arg(command)
            .stdout(Stdio::from(fs::File::create(stdout).unwrap()))
            .stderr(Stdio::from(fs::File::create(stderr).unwrap()))
            .spawn()
            .expect("spawn substrate")
    }

    fn diagnostics(stdout: &std::path::Path, stderr: &std::path::Path) -> String {
        format!(
            "stdout: {}\nstderr: {}",
            fs::read_to_string(stdout).unwrap_or_default(),
            fs::read_to_string(stderr).unwrap_or_default()
        )
    }

    pub fn run() {
        let custody = Custody::new();
        let fixture = ShellEnvFixture::new_secure();
        let home = setup_isolated_home(&fixture);
        let root = home.parent().unwrap();
        let stdout = root.join("signal.stdout");
        let stderr = root.join("signal.stderr");
        let mut child = spawn(&home, "sleep 5", &stdout, &stderr);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                panic!(
                    "substrate exited before sleep: {status}; {}",
                    diagnostics(&stdout, &stderr)
                );
            }
            let live_sleep = descendants(child.id() as i32)
                .expect("inspect descendants")
                .into_iter()
                .any(|pid| {
                    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
                    comm.trim() == "sleep" && is_live(pid)
                });
            if live_sleep {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "sleep not observed; {}",
                diagnostics(&stdout, &stderr)
            );
            thread::sleep(Duration::from_millis(10));
        }
        println!("observed live sleep descendant before SIGTERM");
        // Child is unreaped, so its PID cannot be reused between try_wait and kill.
        kill(Pid::from_raw(child.id() as i32), Signal::SIGTERM).unwrap();
        let status = wait(&mut child, Instant::now() + Duration::from_secs(10));
        println!("signal result: {status}; {}", diagnostics(&stdout, &stderr));
        if let Some(code) = status.code() {
            assert!(
                code == 143 || code == 0,
                "expected SIGTERM exit (143) or graceful shutdown (0), got {code}"
            );
        } else {
            use std::os::unix::process::ExitStatusExt;
            let signal = status.signal().unwrap_or_default();
            assert_eq!(
                signal,
                Signal::SIGTERM as i32,
                "expected SIGTERM signal ({}) but got {}",
                Signal::SIGTERM as i32,
                signal
            );
        }
        println!(
            "normal cleanup reaped {} adopted descendants",
            custody.cleanup().expect("normal cleanup").len()
        );

        // A shell waits at a FIFO after announcing itself. Killing Substrate at
        // this point exercises adoption before any sleep-readiness observation.
        let fifo = root.join("early.fifo");
        nix::unistd::mkfifo(
            &fifo,
            nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
        )
        .unwrap();
        let marker = root.join("early.marker");
        let command = format!(
            "printf ready > '{}'; read -r value < '{}'; exec sleep 5",
            marker.display().to_string().replace('\'', "'\\''"),
            fifo.display().to_string().replace('\'', "'\\''")
        );
        let mut early = spawn(&home, &command, &stdout, &stderr);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !marker.exists() {
            if let Some(status) = early.try_wait().unwrap() {
                panic!(
                    "substrate exited before early marker: {status}; {}",
                    diagnostics(&stdout, &stderr)
                );
            }
            assert!(
                Instant::now() < deadline,
                "early marker not observed; {}",
                diagnostics(&stdout, &stderr)
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            descendants(early.id() as i32)
                .unwrap()
                .into_iter()
                .any(is_live),
            "forced early case has no live descendant"
        );
        early.kill().unwrap();
        let status = wait(&mut early, Instant::now() + Duration::from_secs(10));
        assert!(
            !status.success(),
            "forced early substrate unexpectedly succeeded"
        );
        let adopted = custody.children().expect("inspect adopted children");
        assert!(
            !adopted.is_empty(),
            "early exit failed to expose an adopted descendant"
        );
        assert!(
            adopted.iter().copied().any(is_live),
            "adopted descendant was not live"
        );
        let reaped = custody.cleanup().expect("early cleanup");
        assert!(
            adopted
                .iter()
                .all(|pid| reaped.iter().any(|(reaped_pid, status)| {
                    pid == reaped_pid
                        && libc::WIFSIGNALED(*status)
                        && libc::WTERMSIG(*status) == libc::SIGKILL
                })),
            "failed to kill and reap the live adopted descendants: {reaped:?}"
        );
        assert!(
            custody.children().unwrap().is_empty(),
            "children remain after cleanup"
        );
        println!(
            "forced early parent exit adopted {} and killed/reaped {} descendants",
            adopted.len(),
            reaped.len()
        );
    }
}

#[test]
#[cfg(target_os = "linux")]
fn test_sigterm_exit_code() {
    const WORKER: &str = "SUBSTRATE_TEST_SIGNAL_CUSTODY_WORKER";
    if let Some(parent) = std::env::var_os(WORKER) {
        let parent = parent
            .to_string_lossy()
            .parse::<u32>()
            .expect("worker parent PID");
        // SAFETY: getppid takes no arguments and has no memory effects.
        let actual_parent = unsafe { libc::getppid() } as u32;
        assert_eq!(parent, actual_parent, "worker parent changed");
        assert_eq!(
            fs::read_link(format!("/proc/{parent}/exe")).expect("worker parent executable"),
            std::env::current_exe().expect("worker executable"),
            "signal custody worker must be re-executed by this test binary"
        );
        signal_custody::run();
        return;
    }
    ensure_substrate_built();
    let executable = std::env::current_exe().unwrap();
    let invalid = StdCommand::new(&executable)
        .args(["--exact", "test_sigterm_exit_code", "--nocapture"])
        .env(WORKER, "0")
        .output()
        .expect("run invalid signal worker probe");
    assert!(
        !invalid.status.success(),
        "invalid worker parent must be rejected"
    );
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("worker parent changed"));
    let output = StdCommand::new(executable)
        .args(["--exact", "test_sigterm_exit_code", "--nocapture"])
        .env(WORKER, std::process::id().to_string())
        .output()
        .expect("run isolated signal custody worker");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    eprintln!("signal worker stdout: {stdout}\nsignal worker stderr: {stderr}");
    assert!(
        output.status.success(),
        "signal custody worker failed: {}",
        output.status
    );
}

#[test]
fn test_cd_minus_behavior() {
    let fixture = ShellEnvFixture::new_secure();
    let home = setup_isolated_home(&fixture);
    let temp = home.parent().unwrap();
    let conflicting_log = temp.join("trace.jsonl");
    let log_file = home.join(".substrate/trace.jsonl");

    get_substrate_binary()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &conflicting_log)
        .env("SUBSTRATE_CAGED", "0")
        .arg("--uncaged")
        .arg("-c")
        .arg("cd /tmp && pwd")
        .assert()
        .success()
        .stdout(predicate::str::contains("/tmp"));

    assert!(
        !conflicting_log.exists(),
        "conflicting trace path must remain unused"
    );
    let log_content = fs::read_to_string(&log_file).unwrap();
    assert!(
        log_content.contains("cd /tmp"),
        "cd command should be logged"
    );
}

#[test]
fn test_export_complex_values_deferred() {
    let fixture = ShellEnvFixture::new_secure();
    let home = setup_isolated_home(&fixture);
    let temp = home.parent().unwrap();
    let log_file = temp.join("trace.jsonl");

    get_substrate_binary()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SUBSTRATE_HOME", home.join(".substrate"))
        .arg("--install-prefix")
        .arg(home.join(".substrate"))
        .env("SHIM_TRACE_LOG", &log_file)
        .arg("-c")
        .arg("export FOO=\"bar baz\" && echo $FOO")
        .assert()
        .success()
        .stdout(predicate::str::contains("bar baz"));
}
