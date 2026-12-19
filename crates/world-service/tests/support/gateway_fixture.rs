use super::EnvGuard;
use std::fs;
use std::io;
use std::path::Path;
use tempfile::TempDir;

/// Hold the existing environment lock for this fixture's entire lifetime.
/// Recovery tests deliberately drop and recreate the service inside that lifetime.
pub(super) struct GatewayFixture<'a> {
    dir: &'a TempDir,
    _root: EnvGuard,
}

impl<'a> GatewayFixture<'a> {
    pub(super) fn new(dir: &'a TempDir) -> Self {
        let root = dir.path().join("runtime-root");
        fs::write(dir.path().join("runtime-root.pids"), "").unwrap();
        Self {
            dir,
            _root: EnvGuard::set("SUBSTRATE_GATEWAY_RUNTIME_ROOT", root),
        }
    }
}

impl Drop for GatewayFixture<'_> {
    fn drop(&mut self) {
        // Each launcher records itself before exec, including launches before
        // readiness and replacements that overwrite an earlier manifest.
        let result = cleanup(self.dir.path());
        if let Err(err) = result {
            if std::thread::panicking() {
                eprintln!("gateway fixture cleanup failed during unwind: {err}");
            } else {
                panic!("gateway fixture cleanup failed: {err}");
            }
        }
    }
}

fn cleanup(dir: &Path) -> io::Result<()> {
    let launches = fs::read_to_string(dir.join("runtime-root.pids"))?;
    let mut result = Ok(());
    for line in launches.lines() {
        let pid = line
            .parse::<libc::pid_t>()
            .ok()
            .filter(|pid| *pid > 1)
            .ok_or_else(|| io::Error::other("invalid gateway fixture PID"))?;
        if let Err(err) = stop_child(pid, dir) {
            result = Err(err);
        }
    }
    result
}

fn stop_child(pid: libc::pid_t, dir: &Path) -> io::Result<()> {
    // Restart, timeout and exit tests may already have reaped this launch.
    // Only signal an unreaped direct child still in this fixture's directory.
    if wait(pid, libc::WNOHANG)? {
        return Ok(());
    }
    let cwd = fs::read_link(format!("/proc/{pid}/cwd"))?;
    if !cwd.starts_with(dir) {
        return Err(io::Error::other("gateway child outside fixture directory"));
    }
    // The service and manager have been dropped. This child keeps its PID
    // until we reap it, even if it exits between the check and the signal.
    if unsafe { libc::kill(pid, libc::SIGKILL) } != 0 {
        return Err(io::Error::last_os_error());
    }
    wait(pid, 0)?;
    Ok(())
}

fn wait(pid: libc::pid_t, options: libc::c_int) -> io::Result<bool> {
    loop {
        let rc = unsafe { libc::waitpid(pid, std::ptr::null_mut(), options) };
        if rc >= 0 {
            return Ok(rc == pid);
        }
        let err = io::Error::last_os_error();
        match err.raw_os_error() {
            Some(libc::ECHILD) => return Ok(true),
            Some(libc::EINTR) => continue,
            _ => return Err(err),
        }
    }
}
