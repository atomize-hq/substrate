//! World agent library for execution inside worlds/VMs.

#[cfg(target_os = "linux")]
mod e3_child_security;
#[cfg(target_os = "linux")]
mod e3_config_projection_prepare;
#[cfg(target_os = "linux")]
mod e3_local_transport;
mod enforcement_plan;
#[cfg(target_os = "linux")]
mod gateway_runtime;
pub mod gc;
pub mod handlers;
pub mod internal_exec;
#[cfg(target_os = "linux")]
mod member_runtime;
#[cfg(target_os = "linux")]
mod member_turn_join;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod native_lanes;
#[cfg(target_os = "linux")]
mod prompt_fulfillment;
pub mod pty;
mod request_routing;
#[cfg(target_os = "linux")]
mod runtime_replay;
pub mod service;
#[cfg(unix)]
mod socket_activation;
mod world_exec_guard;
#[cfg(unix)]
pub use crate::socket_activation::test_support as socket_activation_test_support;

pub use service::WorldService;

#[cfg(unix)]
use crate::socket_activation::{
    collect_socket_activation, InheritedUnixListener, SocketActivation,
};
use anyhow::{Context, Result};
use axum::routing::{get, post};
use axum::Router;
use futures_util::future::{try_join_all, BoxFuture};
use futures_util::FutureExt;
use hyper::server::accept::from_stream;
use std::net::SocketAddr;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::sync::Arc;
use substrate_broker::{set_global_broker, BrokerHandle};
use tokio::net::TcpListener;
#[cfg(unix)]
use tokio::net::UnixListener;
use tokio_stream::wrappers::TcpListenerStream;
#[cfg(unix)]
use tokio_stream::wrappers::UnixListenerStream;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use tracing_subscriber::{fmt, EnvFilter};

const SOCKET_PATH: &str = "/run/substrate.sock";
const TCP_ENV_VAR: &str = "SUBSTRATE_AGENT_TCP_PORT";
const SOCKET_ENV_VAR: &str = "SUBSTRATE_WORLD_SOCKET";

