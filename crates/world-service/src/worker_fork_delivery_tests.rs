use super::*;

fn record(scope: WorkerForkScope, item: &str, recommendation: bool) -> serde_json::Value {
    let endpoint = scope.endpoint();
    let scope = endpoint.split_once("&scope=").unwrap().1;
    let (tool, class) = if recommendation {
        ("recommend_self_fork", "fork_recommendation")
    } else {
        ("request_self_fork", "fork_request")
    };
    let intent =
        json!({"reason":"independent","goal":"private-goal","context_handoff_summary":"handoff"});
    json!({"type":"item.completed","item":{"type":"mcp_tool_call","id":item,
    "server":"substrate_worker","tool":tool,"status":"completed","arguments":intent,
    "error":null,"result":{"content":[],"structured_content":{
        "schema_version":2,"event_class":class,"intent":intent,"scope":scope,
        "invocation":uuid::Uuid::new_v4(),
    }}}})
}

#[tokio::test]
async fn worker_fork_delivery_uses_one_admitted_resume_and_only_the_private_facet() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let binary = temp.path().join("codex");
    let scope = WorkerForkScope::new(true, true);
    let request = record(scope, "item_1", false);
    let mut replay = request.clone();
    replay["item"]["id"] = json!("item_3");
    let mut failed = record(scope, "item_4", false);
    failed["item"]["status"] = json!("failed");
    let mut conflict = request.clone();
    conflict["item"]["arguments"]["goal"] = json!("changed");
    conflict["item"]["result"]["structured_content"]["intent"]["goal"] = json!("changed");
    let records = [
        record(scope, "item_2", false),
        request,
        replay,
        failed,
        record(scope, "item_5", true),
        conflict,
    ];
    let body = records
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        &binary,
        format!(
            r#"#!/bin/sh
case " $* " in *" resume "*) ;; *) exit 33;; esac
cat >/dev/null
cat <<'JSONL'
{{"type":"thread.started","thread_id":"thread-test"}}
{{"type":"turn.started"}}
{body}
{{"type":"turn.completed","usage":{{"input_tokens":1,"cached_input_tokens":0,"output_tokens":1}}}}
JSONL
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let bridge =
        PromptFulfillmentBridge::for_member_backend(&MemberRuntimeBackendKindV1::Codex, binary)
            .unwrap()
            .observe_worker_mcp();
    let mut control = bridge
        .run_control(AgentWrapperRunRequest {
            working_dir: Some(temp.path().to_path_buf()),
            prompt: "offline".into(),
            timeout: Some(std::time::Duration::from_secs(8)),
            extensions: BTreeMap::from([(
                SESSION_RESUME_EXTENSION_V1.into(),
                json!({"selector":"id","id":"thread-test"}),
            )]),
            ..Default::default()
        })
        .await
        .unwrap();
    let mut context =
        sample_member_stream_context(Some("wwm_018f0f3a-9b2c-7def-8abc-0123456789ac"));
    context.authenticated_thread_id = Some("thread-test".into());
    let binding = sample_world_binding();
    let mut turn = sample_e2_submit_turn_request();
    turn.acceptance_context = context.acceptance_context.clone();
    turn.policy_snapshot_carrier
        .as_mut()
        .unwrap()
        .subject
        .message_id = context
        .acceptance_context
        .as_ref()
        .unwrap()
        .message_id
        .clone();
    let root = tempfile::tempdir().unwrap();
    let registry = MemberTurnJoinRegistry::open(root.path()).unwrap();
    let reservation = registry.reserve(&turn).unwrap();
    let mut leader = registry.try_become_leader(&reservation).unwrap().unwrap();
    leader.mark_call_entered().unwrap();
    let span = reservation.span_id();
    let mut producer =
        RuntimeEventStreamProducer::with_stream_id(reservation.stream_id().to_owned()).unwrap();
    let start = producer.start(span.to_owned()).unwrap();
    leader.publish_frame(&start).unwrap();
    let mut published = vec![start.canonical_ndjson_bytes().unwrap()];
    let mut seen = WorkerForkDelivery::new(Some(scope));
    let mut classes = Vec::new();
    let mut duplicates = 0;
    let mut conflicts = 0;
    while let Some(delivery) = control.handle.events.next().await {
        let event = delivery.event;
        assert!(!format!("{event:?}").contains("private-goal"));
        let call = delivery.mcp.as_deref();
        if call.is_some() {
            let mut wrong = WorkerForkDelivery::new(Some(WorkerForkScope::new(true, true)));
            assert!(wrong.prepare(&context, &event, call).is_err());
            let mut wrong_context =
                sample_member_stream_context(Some("wwm_018f0f3a-9b2c-7def-8abc-0123456789ac"));
            wrong_context.authenticated_thread_id = Some("different".into());
            assert!(seen.prepare(&wrong_context, &event, call).is_err());
        }
        let intent = match seen.prepare(&context, &event, call) {
            Err(err) => {
                assert!(err.to_string().contains("conflicting"));
                leader
                    .mark_launch_indeterminate("invalid_worker_completion")
                    .unwrap();
                conflicts += 1;
                continue;
            }
            Ok(None) => {
                duplicates += 1;
                continue;
            }
            Ok(Some(intent)) => intent,
        };
        let frame = frame_from_wrapper_event(
            &context,
            &binding,
            span,
            event,
            intent,
            &mut false,
            MemberStreamMode::SubmittedTurn,
            "codex_world",
            &mut producer,
        )
        .unwrap();
        let Some(frame) = frame else { continue };
        leader.publish_frame(&frame).unwrap();
        published.push(frame.canonical_ndjson_bytes().unwrap());
        let ExecuteStreamFrame::Event { event, .. } = frame else {
            continue;
        };
        assert!(!event.data.to_string().contains("private-goal"));
        let worker = event.worker_event.unwrap();
        if matches!(
            worker.event_class,
            WorldWorkerEventClassV1::ForkRequest | WorldWorkerEventClassV1::ForkRecommendation
        ) {
            assert_eq!(worker.payload["fork_intent"]["goal"], "private-goal");
            assert_eq!(
                worker.attention_required,
                worker.event_class == WorldWorkerEventClassV1::ForkRequest
            );
            assert_eq!(worker.thread_id, "thread-test");
            assert_eq!(worker.source_participant_id, context.participant_id);
            assert_eq!(worker.world_generation, binding.world_generation);
            classes.push(worker.event_class);
        }
    }
    assert!(control.handle.completion.await.unwrap().status.success());
    control.terminal.wait().await.require_checked().unwrap();
    assert_eq!((duplicates, conflicts), (1, 1));
    drop((leader, reservation, registry));
    // A lost subscriber can replay the exact checked prefix after restart.
    // The conflicting completion closes it without a second launch.
    let reopened = MemberTurnJoinRegistry::open(root.path()).unwrap();
    let retry = reopened.reserve(&turn).unwrap();
    let mut replay = reopened.subscribe(&retry, 0).unwrap();
    for bytes in published {
        assert_eq!(
            replay
                .next()
                .await
                .unwrap()
                .canonical_ndjson_bytes()
                .unwrap(),
            bytes
        );
    }
    assert!(matches!(
        replay.next().await,
        Some(ExecuteStreamFrame::Error { .. })
    ));
    assert!(replay.next().await.is_none());
    assert_eq!(
        classes,
        [
            WorldWorkerEventClassV1::ForkRequest,
            WorldWorkerEventClassV1::ForkRequest,
            WorldWorkerEventClassV1::ForkRecommendation
        ]
    );
}

#[test]
fn worker_fork_delivery_rejects_generic_intent_labels() {
    for class in ["fork_request", "fork_recommendation"] {
        let event = AgentWrapperEvent {
            agent_kind: agent_api::AgentWrapperKind::new("codex").unwrap(),
            kind: AgentWrapperEventKind::ToolResult,
            channel: Some("tool".into()),
            text: None,
            message: None,
            data: Some(json!({"event_class":class,"payload":{"fork_intent":{}}})),
        };
        assert!(normalized_world_worker_event_class_v1(&event).is_err());
    }
}
