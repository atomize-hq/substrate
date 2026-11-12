#![cfg(unix)]

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use support::{
    dedupe_path, path_str, payload_lines, substrate_command_for_home, ShellEnvFixture,
    PAYLOAD_MARKER,
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn compile_account_home_preload(root: &std::path::Path) -> std::path::PathBuf {
    let source = root.join("account_home_preload.c");
    let library = root.join("account_home_preload.so");
    fs::write(
        &source,
        r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <pwd.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>
#include <unistd.h>

typedef int (*getpwuid_r_fn)(uid_t, struct passwd *, char *, size_t, struct passwd **);

#ifdef __APPLE__
#define TEST_GETPWUID_R substrate_test_getpwuid_r
#define REAL_GETPWUID_R "getpwuid_r"
#else
#define TEST_GETPWUID_R getpwuid_r
#define REAL_GETPWUID_R "getpwuid_r"
#endif

int TEST_GETPWUID_R(uid_t uid, struct passwd *pwd, char *buf, size_t len, struct passwd **result) {
    getpwuid_r_fn real = (getpwuid_r_fn)dlsym(RTLD_NEXT, REAL_GETPWUID_R);
    if (!real) return ENOSYS;
    const char *home = getenv("SUBSTRATE_TEST_ACCOUNT_HOME");
    if (uid != geteuid() || !home) return real(uid, pwd, buf, len, result);
    size_t home_len = strlen(home) + 1;
    if (home_len >= len) { *result = NULL; return ERANGE; }
    size_t original_len = len - home_len;
    int status = real(uid, pwd, buf, original_len, result);
    if (status || !*result) return status;
    memcpy(buf + original_len, home, home_len);
    pwd->pw_dir = buf + original_len;
    return 0;
}

#ifdef __APPLE__
__attribute__((used, section("__DATA,__interpose")))
static const struct { const void *replacement; const void *original; } account_home_interpose = {
    (const void *)substrate_test_getpwuid_r, (const void *)getpwuid_r
};
#endif
"#,
    )
    .expect("write account home preload source");
    let mut compiler = std::process::Command::new("/usr/bin/cc");
    #[cfg(target_os = "linux")]
    compiler.args(["-shared", "-fPIC", "-O2"]);
    #[cfg(target_os = "macos")]
    compiler.args(["-dynamiclib", "-fPIC", "-O2"]);
    compiler.arg(&source).arg("-o").arg(&library);
    #[cfg(target_os = "linux")]
    compiler.arg("-ldl");
    let output = compiler.output().expect("compile account home preload");
    assert!(
        output.status.success(),
        "account home preload compilation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    library
}

// The disposable account-home fixture supports Linux and macOS.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn shell_env_injects_manager_snippets() {
    let fixture = ShellEnvFixture::new_secure();
    let account_home = {
        let path = fixture.home().join("account-home");
        fs::create_dir(&path).expect("create disposable account home");
        path
    };
    let manifest = fixture.home().join(".substrate/manager_hooks.yaml");
    fs::write(
        &manifest,
        r#"version: 2
managers:
  - name: DemoManager
    detect:
      script: "exit 0"
    init:
      shell: |
        export MANAGER_MARKER="manager_init_loaded"
  - name: Volta
    detect:
      script: "exit 0"
    init:
      shell: |
        export VOLTA_MARKER="volta_loaded"
"#,
    )
    .unwrap();
    fs::set_permissions(&manifest, fs::Permissions::from_mode(0o600)).unwrap();
    let host_bash_env = fixture.home().join("host_bash_env.sh");
    fs::write(&host_bash_env, "export HOST_BE_VALUE=\"host_env\"\n").unwrap();
    let legacy_bashenv = account_home.join(".substrate_bashenv");
    fs::write(&legacy_bashenv, "export LEGACY_MARKER=\"legacy_env\"\n").unwrap();
    let host_path = fixture.home().join("host-bin");
    fs::create_dir_all(&host_path).unwrap();
    let host_segment = path_str(&host_path);
    let host_path_str = format!("{host_segment}:/usr/bin:/bin");

    let manager_env_path = fixture.manager_env_path();
    let substrate_home = manager_env_path
        .parent()
        .expect("manager_env_path should have parent directory");
    let env_sh_path = substrate_home.join("env.sh");
    fs::write(
        &env_sh_path,
        "#!/usr/bin/env bash\nexport ENVSH_MARKER=\"envsh_loaded\"\n",
    )
    .unwrap();
    let mut env_perms = fs::metadata(&env_sh_path).unwrap().permissions();
    env_perms.set_mode(0o444);
    fs::set_permissions(&env_sh_path, env_perms).unwrap();
    let expected_env_sh = fs::read_to_string(&env_sh_path).unwrap();

    fs::write(&manager_env_path, "# stale manager env\n").unwrap();

    let legacy_manager_env = fixture.home().join("legacy_manager_env.sh");

    let script = format!(
        "printf '%s\\n' \"{marker}\" \"$PATH\" \"${{MANAGER_MARKER:-missing_manager}}\" \"$LEGACY_MARKER\" \
         \"$HOST_BE_VALUE\" \"${{ENVSH_MARKER:-missing}}\" \"${{BASH_ENV:-}}\" \
         \"${{SUBSTRATE_MANAGER_ENV:-none}}\" \"${{SUBSTRATE_ORIGINAL_BASH_ENV:-none}}\"",
        marker = PAYLOAD_MARKER
    );
    let mut command = substrate_command_for_home(&fixture);
    {
        let preload = compile_account_home_preload(fixture.home());
        #[cfg(target_os = "linux")]
        let loader_env = "LD_PRELOAD";
        #[cfg(target_os = "macos")]
        let loader_env = "DYLD_INSERT_LIBRARIES";
        command
            .env(loader_env, preload)
            .env("SUBSTRATE_TEST_ACCOUNT_HOME", &account_home);
    }
    let output = command
        .arg("--install-prefix")
        .arg(fixture.home().join(".substrate"))
        .env("PATH", &host_path_str)
        .env("BASH_ENV", &host_bash_env)
        // Ensure we don't accidentally route the command through a host-installed world-service
        // (e.g., /run/substrate.sock) which would bypass host-side env injection.
        .env(
            "SUBSTRATE_WORLD_SOCKET",
            fixture.home().join("missing-world.sock"),
        )
        .env_remove("SUBSTRATE_SKIP_MANAGER_INIT")
        .env_remove("SUBSTRATE_SKIP_MANAGER_INIT_LIST")
        .env("SUBSTRATE_SHIM_PATH", path_str(&fixture.shim_dir()))
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env("SUBSTRATE_MANAGER_ENV", path_str(&legacy_manager_env))
        .env("SUBSTRATE_MANAGER_MANIFEST", path_str(&manifest))
        .arg("-c")
        .arg(script)
        .output()
        .expect("failed to run substrate -c for shell env test");

    assert!(
        output.status.success(),
        "substrate -c failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let lines = payload_lines(&output.stdout);
    assert_eq!(
        lines.len(),
        8,
        "unexpected payload: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let path_line = &lines[0];
    let shim_prefix = format!("{}:", fixture.shim_dir().display());
    assert!(
        path_line.starts_with(&shim_prefix),
        "PATH did not start with shims: {}",
        path_line
    );
    let remainder = &path_line[shim_prefix.len()..];
    assert_eq!(remainder, dedupe_path(&host_path_str));
    assert_eq!(lines[1], "manager_init_loaded");
    assert_eq!(lines[2], "legacy_env");
    assert_eq!(lines[3], "host_env");
    assert_eq!(lines[4], "envsh_loaded");
    assert_eq!(
        lines[5],
        fixture
            .home()
            .join(".substrate/.substrate_preexec")
            .display()
            .to_string()
    );
    assert_eq!(
        lines[6], "none",
        "legacy SUBSTRATE_MANAGER_ENV should be removed inside runtime shell env"
    );
    assert_eq!(lines[7], host_bash_env.display().to_string());

    assert!(
        !legacy_manager_env.exists(),
        "legacy SUBSTRATE_MANAGER_ENV path should not be written"
    );

    let manager_env_contents = fs::read_to_string(&manager_env_path).expect("manager env contents");
    assert!(
        manager_env_contents.contains("# Generated by Substrate"),
        "manager_env should be regenerated on startup"
    );
    assert!(
        manager_env_contents.contains("/env.sh"),
        "manager_env missing env.sh sourcing: {manager_env_contents}"
    );
    assert!(
        manager_env_contents.contains("manager_init.sh"),
        "manager_env missing manager_init.sh sourcing"
    );
    assert!(
        manager_env_contents.contains("SUBSTRATE_ORIGINAL_BASH_ENV"),
        "manager_env missing original BASH_ENV sourcing"
    );
    assert!(
        manager_env_contents.contains(".substrate_bashenv"),
        "manager_env missing legacy bashenv sourcing"
    );
    let manager_init_contents =
        fs::read_to_string(fixture.manager_init_path()).expect("manager init contents");
    assert!(
        manager_init_contents.contains("VOLTA_MARKER"),
        "manager init snippet missing Tier-2 manager content"
    );

    let env_sh_after = fs::read_to_string(&env_sh_path).unwrap();
    assert_eq!(
        env_sh_after, expected_env_sh,
        "runtime substrate execution must not rewrite env.sh"
    );
}

#[test]
fn shell_env_wrap_mode_does_not_set_preexec_flag() {
    let fixture = ShellEnvFixture::new_secure();
    let host_bash_env = fixture.home().join("host_wrap_env.sh");
    fs::write(&host_bash_env, "export HOST_WRAP=1\n").unwrap();

    let script = format!(
        "printf '%s\\n' \"{marker}\" \"${{BASH_ENV:-none}}\" \
         \"${{SUBSTRATE_ENABLE_PREEXEC:-none}}\"",
        marker = PAYLOAD_MARKER
    );
    let output = substrate_command_for_home(&fixture)
        .arg("--install-prefix")
        .arg(fixture.home().join(".substrate"))
        .env("BASH_ENV", &host_bash_env)
        .env(
            "SUBSTRATE_WORLD_SOCKET",
            fixture.home().join("missing-world.sock"),
        )
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .arg("-c")
        .arg(script)
        .output()
        .expect("failed to run substrate -c for wrap preexec env test");

    assert!(
        output.status.success(),
        "substrate -c failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let lines = payload_lines(&output.stdout);
    assert_eq!(
        lines.len(),
        2,
        "unexpected payload: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(
        lines[0],
        fixture
            .home()
            .join(".substrate/.substrate_preexec")
            .display()
            .to_string()
    );
    assert_eq!(lines[1], "none");
}

#[test]
fn shell_env_script_mode_sets_preexec_flag_for_bash() {
    let fixture = ShellEnvFixture::new_secure();
    let script_path = fixture.home().join("script-mode-preexec.sh");
    fs::write(
        &script_path,
        format!(
            "printf '%s\\n' \"{marker}\" \"${{SUBSTRATE_ENABLE_PREEXEC:-none}}\" \"${{BASH_ENV:-none}}\"",
            marker = PAYLOAD_MARKER
        ),
    )
    .unwrap();

    let output = substrate_command_for_home(&fixture)
        .arg("--install-prefix")
        .arg(fixture.home().join(".substrate"))
        .env(
            "SUBSTRATE_WORLD_SOCKET",
            fixture.home().join("missing-world.sock"),
        )
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .arg("-f")
        .arg(&script_path)
        .output()
        .expect("failed to run substrate -f for script preexec env test");

    assert!(
        output.status.success(),
        "substrate -f failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let lines = payload_lines(&output.stdout);
    assert_eq!(
        lines.len(),
        2,
        "unexpected payload: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(lines[0], "1");
    assert_eq!(
        lines[1],
        fixture
            .home()
            .join(".substrate/.substrate_preexec")
            .display()
            .to_string()
    );
}

#[test]
fn shell_env_no_world_skips_manager_env() {
    let fixture = ShellEnvFixture::new_secure();
    let host_path = fixture.home().join("host-only");
    fs::create_dir_all(&host_path).unwrap();
    let host_path_str = path_str(&host_path);
    let host_bash_env = fixture.home().join("host_env.sh");
    fs::write(&host_bash_env, "export HOST_ONLY=1\n").unwrap();

    let script = format!(
        "printf '%s\\n' \"{marker}\" \"$PATH\" \"${{BASH_ENV:-}}\" \
         \"${{SUBSTRATE_MANAGER_ENV:-none}}\" \"${{SUBSTRATE_MANAGER_INIT:-none}}\" \
         \"${{SUBSTRATE_ORIGINAL_BASH_ENV:-none}}\"",
        marker = PAYLOAD_MARKER
    );
    let output = substrate_command_for_home(&fixture)
        .arg("--install-prefix")
        .arg(fixture.home().join(".substrate"))
        .env("PATH", &host_path_str)
        .env("BASH_ENV", &host_bash_env)
        .arg("--no-world")
        .arg("-c")
        .arg(script)
        .output()
        .expect("failed to run substrate --no-world");

    assert!(
        output.status.success(),
        "substrate --no-world failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let lines = payload_lines(&output.stdout);
    assert_eq!(
        lines.len(),
        5,
        "unexpected payload: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(lines[0], host_path_str);
    assert_eq!(lines[1], host_bash_env.display().to_string());
    assert_eq!(lines[2], "none");
    assert_eq!(lines[3], "none");
    assert_eq!(lines[4], "none");
}

#[test]
fn shell_env_applies_overlay_manifest() {
    let fixture = ShellEnvFixture::new_secure();
    let script = format!(
        "source \"{manager_env}\"; printf '%s\\n' \"{marker}\" \"$OVERLAY_VALUE\"",
        marker = PAYLOAD_MARKER,
        manager_env = fixture.manager_env_path().display()
    );
    let output = substrate_command_for_home(&fixture)
        .arg("--install-prefix")
        .arg(fixture.home().join(".substrate"))
        .env_remove("SUBSTRATE_WORLD")
        .env_remove("SUBSTRATE_WORLD_ENABLED")
        .env(
            "SUBSTRATE_WORLD_SOCKET",
            fixture.home().join("missing-world.sock"),
        )
        .env("SUBSTRATE_SHIM_PATH", path_str(&fixture.shim_dir()))
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env("OVERLAY_VALUE", "overlay-active")
        .env("SUBSTRATE_WORLD", "enabled")
        .env("SUBSTRATE_WORLD_ENABLED", "1")
        .arg("-c")
        .arg(script)
        .output()
        .expect("failed to run substrate for overlay manifest");
    assert!(
        output.status.success(),
        "substrate -c failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let lines = payload_lines(&output.stdout);
    assert_eq!(
        lines.len(),
        1,
        "unexpected payload: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(lines[0], "overlay-active");
}
