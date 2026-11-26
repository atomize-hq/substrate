use crate::support::{AgentSocket, SocketResponse};
use std::path::PathBuf;
use tempfile::{Builder, TempDir};

#[cfg(target_os = "linux")]
use crate::support::ShellEnvFixture;
#[cfg(target_os = "linux")]
use std::{env, fs, process::Command as ProcessCommand};

#[cfg(target_os = "linux")]
const FIXTURE_TEST: &str = "/fixture/test";
#[cfg(target_os = "linux")]
const GUEST_BIN: &str = "/var/lib/substrate/world-deps/bin";

/// Return true in the parent after the same libtest case passes in a fresh fixture.
pub fn run_in_private_world(_case: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        let executable = env::current_exe().expect("locate World Dependencies test executable");
        if executable == std::path::Path::new(FIXTURE_TEST) {
            require_private_world();
            return false;
        }

        crate::support::ensure_substrate_built();
        let binary = env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(crate::support::binary_path()),
            |target| PathBuf::from(target).join("debug/substrate"),
        );
        let binary = fs::canonicalize(binary).expect("locate the Cargo-built substrate CLI");
        // Install-prefix authentication resolves the effective UID through NSS.
        let accounts = tempfile::tempdir().expect("allocate fixture account database");
        for (name, contents) in [
            (
                "passwd",
                "world-deps:x:1000:1000::/fixture/home:/bin/bash\n",
            ),
            ("group", "world-deps:x:1000:\n"),
            ("nsswitch.conf", "passwd: files\ngroup: files\n"),
        ] {
            fs::write(accounts.path().join(name), contents)
                .expect("write fixture account database");
        }
        let mut sandbox = ProcessCommand::new("bwrap");
        sandbox.args([
            "--unshare-user",
            "--uid",
            "1000",
            "--gid",
            "1000",
            "--unshare-pid",
            "--unshare-net",
            "--die-with-parent",
            "--new-session",
            "--cap-drop",
            "ALL",
            "--clearenv",
            "--ro-bind",
            "/usr",
            "/usr",
        ]);
        sandbox.args(["--ro-bind"]).arg(accounts.path()).arg("/etc");
        for path in ["/bin", "/sbin", "/lib", "/lib64"] {
            if let Ok(target) = fs::read_link(path) {
                sandbox.arg("--symlink").arg(target).arg(path);
            } else if std::path::Path::new(path).is_dir() {
                sandbox.args(["--ro-bind", path, path]);
            }
        }
        for path in [
            "/usr/local",
            "/usr/libexec/substrate",
            "/usr/lib/credstore",
            "/usr/lib/credstore.encrypted",
        ] {
            if std::path::Path::new(path).is_dir() {
                sandbox.args(["--tmpfs", path]);
            }
        }
        let output = sandbox
            .args([
                "--proc",
                "/proc",
                "--dev",
                "/dev",
                "--perms",
                "01777",
                "--tmpfs",
                "/tmp",
                "--tmpfs",
                "/run",
                "--tmpfs",
                GUEST_BIN,
                "--perms",
                "0700",
                "--dir",
                "/fixture/home",
                "--chdir",
                "/fixture/home",
                "--setenv",
                "PATH",
                "/usr/bin:/bin",
                "--setenv",
                "HOME",
                "/fixture/home",
                "--setenv",
                "TMPDIR",
                "/tmp",
                "--setenv",
                "LC_ALL",
                "C",
                "--ro-bind",
            ])
            .arg(binary)
            .args(["/fixture/substrate", "--ro-bind"])
            .arg(executable)
            .args([
                FIXTURE_TEST,
                "--",
                FIXTURE_TEST,
                "--exact",
                _case,
                "--nocapture",
            ])
            .output()
            .expect("start the private World Dependencies fixture with bubblewrap (bwrap)");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success()
                && stdout.lines().any(|line| {
                    line.starts_with("test result: ok. 1 passed; 0 failed; 0 ignored;")
                }),
            "World Dependencies case {_case} did not pass in the private fixture ({})\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
        );
        true
    }
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(target_os = "linux")]
fn require_private_world() {
    let mounts = fs::read_to_string("/proc/self/mountinfo").expect("read fixture mounts");
    for path in ["/", "/run", GUEST_BIN] {
        assert!(
            mounts.lines().any(|line| {
                let Some((mount, filesystem)) = line.split_once(" - ") else {
                    return false;
                };
                mount.split_whitespace().nth(4) == Some(path) && filesystem.starts_with("tmpfs ")
            }),
            "expected private tmpfs at {path} before running a World Dependencies test",
        );
    }
}

#[cfg(target_os = "linux")]
pub fn command(fixture: &ShellEnvFixture) -> assert_cmd::Command {
    let mut cmd = assert_cmd::Command::new("/fixture/substrate");
    cmd.arg("--install-prefix")
        .arg(fixture.home().join(".substrate"))
        .current_dir(fixture.home())
        .env("HOME", fixture.home())
        .env("SHELL", "/bin/bash")
        .env("SUBSTRATE_HOME", fixture.home().join(".substrate"))
        .env("SUBSTRATE_OVERRIDE_WORLD", "enabled");
    cmd
}

#[cfg(not(target_os = "linux"))]
pub use crate::support::substrate_command_for_secure_home as command;

pub fn start_socket(prefix: &str, response: SocketResponse) -> (TempDir, PathBuf, AgentSocket) {
    let directory = Builder::new()
        .prefix(prefix)
        .tempdir_in("/tmp")
        .expect("socket tempdir");
    let legacy_path = directory.path().join("world.sock");
    #[cfg(target_os = "linux")]
    let path = {
        require_private_world();
        PathBuf::from("/run/substrate.sock")
    };
    #[cfg(not(target_os = "linux"))]
    let path = legacy_path.clone();
    let socket = AgentSocket::start(&path, response);
    (directory, legacy_path, socket)
}

#[allow(
    dead_code,
    reason = "some World Dependencies targets use a recording stub without guest tools"
)]
pub fn guest_bin(_legacy_path: PathBuf) -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        require_private_world();
        PathBuf::from(GUEST_BIN)
    }
    #[cfg(not(target_os = "linux"))]
    _legacy_path
}