pub async fn run_world_service() -> Result<()> {
    fmt().with_env_filter(EnvFilter::from_default_env()).init();

    #[cfg(target_os = "linux")]
    lock_e3_service_secret_memory_v1()?;

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    if let Some(socket) = std::env::var_os(native_lanes::SOCKET_ENV) {
        return native_lanes::run(PathBuf::from(socket)).await;
    }
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    if std::env::var_os("SUBSTRATE_NATIVE_LANE_SERVICE_SOCKET").is_some() {
        anyhow::bail!("native Lane service requires Linux 64-bit");
    }

    let _ = set_global_broker(BrokerHandle::new());

    info!("Starting Substrate World Service");

    #[cfg(target_os = "linux")]
    let privileged_child_exclusion =
        e3_child_security::E3PrivilegedChildExclusionV1::new_recovering()?;
    #[cfg(target_os = "linux")]
    let service =
        WorldService::new_with_privileged_child_exclusion(Arc::clone(&privileged_child_exclusion))?;

    #[cfg(target_os = "linux")]
    if let Some(manager) = &service.e3_projection_preparations {
        let service_instance_id = format!("wsi_{}", uuid::Uuid::now_v7());
        if let Err(error) = manager.recover_expired(
            None,
            Some(
                e3_config_projection_prepare::E3PreparationRecoveryV1::Startup {
                    service_instance_id: &service_instance_id,
                },
            ),
        ) {
            privileged_child_exclusion.poison_recovering()?;
            return Err(error)
                .context("E3 preparation recovery failed before startup GC/admission");
        }
    }

    let socket_path = std::env::var_os(SOCKET_ENV_VAR)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(SOCKET_PATH));
    #[cfg(unix)]
    let mut socket_activation = collect_socket_activation()?;
    #[cfg(unix)]
    log_listener_mode(socket_activation.as_ref());
    #[cfg(not(unix))]
    info!(
        component = "world-service",
        event = "listener_state",
        mode = "direct_bind",
        listen_fds = 0,
        uds_inherited = 0,
        tcp_inherited = 0,
        "Socket activation is unavailable; binding listeners directly"
    );

    #[cfg(target_os = "linux")]
    let inherited_uds_count = socket_activation
        .as_ref()
        .map_or(0, |activation| activation.unix_listeners.len());

    #[cfg(unix)]
    let inherited_uds = socket_activation
        .as_mut()
        .and_then(|activation| activation.unix_listeners.pop());
    #[cfg(unix)]
    {
        if let Some(ref mut activation) = socket_activation {
            if !activation.unix_listeners.is_empty() && inherited_uds.is_some() {
                warn!(
                    remaining = activation.unix_listeners.len(),
                    "Multiple inherited Unix sockets detected; only the first will be consumed"
                );
            }
        }
    }
    #[cfg(unix)]
    let uds_cleanup_required = inherited_uds.is_none();
    #[cfg(unix)]
    if socket_activation.is_some() && inherited_uds.is_none() {
        warn!("LISTEN_FDS was set but no Unix stream sockets were provided; falling back to direct bind");
    }
    #[cfg(unix)]
    if uds_cleanup_required {
        prepare_socket_path(&socket_path)?;
    }

    info!("Running initial netns GC sweep");
    let ttl = get_env_u64("SUBSTRATE_NETNS_GC_TTL_SECS", 0)
        .filter(|&t| t > 0)
        .map(std::time::Duration::from_secs);

    #[cfg(target_os = "linux")]
    match gc::sweep(ttl, gc::E3GcSweepAdmissionV1::StartupRecovery).await {
        Ok(report) => {
            info!(
                "Initial GC sweep complete: removed={}, kept={}, errors={}",
                report.removed.len(),
                report.kept.len(),
                report.errors.len()
            );
        }
        Err(e) => {
            privileged_child_exclusion.poison_recovering()?;
            return Err(e).context("initial E3-D startup recovery sweep failed");
        }
    }

    #[cfg(not(target_os = "linux"))]
    if let Err(error) = gc::sweep(ttl, gc::E3GcSweepAdmissionV1::StartupRecovery).await {
        warn!("Initial GC sweep failed: {}", error);
    }

    #[cfg(target_os = "linux")]
    privileged_child_exclusion.finish_recovery()?;

    #[cfg(not(target_os = "linux"))]
    let service = WorldService::new()?;
    let router = build_router(service.clone());

    info!("Routes registered, starting listeners");

    let gc_interval_secs = get_env_u64("SUBSTRATE_NETNS_GC_INTERVAL_SECS", 600).unwrap_or(600);
    if gc_interval_secs > 0 {
        info!(
            "Starting periodic GC sweep every {} seconds",
            gc_interval_secs
        );
        spawn_periodic_gc(gc_interval_secs, service.clone());
    } else {
        info!("Periodic GC sweep disabled");
    }

    let mut tcp_handles: Vec<TcpListenerHandle> = Vec::new();
    #[cfg(unix)]
    if let Some(ref mut activation) = socket_activation {
        for listener in activation.tcp_listeners.drain(..) {
            tcp_handles.push(TcpListenerHandle {
                listener: listener.listener,
                source: TcpListenerSource::SocketActivation {
                    fd: listener.fd,
                    name: listener.name,
                },
            });
        }
    }

    let tcp_port = read_tcp_port()?;
    if let Some(port) = tcp_port {
        if tcp_handles.is_empty() {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let listener = TcpListener::bind(addr)
                .await
                .with_context(|| format!("Failed to bind TCP listener on {addr}"))?;
            info!(
                component = "world-service",
                event = "listener_state",
                listener_kind = "tcp",
                listener_mode = "direct_bind",
                tcp_port = port,
                "Loopback TCP listener enabled via environment configuration"
            );
            tcp_handles.push(TcpListenerHandle {
                listener,
                source: TcpListenerSource::Manual,
            });
        } else {
            info!(
                component = "world-service",
                event = "listener_state",
                listener_kind = "tcp",
                listener_mode = "socket_activation",
                tcp_listeners = tcp_handles.len(),
                env_override = port,
                "SUBSTRATE_AGENT_TCP_PORT ignored because TCP listeners were inherited"
            );
        }
    } else if tcp_handles.is_empty() {
        info!(
            component = "world-service",
            event = "listener_state",
            listener_kind = "tcp",
            listener_mode = "disabled",
            "Loopback TCP listener disabled"
        );
    } else {
        info!(
            component = "world-service",
            event = "listener_state",
            listener_kind = "tcp",
            listener_mode = "socket_activation",
            tcp_listeners = tcp_handles.len(),
            "Loopback TCP listener(s) provided via socket activation"
        );
    }

    let shutdown = CancellationToken::new();
    tokio::spawn(watch_for_shutdown(shutdown.clone()));

    let mut server_tasks: Vec<BoxFuture<'static, Result<()>>> = Vec::new();
    #[cfg(unix)]
    {
        let uds_future = run_uds_server(
            router.clone(),
            socket_path.clone(),
            inherited_uds,
            #[cfg(target_os = "linux")]
            Some((service.clone(), inherited_uds_count)),
            shutdown.clone(),
        );
        server_tasks.push(uds_future.boxed());
    }
    #[cfg(not(unix))]
    {
        server_tasks
            .push(run_uds_server(router.clone(), socket_path.clone(), shutdown.clone()).boxed());
    }

    for handle in tcp_handles {
        let router_clone = router.clone();
        let shutdown_clone = shutdown.clone();
        server_tasks.push(run_tcp_server(router_clone, handle, shutdown_clone).boxed());
    }

    let result = try_join_all(server_tasks).await.map(|_| ());

    shutdown.cancel();
    #[cfg(unix)]
    if uds_cleanup_required && socket_path.exists() {
        if let Err(err) = std::fs::remove_file(&socket_path) {
            warn!(error = %err, "Failed to remove socket on shutdown");
        }
    }

    result
}

