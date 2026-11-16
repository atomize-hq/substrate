#![cfg(target_os = "linux")]

mod support;

use support::{
    substrate_command_for_secure_home, AgentSocket, ReplWorldAgentStub, ShellEnvFixture,
};
use support::{SocketResponse, StreamBehavior};

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::Builder;

// Forward the actual Unix/WebSocket transport to the existing stub while retaining
// the unredacted client start frame. The shared stub intentionally redacts other
// environment fields in its public record.
struct RecordingProxy {
    shutdown: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
    listener: Option<thread::JoinHandle<()>>,
}

impl RecordingProxy {
    fn start(path: &Path, target: &Path) -> Self {
        let listener = UnixListener::bind(path).expect("bind recording proxy");
        listener.set_nonblocking(true).expect("configure proxy");
        let shutdown = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = shutdown.clone();
        let captured = requests.clone();
        let target = target.to_owned();
        let listener = thread::spawn(move || {
            let mut workers = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut client, _)) => {
                        let mut server = UnixStream::connect(&target).expect("connect stub");
                        let mut from_server = server.try_clone().expect("clone server");
                        let mut to_client = client.try_clone().expect("clone client");
                        let captured = captured.clone();
                        workers.push(thread::spawn(move || {
                            let response = thread::spawn(move || {
                                let _ = std::io::copy(&mut from_server, &mut to_client);
                                let _ = to_client.shutdown(std::net::Shutdown::Write);
                            });
                            let mut bytes = Vec::new();
                            let mut buf = [0; 8192];
                            while let Ok(n) = client.read(&mut buf) {
                                if n == 0 {
                                    break;
                                }
                                bytes.extend_from_slice(&buf[..n]);
                                if server.write_all(&buf[..n]).is_err() {
                                    break;
                                }
                            }
                            let _ = server.shutdown(std::net::Shutdown::Both);
                            let _ = response.join();
                            captured.lock().expect("capture lock").push(bytes);
                        }));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("proxy accept: {error}"),
                }
            }
            for worker in workers {
                worker.join().expect("proxy worker");
            }
        });
        Self {
            shutdown,
            requests,
            listener: Some(listener),
        }
    }

    fn start_frame(&self) -> serde_json::Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            for request in self.requests.lock().expect("capture lock").iter() {
                if request.starts_with(b"GET /v1/stream ") {
                    let header_end = request
                        .windows(4)
                        .position(|w| w == b"\r\n\r\n")
                        .expect("complete websocket header")
                        + 4;
                    let frame = &request[header_end..];
                    assert!(
                        frame.len() >= 6 && frame[0] & 0x0f == 1 && frame[1] & 0x80 != 0,
                        "expected masked WebSocket text start frame"
                    );
                    let mut offset = 2;
                    let mut len = usize::from(frame[1] & 0x7f);
                    if len == 126 {
                        len = u16::from_be_bytes(frame[offset..offset + 2].try_into().unwrap())
                            as usize;
                        offset += 2;
                    } else if len == 127 {
                        len = u64::from_be_bytes(frame[offset..offset + 8].try_into().unwrap())
                            as usize;
                        offset += 8;
                    }
                    let mask: [u8; 4] = frame[offset..offset + 4].try_into().unwrap();
                    offset += 4;
                    let payload: Vec<u8> = frame[offset..offset + len]
                        .iter()
                        .enumerate()
                        .map(|(i, byte)| byte ^ mask[i % 4])
                        .collect();
                    return serde_json::from_slice(&payload).expect("JSON start frame");
                }
            }
            assert!(
                Instant::now() < deadline,
                "no WebSocket start frame captured"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for RecordingProxy {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.listener
            .take()
            .unwrap()
            .join()
            .expect("proxy listener");
    }
}

const BASELINE_PATH: &str =
    "/var/lib/substrate/world-deps/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/usr/games:/usr/local/games";

fn hostile_host_path() -> String {
    "/home/test/.config/nvm/versions/node/v20.0.0/bin:/home/test/.pyenv/shims:/home/test/.cargo/bin:/home/test/.local/bin:/usr/bin:/bin".to_string()
}

fn assert_path_is_sanitized(path: &str) {
    assert_eq!(path, BASELINE_PATH, "PATH mismatch (expected baseline)");
    for banned in ["/.config/nvm/", "/.pyenv/", "/.cargo/bin", "/.local/bin"] {
        assert!(
            !path.contains(banned),
            "PATH must not include host toolchain segment {banned:?}; got PATH={path:?}"
        );
    }
    assert!(
        path.starts_with("/var/lib/substrate/world-deps/bin:"),
        "PATH must be prefixed with world-deps bin; got PATH={path:?}"
    );
}

fn start_world_socket_execute_record(
    prefix: &str,
) -> (
    tempfile::TempDir,
    PathBuf,
    AgentSocket,
    Arc<Mutex<Vec<serde_json::Value>>>,
) {
    // Keep the Unix socket path short to avoid `SUN_LEN` failures.
    let sock_tmp = Builder::new()
        .prefix(prefix)
        .tempdir_in("/tmp")
        .expect("socket tempdir");
    let socket_path = sock_tmp.path().join("world.sock");

    let records: Arc<Mutex<Vec<serde_json::Value>>> = Arc::new(Mutex::new(Vec::new()));
    let socket = AgentSocket::start(
        &socket_path,
        SocketResponse::CapabilitiesAndExecuteRecord {
            stdout: "".to_string(),
            stderr: "".to_string(),
            exit: 0,
            scopes: vec![],
            records: records.clone(),
        },
    );

    (sock_tmp, socket_path, socket, records)
}

