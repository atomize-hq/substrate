use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::AtomicUsize;

#[tokio::test]
async fn test_actual_preflight_uses_admission_and_denial_prevents_fallback_spawns() {
    let temp = tempfile::tempdir().unwrap();
    let binary = temp.path().join("preflight-executable");
    let marker = temp.path().join("spawned");
    std::fs::write(
        &binary,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let checked = calls.clone();
    let custody = ExecProcessCustody::with_spawn_admission(move || {
        checked.fetch_add(1, Ordering::SeqCst);
        async { Err(io::Error::new(io::ErrorKind::PermissionDenied, "revoked")) }
    });
    let client = crate::CodexClient::builder()
        .binary(&binary)
        .working_dir(temp.path())
        .build();
    let mut env = std::collections::BTreeMap::new();
    env.insert("SYNTHETIC_ADMISSION_TEST".into(), "1".into());
    // Nonempty overrides force the actual uncached preflight path.
    let _ = client
        .probe_capabilities_with_env_overrides_custody(&env, &custody)
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(!marker.exists());
    assert!(custody.ensure_open().is_err());
    custody.settle().await.unwrap();
}

#[tokio::test]
async fn test_denial_seals_all_clones_before_actual_spawn() {
    let temp = tempfile::tempdir().unwrap();
    let marker = temp.path().join("spawned");
    let custody = ExecProcessCustody::with_spawn_admission(|| async {
        Err(io::Error::other("private credential canary"))
    });
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg("touch \"$1\"").arg("sh").arg(&marker);
    let error = custody
        .spawn_admitted(&mut command, Path::new("/bin/sh"))
        .await
        .err()
        .unwrap();
    assert!(!error.to_string().contains("private credential canary"));
    assert!(!marker.exists());
    assert!(custody.clone().ensure_open().is_err());
    custody.settle().await.unwrap();
}

#[tokio::test]
async fn test_cancellation_during_admission_prevents_spawn_after_ack() {
    let custody = ExecProcessCustody::new();
    let (entered, observed) = oneshot::channel();
    let entered = Arc::new(Mutex::new(Some(entered)));
    custody
        .install_spawn_admission(move || {
            let entered = entered.clone();
            async move {
                if let Some(entered) = entered.lock().unwrap().take() {
                    let _ = entered.send(());
                }
                std::future::pending::<io::Result<()>>().await
            }
        })
        .unwrap();
    let spawning = custody.clone();
    let temp = tempfile::tempdir().unwrap();
    let marker = temp.path().join("spawned");
    let path = marker.clone();
    let task = tokio::spawn(async move {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("touch \"$1\"").arg("sh").arg(path);
        spawning
            .spawn_admitted(&mut command, Path::new("/bin/sh"))
            .await
            .err()
            .unwrap()
    });
    observed.await.unwrap();
    custody.request_termination();
    custody.settle().await.unwrap();
    assert!(task.await.is_ok());
    assert!(!marker.exists());
}

#[tokio::test]
async fn test_executable_busy_retry_requires_new_admission() {
    let temp = tempfile::tempdir().unwrap();
    let binary = temp.path().join("busy-executable");
    let marker = temp.path().join("spawned");
    std::fs::write(
        &binary,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    // Linux refuses exec while this real executable has a writer, with ETXTBSY.
    let _writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&binary)
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let custody = ExecProcessCustody::with_spawn_admission(move || {
        let attempt = count.fetch_add(1, Ordering::SeqCst);
        async move {
            if attempt == 0 {
                Ok(())
            } else {
                Err(io::Error::other("revoked"))
            }
        }
    });
    let mut command = Command::new(&binary);
    assert!(custody.spawn_admitted(&mut command, &binary).await.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(!marker.exists());
    assert!(custody.ensure_open().is_err());
    custody.settle().await.unwrap();
}
