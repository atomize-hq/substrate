//! Host-side persistent REPL session client for world-service `/v1/stream` (PROTOCOL v1).

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(dead_code)]
mod imp {
    use super::super::shim_ops::build_world_env_map_for_cwd;
    #[cfg(target_os = "macos")]
    use crate::execution::platform_world::WorldTransportWsIo;
    use crate::execution::policy_snapshot;
    use crate::execution::pty;
    #[cfg(target_os = "macos")]
    use crate::execution::pw;
    use anyhow::{anyhow, Context, Result};
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use futures::{SinkExt, StreamExt};
    use serde::{Deserialize, Serialize};
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Arc;
    #[cfg(target_os = "linux")]
    use tokio::net::UnixStream;
    use tokio::sync::{Mutex, OnceCell};
    use tokio_tungstenite as tungs;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ReplStdinMode {
        Eof,
        Passthrough,
    }

    impl ReplStdinMode {
        fn as_str(self) -> &'static str {
            match self {
                ReplStdinMode::Eof => "eof",
                ReplStdinMode::Passthrough => "passthrough",
            }
        }
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReplCommandComplete {
        pub(crate) exit: i32,
        pub(crate) cwd: String,
    }

    pub(crate) struct ReplPersistentSessionClient {
        sink: Arc<
            Mutex<
                futures::stream::SplitSink<
                    tungs::WebSocketStream<WsIo>,
                    tungs::tungstenite::Message,
                >,
            >,
        >,
        state: Arc<Mutex<SessionState>>,
        ready: OnceCell<ReadyFrame>,
        #[cfg(target_os = "linux")]
        installed_service: bool,
        fatal: tokio::sync::watch::Receiver<Option<String>>,
        read_task: tokio::task::JoinHandle<Result<()>>,
    }

    #[derive(Debug)]
    enum SessionState {
        Starting {
            ready_tx: tokio::sync::oneshot::Sender<ReadyFrame>,
            requested_shared_world: Option<transport_api_types::SharedWorldOwnerSpec>,
        },
        Ready {
            next_seq: u64,
        },
        InFlight {
            expected_seq: u64,
            expected_token: String,
            complete_tx: tokio::sync::oneshot::Sender<ReplCommandComplete>,
        },
        #[cfg(target_os = "linux")]
        RetiringBootstrap {
            world_id: String,
            session_nonce: String,
            confirmed: tokio::sync::oneshot::Sender<()>,
        },
        Closing {
            confirmed: tokio::sync::oneshot::Sender<()>,
        },
        Closed,
    }

    #[cfg(target_os = "linux")]
    pub(crate) struct ConfirmedReplBootstrapWorldRetirementV1 {
        world_id: String,
        world_generation: u64,
        producer_nonce_sha256: String,
    }

    #[cfg(target_os = "linux")]
    impl ConfirmedReplBootstrapWorldRetirementV1 {
        pub(crate) fn world_id(&self) -> &str {
            &self.world_id
        }

        pub(crate) fn world_generation(&self) -> u64 {
            self.world_generation
        }