fn last_env(
    records: &Arc<Mutex<Vec<serde_json::Value>>>,
) -> serde_json::Map<String, serde_json::Value> {
    let guard = records.lock().expect("lock records");
    let last = guard
        .last()
        .cloned()
        .expect("expected at least one execute request recorded");
    last.get("env")
        .and_then(|v| v.as_object())
        .cloned()
        .expect("expected recorded execute request to include env map")
}

#[test]
fn test_non_pty_request_builder_sanitizes_world_path() {
    let fixture = ShellEnvFixture::new_secure();
    let (_sock_tmp, socket_path, _socket, records) =
        start_world_socket_execute_record("substrate-wdh0-nonpty-path-");

    substrate_command_for_secure_home(&fixture)
        .env("SUBSTRATE_WORLD_SOCKET", &socket_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env("PATH", hostile_host_path())
        .args(["--world", "-c", ":"])
        .assert()
        .success();

    let env = last_env(&records);
    assert_eq!(
        env.get("SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR")
            .and_then(|v| v.as_str()),
        Some("/var/lib/substrate/world-deps/bin"),
        "missing or unexpected SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR"
    );
    let path = env.get("PATH").and_then(|v| v.as_str()).unwrap_or_default();
    assert_path_is_sanitized(path);
    println!("NON_PTY_SANITIZED_PATH_ASSERTIONS_PASSED");
}

#[test]
fn test_pty_request_builder_sanitizes_world_path() {
    let fixture = ShellEnvFixture::new_secure();

    // Keep the Unix socket path short to avoid `SUN_LEN` failures.
    let sock_tmp = Builder::new()
        .prefix("substrate-wdh0-pty-path-")
        .tempdir_in("/tmp")
        .expect("socket tempdir");
    let socket_path = sock_tmp.path().join("world.sock");

    let stub = ReplWorldAgentStub::start(&socket_path, StreamBehavior::Normal);
    let proxy_path = sock_tmp.path().join("proxy.sock");
    let proxy = RecordingProxy::start(&proxy_path, stub.path());

    substrate_command_for_secure_home(&fixture)
        .env("SUBSTRATE_WORLD_SOCKET", &proxy_path)
        .env("SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE", "manual")
        .env("PATH", hostile_host_path())
        .args(["--world", "-c", ":pty :"])
        .assert()
        .success();

    let frame = proxy.start_frame();
    assert_eq!(frame.get("type").and_then(|v| v.as_str()), Some("start"));
    assert_eq!(frame.get("cmd").and_then(|v| v.as_str()), Some(":"));
    let raw_env = frame
        .get("env")
        .and_then(|v| v.as_object())
        .expect("start env");
    assert_eq!(
        raw_env
            .get("SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR")
            .and_then(|v| v.as_str()),
        Some("/var/lib/substrate/world-deps/bin")
    );
    assert_path_is_sanitized(
        raw_env
            .get("PATH")
            .and_then(|v| v.as_str())
            .unwrap_or_default(),
    );

    let records = stub.records();
    let guard = records.lock().expect("lock records");
    assert!(
        !guard.legacy_pty_starts.is_empty(),
        "expected at least one legacy PTY start frame recorded; got {guard:#?}"
    );
    let env = &guard.legacy_pty_starts[0].env;
    assert_eq!(
        env.get("SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR")
            .map(String::as_str),
        Some("/var/lib/substrate/world-deps/bin"),
        "missing or unexpected SUBSTRATE_WORLD_DEPS_GUEST_BIN_DIR"
    );
    let path = env.get("PATH").map(String::as_str).unwrap_or_default();
    assert_path_is_sanitized(path);
    assert_eq!(guard.legacy_pty_starts[0].cmd, ":");
    println!("PTY_START_FRAME_PATH_AND_STUB_ASSERTIONS_PASSED");
}

#[test]
fn test_recording_proxy_forwards_upstream_eof() {
    let sock_tmp = Builder::new()
        .prefix("substrate-pty-proxy-eof-")
        .tempdir_in("/tmp")
        .expect("socket tempdir");
    let upstream_path = sock_tmp.path().join("upstream.sock");
    let proxy_path = sock_tmp.path().join("proxy.sock");
    let upstream = UnixListener::bind(&upstream_path).expect("bind upstream");
    let server = thread::spawn(move || {
        let (mut stream, _) = upstream.accept().expect("accept upstream");
        let mut byte = [0];
        stream.read_exact(&mut byte).expect("read client byte");
    });
    let proxy = RecordingProxy::start(&proxy_path, &upstream_path);
    let mut client = UnixStream::connect(&proxy_path).expect("connect proxy");
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("set read timeout");
    client.write_all(b"x").expect("send client byte");
    let mut byte = [0];
    let received = client
        .read(&mut byte)
        .expect("upstream EOF must reach client");
    assert_eq!(received, 0, "expected upstream EOF");
    drop(client);
    server.join().expect("join upstream");
    drop(proxy);
    println!("PROXY_UPSTREAM_EOF_ASSERTION_PASSED");
}
