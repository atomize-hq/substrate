#![cfg(feature = "codex")]

use codex::{ExecStreamError, JsonlThreadEventParser, ThreadEvent};

const THREAD: &str = r#"{"type":"thread.started","thread_id":"session"}"#;
const STREAM: &str = include_str!("fixtures/codex_0156_fallback.jsonl");
const START: &str = r#"{"type":"turn.started"}"#;

#[test]
fn test_codex_startup_warning_is_not_a_turn() {
    let warning = STREAM.lines().nth(1).unwrap();
    for opener in [THREAD.to_owned(), THREAD.replace("started", "resumed")] {
        let mut parser = JsonlThreadEventParser::new();
        parser.parse_line(&opener).unwrap();
        let notice = parser.parse_line(warning).unwrap().unwrap();
        assert!(notice.thread_id().is_none());
        assert_eq!(
            serde_json::to_value(notice).unwrap(),
            serde_json::json!({"type":"model_metadata_fallback"})
        );
        assert!(parser.parse_line(warning).is_err());
        assert!(parser.parse_line(r#"{"type":"turn.completed"}"#).is_err());
        let Some(ThreadEvent::TurnStarted(start)) = parser.parse_line(START).unwrap() else {
            panic!()
        };
        assert_eq!(start.turn_id, "synthetic-turn-1");
        assert_eq!(start.thread_id, "session");
        assert!(matches!(
            parser.parse_line(r#"{"type":"turn.completed"}"#),
            Ok(Some(ThreadEvent::TurnCompleted(_)))
        ));
        assert!(parser.parse_line(warning).is_err());
    }
}

#[test]
fn test_codex_startup_rejects_unrelated_and_malformed_events() {
    let warning = STREAM.lines().nth(1).unwrap();
    let mut parser = JsonlThreadEventParser::new();
    assert!(parser.parse_line(warning).is_err());
    for line in [
        warning.replace("item.completed", "item.failed"),
        warning.replace("item_0", "item_1"),
        warning.replace(r#""id":"item_0""#, r#""id":"PRIVATE","id":"item_0""#),
        warning.replace("gpt-6.1-terra", ""),
        warning.replace("error", "agent_message"),
        warning.replace("issues.", "issues. PRIVATE"),
        warning.replace("gpt-6.1-terra", "PRIVATE\u{001b}"),
        warning.replace("\"item\":", "\"turn_id\":null,\"item\":"),
        warning.replace("\"id\":", "\"code\":\"fatal\",\"id\":"),
        r#"{"type":"model_metadata_fallback"}"#.into(),
        r#"{"type":"item.PRIVATE"}"#.into(),
        r#"{"type":"PRIVATE"}"#.into(),
    ] {
        parser.reset();
        parser.parse_line(THREAD).unwrap();
        let err = parser.parse_line(&line).unwrap_err();
        assert!(matches!(
            err,
            ExecStreamError::Parse { .. } | ExecStreamError::Normalize { .. }
        ));
        assert!(!err.to_string().contains("PRIVATE"));
        assert!(parser.parse_line(warning).is_err());
    }
    parser.reset();
    parser.parse_line(THREAD).unwrap();
    assert!(matches!(
        parser.parse_line(r#"{"type":"error","message":"transport failed"}"#),
        Ok(Some(ThreadEvent::Error(_)))
    ));
    assert!(parser.parse_line(warning).is_err());
    parser.parse_line(START).unwrap();
    assert!(matches!(
        parser.parse_line(warning),
        Err(ExecStreamError::Parse { .. })
    ));
    assert!(matches!(
        parser.parse_line(r#"{"type":"turn.failed","error":{"message":"failed"}}"#),
        Ok(Some(ThreadEvent::TurnFailed(_)))
    ));
}

#[cfg(unix)]
#[tokio::test]
async fn test_world_codex_startup_notice_survives_start_and_resume() {
    use agent_api::backends::codex::{CodexBackend, CodexBackendConfig};
    use agent_api::{AgentWrapperBackend, AgentWrapperEventKind as Kind, AgentWrapperRunRequest};
    use futures_util::StreamExt;
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

    let home = tempfile::tempdir().unwrap();
    let binary = home.path().join("fixture");
    fs::write(
        &binary,
        format!("#!/bin/sh\ncat >/dev/null\ncat <<'JSONL'\n{STREAM}JSONL\n"),
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let backend = CodexBackend::new(CodexBackendConfig {
        binary: Some(binary),
        codex_home: Some(home.path().join("codex")),
        ..Default::default()
    });
    for resume in [false, true] {
        let mut request = AgentWrapperRunRequest {
            prompt: "offline fixture".into(),
            working_dir: Some(home.path().to_owned()),
            timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        };
        if resume {
            request.extensions.insert(
                "agent_api.session.resume.v1".into(),
                serde_json::json!({"selector":"id","id":"thread-test"}),
            );
        }
        let run = backend.run(request).await.unwrap();
        let events: Vec<_> = run.events.collect().await;
        assert!(run.completion.await.unwrap().status.success());
        assert!(!events.iter().any(|e| e.kind == Kind::Error), "{events:?}");
        let notices: Vec<_> = events
            .iter()
            .filter(|e| e.message.as_deref() == Some(ThreadEvent::MODEL_METADATA_FALLBACK_NOTICE))
            .collect();
        assert_eq!(notices.len(), 1, "{events:?}");
        assert_eq!(notices[0].kind, Kind::Status);
        assert!(notices[0].data.is_none() && notices[0].text.is_none());
        assert_eq!(
            events
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>(),
            ["READY"]
        );
    }
}
