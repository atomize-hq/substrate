//! Stop at the claim boundary. No helper or successor may be issued here.
use super::*;
use OrchestrationObligationKind::{ApprovalRequired, Blocked, FollowUpRequired};

const ALLOW_BLOCKED: &str = "
workflow:
  router:
    enabled: true
agents:
  world_dispatch:
    obligations:
      blocked_allowed: true
";
const SESSION: &str = "sess_claim";
const OWNER: &str = "router::one";

fn context(store: &AgentRuntimeStateStore) -> PostHsaAutoAttachAuthorityContextV1 {
    resolve_post_hsa_auto_attach_authority_context(store, SESSION)
        .unwrap()
        .unwrap()
}

fn seed(store: &AgentRuntimeStateStore) -> PostHsaAutoAttachAuthorityContextV1 {
    seed_post_hsa_auto_attach_ledger(
        store,
        SESSION,
        &[
            ("approval", ApprovalRequired),
            ("blocker", Blocked),
            ("question", FollowUpRequired),
        ],
    );
    let world = auto_attach_world_binding();
    for id in ["approval", "blocker", "question"] {
        let path = store.canonical_obligation_ledger_obligation_path(
            SESSION,
            &format!("acceptance-{SESSION}"),
            id,
        );
        let mut row: OrchestrationObligationRecord =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        row.world_id = Some(world.world_id.clone());
        row.world_generation = Some(world.world_generation);
        if id == "blocker" {
            row.review_state = OrchestrationObligationReviewState::Acknowledged;
        }
        fs::write(path, serde_json::to_vec_pretty(&row).unwrap()).unwrap();
    }
    seed_settled_auto_attach_authority(store, SESSION, Some(world));
    let ctx = context(store);
    write_workspace_policy(Path::new(&ctx.workspace_root), ALLOW_BLOCKED);
    ctx
}

fn assert_refused(
    change: impl FnOnce(
        &mut OrchestrationObligationRecord,
        &mut PostHsaAutoAttachAuthorityContextV1,
        &mut Policy,
    ),
) {
    with_store(|store| {
        let mut ctx = seed(store);
        let mut policy = router_auto_attach_policy(Blocked);
        let path = store.canonical_obligation_ledger_obligation_path(
            SESSION,
            &format!("acceptance-{SESSION}"),
            "blocker",
        );
        let mut row = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        change(&mut row, &mut ctx, &mut policy);
        fs::write(path, serde_json::to_vec_pretty(&row).unwrap()).unwrap();
        let before = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        let result = claim_post_hsa_session_auto_attach(store, SESSION, OWNER, Some(&policy), &ctx);
        let after = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        assert_eq!(
            after
                .obligations
                .iter()
                .map(|row| row.attach_attempt_count)
                .sum::<u64>(),
            0,
            "{result:?}"
        );
        assert_eq!(before, after);
        assert!(matches!(
            result,
            Ok(SessionAutoAttachClaim::NoCandidate { .. }) | Err(_)
        ));
    });
}

#[test]
#[serial_test::serial]
fn test_disabled_router_cannot_claim() {
    assert_refused(|_, _, policy| *policy = Policy::default());
}

#[test]
#[serial_test::serial]
fn test_denied_kinds_cannot_claim() {
    assert_refused(|_, _, policy| policy.agents_world_dispatch_obligations_blocked_allowed = false);
}

#[test]
#[serial_test::serial]
fn test_revocation_after_selection_blocks_claim() {
    assert_refused(|_, ctx, _| {
        write_workspace_policy(
            Path::new(&ctx.workspace_root),
            "workflow: {router: {enabled: false}}",
        )
    });
}

#[test]
#[serial_test::serial]
fn test_foreign_target_cannot_claim() {
    assert_refused(|row, _, _| row.target_host_id = Some(guaranteed_foreign_target_host_id()));
}

#[test]
#[serial_test::serial]
fn test_world_mismatch_cannot_claim() {
    assert_refused(|row, _, _| row.world_generation = Some(18));
    assert_refused(|row, _, _| row.world_id = Some("another-world".into()));
    assert_refused(|row, _, _| {
        row.world_id = None;
        row.world_generation = None;
    });
}

#[test]
#[serial_test::serial]
fn test_posture_and_participant_guard_claims() {
    for posture in [
        HostSessionPostureV1::ActiveAttached,
        HostSessionPostureV1::Terminal,
    ] {
        assert_refused(|_, ctx, _| ctx.posture = posture);
    }
    assert_refused(|_, ctx, _| ctx.active_participant_id = "another-participant".into());
}