#[cfg(target_os = "linux")]
fn lock_e3_service_secret_memory_v1() -> Result<()> {
    if unsafe { libc::geteuid() } != 0 {
        anyhow::bail!("installed E3-D world-service must run as trusted host UID 0");
    }
    let zero = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &zero) } != 0 {
        return Err(std::io::Error::last_os_error()).context("disable world-service core dumps");
    }
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        return Err(std::io::Error::last_os_error()).context("disable world-service dumpability");
    }
    let mut observed = libc::rlimit {
        rlim_cur: libc::RLIM_INFINITY,
        rlim_max: libc::RLIM_INFINITY,
    };
    if unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut observed) } != 0 {
        return Err(std::io::Error::last_os_error()).context("read world-service core limit");
    }
    if observed.rlim_cur != 0
        || observed.rlim_max != 0
        || unsafe { libc::prctl(libc::PR_GET_DUMPABLE, 0, 0, 0, 0) } != 0
    {
        anyhow::bail!("world-service dump/core posture readback mismatch");
    }
    Ok(())
}

#[cfg(unix)]
fn prepare_socket_path(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context("Failed to create socket directory")?;
    }

    if path.exists() {
        std::fs::remove_file(path).context("Failed to remove existing socket")?;
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn build_e3_authenticated_uds_router(
    service: WorldService,
    inherited: &InheritedUnixListener,
    inherited_uds_count: usize,
) -> Option<(
    Router,
    e3_local_transport::E3AuthenticatedLinuxUdsListenerV1,
)> {
    let configured = service.accepted_home_authority.as_ref()?;
    let mut core = libc::rlimit {
        rlim_cur: libc::RLIM_INFINITY,
        rlim_max: libc::RLIM_INFINITY,
    };
    // Registration is an observation only: service startup owns the irreversible hardening.
    if unsafe { libc::prctl(libc::PR_GET_DUMPABLE) } != 0
        || unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut core) } != 0
        || core.rlim_cur != 0
        || core.rlim_max != 0
    {
        return None;
    }
    let authentication = e3_local_transport::E3AuthenticatedLinuxUdsListenerV1::from_inherited(
        inherited,
        inherited_uds_count,
        Arc::clone(configured),
    )
    .ok()?;
    let routes = Router::new()
        .route("/v1/gateway/host-turn", post(handlers::gateway_host_turn))
        .route(
            "/v1/ordinary/member/execute/stream",
            post(handlers::ordinary_initial_execute_stream),
        )
        .route(
            "/v1/ordinary/repl/stream",
            get(handlers::ordinary_repl_stream),
        )
        .route(
            "/v1/ordinary/repl/world/adopt",
            post(handlers::ordinary_repl_world_adopt),
        )
        .route(
            "/v1/ordinary/repl/workspace/sync",
            post(handlers::ordinary_repl_workspace_sync),
        )
        .route(
            "/v1/ordinary/repl/member_turn/stream",
            post(handlers::ordinary_repl_member_turn_stream),
        )
        .route(
            "/v1/ordinary/member/stop",
            post(handlers::ordinary_retained_worker_stop),
        )
        .route(
            "/v1/ordinary/member/bootstrap/control",
            post(handlers::ordinary_initial_bootstrap_control),
        )
        .route(
            "/v1/ordinary/work/cancel",
            post(handlers::ordinary_accepted_work_cancel),
        );
    #[cfg(target_pointer_width = "64")]
    let routes = routes.route(
        "/v1/ordinary/world/retire",
        post(handlers::ordinary_public_world_retire),
    );
    // Ordinary Host admission needs authenticated installed-home/peer custody,
    // while protected preparation additionally needs its complete E3 owner.
    let routes = if service.e3_projection_preparations.is_some() {
        routes
            .route(
                "/v1/e3/config-projection/prepare",
                post(handlers::e3_config_projection_prepare),
            )
            .route(
                "/v1/e3/config-projection/cancel",
                post(handlers::e3_config_projection_cancel),
            )
    } else {
        routes
    };
    let routes = routes.with_state(service.clone());
    Some((build_router(service).merge(routes), authentication))
}

