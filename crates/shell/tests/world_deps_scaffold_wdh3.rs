#![cfg(unix)]

mod common;

use common::{binary_path, ensure_substrate_built, shared_tmpdir};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::{Builder, TempDir};
use transport_api_types::{InstallBootstrapContextCarrierV1, InstallBootstrapContextV1};

struct DepsScaffoldFixture {
    _temp: TempDir,
    home: PathBuf,
    substrate_home: PathBuf,
    cwd: PathBuf,
}

impl DepsScaffoldFixture {
    fn new() -> Self {
        let safe_parent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::geteuid() })));
        let temp = Builder::new()
            .prefix("substrate-wdh3-scaffold-")
            .tempdir_in(safe_parent)
            .expect("allocate private scaffold test root");
        let home = temp.path().join("home");
        let substrate_home = temp.path().join("substrate-home");
        let cwd = temp.path().join("cwd");
        fs::create_dir_all(&home).expect("create HOME");
        fs::create_dir_all(&substrate_home).expect("create SUBSTRATE_HOME");
        fs::set_permissions(&substrate_home, fs::Permissions::from_mode(0o700))
            .expect("secure SUBSTRATE_HOME");
        fs::create_dir_all(&cwd).expect("create cwd");
        Self {
            _temp: temp,
            home,
            substrate_home,
            cwd,
        }
    }

    fn bootstrap(&self) -> Output {
        let uid = unsafe { libc::geteuid() };
        let account = Command::new("id")
            .args(["-nu", &uid.to_string()])
            .output()
            .expect("resolve current Unix account");
        assert!(account.status.success(), "resolve current Unix account");
        let account = String::from_utf8(account.stdout).expect("account is UTF-8");
        let account = account.trim();
        let context = InstallBootstrapContextV1::new_unix(
            self.substrate_home.to_str().expect("prefix is UTF-8"),
            account,
            uid,
        )
        .expect("construct install bootstrap context");
        let carrier = InstallBootstrapContextCarrierV1::from_context(context)
            .expect("commit install bootstrap context");
        let encoded = carrier.encode().expect("encode install bootstrap context");
        let host_path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
        Command::new(binary_path())
            .env_clear()
            .env("PATH", host_path)
            .env("TMPDIR", shared_tmpdir())
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env("SUBSTRATE_ROOT", &self.substrate_home)
            .env(
                "SUBSTRATE_INSTALL_HOST_CONTEXT_COMMITMENT",
                carrier.host_context_commitment,
            )
            .env("SUBSTRATE_INSTALL_PRIMARY_USER", account)
            .env("SUBSTRATE_INSTALL_PRIMARY_UID", uid.to_string())
            .env("SUBSTRATE_INSTALL_BOOTSTRAP_CONTEXT_V1", &encoded)
            .current_dir(&self.cwd)
            .arg("--install-bootstrap-context-v1")
            .arg(encoded)
            .arg("--install-bootstrap-home-v1")
            .output()
            .expect("run bootstrap command")
    }

    fn public_config(&self) -> Output {
        let host_path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
        Command::new(binary_path())
            .env_clear()
            .env("PATH", host_path)
            .env("TMPDIR", shared_tmpdir())
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("SUBSTRATE_HOME", &self.substrate_home)
            .env("SUBSTRATE_ROOT", &self.substrate_home)
            .current_dir(&self.cwd)
            .arg("--install-prefix")
            .arg(&self.substrate_home)
            .arg("--no-world")
            .args(["config", "current", "show", "--json"])
            .output()
            .expect("run public config command")
    }
}

fn deps_dir(substrate_home: &Path) -> PathBuf {
    substrate_home.join("deps")
}

fn required_scaffold_dirs(substrate_home: &Path) -> Vec<PathBuf> {
    let deps = deps_dir(substrate_home);
    vec![
        deps.join("packages"),
        deps.join("bundles"),
        deps.join("scripts"),
    ]
}

