use super::custody::{self, McpProcessCustody};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsString,
    future::poll_fn,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use serde::Deserialize;
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::{ChildStderr, ChildStdin, Command},
    sync::{mpsc, oneshot, watch, Mutex},
    time,
};
use tracing::debug;
mod reader;
use super::interactions::{AppServerMessageStream, InteractionState};
use reader::reader_task;

pub(super) enum WriteMessage {
    Line(String),
    Exit(String),
    Close,
    Reply {
        state: Arc<InteractionState>,
        token: u64,
        line: String,
        _bytes: super::interactions::AppServerRetention,
    },
}

use super::{
    AppNotification, CodexEvent, EventStream, InitializeParams, McpError, RequestId,
    StdioServerConfig, METHOD_CANCEL, METHOD_EXIT, METHOD_INITIALIZE, METHOD_SHUTDOWN,
};

#[derive(Clone)]
enum NotificationHook {
    Codex {
        sinks: Arc<Mutex<Vec<mpsc::UnboundedSender<CodexEvent>>>>,
    },
    App {
        sinks: Arc<Mutex<Vec<mpsc::UnboundedSender<AppNotification>>>>,
        interactions: Option<InteractionDelivery>,
    },
}

#[derive(Clone)]
struct InteractionDelivery {
    state: Arc<InteractionState>,
    messages: mpsc::Sender<super::interactions::Delivery>,
}

type PendingRequests = Arc<Mutex<HashMap<RequestId, oneshot::Sender<Result<Value, McpError>>>>>;

/// Internal transport that handles stdio JSON-RPC.
pub(super) struct JsonRpcTransport {
    writer: mpsc::UnboundedSender<WriteMessage>,
    pending: PendingRequests,
    notification_hook: NotificationHook,
    next_id: AtomicU64,
    custody: McpProcessCustody,
    child_pid: Option<u32>,
    startup_timeout: Duration,
    is_app: bool,
    diagnostic_owner: u64,
}

impl JsonRpcTransport {
    pub(super) fn diagnostic_owner(&self) -> u64 {
        self.diagnostic_owner
    }
    pub(super) async fn spawn_mcp(config: StdioServerConfig) -> Result<Self, McpError> {
        let hook = NotificationHook::Codex {
            sinks: Arc::new(Mutex::new(Vec::new())),
        };
        Self::spawn_with_subcommand(
            config,
            "mcp-server",
            hook,
            None,
            BTreeMap::new(),
            Default::default(),
        )
        .await
    }

    pub(super) async fn spawn_app(
        config: StdioServerConfig,
        custody: McpProcessCustody,
    ) -> Result<Self, McpError> {
        let hook = NotificationHook::App {
            sinks: Arc::new(Mutex::new(Vec::new())),
            interactions: None,
        };
        Self::spawn_with_subcommand(config, "app-server", hook, None, BTreeMap::new(), custody)
            .await
    }

    pub(super) async fn spawn_app_with_interactions(
        config: StdioServerConfig,
        overrides: BTreeMap<String, Value>,
        custody: McpProcessCustody,
    ) -> Result<(Self, AppServerMessageStream), McpError> {
        let (writer, rx) = mpsc::unbounded_channel();
        let (errors, error_rx) = mpsc::unbounded_channel();
        let state = InteractionState::new(writer.clone(), errors);
        // Backpressure is bounded independently of the 16 outstanding native request limit.
        let (messages, message_rx) = mpsc::channel(16);
        let hook = NotificationHook::App {
            sinks: Arc::new(Mutex::new(Vec::new())),
            interactions: Some(InteractionDelivery {
                state: state.clone(),
                messages,
            }),
        };
        let transport = Self::spawn_with_subcommand(
            config,
            "app-server",
            hook,
            Some((writer, rx)),
            overrides,
            custody,
        )
        .await?;
        Ok((
            transport,
            AppServerMessageStream {
                rx: message_rx,
                errors: error_rx,
                state,
                terminal: false,
            },
        ))
    }

