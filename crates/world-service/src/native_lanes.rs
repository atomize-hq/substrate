//! Dedicated ordinary native-Lane topology. Never merged with generic/E3 routes.
//! One traced producer per OS process; unrelated subprocess managers are absent.
use crate::e3_child_security::E3PrivilegedChildExclusionV1;
use anyhow::{Context, Result};
use axum::{
    extract::{DefaultBodyLimit, State},
    routing::{get, post},
    Extension, Json, Router,
};
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::PathBuf,
    sync::Arc,
};
use substrate_shell::{
    NativeLaneWorldCoordinatorV1, NativeLaneWorldPreparationV1, WorkspaceNativePeerV1,
};
use tokio::{net::UnixListener, sync::Semaphore};
use transport_api_types::{
    NativeLaneWorldEnvelopeV1 as Envelope, NativeLaneWorldOperationV1 as Operation,
    NativeLaneWorldResponseV1 as Response, WorkspaceLanesRefusalV1,
};

pub(crate) const SOCKET_ENV: &str = "SUBSTRATE_NATIVE_LANE_SERVICE_SOCKET";
#[derive(Clone)]
struct NativeService {
    gate: Arc<Semaphore>,
    exclusion: Arc<E3PrivilegedChildExclusionV1>,
}
async fn operate(
    State(service): State<NativeService>,
    Extension(peer): Extension<WorkspaceNativePeerV1>,
    Json(envelope): Json<Envelope>,
) -> Json<Response> {
    let producer = matches!(envelope.request.operation, Operation::Inspect { .. });
    let gate = if producer {
        match service.gate.clone().try_acquire_owned() {
            Ok(guard) => Some(guard),
            Err(_) => return Json(Response::Busy),
        }
    } else {
        None
    };
    let non_e3 = if producer {
        match service.exclusion.acquire_non_e3_child() {
            Ok(lease) => Some(lease),
            Err(_) => {
                return Json(Response::Refused {
                    reason: WorkspaceLanesRefusalV1::Unavailable,
                })
            }
        }
    } else {
        None
    };
    let failed = envelope
        .request
        .operation
        .changes_owner()
        .then(|| Response::Uncertain {
            operation_key: envelope
                .request
                .operation
                .operation_key()
                .unwrap_or_default()
                .into(),
            world: None,
        });
    // The blocking closure owns all producer guards even after a client disconnects.
    let response = tokio::task::spawn_blocking(move || {
        let _gate = gate;
        let _non_e3 = non_e3;
        let coordinator = match NativeLaneWorldCoordinatorV1::for_peer(&peer, envelope) {
            Ok(value) => value,
            Err(reason) => return Response::Refused { reason },
        };
        match coordinator.prepare() {
            NativeLaneWorldPreparationV1::Response(value) => *value,
            NativeLaneWorldPreparationV1::Probe(permit) => permit.run(),
        }
    })
    .await
    .unwrap_or_else(|_| {
        failed.unwrap_or(Response::Refused {
            reason: WorkspaceLanesRefusalV1::Unavailable,
        })
    });
    Json(response)
}
/// No default socket, inherited listener, generic cache, startup GC or protected route.
pub(crate) async fn run(socket: PathBuf) -> Result<()> {
    anyhow::ensure!(socket.is_absolute(), "native Lane socket must be absolute");
    anyhow::ensure!(
        std::env::var_os("LISTEN_FDS").is_none(),
        "native Lane mode requires its own listener"
    );
    let parent = socket
        .parent()
        .context("native Lane socket parent missing")?;
    anyhow::ensure!(
        parent.canonicalize()? == parent,
        "native Lane socket parent must be canonical"
    );
    let directory = std::fs::File::open(parent)?;
    let metadata = directory.metadata()?;
    anyhow::ensure!(
        metadata.is_dir()
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o022 == 0,
        "unsafe native Lane socket parent"
    );
    match std::fs::symlink_metadata(&socket) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => anyhow::bail!("native Lane socket already exists; explicit owner cleanup required"),
    }
    let exclusion = E3PrivilegedChildExclusionV1::new_recovering()?;
    exclusion.finish_recovery()?;
    let listener = UnixListener::bind(&socket)?;
    let group = unsafe { libc::getgrnam(c"substrate".as_ptr()) };
    anyhow::ensure!(!group.is_null(), "substrate socket group unavailable");
    let gid = unsafe { (*group).gr_gid };
    let name = std::ffi::CString::new(socket.as_os_str().as_encoded_bytes())?;
    anyhow::ensure!(
        unsafe { libc::chown(name.as_ptr(), u32::MAX, gid) } == 0,
        "native Lane socket group unavailable"
    );
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o660))?;
    let now = std::fs::metadata(parent)?;
    anyhow::ensure!(
        (now.dev(), now.ino()) == (metadata.dev(), metadata.ino()),
        "native Lane socket parent changed"
    );
    directory.sync_all()?;
    let app = Router::new()
        .route("/v1/health", get(|| async { "native-lanes-v1" }))
        .route("/v1/workspace/lane-worlds", post(operate))
        .layer(DefaultBodyLimit::max(32768))
        .with_state(NativeService {
            gate: Arc::new(Semaphore::new(1)),
            exclusion,
        });
    tracing::info!(
        component = "world-service",
        event = "native_lane_listener_ready",
        "Native Lane listener ready"
    );
    loop {
        let (stream, _) = listener.accept().await?;
        // Capture SO_PEERCRED before creating a parser or reading a request body.
        let Ok(peer) = WorkspaceNativePeerV1::capture_linux_uds_v1(&stream) else {
            continue;
        };
        let connection = app.clone().layer(Extension(peer));
        tokio::spawn(async move {
            let _ = hyper::server::conn::Http::new()
                .http1_only(true)
                .serve_connection(stream, connection)
                .await;
        });
    }
}