#[test]
#[serial_test::serial]
fn test_unreadable_policy_cannot_use_fallback_to_claim() {
    with_store(|store| {
        let ctx = seed(store);
        write_workspace_policy(Path::new(&ctx.workspace_root), "workflow: [");
        let before = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        let result = execute_router_auto_attach_for_session(
            store,
            SESSION,
            OWNER,
            &router_auto_attach_policy(Blocked),
            true,
            false,
        )
        .unwrap()
        .execution;
        assert!(result
            .completion_reason()
            .contains("failed to resolve router auto-attach policy"));
        let after = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        assert!(
            after
                .obligations
                .iter()
                .all(|r| r.attach_attempt_count == 0),
            "{result:?}"
        );
        assert_eq!(before, after);
    });
}

#[test]
#[serial_test::serial]
fn test_competing_claims_converge_and_reopen_without_another_attempt() {
    with_store(|store| {
        let ctx = seed(store);
        let before = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        let gate = std::sync::Barrier::new(2);
        let results = std::thread::scope(|scope| {
            let workers = [OWNER, "router::two"].map(|owner| {
                let gate = &gate;
                scope.spawn(move || {
                    gate.wait();
                    let reader = AgentRuntimeStateStore::new().unwrap();
                    let ctx = context(&reader);
                    (
                        owner,
                        claim_post_hsa_session_auto_attach(
                            &reader,
                            SESSION,
                            owner,
                            Some(&router_auto_attach_policy(Blocked)),
                            &ctx,
                        ),
                    )
                })
            });
            workers.map(|worker| worker.join().unwrap())
        });
        let winners: Vec<_> = results
            .iter()
            .filter(|(_, result)| {
                matches!(result, Ok(SessionAutoAttachClaim::Claimed { obligation_id, .. }) if obligation_id == "blocker")
            })
            .collect();
        assert_eq!(winners.len(), 1, "{results:?}");
        let owner = winners[0].0;
        let reopened = AgentRuntimeStateStore::new().unwrap();
        let ctx = context(&reopened);
        let claimed =
            capture_post_hsa_auto_attach_ledger_snapshot(&reopened, &ctx.observation).unwrap();
        for row in &claimed.obligations {
            if row.obligation_id == "blocker" {
                assert_eq!(row.attach_claim_owner.as_deref(), Some(owner));
                assert_eq!(row.attach_attempt_count, 1);
                assert_eq!(
                    row.review_state,
                    OrchestrationObligationReviewState::Acknowledged
                );
                assert!(row.attention_required);
            } else {
                assert!(before.obligations.contains(row));
            }
        }
        for other in [OWNER, "router::two"] {
            let retry = claim_post_hsa_session_auto_attach(
                &reopened,
                SESSION,
                other,
                Some(&router_auto_attach_policy(Blocked)),
                &ctx,
            );
            if other == owner {
                assert!(
                    matches!(retry, Ok(SessionAutoAttachClaim::AlreadyClaimed { obligation_id }) if obligation_id == "blocker")
                );
            } else {
                assert!(retry.is_err());
            }
        }
        assert_eq!(
            claimed,
            capture_post_hsa_auto_attach_ledger_snapshot(&reopened, &ctx.observation).unwrap()
        );
        assert!(auto_attach_authority(&reopened)
            .unwrap()
            .read_a12b_root()
            .unwrap()
            .successor_transition_intent_map
            .is_empty());
    });
}

#[test]
fn test_permutations_break_claim_ties_by_time_then_id() {
    let policy = router_auto_attach_policy(Blocked);
    let first = eligible_obligation(SESSION, "a", Blocked);
    let mut tied = eligible_obligation(SESSION, "b", Blocked);
    tied.created_at = first.created_at;
    let mut later = eligible_obligation(SESSION, "0", Blocked);
    later.created_at = first.created_at + chrono::Duration::seconds(1);
    let mut rows = [later, tied, first];
    for _ in 0..3 {
        for _ in 0..2 {
            let selected = select_policy_eligible_attach_candidate(&rows, &policy).unwrap();
            assert_eq!(selected.obligation_id, "a");
            rows.swap(0, 1);
        }
        rows.rotate_left(1);
    }
}

#[test]
#[serial_test::serial]
fn test_other_session_cannot_borrow_claim_authority() {
    with_store(|store| {
        let ctx = seed(store);
        let before = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        assert!(claim_post_hsa_session_auto_attach(
            store,
            "sess_other",
            OWNER,
            Some(&router_auto_attach_policy(Blocked)),
            &ctx,
        )
        .is_err());
        assert_eq!(
            before,
            capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap()
        );
    });
}