    async fn spawn_with_subcommand(
        config: StdioServerConfig,
        subcommand: &str,
        notification_hook: NotificationHook,
        writer_channel: Option<(
            mpsc::UnboundedSender<WriteMessage>,
            mpsc::UnboundedReceiver<WriteMessage>,
        )>,
        overrides: BTreeMap<String, Value>,
        custody: McpProcessCustody,
    ) -> Result<Self, McpError> {
        let diagnostic_owner = crate::native_context::new_owner();
        let mut command = Command::new(&config.binary);
        for (key, value) in overrides {
            let native = toml::Value::try_from(value).map_err(|_| {
                McpError::Transport(
                    "native startup configuration cannot be represented in TOML".into(),
                )
            })?;
            command.arg("--config").arg(format!("{key}={native}"));
        }
        command
            .arg(subcommand)
            .args(
                (subcommand == "app-server" && config.app_server_analytics_default_enabled)
                    .then_some(OsString::from("--analytics-default-enabled")),
            )
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        if let Some(dir) = &config.current_dir {
            command.current_dir(dir);
        }

        if let Some(code_home) = &config.code_home {
            command.env("CODEX_HOME", code_home);
        }

        for (key, value) in &config.env {
            command.env(key, value);
        }

        if subcommand == "app-server" {
            if let Some(cwd) = config.current_dir.as_deref() {
                crate::native_context::launch(
                    &command,
                    &config.binary,
                    config.code_home.as_deref(),
                    cwd,
                    crate::native_context::Route::AppServer,
                    false,
                    diagnostic_owner,
                );
            }
        }
        let command_debug = format!("{command:?}");
        let mut backoff = Duration::from_millis(2);
        let (mut child, owner) = {
            let mut child = None;
            for attempt in 0..5 {
                match custody.spawn(&mut command) {
                    Ok(spawned) => {
                        child = Some(spawned);
                        break;
                    }
                    Err(source) => {
                        let is_busy =
                            matches!(source.kind(), std::io::ErrorKind::ExecutableFileBusy)
                                || source.raw_os_error() == Some(26);
                        if is_busy && attempt < 4 {
                            tokio::time::sleep(backoff).await;
                            backoff = std::cmp::min(backoff * 2, Duration::from_millis(50));
                            continue;
                        }
                        return Err(McpError::Spawn {
                            command: command_debug,
                            source,
                        });
                    }
                }
            }
            child.expect("spawn loop should return or set child")
        };

        if subcommand == "app-server" {
            if let Some(cwd) = config.current_dir.as_deref() {
                crate::native_context::launch(
                    &command,
                    &config.binary,
                    config.code_home.as_deref(),
                    cwd,
                    crate::native_context::Route::AppServer,
                    true,
                    diagnostic_owner,
                );
            }
        }
        let child_pid = child.id();
        let stdout = child.stdout.take();
        let stdin = child.stdin.take();
        let stderr = child.stderr.take();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let (writer_tx, writer_rx) = writer_channel.unwrap_or_else(mpsc::unbounded_channel);
        let (stop_tx, stop_rx) = watch::channel(false);
        let (writer_stop_tx, writer_stop_rx) = watch::channel(false);
        let mut tasks = Vec::new();
        let mut setup_failures = 0;
        if let Some(stdin) = stdin {
            tasks.push(custody::pipe_task(
                custody::stdin_category(),
                run_pipe(
                    writer_stop_rx,
                    writer_task(stdin, writer_rx, notification_hook.clone(), child_pid),
                ),
                custody.clone(),
            ));
        } else {
            setup_failures |= custody::SETUP_FAILED;
        }
        if let Some(stdout) = stdout {
            tasks.push(custody::pipe_task(
                custody::stdout_category(),
                reader_task(
                    stdout,
                    pending.clone(),
                    notification_hook.clone(),
                    config.mirror_stdio,
                    writer_tx.clone(),
                    stop_rx.clone(),
                ),
                custody.clone(),
            ));
        } else {
            setup_failures |= custody::SETUP_FAILED;
        }
        if let Some(stderr) = stderr {
            tasks.push(custody::pipe_task(
                custody::stderr_category(),
                run_pipe(
                    stop_rx,
                    stderr_task(stderr, config.mirror_stdio, subcommand == "app-server"),
                ),
                custody.clone(),
            ));
        } else {
            setup_failures |= custody::SETUP_FAILED;
        }
        // The actual Child and every pipe owner are transferred without an await.
        custody::supervise(child, owner, tasks, stop_tx, writer_stop_tx, setup_failures);
        tracing::debug!(target: "codex::mcp::safe_lifecycle", child_pid,
            phase = "child_registered", "MCP startup timing");
        if setup_failures != 0 {
            return Err(McpError::Transport("child stdio unavailable".into()));
        }

        Ok(Self {
            diagnostic_owner,
            writer: writer_tx,
            pending,
            notification_hook,
            next_id: AtomicU64::new(1),
            custody,
            child_pid,
            startup_timeout: config.startup_timeout,
            is_app: subcommand == "app-server",
        })
    }