fn build_router(service: WorldService) -> Router {
    let router = Router::new()
        .route("/v1/capabilities", get(handlers::capabilities))
        .route("/v1/doctor/world", get(handlers::doctor_world))
        .route("/v1/execute", post(handlers::execute))
        .route("/v1/execute/cancel", post(handlers::execute_cancel))
        .route("/v1/pending_diff", post(handlers::pending_diff))
        .route("/v1/pending_diff/clear", post(handlers::pending_diff_clear))
        .route(
            "/v1/pending_diff/reconcile",
            post(handlers::pending_diff_reconcile),
        )
        .route("/v1/world_fs/read", post(handlers::world_fs_read))
        .route("/v1/gateway/status", post(handlers::gateway_status))
        .route("/v1/gateway/sync", post(handlers::gateway_sync))
        .route("/v1/gateway/restart", post(handlers::gateway_restart))
        .route("/v1/execute/stream", post(handlers::execute_stream))
        .route(
            "/v1/execute/stream/replay",
            post(handlers::execute_stream_replay),
        )
        .route("/v1/member_turn/stream", post(handlers::member_turn_stream))
        .route(
            "/v1/ordinary/member_turn/stream",
            post(handlers::ordinary_member_turn_stream),
        )
        .route("/v1/stream", get(handlers::stream))
        .route("/v1/trace/:span_id", get(handlers::get_trace))
        .route("/v1/request_scopes", post(handlers::request_scopes))
        .route("/v1/gc", post(handlers::gc));
    #[cfg(target_os = "linux")]
    let router = router
        .route(
            "/v1/workspace/current",
            post(handlers::workspace_current_v1),
        )
        .route(
            "/v1/workspace/preflight",
            post(handlers::workspace_preflight_v1),
        )
        .route(
            "/v1/workspace/association",
            post(handlers::workspace_association_update_v1),
        );
    router.with_state(service)
}

#[cfg(unix)]
fn log_listener_mode(activation: Option<&SocketActivation>) {
    if let Some(activation) = activation {
        info!(
            component = "world-service",
            event = "listener_state",
            mode = "socket_activation",
            listen_fds = activation.total_fds,
            uds_inherited = activation.unix_listeners.len(),
            tcp_inherited = activation.tcp_listeners.len(),
            "Using inherited listeners via LISTEN_FDS"
        );
    } else {
        info!(
            component = "world-service",
            event = "listener_state",
            mode = "direct_bind",
            listen_fds = 0,
            uds_inherited = 0,
            tcp_inherited = 0,
            "No inherited listeners detected; binding sockets directly"
        );
    }
}

#[cfg(unix)]
async fn run_uds_server(
    router: Router,
    socket_path: PathBuf,
    inherited: Option<InheritedUnixListener>,
    #[cfg(target_os = "linux")] e3: Option<(WorldService, usize)>,
    shutdown: CancellationToken,
) -> Result<()> {
    #[cfg(target_os = "linux")]
    let mut inherited = inherited;
    #[cfg(target_os = "linux")]
    if let Some((service, count)) = e3 {
        if let Some(listener) = inherited.as_ref() {
            if let Some((authenticated_router, authentication)) =
                build_e3_authenticated_uds_router(service, listener, count)
            {
                let listener = Arc::new(
                    inherited
                        .take()
                        .context("E3 inherited listener disappeared")?,
                );
                let mut connections = tokio::task::JoinSet::new();
                loop {
                    tokio::select! {
                        _ = shutdown.cancelled() => break,
                        Some(result) = connections.join_next(), if !connections.is_empty() => {
                            if result.is_err() {
                                warn!("E3 UDS connection task failed");
                            }
                        }
                        accepted = listener.listener.accept() => {
                            let (stream, _) = accepted.context("E3 UDS accept failed")?;
                            // No Hyper task, HTTP parser, or body reader exists before SO_PEERCRED
                            // and the descriptor-bound installed account/process checks succeed.
                            let Ok(peer) = authentication.accept_peer(&listener, &stream) else {
                                drop(stream);
                                continue;
                            };
                            let connection_router = authenticated_router.clone()
                                .layer(axum::Extension(peer))
                                .layer(axum::Extension(Arc::clone(&listener)));
                            let connection_router = match substrate_shell::WorkspaceNativePeerV1::capture_linux_uds_v1(&stream) {
                                Ok(workspace_peer) => connection_router.layer(axum::Extension(workspace_peer)),
                                Err(_) => connection_router,
                            };
                            let connection_shutdown = shutdown.clone();
                            connections.spawn(async move {
                                let connection = hyper::server::conn::Http::new()
                                    .serve_connection(stream, connection_router).with_upgrades();
                                tokio::pin!(connection);
                                tokio::select! {
                                    result = &mut connection => { let _ = result; }
                                    _ = connection_shutdown.cancelled() => {
                                        connection.as_mut().graceful_shutdown();
                                        let _ = connection.await;
                                    }
                                }
                            });
                        }
                    }
                }
                while connections.join_next().await.is_some() {}
                return Ok(());
            }
        }
    }
    let (listener, mode, fd, name) = match inherited {
        Some(inherited) => (
            inherited.listener,
            "socket_activation",
            Some(inherited.fd),
            inherited.name,
        ),
        None => {
            let uds = UnixListener::bind(&socket_path)
                .with_context(|| format!("Failed to bind Unix socket {}", socket_path.display()))?;
            if let Ok(meta) = std::fs::metadata(&socket_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o666);
                let _ = std::fs::set_permissions(&socket_path, perms);
            }
            (uds, "direct_bind", None, None)
        }
    };

    let stream = UnixListenerStream::new(listener);
    let inherited_name = name.as_deref().unwrap_or("");
    info!(
        component = "world-service",
        event = "listener_ready",
        listener_kind = "uds",
        listener_mode = mode,
        inherited_fd = fd,
        inherited_name,
        socket = %socket_path.display(),
        "World agent listening on Unix socket"
    );

    #[cfg(target_os = "linux")]
    let make_service =
        hyper::service::make_service_fn(move |connection: &tokio::net::UnixStream| {
            let router =
                match substrate_shell::WorkspaceNativePeerV1::capture_linux_uds_v1(connection) {
                    Ok(peer) => router.clone().layer(axum::Extension(peer)),
                    Err(_) => router.clone(),
                };
            async move { Ok::<_, std::convert::Infallible>(router) }
        });
    #[cfg(not(target_os = "linux"))]
    let make_service = router.into_make_service();
    hyper::Server::builder(from_stream(stream))
        .serve(make_service)
        .with_graceful_shutdown(async move {
            shutdown.cancelled().await;
        })
        .await
        .context("Unix socket server failed")
}

