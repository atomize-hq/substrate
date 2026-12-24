#![cfg(target_os = "linux")]
//! Explicit private D1 prototype. This target grants no Workspace/Lane authority.

use anyhow::{bail, ensure, Context, Result};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use transport_api_types::{
    ExecuteRequest, ExecuteResponse, PolicySnapshotV3, PolicySnapshotWorldFsDimensionV3,
    PolicySnapshotWorldFsFailClosedV3, PolicySnapshotWorldFsV3, PolicySnapshotWorldFsWriteV3,
    WorldFsMode,
};
use world_service::WorldService;

const STATE_LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct Usage {
    logical: u64,
    allocated_files: u64,
    allocated_directories: u64,
    files: u64,
    skipped_mounts: u64,
    disappeared: u64,
    work_device: u64,
    free_disk: u64,
    logical_headroom: u64,
    allocated_headroom: u64,
    file_headroom: u64,
    scope_cpu_micros: u64,
    scope_memory_peak: u64,
}

fn usage(roots: &[&Path]) -> Result<Usage> {
    fn visit(
        path: &Path,
        root: bool,
        mounts: &HashSet<PathBuf>,
        seen: &mut HashSet<(u64, u64)>,
        out: &mut Usage,
    ) -> Result<()> {
        if !root && mounts.contains(path) {
            out.skipped_mounts += 1;
            return Ok(());
        }
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                out.disappeared += 1;
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        if !seen.insert((meta.dev(), meta.ino())) {
            return Ok(());
        }
        if meta.is_dir() {
            out.allocated_directories += meta.blocks() * 512;
            let entries = match fs::read_dir(path) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    out.disappeared += 1;
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
            };
            for item in entries {
                visit(&item?.path(), false, mounts, seen, out)?;
            }
        } else {
            out.logical += meta.len();
            out.allocated_files += meta.blocks() * 512;
            out.files += 1;
        }
        Ok(())
    }
    let mounts = fs::read_to_string("/proc/self/mountinfo")?
        .lines()
        .filter_map(|s| s.split_whitespace().nth(4).map(PathBuf::from))
        .collect();
    let mut out = Usage::default();
    let mut seen = HashSet::new();
    for root in roots {
        visit(root, true, &mounts, &mut seen, &mut out)?;
    }
    let mut space = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    ensure!(
        unsafe { libc::statvfs(c"/work".as_ptr(), space.as_mut_ptr()) } == 0,
        "statvfs failed"
    );
    let space = unsafe { space.assume_init() };
    out.work_device = fs::metadata("/work")?.dev();
    out.free_disk = space.f_bavail * space.f_frsize;
    out.logical_headroom = STATE_LIMIT.saturating_sub(out.logical);
    out.allocated_headroom =
        STATE_LIMIT.saturating_sub(out.allocated_files + out.allocated_directories);
    out.file_headroom = 5000u64.saturating_sub(out.files);
    out.scope_cpu_micros = fs::read_to_string("/sys/fs/cgroup/cpu.stat")?
        .lines()
        .find_map(|s| s.strip_prefix("usage_usec "))
        .context("scope CPU counter missing")?
        .parse()?;
    out.scope_memory_peak = fs::read_to_string("/sys/fs/cgroup/memory.peak")?
        .trim()
        .parse()?;
    Ok(out)
}