fn required_scaffold_files(substrate_home: &Path) -> Vec<PathBuf> {
    let deps = deps_dir(substrate_home);
    vec![
        deps.join("README.md"),
        deps.join("packages").join("example-manual.yaml"),
        deps.join("packages").join("example-script.yaml"),
        deps.join("packages").join("example-apt.yaml"),
        deps.join("bundles").join("example-bundle.yaml"),
        deps.join("scripts").join("example-install.sh"),
    ]
}

fn assert_scaffold_present(substrate_home: &Path) {
    let deps = deps_dir(substrate_home);
    assert!(
        deps.is_dir(),
        "expected deps scaffold dir at {}",
        deps.display()
    );
    for dir in required_scaffold_dirs(substrate_home) {
        assert!(dir.is_dir(), "expected scaffold dir at {}", dir.display());
    }
    for file in required_scaffold_files(substrate_home) {
        assert!(
            file.is_file(),
            "expected scaffold file at {}",
            file.display()
        );
    }
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write file");
}

#[test]
fn deps_scaffold_is_idempotent_wdh3() {
    ensure_substrate_built();
    let fixture = DepsScaffoldFixture::new();

    assert!(
        !deps_dir(&fixture.substrate_home).exists(),
        "precondition: deps scaffold should not exist yet"
    );

    let first = fixture.bootstrap();
    assert!(
        first.status.success(),
        "bootstrap should succeed (first run): {}",
        first.status
    );
    assert_scaffold_present(&fixture.substrate_home);

    let second = fixture.bootstrap();
    assert!(
        second.status.success(),
        "bootstrap should succeed (second run): {}",
        second.status
    );
    assert_scaffold_present(&fixture.substrate_home);

    let public_fixture = DepsScaffoldFixture::new();
    assert!(
        !deps_dir(&public_fixture.substrate_home).exists(),
        "precondition: public config scaffold should not exist yet"
    );
    assert!(
        public_fixture.public_config().status.success(),
        "public config should succeed (first run)"
    );
    assert_scaffold_present(&public_fixture.substrate_home);
    assert!(
        public_fixture.public_config().status.success(),
        "public config should succeed (second run)"
    );
    assert_scaffold_present(&public_fixture.substrate_home);
}

#[test]
fn deps_scaffold_does_not_overwrite_existing_files_wdh3() {
    ensure_substrate_built();
    let fixture = DepsScaffoldFixture::new();

    let readme = deps_dir(&fixture.substrate_home).join("README.md");
    let manual = deps_dir(&fixture.substrate_home)
        .join("packages")
        .join("example-manual.yaml");

    write_file(&readme, "user README\n");
    write_file(&manual, "user example\n");

    let output = fixture.bootstrap();
    assert!(
        output.status.success(),
        "bootstrap should succeed: {}",
        output.status
    );
    assert_scaffold_present(&fixture.substrate_home);

    let readme_after = fs::read_to_string(&readme).expect("read seeded README");
    assert_eq!(
        readme_after, "user README\n",
        "bootstrap must not overwrite existing README.md"
    );
    let manual_after = fs::read_to_string(&manual).expect("read seeded manual example");
    assert_eq!(
        manual_after, "user example\n",
        "bootstrap must not overwrite existing example-manual.yaml"
    );

    let public_fixture = DepsScaffoldFixture::new();
    let readme = deps_dir(&public_fixture.substrate_home).join("README.md");
    let manual = deps_dir(&public_fixture.substrate_home)
        .join("packages")
        .join("example-manual.yaml");
    write_file(&readme, "user README\n");
    write_file(&manual, "user example\n");
    assert!(
        !deps_dir(&public_fixture.substrate_home)
            .join("packages/example-script.yaml")
            .exists(),
        "precondition: public config scaffold should be incomplete"
    );
    assert!(
        public_fixture.public_config().status.success(),
        "public config should succeed"
    );
    assert_scaffold_present(&public_fixture.substrate_home);
    assert_eq!(
        fs::read_to_string(&readme).expect("read README after public config"),
        "user README\n"
    );
    assert_eq!(
        fs::read_to_string(&manual).expect("read manual after public config"),
        "user example\n"
    );
}