#[cfg(not(unix))]
async fn run_uds_server(
    _router: Router,
    _socket_path: PathBuf,
    _shutdown: CancellationToken,
) -> Result<()> {
    // UDS server is not available on non-Unix platforms; forwarder uses TCP inside WSL.
    Ok(())
}

struct TcpListenerHandle {
    listener: TcpListener,
    source: TcpListenerSource,
}

enum TcpListenerSource {
    Manual,
    #[cfg(unix)]
    SocketActivation {
        fd: i32,
        name: Option<String>,
    },
}

impl TcpListenerSource {
    fn mode(&self) -> &'static str {
        match self {
            TcpListenerSource::Manual => "direct_bind",
            #[cfg(unix)]
            TcpListenerSource::SocketActivation { .. } => "socket_activation",
        }
    }

    #[cfg(unix)]
    fn fd(&self) -> Option<i32> {
        match self {
            TcpListenerSource::Manual => None,
            TcpListenerSource::SocketActivation { fd, .. } => Some(*fd),
        }
    }

    #[cfg(not(unix))]
    fn fd(&self) -> Option<i32> {
        let _ = self;
        None
    }

    #[cfg(unix)]
    fn name(&self) -> Option<&str> {
        match self {
            TcpListenerSource::Manual => None,
            TcpListenerSource::SocketActivation { name, .. } => name.as_deref(),
        }
    }

    #[cfg(not(unix))]
    fn name(&self) -> Option<&str> {
        let _ = self;
        None
    }
}

async fn run_tcp_server(
    router: Router,
    handle: TcpListenerHandle,
    shutdown: CancellationToken,
) -> Result<()> {
    let TcpListenerHandle { listener, source } = handle;
    let addr = listener
        .local_addr()
        .context("Failed to read TCP listener address")?;
    let inherited_fd = source.fd();
    let inherited_name = source.name().unwrap_or("");
    info!(
        component = "world-service",
        event = "listener_ready",
        listener_kind = "tcp",
        listener_mode = source.mode(),
        tcp_port = addr.port(),
        inherited_fd,
        inherited_name,
        "World agent listening on loopback TCP"
    );

    let stream = TcpListenerStream::new(listener);
    hyper::Server::builder(from_stream(stream))
        .serve(router.into_make_service())
        .with_graceful_shutdown(async move {
            shutdown.cancelled().await;
        })
        .await
        .context("TCP server failed")
}

fn read_tcp_port() -> Result<Option<u16>> {
    match std::env::var(TCP_ENV_VAR) {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                anyhow::bail!(
                    "{TCP_ENV_VAR} is set but empty; unset it or provide a valid port number"
                );
            }
            let port: u16 = trimmed
                .parse()
                .with_context(|| format!("Failed to parse {TCP_ENV_VAR}={trimmed}"))?;
            if port == 0 {
                anyhow::bail!("{TCP_ENV_VAR} must be between 1 and 65535 (got 0)");
            }
            Ok(Some(port))
        }
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("{TCP_ENV_VAR} contains non-Unicode data")
        }
    }
}

async fn watch_for_shutdown(token: CancellationToken) {
    shutdown_signal().await;
    info!("Shutdown signal received; closing listeners");
    token.cancel();
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};

        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(signal) => signal,
            Err(err) => {
                warn!(error = %err, "Failed to install SIGTERM handler");
                if let Err(ctrl_err) = tokio::signal::ctrl_c().await {
                    warn!(error = %ctrl_err, "ctrl_c handler error");
                }
                return;
            }
        };

        tokio::select! {
            res = tokio::signal::ctrl_c() => {
                if let Err(err) = res {
                    warn!(error = %err, "ctrl_c handler error");
                }
            }
            _ = terminate.recv() => {}
        }
    }

    #[cfg(not(unix))]
    {
        if let Err(err) = tokio::signal::ctrl_c().await {
            warn!(error = %err, "ctrl_c handler error");
        }
    }
}

fn get_env_u64(key: &str, default: u64) -> Option<u64> {
    std::env::var(key)
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .or(Some(default))
}

