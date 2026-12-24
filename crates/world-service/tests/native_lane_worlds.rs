#![cfg(all(target_os = "linux", target_pointer_width = "64"))]
//! Explicit disposable qualification of the production native CLI and dedicated service.
use anyhow::{ensure, Context, Result};
use config_projection::{
    CanonicalDirectoryV1, ConfigProjectionCodecV1 as Codec,
    InstalledAcceptedHomeBootstrapHeadV1 as Head, InstalledAcceptedHomeBootstrapRecordV1 as Record,
    Timestamp,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::{
        fd::AsFd,
        unix::{fs::PermissionsExt, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use transport_api_types::{InstallBootstrapContextCarrierV1, InstallBootstrapContextV1};

fn owned(path: &Path, bytes: Option<&[u8]>, mode: u32, uid: u32, gid: u32) -> Result<()> {
    if let Some(bytes) = bytes {
        fs::write(path, bytes)?;
    } else {
        fs::create_dir_all(path)?;
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    std::os::unix::fs::chown(path, Some(uid), Some(gid))?;
    Ok(())
}
fn hash<T: Serialize>(domain: &str, member: &str, value: &T, omitted: &str) -> String {
    let mut value = serde_json::to_value(value).unwrap();
    value.as_object_mut().unwrap().remove(omitted);
    Codec::domain_sha256(
        domain,
        &serde_json::Map::from_iter([(member.into(), value)]),
    )
    .unwrap()
}
fn install_home() -> Result<()> {
    let carrier = InstallBootstrapContextCarrierV1::from_context(
        InstallBootstrapContextV1::new_unix("/work/product", "actor", 1000)
            .map_err(anyhow::Error::msg)?,
    )
    .map_err(anyhow::Error::msg)?;
    let mut record = Record {
        schema_version: 1,
        install_bootstrap_carrier: carrier.encode().map_err(anyhow::Error::msg)?,
        host_context_commitment: carrier.host_context_commitment,
        intended_account: "actor".into(),
        intended_uid: 1000,
        intended_gid: 1000,
        accepted_home: CanonicalDirectoryV1::capture_linux_from_fd(
            File::open("/work/product")?.as_fd(),
        )
        .map_err(|e| anyhow::anyhow!("{e:?}"))?,
        installed_at: Timestamp("2026-12-24T00:00:00.000000Z".into()),
        record_hash: String::new(),
    };
    record.record_hash = hash(
        "substrate.e3.installed-accepted-home-bootstrap.v1",
        "record",
        &record,
        "record_hash",
    );
    let mut head = Head {
        schema_version: 1,
        head_record_hash: record.record_hash.clone(),
        predecessor_head_hash: None,
        updated_at: record.installed_at.clone(),
        head_hash: String::new(),
    };
    head.head_hash = hash(
        "substrate.e3.installed-accepted-home-bootstrap-head.v1",
        "head",
        &head,
        "head_hash",
    );
    let root = Path::new("/var/lib/substrate/install-bootstrap-authority-v1");
    owned(root, None, 0o750, 0, 954)?;
    owned(&root.join("records"), None, 0o750, 0, 954)?;
    owned(&root.join("lock"), Some(b""), 0o600, 0, 0)?;
    owned(
        &root.join("active.json"),
        Some(&Codec::encode_canonical_json(&head).unwrap()),
        0o640,
        0,
        954,
    )?;
    owned(
        &root
            .join("records")
            .join(format!("{}.json", record.record_hash)),
        Some(&Codec::encode_canonical_json(&record).unwrap()),
        0o640,
        0,
        954,
    )?;
    Ok(())
}
fn native_command() -> Command {
    let mut command = Command::new("/input/substrate");
    command.args(["--install-prefix", "/work/product"]);
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", "/work/user")
        .env("SUBSTRATE_HOME", "/work/product")
        .env("XDG_RUNTIME_DIR", "/work/runtime")
        .env("SUBSTRATE_NATIVE_LANE_SOCKET", "/run/native-lanes/a.sock")
        .current_dir("/work/project");
    unsafe {
        command.pre_exec(|| {
            let groups = [1000, 954];
            if libc::setgroups(groups.len(), groups.as_ptr()) != 0
                || libc::setgid(1000) != 0
                || libc::setuid(1000) != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}
fn cli(args: &[&str]) -> Result<Value> {
    let output = native_command().args(args).output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_slice(&output.stdout).with_context(|| {
        format!(
            "CLI {args:?}: status={} stdout={text} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
    })
}
fn launch_request(resource: &Value, operation: Value, socket: &str) -> Result<Child> {
    let bytes =
        serde_json::to_vec(&json!({"schema_version":1,"resource":resource,"operation":operation}))?;
    let path = format!("/work/request-{}.json", uuid::Uuid::now_v7().simple());
    owned(Path::new(&path), Some(&bytes), 0o600, 1000, 1000)?;
    Ok(native_command()
        .env("SUBSTRATE_NATIVE_LANE_SOCKET", socket)
        .args(["workspace", "lane-worlds", "--request", &path])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?)
}
fn response(child: Child) -> Result<Value> {
    let output = child.wait_with_output()?;
    serde_json::from_slice(&output.stdout).with_context(|| {
        format!(
            "native response status={} stdout={} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}
fn request(resource: &Value, operation: Value, socket: &str) -> Result<Value> {
    let at = Instant::now();
    let kind = operation["kind"].as_str().unwrap_or_default().to_string();
    let value = response(launch_request(resource, operation, socket)?)?;
    println!(
        "native_lane_metric kind={kind} elapsed_ms={:.3}",
        at.elapsed().as_secs_f64() * 1000.0
    );
    Ok(value)
}
fn population(cgroup: &str, expected: bool) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let events = fs::read_to_string(format!("{cgroup}/cgroup.events"))?;
        if events.lines().any(|l| {
            l == if expected {
                "populated 1"
            } else {
                "populated 0"
            }
        }) {
            return Ok(());
        }
        ensure!(
            Instant::now() < until,
            "cgroup population did not become {expected}: {events}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn prepared_probe(
    resource: &Value,
    selected: &Value,
) -> Result<Box<substrate_shell::NativeLaneWorldProbeV1>> {
    let listener = std::os::unix::net::UnixListener::bind("/run/native-lanes/peer.sock")?;
    fs::set_permissions(
        "/run/native-lanes/peer.sock",
        fs::Permissions::from_mode(0o660),
    )?;
    std::os::unix::fs::chown("/run/native-lanes/peer.sock", None, Some(954))?;
    let child = unsafe { libc::fork() };
    ensure!(child >= 0, "peer fixture fork");
    if child == 0 {
        unsafe {
            let groups = [1000, 954];
            if libc::setgroups(groups.len(), groups.as_ptr()) != 0
                || libc::setgid(1000) != 0
                || libc::setuid(1000) != 0
            {
                libc::_exit(30);
            }
            let result = std::os::unix::net::UnixStream::connect("/run/native-lanes/peer.sock");
            libc::_exit(if result.is_ok() { 0 } else { 31 });
        }
    }
    let (stream, _) = listener.accept()?;
    let mut status = 0;
    ensure!(
        unsafe { libc::waitpid(child, &mut status, 0) } == child && status == 0,
        "peer fixture failed"
    );
    stream.set_nonblocking(true)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _entered = runtime.enter();
    let stream = tokio::net::UnixStream::from_std(stream)?;
    let peer = substrate_shell::WorkspaceNativePeerV1::capture_linux_uds_v1(&stream)
        .map_err(anyhow::Error::msg)?;
    let native_context = InstallBootstrapContextCarrierV1::from_context(
        InstallBootstrapContextV1::new_unix("/work/product", "actor", 1000)
            .map_err(anyhow::Error::msg)?,
    )
    .map_err(anyhow::Error::msg)?;
    let request = serde_json::from_value(json!({"schema_version":1,"resource":resource,
        "operation":{"kind":"inspect","operation_key":"revoked-before-consume","selected":selected}}))?;
    // The production service has a cleared environment; use its physical backend root.
    let prior_runtime = std::env::var_os("XDG_RUNTIME_DIR");
    std::env::remove_var("XDG_RUNTIME_DIR");
    let coordinator = substrate_shell::NativeLaneWorldCoordinatorV1::for_peer(
        &peer,
        transport_api_types::NativeLaneWorldEnvelopeV1 {
            native_context,
            request,
        },
    )
    .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let prepared = coordinator.prepare();
    if let Some(value) = prior_runtime {
        std::env::set_var("XDG_RUNTIME_DIR", value);
    }
    match prepared {
        substrate_shell::NativeLaneWorldPreparationV1::Probe(probe) => Ok(probe),
        substrate_shell::NativeLaneWorldPreparationV1::Response(response) => {
            anyhow::bail!("{response:?}")
        }
    }
}
struct Service(Child);
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn service(name: &str) -> Result<Service> {
    let caps="+net_admin,+net_bind_service,+sys_admin,+sys_chroot,+dac_override,+chown,+sys_ptrace,+setuid,+setgid,+setpcap";
    let log = File::create(format!("/work/{name}.log"))?;
    let child = Command::new("/usr/bin/setpriv")
        .args([
            "--inh-caps",
            caps,
            "--ambient-caps",
            caps,
            "--securebits",
            "+noroot,+noroot_locked",
            "/input/world-service",
        ])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", "/root")
        .env(
            "SUBSTRATE_NATIVE_LANE_SERVICE_SOCKET",
            format!("/run/native-lanes/{name}.sock"),
        )
        .env("RUST_LOG", "info")
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .spawn()?;
    let mut child = Service(child);
    let start = Instant::now();
    loop {
        let socket = format!("/run/native-lanes/{name}.sock");
        let ready = (|| -> Result<bool> {
            use std::os::unix::fs::MetadataExt;
            let m = fs::symlink_metadata(&socket)?;
            if m.uid() != 0 || m.gid() != 954 || m.mode() & 0o7777 != 0o660 {
                return Ok(false);
            }
            let mut stream = std::os::unix::net::UnixStream::connect(&socket)?;
            stream.set_read_timeout(Some(Duration::from_millis(200)))?;
            stream.write_all(
                b"GET /v1/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            )?;
            let mut bytes = String::new();
            stream.take(4096).read_to_string(&mut bytes)?;
            Ok(bytes.starts_with("HTTP/1.1 200") && bytes.contains("native-lanes-v1"))
        })()
        .unwrap_or(false);
        if ready {
            break;
        }

        if let Some(status) = child.0.try_wait()? {
            anyhow::bail!(
                "service {name} exited {status}: {}",
                fs::read_to_string(format!("/work/{name}.log"))?
            );
        }
        ensure!(
            start.elapsed() < Duration::from_secs(15),
            "service startup timed out"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(child)
}
fn applied(response: &Value) -> Result<&Value> {
    ensure!(response["state"] == "applied", "{response}");
    Ok(&response["result"]["outcome"])
}
#[test]
#[ignore = "requires the explicit isolated Stage 5.1 namespace, never the developer installation"]
fn test_native_lane_world_public_binding_and_reassociation() -> Result<()> {
    ensure!(
        std::env::var_os("SUBSTRATE_STAGE51_DISPOSABLE").as_deref()
            == Some(std::ffi::OsStr::new("1"))
            && unsafe { libc::geteuid() } == 0
            && fs::read_to_string("/proc/self/cgroup")? == "0::/manager\n",
        "disposable namespace required"
    );
    for path in [
        "/work/user",
        "/work/product",
        "/work/project",
        "/work/runtime",
    ] {
        owned(Path::new(path), None, 0o700, 1000, 1000)?;
    }
    owned(
        Path::new("/work/project/.substrate"),
        None,
        0o700,
        1000,
        1000,
    )?;
    owned(
        Path::new("/work/project/.substrate/workspace.yaml"),
        Some(b"world: {enabled: true, caged: false, net: {filter: false}}\n"),
        0o600,
        1000,
        1000,
    )?;
    owned(
        Path::new("/work/project/.substrate/policy.yaml"),
        Some(b"{}\n"),
        0o600,
        1000,
        1000,
    )?;
    owned(
        Path::new("/work/product/config.yaml"),
        Some(b"world: {enabled: true, caged: false, net: {filter: false}}\n"),
        0o600,
        1000,
        1000,
    )?;
    owned(
        Path::new("/work/product/policy.yaml"),
        Some(b"llm: {fail_closed: {routing: false}}\n"),
        0o600,
        1000,
        1000,
    )?;
    let published = native_command()
        .args(["workspace", "init", "--publish-owner", "/work/project"])
        .output()?;
    ensure!(
        published.status.success(),
        "owner publication: {} {}",
        String::from_utf8_lossy(&published.stdout),
        String::from_utf8_lossy(&published.stderr)
    );
    fs::write("/work/owner-publication.log", &published.stdout)?;
    let state: Value = serde_json::from_slice(&fs::read(
        "/work/project/.substrate/workspace-state.v1.json",
    )?)?;
    let resource = json!({"workspace_path":"/work/project","workspace_ref":state["workspace_ref"],"workspace_incarnation":state["store_incarnation"]});
    let mut grants = json!([{"workspace_ref":resource["workspace_ref"],"workspace_incarnation":resource["workspace_incarnation"],
        "read":"allow","create":"allow","update":"allow","world_read":"allow","world_create":"allow",
        "world_bind":"allow","world_move":"allow","world_execute":"allow","world_retain":"allow",
        "world_recover":"allow","world_retire":"allow"}]);
    let publish_grants = |grants: &Value| -> Result<()> {
        let update = format!("native_lanes={grants}");
        let result = native_command()
            .args(["policy", "global", "set", &update])
            .output()?;
        ensure!(
            result.status.success(),
            "grant publication: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    };
    publish_grants(&grants)?;
    let mut lanes = Vec::new();
    let mut catalog = Value::Null;
    for index in 0..2 {
        let operation = json!({"kind":"create","operation_key":format!("lane-{index}"),"expected_catalog":catalog,
            "display_name":format!("Lane {index}"),"purpose":"qualification"});
        owned(
            Path::new("/work/request.json"),
            Some(&serde_json::to_vec(
                &json!({"schema_version":1,"resource":resource,"operation":operation}),
            )?),
            0o600,
            1000,
            1000,
        )?;
        let response = cli(&["workspace", "lanes", "--request", "/work/request.json"])?;
        ensure!(response["state"] == "applied", "{response}");
        let lane = response["result"]["lane"]["reference"].clone();
        catalog = lane["catalog_incarnation"].clone();
        lanes.push(lane);
    }
    install_home()?;
    owned(Path::new("/run/native-lanes"), None, 0o755, 0, 0)?;
    // Both service instances start before either producer, preserving startup exclusion.
    let mut a = service("a")?;
    let b = service("b")?;
    for path in [
        "/v1/execute",
        "/v1/ordinary/repl/stream",
        "/v1/e3/config-projection/prepare",
    ] {
        let mut stream = std::os::unix::net::UnixStream::connect("/run/native-lanes/a.sock")?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )?;
        let mut reply = String::new();
        stream.take(4096).read_to_string(&mut reply)?;
        ensure!(
            reply.starts_with("HTTP/1.1 404"),
            "unexpected legacy route: {path} {reply}"
        );
    }
    let socket = "/run/native-lanes/a.sock";
    let mut worlds = Vec::new();
    let mut selected = Vec::new();
    for (index, lane) in lanes.iter().enumerate() {
        let created = request(
            &resource,
            json!({"kind":"create","operation_key":format!("world-{index}")}),
            socket,
        )?;
        let world = applied(&created)?["world"].clone();
        worlds.push(world.clone());
        let bound = request(
            &resource,
            json!({"kind":"bind","operation_key":format!("bind-{index}"),"world":world,"lane":lane}),
            socket,
        )?;
        selected.push(applied(&bound)?["selected"].clone());
    }
    let first_page = request(
        &resource,
        json!({"kind":"list","lane":null,"cut":null,"after":null,"limit":1}),
        socket,
    )?;
    ensure!(
        first_page["state"] == "listed"
            && first_page["worlds"]
                .as_array()
                .is_some_and(|v| v.len() == 1),
        "{first_page}"
    );
    let next_page = request(
        &resource,
        json!({"kind":"list","lane":null,"cut":first_page["cut"],"after":first_page["next_after"],"limit":1}),
        socket,
    )?;
    ensure!(
        next_page["state"] == "listed"
            && next_page["worlds"].as_array().is_some_and(|v| v.len() == 1)
            && next_page["worlds"][0]["world"] != first_page["worlds"][0]["world"],
        "{next_page}"
    );
    let first = selected[0].clone();
    for (index, destination) in [lanes[1].clone(), lanes[0].clone()].into_iter().enumerate() {
        let moved = request(
            &resource,
            json!({"kind":"move","operation_key":format!("move-{index}"),"selected":selected[0],"destination":destination}),
            socket,
        )?;
        selected[0] = applied(&moved)?["selected"].clone();
        ensure!(selected[0]["world"] == worlds[0], "physical World changed");
    }
    ensure!(selected[0]["association_revision"] == 3, "A-B-A revision");
    let stale_page = request(
        &resource,
        json!({"kind":"list","lane":null,"cut":first_page["cut"],"after":first_page["next_after"],"limit":1}),
        socket,
    )?;
    ensure!(
        stale_page["state"] == "refused" && stale_page["reason"] == "changed",
        "{stale_page}"
    );
    let history = request(
        &resource,
        json!({"kind":"history","world":worlds[0],"after_revision":0,"limit":100}),
        socket,
    )?;
    ensure!(
        history["state"] == "history"
            && history["entries"].as_array().is_some_and(|v| v.len() == 4),
        "{history}"
    );
    let stale = request(
        &resource,
        json!({"kind":"inspect","operation_key":"stale","selected":first}),
        socket,
    )?;
    ensure!(
        stale["state"] == "refused" && stale["reason"] == "conflict",
        "{stale}"
    );
    // Current execution permission is rechecked when an admitted, unconsumed permit runs.
    let permit = prepared_probe(&resource, &selected[1])?;
    grants[0]["world_execute"] = json!("deny");
    publish_grants(&grants)?;
    let not_launched = serde_json::to_value(permit.run())?;
    ensure!(
        applied(&not_launched)?["kind"] == "not_launched",
        "{not_launched}"
    );
    grants[0]["world_execute"] = json!("allow");
    publish_grants(&grants)?;
    for sample in 0..3 {
        let measured = request(
            &resource,
            json!({"kind":"inspect","operation_key":format!("steady-{sample}"),"selected":selected[0]}),
            socket,
        )?;
        ensure!(
            applied(&measured)?["kind"] == "inspected"
                && measured["result"]["outcome"]["exit_code"] == 0,
            "{measured}"
        );
        fs::write(
            format!("/work/steady-{sample}.json"),
            serde_json::to_vec_pretty(&measured)?,
        )?;
    }
    let cgroups = worlds
        .iter()
        .map(|w| {
            format!(
                "/sys/fs/cgroup/substrate/{}",
                w["world_id"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for cgroup in &cgroups {
        fs::write(format!("{cgroup}/cgroup.freeze"), b"1\n")?;
    }
    let first_probe = launch_request(
        &resource,
        json!({"kind":"inspect","operation_key":"inspect-0","selected":selected[0]}),
        socket,
    )?;
    population(&cgroups[0], true)?;
    let same_process = request(
        &resource,
        json!({"kind":"inspect","operation_key":"same-process","selected":selected[1]}),
        socket,
    )?;
    ensure!(same_process["state"] == "busy", "{same_process}");
    let blocked = request(
        &resource,
        json!({"kind":"move","operation_key":"busy-move","selected":selected[0],"destination":lanes[1]}),
        "/run/native-lanes/b.sock",
    )?;
    ensure!(blocked["state"] == "busy", "{blocked}");
    let second_probe = launch_request(
        &resource,
        json!({"kind":"inspect","operation_key":"inspect-1","selected":selected[1]}),
        "/run/native-lanes/b.sock",
    )?;
    population(&cgroups[1], true)?;
    population(&cgroups[0], true)?;
    println!(
        "native_lane_overlap both actual producer cgroups populated, same relative project path"
    );
    grants[0]["world_execute"] = json!("deny");
    publish_grants(&grants)?;
    fs::write(format!("{}/cgroup.freeze", cgroups[1]), b"0\n")?;
    let second = response(second_probe)?;
    ensure!(applied(&second)?["kind"] == "inspected", "{second}");
    population(&cgroups[0], true)?;
    fs::write(format!("{}/cgroup.freeze", cgroups[0]), b"0\n")?;
    let first_response = response(first_probe)?;
    ensure!(
        applied(&first_response)?["kind"] == "inspected",
        "{first_response}"
    );
    for (index, response) in [first_response, second].iter().enumerate() {
        ensure!(
            response["result"]["outcome"]["exit_code"] == 0,
            "{response}"
        );
        ensure!(
            response["result"]["outcome"]["process_telemetry"]["process_events_status"] == "ok"
                && response["result"]["outcome"]["process_telemetry"]["process_events"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty()),
            "missing process capture: {response}"
        );
        fs::write(
            format!("/work/inspect-{index}.json"),
            serde_json::to_vec_pretty(response)?,
        )?;
    }
    grants[0]["world_execute"] = json!("allow");
    publish_grants(&grants)?;
    // Interrupt this disposable service after durable acceptance and kernel placement.
    fs::write(format!("{}/cgroup.freeze", cgroups[0]), b"1\n")?;
    let interrupted = launch_request(
        &resource,
        json!({"kind":"inspect","operation_key":"interrupted","selected":selected[0]}),
        socket,
    )?;
    population(&cgroups[0], true)?;
    a.0.kill()?;
    a.0.wait()?;
    let blocked = request(
        &resource,
        json!({"kind":"recover","operation_key":"interrupted","world":worlds[0]}),
        "/run/native-lanes/b.sock",
    )?;
    ensure!(
        blocked["state"] == "busy"
            || blocked["state"] == "uncertain"
            || (blocked["state"] == "applied"
                && blocked["result"]["outcome"]["kind"] == "interrupted_inspection"),
        "{blocked}"
    );
    fs::write(format!("{}/cgroup.kill", cgroups[0]), b"1\n")?;
    fs::write(format!("{}/cgroup.freeze", cgroups[0]), b"0\n")?;
    population(&cgroups[0], false)?;
    let failed = response(interrupted)?;
    ensure!(
        failed["state"] == "uncertain",
        "lost acceptance must stay uncertain: {failed}"
    );
    fs::write(
        "/work/interrupted-client.json",
        serde_json::to_vec_pretty(&failed)?,
    )?;
    let recovered = request(
        &resource,
        json!({"kind":"recover","operation_key":"interrupted","world":worlds[0]}),
        "/run/native-lanes/b.sock",
    )?;
    ensure!(
        (recovered["state"] == "applied" || recovered["state"] == "original")
            && recovered["result"]["outcome"]["kind"] == "interrupted_inspection",
        "{recovered}"
    );
    ensure!(
        recovered["result"]["outcome"]["outcome_unknown"] == true,
        "{recovered}"
    );
    let original = request(
        &resource,
        json!({"kind":"original","operation_key":"interrupted","world":worlds[0]}),
        "/run/native-lanes/b.sock",
    )?;
    ensure!(
        original["state"] == "original" && original["result"] == recovered["result"],
        "{original}"
    );
    fs::remove_file(socket)?;
    a = service("a")?;
    let original = request(
        &resource,
        json!({"kind":"original","operation_key":"move-0","world":worlds[0]}),
        socket,
    )?;
    ensure!(original["state"] == "original", "{original}");
    let wrong = request(
        &resource,
        json!({"kind":"create","operation_key":"move-0"}),
        socket,
    )?;
    ensure!(
        wrong["state"] == "refused" && wrong["reason"] == "conflict",
        "{wrong}"
    );
    // Reads and previously completed originals survive action revocation, no new input does.
    grants[0]["world_execute"] = json!("deny");
    publish_grants(&grants)?;
    let denied = request(
        &resource,
        json!({"kind":"inspect","operation_key":"revoked","selected":selected[0]}),
        socket,
    )?;
    ensure!(
        denied["state"] == "refused" && denied["reason"] == "denied",
        "{denied}"
    );
    let original = request(
        &resource,
        json!({"kind":"original","operation_key":"inspect-0","world":worlds[0]}),
        socket,
    )?;
    ensure!(original["state"] == "original", "{original}");
    drop(a);
    drop(b);
    // Socket cleanup is explicit owner work, never startup unlink of an uncertain listener.
    fs::remove_file("/run/native-lanes/a.sock")?;
    let cold = service("a")?;
    let current = request(&resource, json!({"kind":"get","world":worlds[0]}), socket)?;
    ensure!(current["world"]["selection"] == selected[0], "{current}");
    let retired = request(
        &resource,
        json!({"kind":"retire","operation_key":"retire","world":worlds[0],"selected":selected[0]}),
        socket,
    )?;
    ensure!(applied(&retired)?["kind"] == "retired", "{retired}");
    let original = request(
        &resource,
        json!({"kind":"recover","operation_key":"retire","world":worlds[0]}),
        socket,
    )?;
    ensure!(original["state"] == "original", "{original}");
    drop(cold);
    let mut diagnostics = serde_json::Map::new();
    for (name, args) in [
        ("world-doctor", vec!["world", "doctor", "--json"]),
        ("shim-doctor", vec!["shim", "doctor", "--json"]),
        ("health", vec!["health", "--json"]),
    ] {
        let output = native_command().args(args).output()?;
        fs::write(format!("/work/{name}.stdout"), &output.stdout)?;
        fs::write(format!("/work/{name}.stderr"), &output.stderr)?;
        diagnostics.insert(name.into(), json!({"exit_code":output.status.code()}));
    }
    fs::write(
        "/work/diagnostic-status.json",
        serde_json::to_vec_pretty(&diagnostics)?,
    )?;
    fs::write(
        "/work/public-qualified.json",
        serde_json::to_vec_pretty(
            &json!({"worlds":worlds,"selected":selected,"original_move":original,"case":"public binding A-B-A revocation cold recovery retirement"}),
        )?,
    )?;
    Ok(())
}