#[test]
#[serial_test::serial]
fn test_legacy_denial_does_not_settle_an_intervening_claim() {
    with_store(|store| {
        let (session, participant) = detached_orchestrator(SESSION, "ash_claim");
        store.persist_orchestration_session(&session).unwrap();
        store.persist_participant(&participant).unwrap();
        let candidate = eligible_obligation(SESSION, "blocker", Blocked);
        store.persist_obligation(&candidate).unwrap();
        let preview =
            preview_router_auto_attach_claim_candidate(store, SESSION, &Policy::default())
                .unwrap()
                .unwrap();
        assert!(matches!(
            store
                .claim_session_auto_attach(SESSION, "manual::reattach")
                .unwrap(),
            SessionAutoAttachClaim::Claimed { .. }
        ));
        let before = store.list_obligations(SESSION).unwrap();
        let _ = refuse_legacy_auto_attach(store, &preview.0, &preview.1, false, "denied");
        assert_eq!(store.list_obligations(SESSION).unwrap(), before);
    });
}

#[test]
#[serial_test::serial]
fn test_foreign_target_stays_a_session_local_refusal() {
    with_store(|store| {
        let ctx = seed(store);
        let path = store.canonical_obligation_ledger_obligation_path(
            SESSION,
            &format!("acceptance-{SESSION}"),
            "blocker",
        );
        let mut row: OrchestrationObligationRecord =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        row.target_host_id = Some(guaranteed_foreign_target_host_id());
        fs::write(path, serde_json::to_vec_pretty(&row).unwrap()).unwrap();
        let before = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        let result = execute_router_auto_attach_for_session(
            store,
            SESSION,
            OWNER,
            &Policy::default(),
            true,
            false,
        )
        .unwrap()
        .execution;
        assert!(result.completion_reason().contains("wrong_target_host"));
        assert_eq!(
            capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap(),
            before
        );
    });
}

#[test]
#[serial_test::serial]
fn test_two_independent_sessions_can_each_claim_once() {
    with_store(|store| {
        seed(store);
        let other = "sess_second";
        seed_post_hsa_auto_attach_ledger(store, other, &[("other", Blocked)]);
        seed_settled_auto_attach_authority(store, other, None);
        for session in [SESSION, other] {
            let ctx = resolve_post_hsa_auto_attach_authority_context(store, session)
                .unwrap()
                .unwrap();
            let policy = router_auto_attach_policy(Blocked);
            let result =
                claim_post_hsa_session_auto_attach(store, session, OWNER, Some(&policy), &ctx)
                    .unwrap();
            assert!(matches!(result, SessionAutoAttachClaim::Claimed { .. }));
        }
        for session in [SESSION, other] {
            let ctx = resolve_post_hsa_auto_attach_authority_context(store, session)
                .unwrap()
                .unwrap();
            let snapshot =
                capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
            assert_eq!(
                snapshot
                    .obligations
                    .iter()
                    .filter(|r| r.is_auto_attach_claimed())
                    .count(),
                1
            );
        }
    });
}

#[test]
#[serial_test::serial]
fn test_revocation_blocks_continuation_of_a_detached_claim() {
    with_store(|store| {
        let ctx = seed(store);
        let policy = router_auto_attach_policy(Blocked);
        let claim =
            || claim_post_hsa_session_auto_attach(store, SESSION, OWNER, Some(&policy), &ctx);
        assert!(matches!(
            claim().unwrap(),
            SessionAutoAttachClaim::Claimed { .. }
        ));
        let before = capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap();
        write_workspace_policy(
            Path::new(&ctx.workspace_root),
            "workflow: {router: {enabled: false}}",
        );
        // An exact same-owner join would let the executor proceed on its stale policy.
        assert!(matches!(
            claim().unwrap(),
            SessionAutoAttachClaim::NoCandidate { .. }
        ));
        assert_eq!(
            capture_post_hsa_auto_attach_ledger_snapshot(store, &ctx.observation).unwrap(),
            before
        );
    });
}