fn aggregate_usage() -> Result<Usage> {
    let mut roots = vec![
        Path::new("/work"),
        Path::new("/var/lib/substrate"),
        Path::new("/tmp"),
    ];
    if Path::new("/prior").exists() {
        roots.push(Path::new("/prior"));
    }
    let out = usage(&roots)?;
    ensure!(out.scope_cpu_micros < 180_000_000, "scope CPU ceiling");
    ensure!(
        out.free_disk >= 10 * 1024 * 1024 * 1024,
        "disk headroom below floor"
    );
    ensure!(
        out.logical <= STATE_LIMIT
            && out.allocated_files + out.allocated_directories <= STATE_LIMIT
            && out.files <= 5000,
        "prototype state limit exceeded: {out:?}"
    );
    Ok(out)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Entry {
    directory: bool,
    mode: u32,
    bytes: u64,
    sha256: String,
}
type Manifest = BTreeMap<PathBuf, Entry>;

fn manifest(root: &Path) -> Result<Manifest> {
    fn visit(root: &Path, dir: &Path, out: &mut Manifest) -> Result<()> {
        for item in fs::read_dir(dir)? {
            let path = item?.path();
            let meta = fs::symlink_metadata(&path)?;
            ensure!(meta.is_dir() || meta.is_file(), "unsupported file type");
            ensure!(meta.mode() & 0o7000 == 0, "unsupported special mode");
            ensure!(meta.is_dir() || meta.nlink() == 1, "hard links unsupported");
            ensure!(
                meta.is_dir() || meta.len() <= 16 * 1024 * 1024,
                "file limit"
            );
            out.insert(
                path.strip_prefix(root)?.to_owned(),
                Entry {
                    directory: meta.is_dir(),
                    mode: meta.mode() & 0o777,
                    bytes: if meta.is_dir() { 0 } else { meta.len() },
                    sha256: if meta.is_dir() {
                        String::new()
                    } else {
                        format!("{:x}", Sha256::digest(fs::read(&path)?))
                    },
                },
            );
            if meta.is_dir() {
                visit(root, &path, out)?;
            }
        }
        Ok(())
    }
    ensure!(
        fs::symlink_metadata(root)?.is_dir(),
        "source is not a directory"
    );
    let mut out = BTreeMap::new();
    visit(root, root, &mut out)?;
    Ok(out)
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Receipt {
    operation: PathBuf,
    tree_sha256: String,
    device: u64,
    inode: u64,
    staging_aggregate: Usage,
    staging_local: Usage,
}

fn boundary(requested: &str, cut: &str, destination: &Path) -> Result<()> {
    if requested == cut {
        if std::env::var_os("D1_COPY_CHILD").is_some() {
            fs::write(destination.with_extension("boundary"), cut)?;
            loop {
                std::thread::park();
            }
        }
        bail!("interrupted at {cut}");
    }
    Ok(())
}

// Reusable backend pattern: original-key staging, verified private bytes, then
// publication and an immutable result. This is not a new cross-owner ledger.
fn materialize(
    source: &Path,
    destination: &Path,
    expected: &Manifest,
    allowance: u64,
    interrupt: &str,
) -> Result<Receipt> {
    ensure!(
        manifest(source)? == *expected,
        "source changed or is unsealed"
    );
    let required: u64 = expected.values().map(|e| e.bytes + 8192).sum();
    ensure!(required <= allowance, "preparation allowance insufficient");
    let staging = destination.with_extension("staging");
    let receipt_path = destination.with_extension("receipt.json");
    ensure!(
        destination.symlink_metadata().is_err() && receipt_path.symlink_metadata().is_err(),
        "destination or original result already exists"
    );
    fs::create_dir(&staging)?;
    for (path, entry) in expected {
        let target = staging.join(path);
        if entry.directory {
            fs::create_dir(&target)?;
        } else {
            let mut input = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(source.join(path))?;
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            let mut buffer = [0; 65536];
            let mut written = 0;
            loop {
                let n = input.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                written += n as u64;
                ensure!(
                    written <= entry.bytes,
                    "source grew beyond sealed file bound"
                );
                output.write_all(&buffer[..n])?;
            }
            fs::set_permissions(&target, fs::Permissions::from_mode(entry.mode))?;
            output.sync_all()?;
            boundary(interrupt, "partial-copy", destination)?;
        }
    }
    // Directory modes are applied after their children, so read-only directories work.
    for (path, entry) in expected.iter().rev().filter(|(_, e)| e.directory) {
        fs::set_permissions(staging.join(path), fs::Permissions::from_mode(entry.mode))?;
    }
    ensure!(
        manifest(&staging)? == *expected && manifest(source)? == *expected,
        "copy or source verification failed"
    );
    File::open(&staging)?.sync_all()?;
    let staging_aggregate = aggregate_usage()?;
    let staging_local = usage(&[&staging])?;
    // The operation's fresh parent is exclusively owned by this prototype.
    fs::rename(&staging, destination)?;
    let meta = fs::symlink_metadata(destination)?;
    let receipt = Receipt {
        operation: destination.to_owned(),
        tree_sha256: format!("{:x}", Sha256::digest(serde_json::to_vec(expected)?)),
        device: meta.dev(),
        inode: meta.ino(),
        staging_aggregate,
        staging_local,
    };
    let mut result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(receipt_path)?;
    result.write_all(&serde_json::to_vec(&receipt)?)?;
    result.sync_all()?;
    File::open(destination.parent().context("missing operation parent")?)?.sync_all()?;
    boundary(interrupt, "published-before-ack", destination)?;
    Ok(receipt)
}

fn fixture(root: &Path, count: usize, width: usize) -> Result<()> {
    fs::create_dir(root)?;
    for i in 0..count {
        let seed = Sha256::digest(format!("fixture-v1:{i}").as_bytes());
        let bytes: Vec<_> = seed.iter().copied().cycle().take(width).collect();
        fs::write(root.join(format!("payload-{i:04}.bin")), bytes)?;
    }
    fs::create_dir(root.join(".protected"))?;
    for (path, value) in [
        ("edited.txt", "baseline edit"),
        ("deleted.txt", "baseline delete"),
        ("conflict.txt", "baseline conflict"),
        (".protected/policy", "protected baseline"),
        ("dirty.txt", "captured dirty state"),
        ("untracked.txt", "captured untracked state"),
        ("same.txt", "baseline"),
        ("tool.sh", "#!/bin/sh\nexit 0\n"),
    ] {
        fs::write(root.join(path), value)?;
    }
    fs::set_permissions(root.join("tool.sh"), fs::Permissions::from_mode(0o755))?;
    fs::create_dir(root.join("empty"))?;
    Ok(())
}

fn request(project: &Path, actor: &str, command: &str) -> ExecuteRequest {
    let dimension = || {
        Some(PolicySnapshotWorldFsDimensionV3 {
            allow_list: vec![".".into()],
            deny_list: vec![],
        })
    };
    ExecuteRequest {
        schema_version: 1,
        ordinary_start_selection: None,
        profile: None,
        cmd: format!("timeout 60 sh -c '{}'", command.replace('\'', "'\\''")),
        cwd: Some(project.display().to_string()),
        env: Some(HashMap::from([(
            "SUBSTRATE_WORLD_REQUIRE_WORLD".into(),
            "1".into(),
        )])),
        pty: false,
        agent_id: actor.into(),
        budget: None,
        policy_snapshot: PolicySnapshotV3 {
            schema_version: 3,
            net_allowed: vec![],
            world_fs: PolicySnapshotWorldFsV3 {
                host_visible: false,
                fail_closed: PolicySnapshotWorldFsFailClosedV3 { routing: true },
                deny_enforcement: None,
                caged_required: true,
                discover: dimension(),
                read: dimension(),
                write: PolicySnapshotWorldFsWriteV3 {
                    enabled: true,
                    allow_list: vec![".".into()],
                    deny_list: vec![],
                },
            },
        },
        shared_world: None,
        world_network: None,
        world_fs_mode: Some(WorldFsMode::Writable),
        acceptance_context: None,
        member_dispatch: None,
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct CommandOutput {
    stdout: String,
    stderr: String,
    seconds: f64,
    span_id: String,
    world_id: String,
}

fn execute(
    service: &WorldService,
    req: ExecuteRequest,
    expected_world: &str,
) -> Result<CommandOutput> {
    let begin = Instant::now();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let response: ExecuteResponse = runtime.block_on(service.execute(req))?;
    ensure!(
        !response.process_telemetry.process_events.is_empty()
            && response.process_telemetry.process_events_status
                == substrate_common::ProcessEventsStatus::Ok
            && response
                .process_telemetry
                .process_events
                .iter()
                .all(|p| p.world_id == expected_world),
        "actual execution identity/telemetry mismatch"
    );
    let stdout = String::from_utf8(BASE64.decode(response.stdout_b64)?)?;
    let stderr = String::from_utf8_lossy(&BASE64.decode(response.stderr_b64)?).into_owned();
    ensure!(
        response.exit == 0,
        "service command exit {}: {}",
        response.exit,
        substrate_common::redact_sensitive(&stderr)
    );
    Ok(CommandOutput {
        stdout,
        stderr: substrate_common::redact_sensitive(&stderr),
        seconds: begin.elapsed().as_secs_f64(),
        span_id: response.span_id,
        world_id: expected_world.to_owned(),
    })
}

fn interruption(
    root: &Path,
    source: &Path,
    expected: &Manifest,
    cut: &str,
) -> Result<serde_json::Value> {
    let destination = root.join(cut);
    let begin = Instant::now();
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", "test_d1_copy_child", "--nocapture"])
        .env("D1_COPY_CHILD", "1")
        .env("D1_COPY_SOURCE", source)
        .env("D1_COPY_DESTINATION", &destination)
        .env("D1_COPY_CUT", cut)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    while !destination.with_extension("boundary").exists() {
        if let Some(status) = child.try_wait()? {
            bail!("copy child exited before cut: {status}");
        }
        if begin.elapsed() > Duration::from_secs(10) {
            child.kill()?;
            let _ = child.wait();
            bail!("copy child boundary timeout");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.kill()?;
    let killed = child.wait()?;
    ensure!(!killed.success(), "copy interruption did not kill child");
    let before = aggregate_usage()?;
    let observation = if cut == "partial-copy" {
        ensure!(
            !destination.exists() && destination.with_extension("staging").is_dir(),
            "partial copy published"
        );
        ensure!(
            recover_preparation(&destination, expected).is_err(),
            "partial copy recovered as Ready"
        );
        ensure!(
            manifest(&destination.with_extension("staging"))?.len() < expected.len(),
            "interruption did not leave a genuinely partial tree"
        );
        let staging = destination.with_extension("staging");
        let meta = fs::symlink_metadata(&staging)?;
        serde_json::json!({"partial_staging_preserved": true, "ready": false,
            "device_inode": [meta.dev(), meta.ino()], "partial_manifest": manifest(&staging)?})
    } else {
        let first = recover_preparation(&destination, expected)?;
        ensure!(
            first == recover_preparation(&destination, expected)?,
            "original result changed"
        );
        ensure!(
            materialize(source, &destination, expected, STATE_LIMIT, "").is_err(),
            "publication repeated"
        );
        serde_json::to_value(first)?
    };
    Ok(
        serde_json::json!({"cut": cut, "killed_status": killed.to_string(),
        "preserved_storage": before, "original_result": observation}),
    )
}

#[test]
#[ignore = "only invoked as the owned copy-interruption child"]
fn test_d1_copy_child() -> Result<()> {
    ensure!(
        std::env::var_os("D1_COPY_CHILD").is_some(),
        "copy child not authorized"
    );
    let source = PathBuf::from(std::env::var("D1_COPY_SOURCE")?);
    let destination = PathBuf::from(std::env::var("D1_COPY_DESTINATION")?);
    ensure!(
        source.starts_with("/work/prototype") && destination.starts_with("/work/prototype"),
        "wrong root"
    );
    materialize(
        &source,
        &destination,
        &manifest(&source)?,
        STATE_LIMIT,
        &std::env::var("D1_COPY_CUT")?,
    )?;
    bail!("copy child missed requested interruption")
}

#[derive(Debug, Deserialize, Serialize)]
struct WorldObservation {
    world_id: String,
    execution: CommandOutput,
    checks: CommandOutput,
    strategy: serde_json::Value,
    live_backend: Usage,
}

// A real service instance per process avoids cross-thread ptrace wait consumers.
// The ready/start files are a finite fixture rendezvous, not an admission API.
#[test]
#[ignore = "only invoked as an owned ordinary World-service child"]
fn test_d1_world_child() -> Result<()> {
    ensure!(
        std::env::var_os("D1_WORLD_CHILD").is_some(),
        "not an owned child"
    );
    let root = PathBuf::from(std::env::var("D1_CASE_ROOT")?);
    ensure!(
        root.starts_with("/work/prototype") && root.join(".d1-case-owned").is_file(),
        "wrong case owner"
    );
    let index: usize = std::env::var("D1_WORLD_INDEX")?.parse()?;
    let count: usize = std::env::var("D1_WORLD_COUNT")?.parse()?;
    ensure!((1..=2).contains(&count) && index < count, "bad child index");
    let project = root.join(format!("world-{index}"));
    let source = root.join("source");
    let other = if count == 2 {
        root.join(format!("world-{}", 1 - index))
    } else {
        root.join("baseline")
    };
    let _override = world::SessionWorld::override_shared_root_dir_for_tests(root.join("runtime"));
    let service = WorldService::new()?;
    let spec = world_api::WorldSpec {
        project_dir: project.clone(),
        always_isolate: true,
        isolate_network: false,
        allowed_domains: vec![],
        ..Default::default()
    };
    let handle = service.ensure_session_world(&spec)?;
    fs::write(root.join(format!("child-{index}.ready")), &handle.id)?;
    let wait = Instant::now();
    while !root.join("start").exists() {
        ensure!(
            wait.elapsed() < Duration::from_secs(10),
            "start rendezvous timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let command = format!("set -eu; test \"$(cat same.txt)\" = baseline; test -f deleted.txt; test ! -e host-created; \
        date +%s%N; printf world-{index} > same.txt; printf absolute-{index} > {}/absolute.txt; \
        sleep 1; test \"$(cat same.txt)\" = world-{index}; date +%s%N", project.display());
    let execution = execute(
        &service,
        request(&project, &handle.id, &command),
        &handle.id,
    )?;
    let command = format!(
        "set -eu; test \"$(cat same.txt)\" = world-{index}; \
        test \"$(cat {}/absolute.txt)\" = absolute-{index}; \
        if cat {}/same.txt; then exit 41; else echo host-read-denied; fi; \
        if sh -c 'echo forbidden > {}/forbidden'; then exit 42; else echo host-write-denied; fi; \
        if cat {}/same.txt; then exit 43; else echo sibling-read-denied; fi; \
        if sh -c 'echo forbidden > {}/forbidden'; then exit 44; else echo sibling-write-denied; fi",
        project.display(),
        source.display(),
        source.display(),
        other.display(),
        other.display()
    );
    let checks = execute(
        &service,
        request(&project, &handle.id, &command),
        &handle.id,
    )?;
    ensure!(
        checks.stdout.lines().collect::<Vec<_>>()
            == [
                "host-read-denied",
                "host-write-denied",
                "sibling-read-denied",
                "sibling-write-denied"
            ],
        "missing individual denial evidence"
    );
    ensure!(
        service.ensure_session_world(&spec)?.id == handle.id,
        "original World changed"
    );
    let strategy = world::overlayfs::world_fs_strategy_meta(&handle.id)
        .context("no actual overlay strategy")?;
    let observation = WorldObservation {
        world_id: handle.id.clone(),
        execution,
        checks,
        strategy: serde_json::json!({"primary": strategy.primary, "final": strategy.final_strategy,
            "fallback_reason": strategy.fallback_reason}),
        live_backend: usage(&[
            Path::new("/var/lib/substrate"),
            &root.join("runtime"),
            Path::new("/tmp"),
        ])?,
    };
    drop(service);
    let overlay = Path::new("/var/lib/substrate/overlay").join(&handle.id);
    ensure!(!overlay.exists(), "backend backing cleanup unresolved");
    let cgroup = Path::new("/sys/fs/cgroup/substrate").join(&handle.id);
    ensure!(
        fs::read_to_string(cgroup.join("cgroup.events"))?
            .lines()
            .any(|s| s == "populated 0"),
        "World processes remain"
    );
    fs::remove_dir(cgroup)?;
    let mut result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join(format!("child-{index}.json")))?;
    result.write_all(&serde_json::to_vec(&observation)?)?;
    result.sync_all()?;
    Ok(())
}

fn run_case(
    root: &Path,
    count: usize,
    width: usize,
    world_count: usize,
) -> Result<serde_json::Value> {
    fs::create_dir(root)?;
    let identity = fs::symlink_metadata(root)?;
    fs::write(
        root.join(".d1-case-owned"),
        root.file_name()
            .context("case name missing")?
            .as_encoded_bytes(),
    )?;
    let source = root.join("source");
    fixture(&source, count, width)?;
    let expected = manifest(&source)?;
    let denominator: u64 = expected.values().map(|e| e.bytes).sum();
    let baseline = root.join("baseline");
    let begin = Instant::now();
    let capture = materialize(&source, &baseline, &expected, STATE_LIMIT, "")?;
    let capture_seconds = begin.elapsed().as_secs_f64();
    let mut peaks = vec![capture.staging_aggregate.clone()];
    let mut preparations = vec![];
    let mut projects = vec![];
    for index in 0..world_count {
        let destination = root.join(format!("world-{index}"));
        let start = Instant::now();
        let receipt = materialize(&baseline, &destination, &expected, STATE_LIMIT, "")?;
        ensure!(
            fs::metadata(destination.join("same.txt"))?.ino()
                != fs::metadata(baseline.join("same.txt"))?.ino(),
            "private copy shares inode"
        );
        peaks.push(receipt.staging_aggregate.clone());
        preparations.push(
            serde_json::json!({"seconds": start.elapsed().as_secs_f64(), "receipt": receipt}),
        );
        projects.push(destination);
    }
    fs::write(source.join("same.txt"), "Host changed")?;
    fs::write(source.join("host-created"), "Host created")?;
    fs::remove_file(source.join("deleted.txt"))?;
    let mut children = vec![];
    for index in 0..world_count {
        let log = File::create(root.join(format!("child-{index}.log")))?;
        children.push(
            Command::new(std::env::current_exe()?)
                .args(["--ignored", "--exact", "test_d1_world_child", "--nocapture"])
                .env("D1_WORLD_CHILD", "1")
                .env("D1_CASE_ROOT", root)
                .env("D1_WORLD_INDEX", index.to_string())
                .env("D1_WORLD_COUNT", world_count.to_string())
                .stdout(Stdio::from(log.try_clone()?))
                .stderr(Stdio::from(log))
                .spawn()?,
        );
    }
    let launch = Instant::now();
    while !(0..world_count).all(|i| root.join(format!("child-{i}.ready")).exists()) {
        for child in &mut children {
            ensure!(
                child.try_wait()?.is_none(),
                "service child exited before ready"
            );
        }
        ensure!(
            launch.elapsed() < Duration::from_secs(10),
            "service ready timeout"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::write(
        root.join("start"),
        b"run explicitly authorized fixture commands",
    )?;
    loop {
        let mut done = true;
        for child in &mut children {
            match child.try_wait()? {
                Some(status) => ensure!(
                    status.success(),
                    "service child failed: {status}; logs retained"
                ),
                None => done = false,
            }
        }
        peaks.push(aggregate_usage()?);
        if done {
            break;
        }
        if launch.elapsed() >= Duration::from_secs(60) {
            for child in &mut children {
                let _ = child.kill();
                let _ = child.wait();
            }
            bail!("World execution deadline; state retained");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let results: Vec<WorldObservation> = (0..world_count)
        .map(|i| {
            Ok(serde_json::from_slice(&fs::read(
                root.join(format!("child-{i}.json")),
            )?)?)
        })
        .collect::<Result<_>>()?;
    let ids: HashSet<_> = results.iter().map(|r| &r.world_id).collect();
    ensure!(ids.len() == world_count, "World identities merged");
    let intervals: Vec<Vec<u128>> = results
        .iter()
        .map(|r| {
            r.execution
                .stdout
                .lines()
                .map(|s| s.parse::<u128>().map_err(anyhow::Error::from))
                .collect::<Result<_>>()
        })
        .collect::<Result<_>>()?;
    ensure!(
        intervals.iter().all(|r| r.len() == 2 && r[1] > r[0]),
        "missing actual command interval"
    );
    let overlap_ns = if world_count == 2 {
        let start = intervals[0][0].max(intervals[1][0]);
        let end = intervals[0][1].min(intervals[1][1]);
        ensure!(end > start, "two-World commands did not overlap");
        end - start
    } else {
        0
    };
    ensure!(
        fs::read_to_string(source.join("same.txt"))? == "Host changed"
            && !source.join("forbidden").exists(),
        "Host mutated"
    );
    ensure!(manifest(&baseline)? == expected, "baseline mutated");
    for project in &projects {
        ensure!(
            manifest(project)? == expected,
            "backend leaked writes into private lower"
        );
    }
    let settled = aggregate_usage()?;
    let mounts = fs::read_to_string("/proc/self/mountinfo")?;
    ensure!(
        !mounts
            .lines()
            .filter_map(|s| s.split_whitespace().nth(4))
            .any(|p| Path::new(p).starts_with(root)),
        "owned state still mounted"
    );
    Ok(
        serde_json::json!({"worlds": results, "case_device_inode": [identity.dev(), identity.ino()],
        "source_manifest": expected, "source_bytes": denominator, "capture_seconds": capture_seconds,
        "capture_receipt": capture, "preparations": preparations, "actual_command_intervals_ns": intervals,
        "actual_overlap_ns": overlap_ns, "settled_aggregate": settled,
        "sampled_peak_logical": peaks.iter().map(|p| p.logical).max(),
        "sampled_peak_allocated": peaks.iter().map(|p| p.allocated_files+p.allocated_directories).max(),
        "sampled_peak_files": peaks.iter().map(|p| p.files).max(),
        "scope_cpu_micros": settled.scope_cpu_micros, "scope_memory_peak": settled.scope_memory_peak,
        "aggregate_logical_amplification": settled.logical as f64 / denominator as f64,
        "aggregate_allocated_amplification": (settled.allocated_files+settled.allocated_directories) as f64 / denominator as f64}),
    )
}

fn run_prototype(root: &Path) -> Result<()> {
    let mut cases = vec![];
    let mut journal = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open("/work/cases.jsonl")?;
    for (size, count, width) in [("small", 8, 1024), ("representative", 256, 32768)] {
        for worlds in [1, 2] {
            for sample in 0..3 {
                let path = root.join(format!("{size}-{worlds}-{sample}"));
                let identity_parent = fs::metadata(root)?;
                let start = Instant::now();
                let record = run_case(&path, count, width, worlds)?;
                let identity = fs::symlink_metadata(&path)?;
                ensure!(
                    fs::metadata(root)?.ino() == identity_parent.ino()
                        && identity.is_dir()
                        && serde_json::json!([identity.dev(), identity.ino()])
                            == record["case_device_inode"]
                        && fs::read(path.join(".d1-case-owned"))?
                            == path.file_name().context("case name")?.as_encoded_bytes(),
                    "cleanup owner changed"
                );
                serde_json::to_writer(&mut journal, &record)?;
                journal.write_all(b"\n")?;
                journal.sync_all()?;
                let cleanup = Instant::now();
                fs::remove_dir_all(&path)?;
                cases.push(serde_json::json!({"size": size, "world_count": worlds, "sample": sample,
                    "elapsed_seconds": start.elapsed().as_secs_f64(), "cleanup_seconds": cleanup.elapsed().as_secs_f64(),
                    "cleanup_device_inode": [identity.dev(), identity.ino()], "record": record}));
            }
        }
    }
    let source = root.join("baseline");
    let expected = manifest(&source)?;
    let interruptions = [
        interruption(root, &source, &expected, "partial-copy")?,
        interruption(root, &source, &expected, "published-before-ack")?,
    ];
    let residual = aggregate_usage()?;
    let helper = usage(&[Path::new("/input/world-service")])?;
    let prior = if Path::new("/prior").exists() {
        Some(usage(&[Path::new("/prior")])?)
    } else {
        None
    };
    let output = serde_json::json!({"cases": cases, "interruptions": interruptions,
        "retained_control_state": residual, "preserved_failed_qualification": prior,
        "fixed_readonly_runtime_helper": helper,
        "accounting": "Host-source fixture + baseline + private lowers + staging + receipts + measured backend/upper/session/runtime; distinct inodes once; bind/merged aliases skipped. Per-file/dir st_blocks, not unique device accounting. Child-private cage tmpfs and filesystem metadata not visible to parent are unmeasured. Preexisting shared system binaries/toolchains excluded; pinned helper is a read-only bind, not a per-World copy.",
        "limitations": "Owned sealed synthetic capture; ordinary commands only. No Lane/Workspace adoption, per-Worker rights, environments, refresh/E4, hard live-growth quota, CoW, power-loss or production performance acceptance."});
    let bytes = serde_json::to_vec_pretty(&output)?;
    ensure!(bytes.len() <= 32 * 1024 * 1024, "evidence limit");
    fs::write("/work/results.json", bytes)?;
    println!("D1 PASS: 12 cases; actual concurrent identical-path writes; 2 killed copy cuts; measured aggregate storage");
    Ok(())
}

fn recover_preparation(destination: &Path, expected: &Manifest) -> Result<Receipt> {
    let receipt: Receipt =
        serde_json::from_slice(&fs::read(destination.with_extension("receipt.json"))?)?;
    let meta = fs::symlink_metadata(destination)?;
    ensure!(
        receipt.operation == destination
            && receipt.device == meta.dev()
            && receipt.inode == meta.ino()
            && receipt.tree_sha256
                == format!("{:x}", Sha256::digest(serde_json::to_vec(expected)?))
            && manifest(destination)? == *expected,
        "original preparation result mismatch"
    );
    Ok(receipt)
}

#[test]
#[ignore = "requires the explicitly authorized disposable D1 namespace"]
fn test_d1_private_materialization() -> Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .with_writer(std::io::stderr)
        .try_init();
    assert_eq!(
        unsafe { libc::geteuid() },
        0,
        "disposable service UID required"
    );
    assert!(world::landlock::detect_support().supported);
    let root = Path::new("/work/prototype");
    fs::create_dir(root)?;
    let source = root.join("source");
    fs::create_dir(&source)?;
    fs::write(source.join("same.txt"), b"captured baseline")?;
    fs::write(source.join("second.txt"), b"second captured file")?;
    let baseline = root.join("baseline");
    let expected = manifest(&source)?;
    assert!(materialize(&source, &root.join("too-small"), &expected, 0, "").is_err());
    assert!(!root.join("too-small.staging").exists());
    let receipt = materialize(&source, &baseline, &expected, 256 * 1024 * 1024, "")?;
    assert_eq!(fs::read(baseline.join("same.txt"))?, b"captured baseline");
    assert_eq!(receipt, recover_preparation(&baseline, &expected)?);
    assert!(materialize(&source, &baseline, &expected, 256 * 1024 * 1024, "").is_err());
    fs::write(source.join("same.txt"), b"changed")?;
    assert!(materialize(
        &source,
        &root.join("drift"),
        &expected,
        256 * 1024 * 1024,
        ""
    )
    .is_err());
    assert!(!root.join("drift.staging").exists());
    let unsupported = root.join("unsupported");
    fs::create_dir(&unsupported)?;
    std::os::unix::fs::symlink("/outside-owned-root", unsupported.join("escape"))?;
    ensure!(
        manifest(&unsupported)
            .unwrap_err()
            .to_string()
            .contains("unsupported file type"),
        "escaping link accepted"
    );
    fs::remove_file(unsupported.join("escape"))?;
    fs::remove_dir(unsupported)?;
    run_prototype(root)?;
    Ok(())
}