        pub(crate) fn producer_nonce_sha256(&self) -> &str {
            &self.producer_nonce_sha256
        }
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReadyFrame {
        pub(crate) session_nonce: String,
        pub(crate) world_id: String,
        pub(crate) cwd: String,
        pub(crate) protocol_version: u32,
        pub(crate) shared_world: Option<transport_api_types::SharedWorldBindingSnapshot>,
        #[cfg(target_os = "linux")]
        repl_replacement: Option<transport_api_types::OrdinaryReplWorldReplacementReadyV1>,
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReplSessionStartParams {
        pub(crate) cwd: String,
        pub(crate) env: HashMap<String, String>,
        pub(crate) policy_snapshot: transport_api_types::PolicySnapshotV3,
        pub(crate) shared_world: Option<transport_api_types::SharedWorldOwnerSpec>,
        #[cfg(target_os = "linux")]
        pub(crate) repl_replacement:
            Option<transport_api_types::OrdinaryReplWorldReplacementRequestV1>,
        pub(crate) world_network: transport_api_types::WorldNetworkRoutingV1,
        pub(crate) cols: u16,
        pub(crate) rows: u16,
    }

    impl ReplSessionStartParams {
        pub(crate) fn for_cwd_and_snapshot(
            cwd: String,
            cwd_path: &Path,
            policy_snapshot: transport_api_types::PolicySnapshotV3,
            world_network: transport_api_types::WorldNetworkRoutingV1,
        ) -> Result<(Self, bool)> {
            let (env, inherit_from_host) = build_world_env_map_for_cwd(cwd_path)?;
            let (cols, rows) = terminal_size_or_default();
            Ok((
                Self {
                    cwd,
                    env,
                    policy_snapshot,
                    shared_world: None,
                    #[cfg(target_os = "linux")]
                    repl_replacement: None,
                    world_network,
                    cols,
                    rows,
                },
                inherit_from_host,
            ))
        }
    }

    type StdoutCallback = Arc<dyn Fn(&[u8]) + Send + Sync>;

    impl ReplPersistentSessionClient {
        pub(crate) async fn start_with(
            start: ReplSessionStartParams,
            on_stdout: StdoutCallback,
        ) -> Result<Self> {
            Self::start_with_repl_reservation(start, on_stdout, false).await
        }

        pub(crate) async fn start_with_repl_reservation(
            start: ReplSessionStartParams,
            on_stdout: StdoutCallback,
            reserve_for_repl: bool,
        ) -> Result<Self> {
            let requested_shared_world = start.shared_world.clone();
            #[cfg(target_os = "linux")]
            let requested_replacement = start.repl_replacement.clone();
            let (ws, start_frame, _installed_service) =
                build_ws_and_start_session_frame(start, reserve_for_repl).await?;
            let (sink, stream) = ws.split();
            let sink = Arc::new(Mutex::new(sink));

            let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
            let state = Arc::new(Mutex::new(SessionState::Starting {
                ready_tx,
                requested_shared_world,
            }));
            let ready_cell = OnceCell::new();
            let (fatal_tx, fatal_rx) = tokio::sync::watch::channel::<Option<String>>(None);

            sink.lock()
                .await
                .send(tungs::tungstenite::Message::Text(start_frame))
                .await
                .context("world session ws send start_session")?;

            let read_state = state.clone();
            let read_sink = sink.clone();
            let read_task = tokio::spawn(async move {
                read_loop(stream, read_sink, read_state, on_stdout, fatal_tx).await
            });

            let ready = ready_rx.await.map_err(|_| {
                fatal_rx
                    .borrow()
                    .clone()
                    .map(anyhow::Error::msg)
                    .unwrap_or_else(|| anyhow!("world session failed before ready"))
            })?;
            if ready.protocol_version != 1 {
                read_task.abort();
                let _ = read_task.await;
                return Err(anyhow!(
                    "unsupported persistent session protocol_version={} (expected 1)",
                    ready.protocol_version
                ));
            }
            if !is_hex_lower(&ready.session_nonce) || ready.session_nonce.len() != 32 {
                read_task.abort();
                let _ = read_task.await;
                return Err(anyhow!(
                    "protocol error: invalid ready.session_nonce (expected 32 lowercase hex chars)"
                ));
            }
            if ready.world_id.trim().is_empty() {
                read_task.abort();
                let _ = read_task.await;
                return Err(anyhow!(
                    "protocol error: ready.world_id must be a non-empty string"
                ));
            }
            if !ready.cwd.starts_with('/') {
                read_task.abort();
                let _ = read_task.await;
                return Err(anyhow!(
                    "protocol error: ready.cwd must be an absolute world path: {}",
                    ready.cwd
                ));
            }

            #[cfg(target_os = "linux")]
            if !match (&requested_replacement, &ready.repl_replacement) {
                (None, None) => true,
                (Some(request), Some(notice)) => {
                    _installed_service
                        && notice.matches_request(request)
                        && ready.world_id == request.next_world_id
                        && ready.session_nonce != request.previous_session_nonce
                }
                _ => false,
            } {
                read_task.abort();
                let _ = read_task.await;
                return Err(anyhow!(
                    "persistent REPL World replacement ready identity differs"
                ));
            }
            let _ = ready_cell.set(ready.clone());

            Ok(Self {
                sink,
                state,
                ready: ready_cell,
                #[cfg(target_os = "linux")]
                installed_service: _installed_service,
                fatal: fatal_rx,
                read_task,
            })
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn confirmed_repl_world_replacement(
            &self,
            request: &transport_api_types::OrdinaryReplWorldReplacementRequestV1,
        ) -> Result<&str> {
            let ready = self.ready();
            anyhow::ensure!(
                self.installed_service
                    && self.fatal.borrow().is_none()
                    && ready.world_id == request.next_world_id
                    && ready
                        .repl_replacement
                        .as_ref()
                        .is_some_and(|notice| notice.matches_request(request)),
                "persistent REPL World replacement custody differs"
            );
            Ok(&ready.session_nonce)
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn uses_installed_service(&self) -> bool {
            self.installed_service
        }

        pub(crate) async fn start(on_stdout: StdoutCallback) -> Result<Self> {
            let cwd_path =
                std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let cwd = cwd_path.display().to_string();
            #[cfg(target_os = "macos")]
            let (env_map, inherit_from_host) = {
                let (mut env_map, inherit_from_host) = build_world_env_map_for_cwd(&cwd_path)?;
                super::super::world_ops::normalize_env_for_linux_guest(&mut env_map);
                (env_map, inherit_from_host)
            };
            #[cfg(not(target_os = "macos"))]
            let (env_map, inherit_from_host) = build_world_env_map_for_cwd(&cwd_path)?;
            if inherit_from_host {
                eprintln!("substrate: warning: world env is forwarding selected host env vars (world.env.inherit_from_host=true)");
            }
            let network_policy = policy_snapshot::resolve_world_network_policy_for_cwd(&cwd_path)?;
            let world_network = policy_snapshot::request_world_network_routing(&network_policy);
            let (cols, rows) = terminal_size_or_default();

            Self::start_with(
                ReplSessionStartParams {
                    cwd,
                    env: env_map,
                    policy_snapshot: network_policy.snapshot,
                    shared_world: None,
                    #[cfg(target_os = "linux")]
                    repl_replacement: None,
                    world_network,
                    cols,
                    rows,
                },
                on_stdout,
            )
            .await
        }

        pub(crate) fn ready(&self) -> &ReadyFrame {
            self.ready.get().expect("ready set during start()")
        }

        pub(crate) async fn exec(
            &self,
            program_utf8: &str,
            stdin_mode: ReplStdinMode,
            cmd_id: &str,
        ) -> Result<ReplCommandComplete> {
            let (seq, token_hex, complete_rx, exec_payload) = {
                let mut guard = self.state.lock().await;
                match &*guard {
                    SessionState::Ready { next_seq } => {
                        let seq = *next_seq;
                        let token_hex = generate_token_hex();
                        let program_b64 = BASE64.encode(program_utf8.as_bytes());
                        let frame = ClientFrame::Exec {
                            seq,
                            token_hex: token_hex.clone(),
                            cmd_id: cmd_id.to_string(),
                            stdin_mode: stdin_mode.as_str().to_string(),
                            program_b64,
                        };
                        let payload =
                            serde_json::to_string(&frame).context("serialize exec frame")?;
                        let (tx, rx) = tokio::sync::oneshot::channel();
                        *guard = SessionState::InFlight {
                            expected_seq: seq,
                            expected_token: token_hex.clone(),
                            complete_tx: tx,
                        };
                        (seq, token_hex, rx, payload)
                    }
                    SessionState::InFlight { .. } => {
                        return Err(anyhow!("protocol error: attempted exec while in-flight"));
                    }
                    SessionState::Starting { .. } => {
                        return Err(anyhow!("protocol error: attempted exec before ready"));
                    }
                    #[cfg(target_os = "linux")]
                    SessionState::RetiringBootstrap { .. } => {
                        return Err(anyhow!(
                            "protocol error: attempted exec during bootstrap retirement"
                        ));
                    }
                    SessionState::Closing { .. } | SessionState::Closed => {
                        return Err(anyhow!("protocol error: attempted exec after close"));
                    }
                }
            };

            self.sink
                .lock()
                .await
                .send(tungs::tungstenite::Message::Text(exec_payload))
                .await
                .with_context(|| format!("world session ws send exec seq={seq}"))?;

            let complete = complete_rx.await.map_err(|_| {
                let fatal = self.fatal.borrow().clone();
                anyhow!(
                    "world session terminated while awaiting command_complete (seq={}, token={}){}",
                    seq,
                    redact_token(&token_hex),
                    fatal
                        .as_ref()
                        .map(|s| format!("; cause: {s}"))
                        .unwrap_or_default()
                )
            })?;
            Ok(complete)
        }

        pub(crate) async fn send_stdin(&self, bytes: &[u8]) -> Result<()> {
            let frame = ClientFrame::Stdin {
                data_b64: BASE64.encode(bytes),
            };
            let payload = serde_json::to_string(&frame).context("serialize stdin frame")?;
            self.sink
                .lock()
                .await
                .send(tungs::tungstenite::Message::Text(payload))
                .await
                .context("world session ws send stdin")?;
            Ok(())
        }

        pub(crate) async fn send_resize(&self, cols: u16, rows: u16) -> Result<()> {
            let frame = ClientFrame::Resize { cols, rows };
            let payload = serde_json::to_string(&frame).context("serialize resize frame")?;
            self.sink
                .lock()
                .await
                .send(tungs::tungstenite::Message::Text(payload))
                .await
                .context("world session ws send resize")?;
            Ok(())
        }

        pub(crate) async fn send_signal(&self, signal: &str) -> Result<()> {
            let frame = ClientFrame::Signal {
                sig: signal.to_string(),
            };
            let payload = serde_json::to_string(&frame).context("serialize signal frame")?;
            self.sink
                .lock()
                .await
                .send(tungs::tungstenite::Message::Text(payload))
                .await
                .context("world session ws send signal")?;
            Ok(())
        }

        pub(crate) async fn close(self) -> Result<()> {
            let (confirmed, waiter) = tokio::sync::oneshot::channel();
            *self.state.lock().await = SessionState::Closing { confirmed };
            #[cfg(target_os = "linux")]
            let require_acknowledgment = self.installed_service;
            #[cfg(not(target_os = "linux"))]
            let require_acknowledgment = false;
            let result = async {
                let payload =
                    serde_json::to_string(&ClientFrame::Close).context("serialize close frame")?;
                let sent = self
                    .sink
                    .lock()
                    .await
                    .send(tungs::tungstenite::Message::Text(payload))
                    .await;
                if require_acknowledgment {
                    sent.context("send World close")?;
                    tokio::time::timeout(std::time::Duration::from_secs(30), waiter)
                        .await
                        .context("World close confirmation timed out")?
                        .context("World close was not confirmed")?;
                }
                Ok(())
            }
            .await;
            self.read_task.abort();
            let _ = self.read_task.await;
            result
        }

        #[cfg(target_os = "linux")]
        pub(crate) async fn retire_failed_bootstrap(
            self,
            world_generation: u64,
        ) -> Result<ConfirmedReplBootstrapWorldRetirementV1> {
            use sha2::{Digest, Sha256};

            let result = async {
                anyhow::ensure!(
                    self.installed_service,
                    "bootstrap World retirement requires its authenticated producer"
                );
                let ready = self.ready();
                let (confirmed, waiter) = tokio::sync::oneshot::channel();
                {
                    let mut state = self.state.lock().await;
                    anyhow::ensure!(
                        matches!(*state, SessionState::Ready { .. }),
                        "bootstrap World is not idle"
                    );
                    *state = SessionState::RetiringBootstrap {
                        world_id: ready.world_id.clone(),
                        session_nonce: ready.session_nonce.clone(),
                        confirmed,
                    };
                }
                let payload = serde_json::to_string(&ClientFrame::RetireBootstrap {
                    world_id: ready.world_id.clone(),
                    session_nonce: ready.session_nonce.clone(),
                })?;
                tokio::time::timeout(std::time::Duration::from_secs(10), async {
                    self.sink
                        .lock()
                        .await
                        .send(tungs::tungstenite::Message::Text(payload))
                        .await?;
                    waiter
                        .await
                        .context("bootstrap World retirement was not confirmed")
                })
                .await
                .context("bootstrap World retirement confirmation timed out")??;
                Ok(ConfirmedReplBootstrapWorldRetirementV1 {
                    world_id: ready.world_id.clone(),
                    world_generation,
                    producer_nonce_sha256: format!(
                        "{:x}",
                        Sha256::digest(ready.session_nonce.as_bytes())
                    ),
                })
            }
            .await;
            self.read_task.abort();
            let _ = self.read_task.await;
            result
        }
    }

    #[cfg(target_os = "linux")]
    type WsIo = UnixStream;
    #[cfg(target_os = "macos")]
    type WsIo = WorldTransportWsIo;

    #[derive(Debug, Serialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum ClientFrame {
        StartSession {
            cwd: String,
            env: HashMap<String, String>,
            policy_snapshot: Box<transport_api_types::PolicySnapshotV3>,
            #[serde(skip_serializing_if = "Option::is_none")]
            shared_world: Option<transport_api_types::SharedWorldOwnerSpec>,
            #[cfg(target_os = "linux")]
            #[serde(skip_serializing_if = "Option::is_none")]
            repl_replacement:
                Option<Box<transport_api_types::OrdinaryReplWorldReplacementRequestV1>>,
            world_network: transport_api_types::WorldNetworkRoutingV1,
            cols: u16,
            rows: u16,
        },
        Exec {
            seq: u64,
            token_hex: String,
            cmd_id: String,
            stdin_mode: String,
            program_b64: String,
        },
        Stdin {
            data_b64: String,
        },
        Resize {
            cols: u16,
            rows: u16,
        },
        Signal {
            sig: String,
        },
        #[cfg(target_os = "linux")]
        RetireBootstrap {
            world_id: String,
            session_nonce: String,
        },
        Close,
    }

    #[derive(Debug, Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum ServerFrame {
        Ready {
            session_nonce: String,
            world_id: String,
            cwd: String,
            protocol_version: u32,
            #[serde(default)]
            shared_world: Option<transport_api_types::SharedWorldBindingSnapshot>,
            #[cfg(target_os = "linux")]
            #[serde(default)]
            repl_replacement: Option<transport_api_types::OrdinaryReplWorldReplacementReadyV1>,
        },
        Stdout {
            data_b64: String,
        },
        CommandComplete {
            seq: u64,
            token_hex: String,
            exit: i32,
            cwd: String,
        },
        Exit {
            code: i32,
        },
        #[cfg(target_os = "linux")]
        BootstrapRetired {
            world_id: String,
            session_nonce: String,
        },
        Error {
            code: String,
            message: String,
            fatal: bool,
            #[serde(default)]
            seq: Option<u64>,
        },
    }

    async fn read_loop(
        mut stream: futures::stream::SplitStream<tungs::WebSocketStream<WsIo>>,
        sink: Arc<
            Mutex<
                futures::stream::SplitSink<
                    tungs::WebSocketStream<WsIo>,
                    tungs::tungstenite::Message,
                >,
            >,
        >,
        state: Arc<Mutex<SessionState>>,
        on_stdout: StdoutCallback,
        fatal_tx: tokio::sync::watch::Sender<Option<String>>,
    ) -> Result<()> {
        use tungs::tungstenite::Message;

        let publish_fatal = |msg: String| {
            let _ = fatal_tx.send(Some(msg));
        };

        while let Some(item) = stream.next().await {
            let msg = match item {
                Ok(m) => m,
                Err(err) => {
                    let err = anyhow!(err).context("world session ws read");
                    publish_fatal(err.to_string());
                    fail_closed(&state).await;
                    return Err(err);
                }
            };
            match msg {
                Message::Text(text) => {
                    let frame: ServerFrame = match serde_json::from_str(&text) {
                        Ok(f) => f,
                        Err(err) => {
                            let err = anyhow!(err).context("protocol error: invalid JSON frame");
                            publish_fatal(err.to_string());
                            fail_closed(&state).await;
                            return Err(err);
                        }
                    };
                    if let Err(err) = handle_server_frame(frame, &state, &on_stdout).await {
                        publish_fatal(err.to_string());
                        fail_closed(&state).await;
                        return Err(err);
                    }
                }
                Message::Ping(payload) => {
                    if let Err(err) = sink.lock().await.send(Message::Pong(payload)).await {
                        let err = anyhow!(err).context("world session ws pong");
                        publish_fatal(err.to_string());
                        fail_closed(&state).await;
                        return Err(err);
                    }
                }
                Message::Pong(_) => {}
                Message::Close(_) => {
                    let closed = matches!(*state.lock().await, SessionState::Closed);
                    if !closed {
                        publish_fatal(
                            "world session closed unexpectedly (protocol fail-closed)".to_string(),
                        );
                        fail_closed(&state).await;
                        return Err(anyhow!(
                            "world session closed unexpectedly (protocol fail-closed)"
                        ));
                    }
                    return Ok(());
                }
                other => {
                    publish_fatal(
                        anyhow!(
                            "protocol error: unexpected websocket message type: {:?}",
                            other
                        )
                        .to_string(),
                    );
                    fail_closed(&state).await;
                    return Err(anyhow!(
                        "protocol error: unexpected websocket message type: {:?}",
                        other
                    ));
                }
            }
        }

        let closed = matches!(*state.lock().await, SessionState::Closed);
        if closed {
            Ok(())
        } else {
            publish_fatal(
                "world session stream ended unexpectedly (protocol fail-closed)".to_string(),
            );
            fail_closed(&state).await;
            Err(anyhow!(
                "world session stream ended unexpectedly (protocol fail-closed)"
            ))
        }
    }

    async fn handle_server_frame(
        frame: ServerFrame,
        state: &Arc<Mutex<SessionState>>,
        on_stdout: &StdoutCallback,
    ) -> Result<()> {
        match frame {
            ServerFrame::Ready {
                session_nonce,
                world_id,
                cwd,
                protocol_version,
                shared_world,
                #[cfg(target_os = "linux")]
                repl_replacement,
            } => {
                if world_id.trim().is_empty() {
                    return Err(anyhow!(
                        "protocol error: ready.world_id must be a non-empty string"
                    ));
                }
                let mut guard = state.lock().await;
                let requested_shared_world = match &*guard {
                    SessionState::Starting {
                        requested_shared_world,
                        ..
                    } => requested_shared_world.clone(),
                    _ => {
                        return Err(anyhow!(
                            "protocol error: unexpected ready frame after session start"
                        ))
                    }
                };
                let validated_shared_world =
                    crate::execution::repl_persistent_session::validate_shared_world_echo(
                        requested_shared_world.as_ref(),
                        shared_world.as_ref(),
                        "ready.shared_world",
                        Some(world_id.as_str()),
                    )
                    .map_err(|message| anyhow!("protocol error: {message}"))?;
                let ready = ReadyFrame {
                    session_nonce,
                    world_id,
                    cwd,
                    protocol_version,
                    shared_world: validated_shared_world,
                    #[cfg(target_os = "linux")]
                    repl_replacement,
                };
                match std::mem::replace(&mut *guard, SessionState::Closed) {
                    SessionState::Starting { ready_tx, .. } => {
                        *guard = SessionState::Ready { next_seq: 1 };
                        let _ = ready_tx.send(ready);
                        Ok(())
                    }
                    other => {
                        *guard = other;
                        Err(anyhow!(
                            "protocol error: unexpected ready frame after session start"
                        ))
                    }
                }
            }
            ServerFrame::Stdout { data_b64 } => {
                let bytes = BASE64
                    .decode(data_b64.as_bytes())
                    .context("protocol error: stdout.data_b64 invalid base64")?;
                (on_stdout)(&bytes);
                Ok(())
            }
            ServerFrame::CommandComplete {
                seq,
                token_hex,
                exit,
                cwd,
            } => {
                if !cwd.starts_with('/') {
                    return Err(anyhow!(
                    "protocol error: command_complete.cwd must be an absolute world path: {cwd}"
                ));
                }
                if !is_hex_lower(&token_hex) || token_hex.len() != 32 {
                    return Err(anyhow!(
                        "protocol error: invalid command_complete.token_hex (expected 32 lowercase hex chars)"
                    ));
                }
                let mut guard = state.lock().await;
                match std::mem::replace(&mut *guard, SessionState::Closed) {
                    SessionState::InFlight {
                        expected_seq,
                        expected_token,
                        complete_tx,
                    } => {
                        if seq != expected_seq || token_hex != expected_token {
                            return Err(anyhow!(
                            "protocol error: command_complete mismatch (expected seq={}, token={} got seq={}, token={})",
                            expected_seq,
                            redact_token(&expected_token),
                            seq,
                            redact_token(&token_hex)
                        ));
                        }
                        *guard = SessionState::Ready {
                            next_seq: expected_seq
                                .checked_add(1)
                                .ok_or_else(|| anyhow!("seq overflow"))?,
                        };
                        let _ = complete_tx.send(ReplCommandComplete { exit, cwd });
                        Ok(())
                    }
                    other => {
                        *guard = other;
                        Err(anyhow!(
                            "protocol error: command_complete received with no command in flight"
                        ))
                    }
                }
            }
            ServerFrame::Exit { code } => {
                let mut guard = state.lock().await;
                if let SessionState::Closing { confirmed } =
                    std::mem::replace(&mut *guard, SessionState::Closed)
                {
                    anyhow::ensure!(code == 0, "World close failed with code {code}");
                    let _ = confirmed.send(());
                    Ok(())
                } else {
                    Err(anyhow!(
                        "world session exited unexpectedly with code={} (protocol fail-closed)",
                        code
                    ))
                }
            }
            #[cfg(target_os = "linux")]
            ServerFrame::BootstrapRetired {
                world_id,
                session_nonce,
            } => {
                let mut guard = state.lock().await;
                match std::mem::replace(&mut *guard, SessionState::Closed) {
                    SessionState::RetiringBootstrap {
                        world_id: expected_world,
                        session_nonce: expected_nonce,
                        confirmed,
                    } if world_id == expected_world && session_nonce == expected_nonce => {
                        let _ = confirmed.send(());
                        Ok(())
                    }
                    _ => Err(anyhow!(
                        "bootstrap World retirement acknowledgment changed its producer"
                    )),
                }
            }
            ServerFrame::Error {
                code,
                message,
                fatal,
                seq,
            } => {
                if !fatal {
                    return Err(anyhow!(
                        "protocol error: error.fatal=false is invalid for protocol_version=1"
                    ));
                }
                let seq_note = seq.map(|s| format!(" seq={s}")).unwrap_or_default();
                Err(anyhow!("world-service error ({code}{seq_note}): {message}"))
            }
        }
    }

    #[cfg(target_os = "linux")]
    async fn build_ws_and_start_session_frame(
        start: ReplSessionStartParams,
        reserve_for_repl: bool,
    ) -> Result<(tungs::WebSocketStream<WsIo>, String, bool)> {
        super::super::world_ops::ensure_world_service_ready()
            .context("world backend unavailable: ensure world-service ready")?;

        let socket_path = std::env::var_os("SUBSTRATE_WORLD_SOCKET")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/run/substrate.sock"));
        let stream = UnixStream::connect(&socket_path)
            .await
            .with_context(|| format!("connect world-service UDS ({})", socket_path.display()))?;

        let reserved = reserve_for_repl
            && start.shared_world.is_none()
            && socket_path == std::path::Path::new("/run/substrate.sock");
        anyhow::ensure!(
            start.repl_replacement.is_none() || reserved,
            "REPL World replacement requires the authenticated installed producer"
        );
        let url = if reserved {
            anyhow::ensure!(
                stream.peer_cred()?.uid() == 0,
                "installed REPL World requires its Root service"
            );
            "ws://localhost/v1/ordinary/repl/stream"
        } else {
            "ws://localhost/v1/stream"
        };
        let url = url::Url::parse(url).expect("static ws URL");
        let io: WsIo = stream;
        let (ws, _resp) = tungs::client_async(url, io)
            .await
            .context("ws handshake /v1/stream")?;

        let ReplSessionStartParams {
            cwd,
            env,
            policy_snapshot,
            shared_world,
            repl_replacement,
            world_network,
            cols,
            rows,
        } = start;
        let start = ClientFrame::StartSession {
            cwd,
            env,
            policy_snapshot: Box::new(policy_snapshot),
            shared_world,
            repl_replacement: repl_replacement.map(Box::new),
            world_network,
            cols,
            rows,
        };
        let payload = serde_json::to_string(&start).context("serialize start_session")?;
        Ok((ws, payload, reserved))
    }

    #[cfg(target_os = "macos")]
    async fn build_ws_and_start_session_frame(
        start: ReplSessionStartParams,
        _reserve_for_repl: bool,
    ) -> Result<(tungs::WebSocketStream<WsIo>, String, bool)> {
        let ReplSessionStartParams {
            cwd,
            mut env,
            policy_snapshot,
            shared_world,
            world_network,
            cols,
            rows,
        } = start;
        pw::reject_non_linux_shared_owner_request(
            shared_world.as_ref(),
            "persistent world session bootstrap",
        )?;
        super::super::world_ops::normalize_env_for_linux_guest(&mut env);
        super::super::world_ops::apply_macos_staged_workspace_project_dir_override(&mut env);

        // Allow explicit socket overrides (used by tests/fixtures and advanced setups).
        if let Some(socket_path) = std::env::var_os("SUBSTRATE_WORLD_SOCKET") {
            let socket_path = std::path::PathBuf::from(socket_path);
            let transport = pw::WorldTransport::Unix(socket_path);
            let ws = pw::connect_transport_stream_ws(&transport).await?;
            let start = ClientFrame::StartSession {
                cwd,
                env,
                policy_snapshot: Box::new(policy_snapshot),
                shared_world: shared_world.clone(),
                world_network: world_network.clone(),
                cols,
                rows,
            };
            let payload = serde_json::to_string(&start).context("serialize start_session")?;
            return Ok((ws, payload, false));
        }

        let ctx = match pw::get_context() {
            Some(ctx) => ctx,
            None => {
                let detected = pw::detect()
                    .map_err(|e| anyhow::anyhow!("platform world detect failed: {e:#}"))?;
                pw::store_context_globally(detected);
                pw::get_context().ok_or_else(|| anyhow!("no platform world context"))?
            }
        };
        pw::ensure_persistent_session_ready_async(&ctx).await?;

        let ws = pw::connect_transport_stream_ws(&ctx.transport).await?;

        let start = ClientFrame::StartSession {
            cwd,
            env,
            policy_snapshot: Box::new(policy_snapshot),
            shared_world,
            world_network,
            cols,
            rows,
        };
        let payload = serde_json::to_string(&start).context("serialize start_session")?;
        Ok((ws, payload, false))
    }

    fn terminal_size_or_default() -> (u16, u16) {
        match pty::get_terminal_size() {
            Ok(sz) if sz.cols > 0 && sz.rows > 0 => (sz.cols, sz.rows),
            _ => (80, 24),
        }
    }

    fn generate_token_hex() -> String {
        use rand::RngCore;
        let mut raw = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut raw);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = [0u8; 32];
        for (i, b) in raw.iter().enumerate() {
            out[i * 2] = HEX[(b >> 4) as usize];
            out[i * 2 + 1] = HEX[(b & 0x0f) as usize];
        }
        std::str::from_utf8(&out)
            .expect("hex token is valid utf8")
            .to_string()
    }