#[test]
#[serial_test::serial]
fn test_legacy_retry_rechecks_the_workspace_before_continuing() {
    with_store(|store| {
        let workspace = tempfile::tempdir().unwrap();
        let (mut session, participant) = detached_orchestrator(SESSION, "ash_claim");
        session.workspace_root = workspace.path().to_str().unwrap().to_owned();
        store.persist_orchestration_session(&session).unwrap();
        store.persist_participant(&participant).unwrap();
        store
            .persist_obligation(&eligible_obligation(SESSION, "blocker", Blocked))
            .unwrap();
        write_workspace_policy(workspace.path(), ALLOW_BLOCKED);
        let policy =
            resolve_router_auto_attach_policy_for_session(store, SESSION, &Policy::default())
                .unwrap();
        assert!(policy.workflow_router_enabled());
        assert!(matches!(
            store.claim_session_auto_attach(SESSION, OWNER).unwrap(),
            SessionAutoAttachClaim::Claimed { .. }
        ));
        let before = store.list_obligations(SESSION).unwrap();
        write_workspace_policy(workspace.path(), "workflow: {router: {enabled: false}}");
        let result =
            execute_session_auto_attach(store, SESSION, OWNER, &policy, false, true).unwrap();
        assert!(matches!(
            result,
            SessionAutoAttachExecution::NoCandidate {
                reason: "router_auto_attach_policy_denied"
            }
        ));
        assert_eq!(before, store.list_obligations(SESSION).unwrap());
    });
}

#[test]
#[serial_test::serial]
fn test_claim_refuses_missing_claimed_sibling() {
    with_store(|store| {
        seed_post_hsa_auto_attach_ledger(store, SESSION, &[("a", Blocked), ("b", Blocked)]);
        seed_settled_auto_attach_authority(store, SESSION, None);
        let ctx = context(store);
        write_workspace_policy(Path::new(&ctx.workspace_root), ALLOW_BLOCKED);
        let policy = router_auto_attach_policy(Blocked);
        let first =
            claim_post_hsa_session_auto_attach(store, SESSION, OWNER, Some(&policy), &ctx).unwrap();
        let SessionAutoAttachClaim::Claimed { obligation_id, .. } = first else {
            panic!("{first:?}")
        };
        let path = store.canonical_obligation_ledger_obligation_path(
            SESSION,
            &format!("acceptance-{SESSION}"),
            &obligation_id,
        );
        let before = store.list_obligations(SESSION).unwrap();
        let held = store.substrate_home().join("held-claim");
        fs::rename(&path, &held).unwrap();
        let reader = AgentRuntimeStateStore::new().unwrap();
        let retry = claim_post_hsa_session_auto_attach(
            &reader,
            SESSION,
            "router::other",
            Some(&policy),
            &context(&reader),
        );
        fs::rename(held, path).unwrap();
        assert!(retry.is_err(), "{retry:?}");
        assert_eq!(store.list_obligations(SESSION).unwrap(), before);
    });
}

#[test]
#[serial_test::serial]
fn test_legacy_denial_preserves_new_arrival() {
    with_store(|store| {
        let (session, participant) = detached_orchestrator(SESSION, "ash_claim");
        store.persist_orchestration_session(&session).unwrap();
        store.persist_participant(&participant).unwrap();
        store
            .persist_obligation(&eligible_obligation(SESSION, "approval", ApprovalRequired))
            .unwrap();
        let policy = router_auto_attach_policy(Blocked);
        let preview = preview_router_auto_attach_claim_candidate(store, SESSION, &policy)
            .unwrap()
            .unwrap();
        let blocker = eligible_obligation(SESSION, "blocker", Blocked);
        store.persist_obligation(&blocker).unwrap();
        let _ = refuse_legacy_auto_attach(store, &preview.0, &preview.1, false, "denied").unwrap();
        assert_eq!(
            store.load_obligation(SESSION, "blocker").unwrap(),
            Some(blocker)
        );
    });
}

#[test]
#[serial_test::serial]
fn test_inbox_requires_current_review() {
    with_store(|store| {
        seed_post_hsa_auto_attach_ledger(
            store,
            SESSION,
            &[("a", ApprovalRequired), ("b", ApprovalRequired)],
        );
        let before = store.list_obligations(SESSION).unwrap();
        for row in &before {
            store.validate_world_inbox_row(row).unwrap();
            let mut updated = row.clone();
            updated.mark_approval_response_closed(
                crate::execution::agent_runtime::obligation_ledger::ApprovalObligationCloseoutDisposition::Resolve,
                None,
                chrono::Utc::now(),
            );
            let path = store.canonical_obligation_ledger_obligation_path(
                SESSION,
                &format!("acceptance-{SESSION}"),
                &row.obligation_id,
            );
            fs::write(path, serde_json::to_vec_pretty(&updated).unwrap()).unwrap();
        }
        let after = store.list_obligations(SESSION).unwrap();
        // A reader that saw A before both writes and B afterwards must retry.
        assert!(store
            .validate_world_inbox_row(&before[0])
            .unwrap_err()
            .to_string()
            .contains("source changed"));
        for row in &after {
            store.validate_world_inbox_row(row).unwrap();
        }
    });
}