fn spawn_periodic_gc(interval_secs: u64, service: WorldService) {
    use tokio::time::{interval, Duration};

    tokio::spawn(async move {
        let base_interval = Duration::from_secs(interval_secs);
        let jitter_range = (interval_secs as f64 * 0.1) as u64;

        let mut interval = interval(base_interval);
        interval.tick().await; // Skip first immediate tick

        loop {
            interval.tick().await;

            let jitter = if jitter_range > 0 {
                use rand::Rng;
                let mut rng = rand::thread_rng();
                Duration::from_secs(rng.gen_range(0..jitter_range))
            } else {
                Duration::ZERO
            };

            tokio::time::sleep(jitter).await;

            let ttl = get_env_u64("SUBSTRATE_NETNS_GC_TTL_SECS", 0)
                .filter(|&t| t > 0)
                .map(Duration::from_secs);

            info!("Starting periodic GC sweep");
            #[cfg(target_os = "linux")]
            let admission = match service.acquire_non_e3_helper_operation() {
                Ok(lease) => gc::E3GcSweepAdmissionV1::NonE3Lease(lease),
                Err(error) => {
                    warn!(error = %error, "Periodic GC sweep skipped by E3-D child exclusion");
                    continue;
                }
            };
            #[cfg(not(target_os = "linux"))]
            let admission = gc::E3GcSweepAdmissionV1::StartupRecovery;
            match gc::sweep(ttl, admission).await {
                Ok(report) => {
                    info!(
                        "Periodic GC sweep complete: removed={}, kept={}, errors={}",
                        report.removed.len(),
                        report.kept.len(),
                        report.errors.len()
                    );
                }
                Err(e) => {
                    warn!("Periodic GC sweep failed: {}", e);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[cfg(target_os = "linux")]
    use axum::{body::Body, http::Request};
    #[cfg(target_os = "linux")]
    use tower::ServiceExt;

    static ENV_GUARD: Mutex<()> = Mutex::new(());

    fn reset_env() {
        std::env::remove_var(TCP_ENV_VAR);
    }

    #[test]
    fn read_tcp_port_returns_none_when_unset() {
        let _guard = ENV_GUARD.lock().unwrap();
        reset_env();
        assert!(read_tcp_port().unwrap().is_none());
    }

    #[test]
    fn read_tcp_port_parses_value() {
        let _guard = ENV_GUARD.lock().unwrap();
        reset_env();
        std::env::set_var(TCP_ENV_VAR, "55001");
        assert_eq!(read_tcp_port().unwrap(), Some(55001));
        reset_env();
    }

    #[test]
    fn read_tcp_port_rejects_invalid() {
        let _guard = ENV_GUARD.lock().unwrap();
        reset_env();
        std::env::set_var(TCP_ENV_VAR, "not-a-number");
        let err = read_tcp_port().unwrap_err();
        assert!(err.to_string().contains("Failed to parse"));
        reset_env();
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn test_ordinary_parked_assertion_rejects_unauthenticated_peer_before_body() {
        use axum::response::IntoResponse;
        use std::sync::atomic::{AtomicBool, Ordering};
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let body = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-body"))
        });
        let request = hyper::Request::post("/v1/ordinary/member_turn/stream")
            .header("x-substrate-ordinary-parked-check", "v1")
            .body(hyper::Body::wrap_stream(body))
            .unwrap();
        let response =
            handlers::ordinary_member_turn_stream(axum::extract::State(service), request)
                .await
                .unwrap_err()
                .into_response();
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn test_ordinary_release_read_rejects_unauthenticated_peer_before_body() {
        use axum::response::IntoResponse;
        use std::sync::atomic::{AtomicBool, Ordering};
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let body = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-body"))
        });
        let request = hyper::Request::post("/v1/ordinary/member_turn/stream")
            .header("x-substrate-ordinary-parked-check", "v2")
            .body(hyper::Body::wrap_stream(body))
            .unwrap();
        let response =
            handlers::ordinary_member_turn_stream(axum::extract::State(service), request)
                .await
                .unwrap_err()
                .into_response();
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));
    }

    /// Test-only process entrypoint for the actual service/slot component. It
    /// uses the caller's inherited peer-authenticated socket; the test runner
    /// itself is not the production main/capability-parking entrypoint.
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "private no-NIC authenticated component fixture only"]
    async fn test_ordinary_durable_service_component_entrypoint() {
        run_world_service().await.unwrap();
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn test_ordinary_initial_stream_refuses_missing_peer_before_body() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let stream = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-body"))
        });
        let request = hyper::Request::post("/v1/ordinary/member/execute/stream")
            .body(hyper::Body::wrap_stream(stream))
            .unwrap();
        let response =
            handlers::ordinary_initial_execute_stream(axum::extract::State(service), request).await;
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn ordinary_repl_stream_refuses_missing_peer_before_upgrade() {
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let request = hyper::Request::get("/v1/ordinary/repl/stream")
            .header(hyper::header::CONNECTION, "Upgrade")
            .header(hyper::header::UPGRADE, "websocket")
            .header(hyper::header::SEC_WEBSOCKET_VERSION, "13")
            .header(hyper::header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==")
            .body(hyper::Body::empty())
            .unwrap();
        let response = handlers::ordinary_repl_stream(axum::extract::State(service), request).await;
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn ordinary_repl_stream_is_absent_from_baseline_router() {
        use tower::ServiceExt;
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let request = hyper::Request::get("/v1/ordinary/repl/stream")
            .body(hyper::Body::empty())
            .unwrap();
        let response = build_router(service).oneshot(request).await.unwrap();
        assert_eq!(response.status(), hyper::StatusCode::NOT_FOUND);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn ordinary_repl_world_adoption_refuses_missing_peer_before_body() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let stream = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-body"))
        });
        let request = hyper::Request::post("/v1/ordinary/repl/world/adopt")
            .body(hyper::Body::wrap_stream(stream))
            .unwrap();
        let response =
            handlers::ordinary_repl_world_adopt(axum::extract::State(service), request).await;
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn ordinary_repl_workspace_sync_requires_authenticated_listener_before_body() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use tower::ServiceExt;

        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let untrusted_body = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-sync-body"))
        });
        let route = "/v1/ordinary/repl/workspace/sync";
        let request = hyper::Request::post(route)
            .body(hyper::Body::wrap_stream(untrusted_body))
            .unwrap();
        let response =
            handlers::ordinary_repl_workspace_sync(axum::extract::State(service.clone()), request)
                .await;
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));

        let request = hyper::Request::post(route)
            .body(hyper::Body::empty())
            .unwrap();
        let response = build_router(service).oneshot(request).await.unwrap();
        assert_eq!(response.status(), hyper::StatusCode::NOT_FOUND);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn ordinary_repl_member_turn_requires_inherited_peer_before_body() {
        use axum::response::IntoResponse;
        use std::sync::atomic::{AtomicBool, Ordering};

        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let body = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-member-turn"))
        });
        let route = "/v1/ordinary/repl/member_turn/stream";
        let request = hyper::Request::post(route)
            .body(hyper::Body::wrap_stream(body))
            .unwrap();
        let response = handlers::ordinary_repl_member_turn_stream(
            axum::extract::State(service.clone()),
            request,
        )
        .await
        .into_response();
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));

        let request = hyper::Request::post(route)
            .body(hyper::Body::empty())
            .unwrap();
        let response = build_router(service).oneshot(request).await.unwrap();
        assert_eq!(response.status(), hyper::StatusCode::NOT_FOUND);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn test_initial_control_refuses_missing_peer_before_body() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        let polled = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&polled);
        let stream = futures_util::stream::once(async move {
            observed.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"untrusted-control-body"))
        });
        let request = hyper::Request::post("/v1/ordinary/member/bootstrap/control")
            .body(hyper::Body::wrap_stream(stream))
            .unwrap();
        let response =
            handlers::ordinary_initial_bootstrap_control(axum::extract::State(service), request)
                .await;
        assert_eq!(response.status(), hyper::StatusCode::FORBIDDEN);
        assert!(!polled.load(Ordering::SeqCst));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn e3_routes_are_absent_from_baseline_router_before_body_read() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use tower::ServiceExt;
        let state = tempfile::tempdir().unwrap();
        let service = WorldService::new_with_member_turn_state_root_for_test(state.path()).unwrap();
        for route in [
            "/v1/e3/config-projection/prepare",
            "/v1/e3/config-projection/cancel",
            "/v1/ordinary/member/stop",
            "/v1/ordinary/member/execute/stream",
            "/v1/ordinary/repl/world/adopt",
            "/v1/ordinary/work/cancel",
            "/v1/ordinary/world/retire",
            "/v1/ordinary/member/bootstrap/control",
        ] {
            let polled = Arc::new(AtomicBool::new(false));
            let observed = Arc::clone(&polled);
            let stream = futures_util::stream::once(async move {
                observed.store(true, Ordering::SeqCst);
                Ok::<_, std::io::Error>(hyper::body::Bytes::from_static(b"synthetic-secret"))
            });
            let response = build_router(service.clone())
                .oneshot(
                    hyper::Request::post(route)
                        .body(hyper::Body::wrap_stream(stream))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), hyper::StatusCode::NOT_FOUND);
            assert!(!polled.load(Ordering::SeqCst));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires the explicit privileged E3-D acceptance environment"]
    fn privileged_service_core_and_dump_posture_is_read_back() {
        assert_eq!(
            std::env::var_os("SUBSTRATE_E3D_PRIVILEGED_TEST").as_deref(),
            Some(std::ffi::OsStr::new("1")),
            "privileged E3-D acceptance must be explicitly enabled"
        );
        assert_eq!(unsafe { libc::geteuid() }, 0);
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0);
        if pid == 0 {
            lock_e3_service_secret_memory_v1().unwrap();
            let mut limit = libc::rlimit {
                rlim_cur: libc::RLIM_INFINITY,
                rlim_max: libc::RLIM_INFINITY,
            };
            assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) }, 0);
            assert_eq!(limit.rlim_cur, 0);
            assert_eq!(limit.rlim_max, 0);
            assert_eq!(unsafe { libc::prctl(libc::PR_GET_DUMPABLE) }, 0);
            unsafe { libc::_exit(0) };
        }
        let mut status = 0;
        assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
        assert!(libc::WIFEXITED(status));
        assert_eq!(libc::WEXITSTATUS(status), 0);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn exact_replay_route_distinguishes_invalid_from_unavailable_producer() {
        let service = WorldService::new().expect("world service");
        let app = build_router(service);

        let invalid = Request::builder()
            .method("POST")
            .uri("/v1/execute/stream/replay")
            .header("content-type", "application/json")
            .body(Body::from(
                r#"{"schema_version":1,"acceptance_record_id":"wwa_fixture","stream_id":"rts_fixture","after_frame_sequence":0,"extra":true}"#,
            ))
            .expect("invalid replay request");
        let invalid_response = app
            .clone()
            .oneshot(invalid)
            .await
            .expect("invalid replay response");
        assert_eq!(
            invalid_response.status(),
            axum::http::StatusCode::BAD_REQUEST
        );

        let unavailable = Request::builder()
            .method("POST")
            .uri("/v1/execute/stream/replay")
            .header("content-type", "application/json")
            .body(Body::from(
                r#"{"schema_version":1,"acceptance_record_id":"wwa_fixture","stream_id":"rts_fixture","after_frame_sequence":0}"#,
            ))
            .expect("exact replay request");
        let unavailable_response = app
            .oneshot(unavailable)
            .await
            .expect("unavailable replay response");
        assert_eq!(
            unavailable_response.status(),
            axum::http::StatusCode::NOT_FOUND
        );
    }

    #[cfg(unix)]
    mod listener_mode {
        use super::super::{log_listener_mode, socket_activation::SocketActivation};
        use std::collections::BTreeMap;
        use std::fmt;
        use std::sync::{Arc, Mutex};
        use tracing::dispatcher::{with_default, Dispatch};
        use tracing::field::{Field, Visit};
        use tracing::span::{Attributes, Id, Record};
        use tracing::{Metadata, Subscriber};

        #[test]
        fn logs_direct_bind_mode() {
            let subscriber = RecordingSubscriber::default();
            let dispatch = Dispatch::new(subscriber.clone());
            with_default(&dispatch, || {
                log_listener_mode(None);
            });
            let events = subscriber.take_events();
            assert_eq!(events.len(), 1);
            assert_eq!(
                events[0].get("mode").map(|s| s.as_str()),
                Some("direct_bind")
            );
        }

        #[test]
        fn logs_socket_activation_mode() {
            let subscriber = RecordingSubscriber::default();
            let dispatch = Dispatch::new(subscriber.clone());
            let activation = SocketActivation {
                total_fds: 2,
                unix_listeners: Vec::new(),
                tcp_listeners: Vec::new(),
            };
            with_default(&dispatch, || {
                log_listener_mode(Some(&activation));
            });
            let events = subscriber.take_events();
            assert_eq!(events.len(), 1);
            assert_eq!(
                events[0].get("mode").map(|s| s.as_str()),
                Some("socket_activation")
            );
            assert_eq!(events[0].get("listen_fds").map(|s| s.as_str()), Some("2"));
        }

        #[derive(Clone, Default)]
        struct RecordingSubscriber {
            events: Arc<Mutex<Vec<BTreeMap<String, String>>>>,
        }

        impl RecordingSubscriber {
            fn take_events(&self) -> Vec<BTreeMap<String, String>> {
                self.events.lock().unwrap().clone()
            }
        }

        impl Subscriber for RecordingSubscriber {
            fn enabled(&self, _: &Metadata<'_>) -> bool {
                true
            }

            fn new_span(&self, _: &Attributes<'_>) -> Id {
                Id::from_u64(1)
            }

            fn record(&self, _: &Id, _: &Record<'_>) {}

            fn event(&self, event: &tracing::Event<'_>) {
                let mut visitor = FieldRecorder::default();
                event.record(&mut visitor);
                self.events.lock().unwrap().push(visitor.fields);
            }

            fn record_follows_from(&self, _: &Id, _: &Id) {}

            fn enter(&self, _: &Id) {}

            fn exit(&self, _: &Id) {}
        }

        #[derive(Default)]
        struct FieldRecorder {
            fields: BTreeMap<String, String>,
        }

        impl Visit for FieldRecorder {
            fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
                self.fields
                    .insert(field.name().to_string(), format!("{value:?}"));
            }

            fn record_str(&mut self, field: &Field, value: &str) {
                self.fields
                    .insert(field.name().to_string(), value.to_string());
            }

            fn record_u64(&mut self, field: &Field, value: u64) {
                self.fields
                    .insert(field.name().to_string(), value.to_string());
            }

            fn record_i64(&mut self, field: &Field, value: i64) {
                self.fields
                    .insert(field.name().to_string(), value.to_string());
            }
        }
    }
}