    fn redact_token(token: &str) -> String {
        if token.len() <= 8 {
            return "***".to_string();
        }
        format!("{}…{}", &token[..4], &token[token.len() - 4..])
    }

    fn is_hex_lower(s: &str) -> bool {
        s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
    }

    async fn fail_closed(state: &Arc<Mutex<SessionState>>) {
        let mut guard = state.lock().await;
        let old = std::mem::replace(&mut *guard, SessionState::Closed);
        match old {
            SessionState::Starting { ready_tx, .. } => {
                drop(ready_tx);
            }
            SessionState::InFlight { complete_tx, .. } => {
                drop(complete_tx);
            }
            _ => {}
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[tokio::test]
        async fn close_requires_successful_exit_from_the_current_connection() {
            let stdout: StdoutCallback = Arc::new(|_| {});
            for code in [0, 1] {
                let (confirmed, waiter) = tokio::sync::oneshot::channel();
                let state = Arc::new(Mutex::new(SessionState::Closing { confirmed }));
                let result = handle_server_frame(ServerFrame::Exit { code }, &state, &stdout).await;
                assert_eq!(result.is_ok(), code == 0);
                assert_eq!(waiter.await.is_ok(), code == 0);
            }
            let (confirmed, waiter) = tokio::sync::oneshot::channel();
            let state = Arc::new(Mutex::new(SessionState::Closing { confirmed }));
            fail_closed(&state).await;
            assert!(waiter.await.is_err());
        }

        #[cfg(target_os = "linux")]
        #[tokio::test]
        async fn bootstrap_retirement_only_confirms_the_exact_pending_producer() {
            let stdout: StdoutCallback = Arc::new(|_| {});
            for (world_id, session_nonce, accepted) in [
                ("wld_other", "expected_nonce", false),
                ("wld_selected", "other_nonce", false),
                ("wld_selected", "expected_nonce", true),
            ] {
                let (confirmed, waited) = tokio::sync::oneshot::channel();
                let state = Arc::new(Mutex::new(SessionState::RetiringBootstrap {
                    world_id: "wld_selected".into(),
                    session_nonce: "expected_nonce".into(),
                    confirmed,
                }));
                let response = ServerFrame::BootstrapRetired {
                    world_id: world_id.into(),
                    session_nonce: session_nonce.into(),
                };
                assert_eq!(
                    handle_server_frame(response, &state, &stdout).await.is_ok(),
                    accepted
                );
                assert_eq!(waited.await.is_ok(), accepted);
            }
            let ready = Arc::new(Mutex::new(SessionState::Ready { next_seq: 1 }));
            let unsolicited = ServerFrame::BootstrapRetired {
                world_id: "wld_selected".into(),
                session_nonce: "expected_nonce".into(),
            };
            assert!(handle_server_frame(unsolicited, &ready, &stdout)
                .await
                .is_err());
        }

        #[cfg(target_os = "macos")]
        use crate::execution::WorldSocketTestGuard;
        #[cfg(target_os = "macos")]
        use anyhow::Result;
        #[cfg(target_os = "macos")]
        use futures::{SinkExt, StreamExt};
        #[cfg(target_os = "macos")]
        use serial_test::serial;
        #[cfg(target_os = "macos")]
        use std::path::{Path, PathBuf};
        #[cfg(target_os = "macos")]
        use std::sync::atomic::{AtomicUsize, Ordering};
        #[cfg(target_os = "macos")]
        use std::sync::{Arc, Mutex, OnceLock};
        #[cfg(target_os = "macos")]
        use tempfile::tempdir;
        #[cfg(target_os = "macos")]
        use tokio::net::UnixListener;
        #[cfg(target_os = "macos")]
        use tokio_tungstenite::accept_async;
        #[cfg(target_os = "macos")]
        use world_api::{ExecRequest, ExecResult, FsDiff, WorldBackend, WorldHandle, WorldSpec};

        #[test]
        fn signal_frame_serializes_sig_field() {
            let frame = ClientFrame::Signal {
                sig: "INT".to_string(),
            };

            let value = serde_json::to_value(&frame).expect("serialize signal frame");
            assert_eq!(value["type"], "signal");
            assert_eq!(value["sig"], "INT");
            assert!(value.get("signal").is_none());
        }

        #[test]
        fn start_session_serializes_world_network_routing() {
            let frame = ClientFrame::StartSession {
                cwd: "/tmp/project".to_string(),
                env: HashMap::new(),
                policy_snapshot: Box::new(transport_api_types::PolicySnapshotV3 {
                    schema_version: 3,
                    net_allowed: vec!["example.com".to_string()],
                    world_fs: transport_api_types::PolicySnapshotWorldFsV3 {
                        host_visible: true,
                        fail_closed: transport_api_types::PolicySnapshotWorldFsFailClosedV3 {
                            routing: false,
                        },
                        deny_enforcement: None,
                        caged_required: false,
                        discover: Some(transport_api_types::PolicySnapshotWorldFsDimensionV3 {
                            allow_list: vec![".".to_string()],
                            deny_list: Vec::new(),
                        }),
                        read: Some(transport_api_types::PolicySnapshotWorldFsDimensionV3 {
                            allow_list: vec![".".to_string()],
                            deny_list: Vec::new(),
                        }),
                        write: transport_api_types::PolicySnapshotWorldFsWriteV3 {
                            enabled: true,
                            allow_list: vec![".".to_string()],
                            deny_list: Vec::new(),
                        },
                    },
                }),
                shared_world: Some(transport_api_types::SharedWorldOwnerSpec {
                    orchestration_session_id: "orch-test".to_string(),
                    action: transport_api_types::SharedWorldOwnerAction::AttachOrCreate,
                }),
                #[cfg(target_os = "linux")]
                repl_replacement: None,
                world_network: transport_api_types::WorldNetworkRoutingV1 {
                    isolate_network: true,
                    allowed_domains: vec!["example.com".to_string()],
                },
                cols: 80,
                rows: 24,
            };

            let value = serde_json::to_value(&frame).expect("serialize start session frame");
            assert_eq!(value["world_network"]["isolate_network"], true);
            assert_eq!(
                value["world_network"]["allowed_domains"],
                serde_json::json!(["example.com"])
            );
            assert_eq!(
                value["shared_world"],
                serde_json::json!({
                    "orchestration_session_id": "orch-test",
                    "action": "attach_or_create",
                })
            );
        }

        #[cfg(target_os = "macos")]
        static TEST_SYNC_READY_CALLS: AtomicUsize = AtomicUsize::new(0);
        #[cfg(target_os = "macos")]
        static TEST_ASYNC_READY_CALLS: AtomicUsize = AtomicUsize::new(0);

        #[cfg(target_os = "macos")]
        fn test_env_lock() -> &'static Mutex<()> {
            static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
            LOCK.get_or_init(|| Mutex::new(()))
        }

        #[cfg(target_os = "macos")]
        #[derive(Clone)]
        struct StubWorldBackend;

        #[cfg(target_os = "macos")]
        impl WorldBackend for StubWorldBackend {
            fn ensure_session(&self, _spec: &WorldSpec) -> Result<WorldHandle> {
                Ok(WorldHandle {
                    id: "wld_test".to_string(),
                    shared_binding: None,
                })
            }

            fn exec(&self, _world: &WorldHandle, _req: ExecRequest) -> Result<ExecResult> {
                anyhow::bail!("exec not implemented in test backend")
            }

            fn fs_diff(&self, _world: &WorldHandle, _span_id: &str) -> Result<FsDiff> {
                Ok(FsDiff::default())
            }

            fn apply_policy(&self, _world: &WorldHandle, _spec: &WorldSpec) -> Result<()> {
                Ok(())
            }
        }

        #[cfg(target_os = "macos")]
        fn test_start_params() -> ReplSessionStartParams {
            ReplSessionStartParams {
                cwd: "/tmp/project".to_string(),
                env: HashMap::new(),
                policy_snapshot: transport_api_types::PolicySnapshotV3 {
                    schema_version: 3,
                    net_allowed: Vec::new(),
                    world_fs: transport_api_types::PolicySnapshotWorldFsV3 {
                        host_visible: true,
                        fail_closed: transport_api_types::PolicySnapshotWorldFsFailClosedV3 {
                            routing: false,
                        },
                        deny_enforcement: None,
                        caged_required: false,
                        discover: None,
                        read: None,
                        write: transport_api_types::PolicySnapshotWorldFsWriteV3 {
                            enabled: true,
                            allow_list: vec![".".to_string()],
                            deny_list: Vec::new(),
                        },
                    },
                },
                shared_world: None,
                #[cfg(target_os = "linux")]
                repl_replacement: None,
                world_network: transport_api_types::WorldNetworkRoutingV1 {
                    isolate_network: false,
                    allowed_domains: Vec::new(),
                },
                cols: 80,
                rows: 24,
            }
        }

        #[cfg(target_os = "macos")]
        async fn spawn_ready_server(socket_path: &Path) -> tokio::task::JoinHandle<Result<()>> {
            if let Some(parent) = socket_path.parent() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .expect("create socket parent");
            }
            let _ = tokio::fs::remove_file(socket_path).await;
            let listener = UnixListener::bind(socket_path).expect("bind ready socket");
            tokio::spawn(async move {
                let (stream, _) = listener.accept().await.expect("accept start_session");
                let mut ws = accept_async(stream).await.expect("accept websocket");
                let message = ws.next().await.expect("start frame").expect("frame");
                let text = message.into_text().expect("text frame");
                assert!(
                    text.contains("\"type\":\"start_session\""),
                    "expected start_session frame, got: {text}"
                );
                let ready = serde_json::json!({
                    "type": "ready",
                    "session_nonce": "0123456789abcdef0123456789abcdef",
                    "world_id": "wld_test",
                    "cwd": "/tmp/project",
                    "protocol_version": 1,
                });
                ws.send(tungs::tungstenite::Message::Text(ready.to_string()))
                    .await
                    .expect("send ready");
                Ok(())
            })
        }

