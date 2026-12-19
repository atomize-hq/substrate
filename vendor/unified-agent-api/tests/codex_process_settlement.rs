#![cfg(all(unix, feature = "codex"))]
use futures_util::StreamExt;
use std::{
    collections::BTreeMap,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
fn fixture(dir: &Path) -> PathBuf {
    let path = dir.join("fake-custody-codex");
    std::fs::write(
        &path,
        "#!/bin/sh\nprintf '%s' \"$*\" > \"$READY\"\nexec /bin/sleep 30\n",
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}
async fn admitted(path: &Path) {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if std::fs::metadata(path)
                .map(|m| m.len() != 0)
                .unwrap_or(false)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("real fixture child admission");
}
#[tokio::test]
async fn test_universal_process_settlement_preserves_cancelled_and_actual_wait() {
    use agent_api::{
        backends::codex::{CodexBackend, CodexBackendConfig},
        AgentWrapperError, AgentWrapperGateway, AgentWrapperKind, AgentWrapperRunRequest,
    };
    use std::{os::unix::process::ExitStatusExt, sync::Arc};
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("universal-actual-pid");
    let binary = dir.path().join("physical-universal-wait");
    std::fs::write(
        &binary,
        r#"#!/bin/sh
printf '%s' "$$" > "$READY"
exec /bin/sleep 30
"#,
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let backend = Arc::new(CodexBackend::new(CodexBackendConfig {
        binary: Some(binary),
        codex_home: Some(dir.path().to_path_buf()),
        default_working_dir: Some(dir.path().to_path_buf()),
        env: BTreeMap::from([("READY".into(), marker.display().to_string())]),
        ..Default::default()
    }));
    let mut gateway = AgentWrapperGateway::new();
    gateway.register(backend).unwrap();
    let kind = AgentWrapperKind::new("codex").unwrap();
    let control = gateway
        .run_control(
            &kind,
            AgentWrapperRunRequest {
                prompt: "owned synthetic process wait fixture".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut process_observation = control
        .cancel
        .process_settlement()
        .expect("real Codex custody must support actual wait observation");
    // Merely polling the observation must not seal or interrupt native startup.
    assert!(
        tokio::time::timeout(Duration::from_millis(20), &mut process_observation)
            .await
            .is_err()
    );
    admitted(&marker).await;
    let actual_pid = std::fs::read_to_string(&marker)
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let unit_ack = control.cancel.settlement().unwrap();
    control.cancel.cancel();
    // Checked native custody is independent of consumer stream finality. Keep
    // both observations and drain the universal stream before gated completion.
    tokio::time::timeout(Duration::from_secs(3), unit_ack)
        .await
        .unwrap()
        .unwrap();
    let actual = tokio::time::timeout(Duration::from_secs(3), process_observation)
        .await
        .unwrap();
    let mut events = control.handle.events;
    tokio::time::timeout(Duration::from_secs(3), async {
        while events.next().await.is_some() {}
    })
    .await
    .unwrap();
    let raw = tokio::time::timeout(Duration::from_secs(3), control.handle.completion)
        .await
        .unwrap();
    assert!(
        matches!(raw, Err(AgentWrapperError::Backend { message }) if message == "cancelled"),
        "physical observation cannot replace normative raw cancellation"
    );
    assert!(actual.acknowledged);
    assert_eq!(actual.closed_before_any_spawn, Some(false));
    let observations = actual
        .observations
        .expect("supported actual wait snapshot absent");
    assert_eq!(observations.len(), 1);
    assert_eq!(observations[0].process_id, Some(actual_pid));
    assert_eq!(observations[0].status.unwrap().signal(), Some(9));
    assert!(observations[0].recovery_status.is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn test_universal_cancel_before_startup_has_positive_admission_closeout() {
    use agent_api::{
        backends::codex::{CodexBackend, CodexBackendConfig},
        AgentWrapperError, AgentWrapperGateway, AgentWrapperKind, AgentWrapperRunRequest,
    };
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("must-not-run");
    let backend = Arc::new(CodexBackend::new(CodexBackendConfig {
        binary: Some(fixture(dir.path())),
        codex_home: Some(dir.path().to_path_buf()),
        default_working_dir: Some(dir.path().to_path_buf()),
        env: BTreeMap::from([("READY".into(), marker.display().to_string())]),
        ..Default::default()
    }));
    let mut gateway = AgentWrapperGateway::new();
    gateway.register(backend).unwrap();
    let control = gateway
        .run_control(
            &AgentWrapperKind::new("codex").unwrap(),
            AgentWrapperRunRequest {
                prompt: "cancel before startup is polled".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    // This current-thread executor has not polled the spawned startup driver.
    let process = control.cancel.process_settlement().unwrap();
    let unit_ack = control.cancel.settlement().unwrap();
    control.cancel.cancel();
    tokio::time::timeout(Duration::from_secs(3), unit_ack)
        .await
        .unwrap()
        .unwrap();
    let observed = tokio::time::timeout(Duration::from_secs(3), process)
        .await
        .unwrap();
    assert!(observed.acknowledged);
    assert_eq!(observed.closed_before_any_spawn, Some(true));
    assert_eq!(observed.observations, Some(Vec::new()));
    let mut events = control.handle.events;
    tokio::time::timeout(Duration::from_secs(3), async {
        while events.next().await.is_some() {}
    })
    .await
    .unwrap();
    assert!(
        matches!(control.handle.completion.await, Err(AgentWrapperError::Backend { message }) if message == "cancelled")
    );
    assert!(!marker.exists());
}

#[tokio::test]
async fn managed_start_and_resume_observe_the_app_server_not_an_empty_exec_attempt() {
    use agent_api::{
        backends::codex::{CodexBackend, CodexBackendConfig},
        AgentWrapperBackend, AgentWrapperRunRequest,
    };
    let backend = CodexBackend::new(CodexBackendConfig {
        binary: Some(env!("CARGO_BIN_EXE_fake_codex_native_bridge").into()),
        ..Default::default()
    });
    for resume in [false, true] {
        let mut request = AgentWrapperRunRequest {
            prompt: "hello".into(),
            timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        };
        request
            .extensions
            .insert("agent_api.exec.non_interactive".into(), false.into());
        request.extensions.insert(
            "backend.codex.exec.approval_policy".into(),
            "on-request".into(),
        );
        if resume {
            request.extensions.insert(
                "agent_api.session.resume.v1".into(),
                serde_json::json!({"selector":"id","id":"source"}),
            );
        }
        let run = backend.run_control(request).await.unwrap();
        let settlement = run.cancel.process_settlement().unwrap();
        let events = tokio::spawn(run.handle.events.collect::<Vec<_>>());
        let completion = run.handle.completion.await.unwrap();
        assert!(completion.status.success());
        assert_eq!(
            events
                .await
                .unwrap()
                .iter()
                .filter(|event| event.text.as_deref() == Some("native final"))
                .count(),
            1
        );
        let observed = settlement.await;
        assert!(observed.acknowledged);
        assert_eq!(observed.closed_before_any_spawn, Some(false));
        let waits = observed.observations.unwrap();
        assert_eq!(waits.len(), 1);
        assert!(waits[0].process_id.is_some());
        assert_eq!(waits[0].status, Some(completion.status));
        assert!(waits[0].recovery_status.is_none());
    }
}