    pub(super) async fn initialize(
        &self,
        params: InitializeParams,
        timeout: Duration,
    ) -> Result<Value, McpError> {
        let (_, rx) = self
            .request(METHOD_INITIALIZE, serde_json::to_value(params)?)
            .await?;
        recv_with_timeout(rx, timeout, self.child_pid, "initialize").await
    }

    pub(super) async fn request(
        &self,
        method: &str,
        params: Value,
    ) -> Result<(RequestId, oneshot::Receiver<Result<Value, McpError>>), McpError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let message = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let serialized = serde_json::to_string(&message)?;
        let (tx, rx) = oneshot::channel();

        {
            let mut guard = self.pending.lock().await;
            guard.insert(id, tx);
        }

        if self.writer.send(WriteMessage::Line(serialized)).is_err() {
            let mut guard = self.pending.lock().await;
            guard.remove(&id);
            return Err(McpError::ChannelClosed);
        }

        Ok((id, rx))
    }

    pub(super) async fn register_codex_listener(&self) -> EventStream<CodexEvent> {
        match &self.notification_hook {
            NotificationHook::Codex { sinks } => {
                let (tx, rx) = mpsc::unbounded_channel();
                let mut guard = sinks.lock().await;
                guard.push(tx);
                rx
            }
            _ => {
                let (_tx, rx) = mpsc::unbounded_channel();
                rx
            }
        }
    }

    pub(super) async fn register_app_listener(&self) -> EventStream<AppNotification> {
        match &self.notification_hook {
            NotificationHook::App {
                interactions: Some(_),
                ..
            } => {
                // The ordered consumer owns notifications; do not retain unbounded duplicates.
                let (_tx, rx) = mpsc::unbounded_channel();
                rx
            }
            NotificationHook::App { sinks, .. } => {
                let (tx, rx) = mpsc::unbounded_channel();
                let mut guard = sinks.lock().await;
                guard.push(tx);
                rx
            }
            _ => {
                let (_tx, rx) = mpsc::unbounded_channel();
                rx
            }
        }
    }

    pub(super) fn cancel(&self, request_id: RequestId) -> Result<(), McpError> {
        self.invalidate_interactions();
        let message = serde_json::json!({
            "jsonrpc": "2.0",
            "method": METHOD_CANCEL,
            "params": { "id": request_id }
        });
        let serialized = serde_json::to_string(&message)?;
        self.writer
            .send(WriteMessage::Line(serialized))
            .map_err(|_| McpError::ChannelClosed)
    }

    pub(super) async fn shutdown(&self) -> Result<(), McpError> {
        if let Ok((_, rx)) = self.request(METHOD_SHUTDOWN, Value::Null).await {
            let _ = recv_with_timeout(rx, Duration::from_secs(5), self.child_pid, "shutdown").await;
        }

        let exit_message = serde_json::json!({
            "jsonrpc": "2.0",
            "method": METHOD_EXIT,
            "params": Value::Null
        });

        let _ = self.writer.send(WriteMessage::Exit(
            serde_json::to_string(&exit_message).unwrap_or_default(),
        ));

        self.terminate_and_settle().await
    }

    pub(super) async fn terminate_and_settle(&self) -> Result<(), McpError> {
        self.custody.request_termination();
        self.custody
            .settle()
            .await
            .map_err(|err| McpError::Transport(err.to_string()))
    }

    pub(super) async fn shutdown_app(&self) -> Result<std::process::ExitStatus, McpError> {
        debug_assert!(self.is_app);
        self.invalidate_interactions();
        // EOF drains queued replies and turn/interrupt. The independent owner
        // keeps the child and all three pipes even if this future is dropped.
        let _ = self.writer.send(WriteMessage::Close);
        match time::timeout(Duration::from_secs(2), self.custody.settle()).await {
            Ok(result) => result.map_err(|err| McpError::Transport(err.to_string()))?,
            Err(_) => self.terminate_and_settle().await?,
        }
        self.custody
            .observed_process_terminations()
            .iter()
            .find(|wait| wait.process_id == self.child_pid)
            .and_then(|wait| wait.status)
            .ok_or_else(|| McpError::Transport("app-server process wait failed".into()))
    }

    fn invalidate_interactions(&self) {
        if let NotificationHook::App {
            interactions: Some(delivery),
            ..
        } = &self.notification_hook
        {
            delivery.state.close();
        }
    }

    pub(super) fn startup_timeout(&self) -> Duration {
        self.startup_timeout
    }
}