        #[cfg(target_os = "macos")]
        fn install_test_platform_context_once(socket_path: PathBuf) {
            if pw::get_context().is_some() {
                return;
            }

            let backend: Arc<dyn WorldBackend> = Arc::new(StubWorldBackend);
            let transport = pw::WorldTransport::Unix(socket_path.clone());
            let ensure_ready = Box::new(|| {
                TEST_SYNC_READY_CALLS.fetch_add(1, Ordering::SeqCst);
                tokio::task::block_in_place(|| Ok(()))
            });
            let ensure_persistent_session_ready_async = Box::new(|| {
                TEST_ASYNC_READY_CALLS.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Ok(()) }) as pw::PersistentSessionReadyFuture
            });

            pw::store_context_globally(pw::PlatformWorldContext {
                backend,
                transport,
                socket_path,
                ensure_ready,
                ensure_persistent_session_ready_async,
            });
        }

        #[cfg(target_os = "macos")]
        #[test]
        #[serial]
        fn macos_no_override_current_thread_start_uses_async_readiness_without_panic() {
            let _guard = test_env_lock().lock().expect("env lock");
            let _world_socket_guard = WorldSocketTestGuard::remove();
            TEST_SYNC_READY_CALLS.store(0, Ordering::SeqCst);
            TEST_ASYNC_READY_CALLS.store(0, Ordering::SeqCst);

            let temp = tempdir().expect("tempdir");
            let socket_path = temp.path().join("world.sock");
            install_test_platform_context_once(socket_path.clone());

            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("current-thread runtime");

            runtime.block_on(async {
                let server = spawn_ready_server(&socket_path).await;
                let client =
                    ReplPersistentSessionClient::start_with(test_start_params(), Arc::new(|_| {}))
                        .await
                        .expect("start persistent session");
                client.close().await.expect("close client");
                server.await.expect("server join").expect("server result");
            });

            assert_eq!(TEST_SYNC_READY_CALLS.load(Ordering::SeqCst), 0);
            assert_eq!(TEST_ASYNC_READY_CALLS.load(Ordering::SeqCst), 1);
        }

        #[cfg(target_os = "macos")]
        #[test]
        #[serial]
        fn macos_socket_override_bypasses_platform_async_readiness() {
            let _guard = test_env_lock().lock().expect("env lock");
            TEST_SYNC_READY_CALLS.store(0, Ordering::SeqCst);
            TEST_ASYNC_READY_CALLS.store(0, Ordering::SeqCst);

            let temp = tempdir().expect("tempdir");
            let socket_path = temp.path().join("override.sock");
            let _world_socket_guard = WorldSocketTestGuard::set(&socket_path);

            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("current-thread runtime");

            runtime.block_on(async {
                let server = spawn_ready_server(&socket_path).await;
                let client =
                    ReplPersistentSessionClient::start_with(test_start_params(), Arc::new(|_| {}))
                        .await
                        .expect("start persistent session with override");
                client.close().await.expect("close client");
                server.await.expect("server join").expect("server result");
            });

            assert_eq!(TEST_SYNC_READY_CALLS.load(Ordering::SeqCst), 0);
            assert_eq!(TEST_ASYNC_READY_CALLS.load(Ordering::SeqCst), 0);
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[allow(dead_code)]
mod imp {
    use anyhow::{anyhow, Result};
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Arc;

    type StdoutCallback = Arc<dyn Fn(&[u8]) + Send + Sync>;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ReplStdinMode {
        Eof,
        Passthrough,
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReplCommandComplete {
        pub(crate) exit: i32,
        pub(crate) cwd: String,
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReadyFrame {
        pub(crate) session_nonce: String,
        pub(crate) world_id: String,
        pub(crate) cwd: String,
        pub(crate) protocol_version: u32,
        pub(crate) shared_world: Option<transport_api_types::SharedWorldBindingSnapshot>,
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReplSessionStartParams {
        pub(crate) cwd: String,
        pub(crate) env: HashMap<String, String>,
        pub(crate) policy_snapshot: transport_api_types::PolicySnapshotV3,
        pub(crate) shared_world: Option<transport_api_types::SharedWorldOwnerSpec>,
        pub(crate) world_network: transport_api_types::WorldNetworkRoutingV1,
        pub(crate) cols: u16,
        pub(crate) rows: u16,
    }

    impl ReplSessionStartParams {
        pub(crate) fn for_cwd_and_snapshot(
            cwd: String,
            _cwd_path: &Path,
            policy_snapshot: transport_api_types::PolicySnapshotV3,
            world_network: transport_api_types::WorldNetworkRoutingV1,
        ) -> Result<(Self, bool)> {
            Ok((
                Self {
                    cwd,
                    env: HashMap::new(),
                    policy_snapshot,
                    shared_world: None,
                    world_network,
                    cols: 80,
                    rows: 24,
                },
                false,
            ))
        }
    }

    #[derive(Debug)]
    pub(crate) struct ReplPersistentSessionClient {
        ready: ReadyFrame,
    }

    impl ReplPersistentSessionClient {
        pub(crate) async fn start_with_repl_reservation(
            start: ReplSessionStartParams,
            on_stdout: StdoutCallback,
            _reserve_for_repl: bool,
        ) -> Result<Self> {
            Self::start_with(start, on_stdout).await
        }

        pub(crate) async fn start_with(
            _start: ReplSessionStartParams,
            _on_stdout: StdoutCallback,
        ) -> Result<Self> {
            Err(anyhow!(
                "persistent world PTY sessions are unsupported on this platform"
            ))
        }

        pub(crate) async fn start(_on_stdout: StdoutCallback) -> Result<Self> {
            Err(anyhow!(
                "persistent world PTY sessions are unsupported on this platform"
            ))
        }

        pub(crate) fn ready(&self) -> &ReadyFrame {
            &self.ready
        }

        pub(crate) async fn exec(
            &self,
            _program_utf8: &str,
            _stdin_mode: ReplStdinMode,
            _cmd_id: &str,
        ) -> Result<ReplCommandComplete> {
            Err(anyhow!(
                "persistent world PTY sessions are unsupported on this platform"
            ))
        }

        pub(crate) async fn send_stdin(&self, _bytes: &[u8]) -> Result<()> {
            Err(anyhow!(
                "persistent world PTY sessions are unsupported on this platform"
            ))
        }

        pub(crate) async fn send_resize(&self, _cols: u16, _rows: u16) -> Result<()> {
            Err(anyhow!(
                "persistent world PTY sessions are unsupported on this platform"
            ))
        }

        pub(crate) async fn send_signal(&self, _signal: &str) -> Result<()> {
            Err(anyhow!(
                "persistent world PTY sessions are unsupported on this platform"
            ))
        }

        pub(crate) async fn close(self) -> Result<()> {
            Ok(())
        }
    }
}

#[allow(unused_imports)]
pub(crate) use imp::*;