impl Drop for JsonRpcTransport {
    fn drop(&mut self) {
        self.invalidate_interactions();
        self.custody.request_termination();
    }
}

async fn run_pipe(
    mut stop: watch::Receiver<bool>,
    work: impl std::future::Future<Output = std::io::Result<()>>,
) -> std::io::Result<()> {
    tokio::select! {
        biased;
        _ = custody::stopped(&mut stop) => Ok(()),
        result = work => result,
    }
}

async fn writer_task(
    mut stdin: ChildStdin,
    mut rx: mpsc::UnboundedReceiver<WriteMessage>,
    hook: NotificationHook,
    child_pid: Option<u32>,
) -> std::io::Result<()> {
    let mut first_write = true;
    while let Some(command) = rx.recv().await {
        let exiting = matches!(command, WriteMessage::Exit(_));
        let (message, offset, _retention) = match command {
            WriteMessage::Line(line) | WriteMessage::Exit(line) => (line, 0, None),
            WriteMessage::Close => break,
            WriteMessage::Reply {
                state,
                token,
                line,
                _bytes,
            } => {
                let Some(line) = state.render_reply(token, line) else {
                    continue;
                };
                let Some(mut active) = state.reply_watch(token) else {
                    continue;
                };
                let first = tokio::select! {
                    biased;
                    first = poll_fn(|cx| state.poll_reply(token, || std::pin::Pin::new(&mut stdin).poll_write(cx,line.as_bytes()))) => first,
                    _ = active.changed() => continue,
                };
                match first {
                    Ok(Some(n)) if n > 0 => (line, n, Some(_bytes)),
                    Ok(None) => continue,
                    _ => {
                        state.fail("app-server write failed");
                        return Err(std::io::Error::other("app-server write failed"));
                    }
                }
            }
        };
        let result = async {
            stdin.write_all(&message.as_bytes()[offset..]).await?;
            stdin.write_all(b"\n").await?;
            stdin.flush().await
        }
        .await;
        if first_write {
            tracing::debug!(target: "codex::mcp::safe_lifecycle", child_pid, write_checked=result.is_ok(), "MCP first write");
            first_write = false;
        }
        if let Err(error) = result {
            if error.kind() == std::io::ErrorKind::BrokenPipe && exiting {
                return Ok(());
            }
            if let NotificationHook::App {
                interactions: Some(delivery),
                ..
            } = &hook
            {
                delivery.state.fail("app-server write failed");
            }
            return Err(error);
        }
    }
    if let NotificationHook::App {
        interactions: Some(delivery),
        ..
    } = hook
    {
        delivery.state.close();
    }
    stdin.shutdown().await
}

async fn stderr_task(stderr: ChildStderr, mirror_stdio: bool, is_app: bool) -> std::io::Result<()> {
    let mut lines = BufReader::new(stderr).lines();
    loop {
        let line = match lines.next_line().await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(err) => {
                return Err(err);
            }
        };

        if is_app {
            continue;
        }
        if mirror_stdio {
            eprintln!("[mcp stderr] {line}");
        } else {
            debug!("mcp stderr: {line}");
        }
    }
    Ok(())
}

// Same owned response task as map_response<Value>, with passive finite read diagnostics.
pub(super) fn map_app_response(
    rx: oneshot::Receiver<Result<Value, McpError>>,
    method: &str,
    owner: u64,
    roles: Option<crate::native_context::ReplyRoles>,
) -> oneshot::Receiver<Result<Value, McpError>> {
    let read = match method {
        "config/read" => 1,
        "configRequirements/read" => 2,
        "thread/start" => 3,
        "thread/resume" => 4,
        "thread/fork" => 5,
        "turn/start" => 6,
        _ => 0,
    };
    let (tx, mapped) = oneshot::channel();
    tokio::spawn(async move {
        let result = rx.await.unwrap_or(Err(McpError::ChannelClosed));
        if let Ok(value) = &result {
            match read {
                1 => crate::native_context::config_reply(value, owner),
                2 => crate::native_context::requirements_reply(value, owner),
                3..=5 => {
                    use crate::native_context::ThreadOperation;
                    let operation = match read {
                        3 => ThreadOperation::Start,
                        4 => ThreadOperation::Resume,
                        _ => ThreadOperation::Fork,
                    };
                    crate::native_context::thread_reply(value, operation, roles.as_ref(), owner);
                }
                6 => crate::native_context::turn_reply(value, owner),
                _ => (),
            }
        }
        let _ = tx.send(result);
    });
    mapped
}

pub(super) fn map_response<T: for<'a> Deserialize<'a> + Send + 'static>(
    rx: oneshot::Receiver<Result<Value, McpError>>,
) -> oneshot::Receiver<Result<T, McpError>> {
    let (tx, mapped_rx) = oneshot::channel();
    tokio::spawn(async move {
        let mapped = match rx.await {
            Ok(Ok(value)) => serde_json::from_value::<T>(value).map_err(McpError::from),
            Ok(Err(err)) => Err(err),
            Err(_) => Err(McpError::ChannelClosed),
        };
        let _ = tx.send(mapped);
    });
    mapped_rx
}

async fn recv_with_timeout(
    rx: oneshot::Receiver<Result<Value, McpError>>,
    timeout: Duration,
    child_pid: Option<u32>,
    operation: &'static str,
) -> Result<Value, McpError> {
    let receive = time::timeout(timeout, rx);
    tracing::debug!(target: "codex::mcp::safe_lifecycle", child_pid, operation,
        phase = "receive_timer_armed", timeout_ms = timeout.as_millis() as u64,
        "MCP startup timing");
    let outcome = receive.await;
    tracing::debug!(target: "codex::mcp::safe_lifecycle", child_pid, operation,
        phase = "receive_timer_resolved", timed_out = outcome.is_err(),
        "MCP startup timing");
    match outcome {
        Ok(Ok(Ok(value))) => Ok(value),
        Ok(Ok(Err(err))) => Err(err),
        Ok(Err(_)) => Err(McpError::ChannelClosed),
        Err(_) => Err(McpError::Timeout(timeout)),
    }
}
