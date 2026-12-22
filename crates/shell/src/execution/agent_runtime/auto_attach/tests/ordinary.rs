//! The public CLI fixture starts a genuine Host in a home owned by this child.
//! Only a session ID comes back. No caller-supplied authority path is writable.
use super::*;
use crate::execution::{agent_runtime::control, install_bootstrap};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;

#[derive(Clone, Default)]
struct RouterTrace(Arc<std::sync::Mutex<Vec<RouterFields>>>);

#[derive(Default)]
struct RouterFields(std::collections::BTreeMap<String, String>);

impl tracing::field::Visit for RouterFields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().into(), format!("{value:?}"));
    }
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.insert(field.name().into(), value.into());
    }
}

impl tracing::Subscriber for RouterTrace {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        metadata.target() == "substrate::ordinary_router"
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut fields = RouterFields::default();
        event.record(&mut fields);
        self.0.lock().unwrap().push(fields);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
#[ignore = "driven by test_ordinary_router_attach_boundary in the private Linux fixture"]
fn test_ordinary_router_claim_witness() -> Result<()> {
    let trace = RouterTrace::default();
    let result = tracing::subscriber::with_default(trace.clone(), run_router_claim_witness);
    if result.is_ok() {
        let events = trace.0.lock().unwrap();
        let mode = std::env::var("SUBSTRATE_TEST_ROUTER_MODE")?;
        let required = match mode.as_str() {
            "disabled" => &["refused"][..],
            "race:terminal_failure" => &["failed"],
            "race:uncertain" => &["uncertain", "restored", "idle"],
            "race:resolution" => &["cancelled"],
            "race:pending_revocation" => &["refused", "restored", "idle"],
            "restore" | "race:helper_loss" | "race:accepted_loss" => &["restored", "idle"],
            _ => &[],
        };
        for status in required {
            let fields = &events
                .iter()
                .find(|event| event.0["status"] == *status)
                .context("missing router diagnostic")?
                .0;
            assert_eq!(fields["trigger"], "witness");
            assert_eq!(fields["owner"], ORDINARY_ROUTER);
            assert_eq!(fields["mode"], "continuity");
            for field in ["reason", "stage", "backend", "participant", "session"] {
                assert!(!fields[field].is_empty());
            }
            if matches!(*status, "restored" | "failed" | "cancelled") {
                assert_eq!(fields["obligation"], "blocker");
            }
            if *status == "uncertain" {
                assert_eq!(fields["obligation"], "blocker");
                assert_eq!(fields["stage"], "startup");
                assert_eq!(fields["reason"], "startup_unconfirmed");
                assert!(!fields["successor"].is_empty());
            }
            if *status == "restored" {
                assert!(!fields["successor"].is_empty());
            }
            assert!(fields.keys().all(|k| matches!(
                k.as_str(),
                "message"
                    | "trigger"
                    | "session"
                    | "obligation"
                    | "owner"
                    | "stage"
                    | "status"
                    | "reason"
                    | "participant"
                    | "successor"
                    | "backend"
                    | "mode"
                    | "world"
                    | "generation"
            )));
            eprintln!(
                "C35 outcome {status} {} {}",
                fields["stage"], fields["reason"]
            );
        }
    }
    check_router_effect_attempts();
    result
}

fn run_router_claim_witness() -> Result<()> {
    const OWNER: &str = "ordinary-retained-router";
    const ID: &str = "blocker";
    let parent = std::env::var_os("XDG_RUNTIME_DIR").context("private test parent")?;
    let temp = tempfile::Builder::new().prefix("sac-").tempdir_in(parent)?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let home = temp.path().join("s");
    fs::create_dir(&home)?;
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700))?;
    println!("ROUTER_HOME={}", home.display());
    std::io::stdout().flush()?;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    let session = input.trim();
    let install_context = install_bootstrap::construct_unix_install_bootstrap_context(
        Some(&home),
        &std::env::args_os().next().unwrap(),
        &std::env::current_exe()?,
        std::env::var_os("PATH").as_deref(),
        &std::env::current_dir()?,
    )?;
    install_bootstrap::install_bootstrap_projections(&install_context)?;
    let selection = control::recover_ordinary_public_selection(&install_context, session)
        .context("recover original selection")?;
    let mode = std::env::var("SUBSTRATE_TEST_ROUTER_MODE")?;
    if mode == "resumed" {
        // A genuine retained registration keeps the producer current across
        // Turn. A settled session without retained work is archived instead.
        use crate::execution::agent_runtime::{
            host_session_authority::facade::RetainedWorkerAuthorityPreconditionV1,
            retained_worker_runtime::{RetainedWorkerRegistrationPlanV1, RetainedWorkerRuntime},
        };
        let current = selection.revalidate_current()?;
        let before = current.observation;
        let plan = RetainedWorkerRegistrationPlanV1 {
            registration_request_id: "router-retained-registration".into(),
            orchestration_session_id: session.into(),
            expected_authority: RetainedWorkerAuthorityPreconditionV1 {
                authority_store_id: before.authority_store_id,
                authority_revision: before.authority_revision,
                authority_record_commitment: before.authority_record_commitment,
            },
            retained_participant_id: "router-retained-worker".into(),
            descriptor:
                crate::execution::agent_runtime::host_session_authority::schema::AgentDescriptorV1 {
                    schema_version: 1,
                    agent_id: "router-retained-agent".into(),
                    backend_id: "cli:codex-world".into(),
                    backend_kind: RuntimeBackendKindV1::Codex,
                    protocol: "substrate.agent.session".into(),
                    execution_scope: AgentExecutionScopeV1::World,
                    binary_path: "/usr/bin/codex".into(),
                },
            internal_uaa_session_id: "router-retained-native".into(),
        };
        RetainedWorkerRuntime.register_retained_target(selection.held_authority(), &plan)?;
        println!("ROUTER_REGISTERED");
        std::io::stdout().flush()?;
        let mut parked = String::new();
        std::io::stdin().read_line(&mut parked)?;
        assert_eq!(parked.trim(), session);
    }
    let active = if mode == "observer" {
        assert_eq!(
            selection.revalidate_current()?.authority.lifecycle_posture,
            HostSessionPostureV1::ActiveAttached
        );
        fs::write(home.join("release"), "")?;
        let mut parked = String::new();
        std::io::stdin().read_line(&mut parked)?;
        assert_eq!(parked.trim(), session);
        Some(selection.clone())
    } else {
        None
    };
    let original_owner = selection.current_participant_id().to_owned();
    let selection = Arc::new(selection.refresh_original_selection()?);
    let ordinary = OrdinaryAutoAttachAuthorityV1 {
        trigger: "witness",
        selection,
        install_context,
    };
    control::revalidate_ordinary_public_reattach_permission(&ordinary.selection)?;
    let store = AgentRuntimeStateStore::new()?;
    assert_eq!(state_store_authority_home(&store)?, home);
    // Exercise the actual pre-validation counter with malformed dispatches,
    // then reset before any router execution in this isolated witness.
    if mode == "disabled" {
        use crate::execution::agent_runtime::dispatch_contract::*;
        for action in [
            WorldDispatchActionV1::SpawnWorldWorker,
            WorldDispatchActionV1::ContinueWorldWorker,
            WorldDispatchActionV1::ForkWorldWorker,
            WorldDispatchActionV1::CancelWorldWork,
            WorldDispatchActionV1::StopWorldWorker,
        ] {
            let request = WorldDispatchRequestV1 {
                request_id: None,
                idempotency_key: None,
                orchestration_session_id: None,
                caller_participant_id: None,
                action,
                mode: WorldDispatchModeV1::Retained,
                target_backend_id: None,
                task_run_id: None,
                target_participant_id: None,
                world_id: None,
                world_generation: None,
                dispatch_policy_narrowing: None,
                payload: WorldDispatchPayloadV1::WorkerStop(Default::default()),
            };
            assert!(
                crate::execution::orchestrator_world_dispatch::prepare_orchestrator_world_dispatch(
                    &store, request
                )
                .is_err()
            );
            assert_eq!(
                std::mem::take(&mut *ROUTER_EFFECT_ATTEMPTS.lock().unwrap()),
                [action.as_str()]
            );
        }
    }
    let parked_source = ordinary.selection.revalidate_current()?;
    use crate::execution::agent_runtime::host_session_authority::schema::HostAttachModePreferenceV1;
    assert_eq!(
        parked_source
            .host_attach_contract
            .attach_launch_knobs
            .attach_mode_preference,
        HostAttachModePreferenceV1::ContinuityRequired
    );
    let context = ordinary_router_context(&parked_source);
    if mode == "resumed" {
        assert_eq!(context.posture, HostSessionPostureV1::AwaitingAttention);
        assert_ne!(context.active_participant_id, original_owner);
        assert_eq!(parked_source.authority.retained_worker_refs.len(), 1);
    } else {
        assert_eq!(context.posture, HostSessionPostureV1::ParkedResumable);
    }
    assert_eq!(
        context.world_binding.is_some(),
        matches!(mode.as_str(), "world" | "resumed")
    );
    let mut requests = vec![(ID, OrchestrationObligationKind::Blocked)];
    if matches!(
        mode.as_str(),
        "race:partial_settlement" | "race:later_arrival" | "race:historical"
    ) {
        requests.push(("sibling", OrchestrationObligationKind::Blocked));
    }
    if mode == "race:historical" {
        requests.extend([
            ("was-target", OrchestrationObligationKind::Blocked),
            ("was-sibling", OrchestrationObligationKind::Blocked),
        ]);
    }
    seed_participant_auto_attach_ledger(
        &store,
        session,
        context.active_participant_id.clone(),
        context.observation.authority_revision,
        &requests,
    );
    let row_path = store.canonical_obligation_ledger_obligation_path(
        session,
        &format!("acceptance-{session}"),
        ID,
    );
    if let Some(world) = &context.world_binding {
        let mut row: OrchestrationObligationRecord = serde_json::from_slice(&fs::read(&row_path)?)?;
        row.world_id = Some(world.world_id.clone());
        row.world_generation = Some(world.world_generation);
        fs::write(&row_path, serde_json::to_vec_pretty(&row)?)?;
    }
    if mode == "race:historical" {
        // Model the retained target and sibling of an earlier coalescence
        // in this same session, before issuing a real new Attach.
        let at = chrono::Utc::now();
        for name in ["was-target", "was-sibling"] {
            let path = row_path.with_file_name(format!("{name}.json"));
            let mut row: OrchestrationObligationRecord = serde_json::from_slice(&fs::read(&path)?)?;
            if name == "was-target" {
                row.mark_attach_claimed(OWNER, at);
                row.mark_attach_satisfied(ROUTER_AUTO_ATTACH_RESTORED_REASON, at);
            } else {
                row.mark_attach_superseded(ROUTER_AUTO_ATTACH_RESTORED_REASON, at);
            }
            row.validate()?;
            fs::write(path, serde_json::to_vec_pretty(&row)?)?;
        }
    }
    let snapshot = || capture_post_hsa_auto_attach_ledger_snapshot(&store, &context.observation);
    let before = snapshot()?;
    assert_eq!(before.obligations.len(), requests.len());
    let policy = crate::execution::policy_model::resolve_effective_policy_for_bootstrap_home(
        Path::new(&context.workspace_root),
        &ordinary.selection.held_authority().bootstrap_home(),
    )?;

    let root = home.join("authority-v1/state-root-v1.json");
    let parked = fs::read(&root)?;
    let run = || {
        execute_ordinary_router_auto_attach_for_session(
            &store, &ordinary, session, OWNER, false, false,
        )
    };
    if let Some(stage) = mode.strip_prefix("race:") {
        return exercise_router_interruption(&ordinary, &store, stage);
    }
    if mode == "disabled" {
        assert!(matches!(
            run()?.execution,
            SessionAutoAttachExecution::NoCandidate {
                reason: "router_auto_attach_disabled"
            }
        ));
        assert_eq!(before, snapshot()?);
        assert_eq!(parked, fs::read(&root)?);
        return Ok(());
    }
    ensure_router_auto_attach_allowed(&policy, &before.obligations[0])?;
    assert!(execute_ordinary_router_auto_attach_for_session(
        &store, &ordinary, "other", OWNER, false, false
    )
    .is_err());
    assert!(execute_ordinary_router_auto_attach_for_session(
        &store, &ordinary, session, "other", false, false
    )
    .is_err());
    assert_eq!(before, snapshot()?);
    assert_eq!(parked, fs::read(&root)?);

    // Only change the local projection. Neither an absent handle nor two
    // matching handles provide evidence for a new conversation.
    let native = {
        let authority = ordinary.selection.held_authority();
        let root = authority
            .read_a12b_root()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut source = ordinary.selection.revalidate_current()?;
        assert!(source.host_attach_contract.capabilities.session_resume);
        let (_, native) = crate::execution::agents_cmd::exact_settled_start_continuation(
            authority, &root, &source,
        )?;
        let handles = &mut source.authority.internal_resume_handle_refs;
        handles.extend_from_within(..);
        assert!(
            crate::execution::agents_cmd::exact_settled_start_continuation(
                authority, &root, &source
            )
            .is_err()
        );
        source.authority.internal_resume_handle_refs.clear();
        assert!(
            crate::execution::agents_cmd::exact_settled_start_continuation(
                authority, &root, &source
            )
            .is_err()
        );
        native
    };

    if mode == "claimed" {
        assert!(matches!(
            claim_post_hsa_session_auto_attach(&store, session, OWNER, Some(&policy), &context)?,
            SessionAutoAttachClaim::Claimed { .. }
        ));
    }
    if matches!(
        mode.as_str(),
        "restore" | "resumed" | "world" | "claimed" | "observer"
    ) {
        let child = control::capture_ordinary_router_child(PathBuf::from(
            std::env::var_os("SUBSTRATE_TEST_ROUTER_CLI").unwrap(),
        ));
        let result = if let Some(active) = active {
            crate::execution::orchestrator_world_dispatch::run_ordinary_router_auto_attach_discovery_once(
                &store, &active, &ordinary.install_context, "worker",
            )
        } else {
            run()
        };
        let mut helper = match child.try_recv() {
            Ok(child) => child,
            Err(_) => {
                result?;
                anyhow::bail!("no helper launched")
            }
        };
        let status = helper.try_wait()?;
        let check = (|| -> Result<()> {
            assert!(
                status.is_none(),
                "helper exited before settlement: {status:?}"
            );
            let outcome = result?;
            let SessionAutoAttachExecution::Attached {
                receipt, settled, ..
            } = outcome.execution
            else {
                anyhow::bail!("claim did not settle")
            };
            assert_eq!(receipt.helper_pid, helper.id());
            assert_eq!(settled.satisfied_obligation_ids, [ID]);
            let current = ordinary.selection.refresh_original_selection()?;
            let after = current.revalidate_current()?;
            assert_eq!(
                after.authority.lifecycle_posture,
                HostSessionPostureV1::ActiveAttached
            );
            assert_eq!(after.caller.participant_id, receipt.participant_id);
            assert_eq!(after.authority.world_binding, context.world_binding);
            assert_eq!(
                after.authority.retained_worker_refs,
                parked_source.authority.retained_worker_refs
            );
            let ledger = capture_post_hsa_auto_attach_ledger_snapshot(&store, &after.observation)?;
            let row = &ledger.obligations[0];
            assert_eq!(
                row.attach_state,
                OrchestrationObligationAttachState::Satisfied
            );
            assert_eq!(row.attach_attempt_count, 1);
            assert_eq!(row.review_state, before.obligations[0].review_state);
            assert!(row.is_pending());
            let root = current.held_authority().read_a12b_root()?;
            let mut intents = root
                .successor_transition_intent_map
                .values()
                .filter(|i| i.caller.kind == HostSessionTransitionCallerKindV1::RouterAutoAttach);
            let intent = intents.next().context("router intent missing")?;
            assert!(intents.next().is_none());
            assert!(intent.transition_input_ref.is_none());
            assert!(
                exact_auto_attach_source_continuity(
                    current.held_authority(),
                    &root,
                    &after,
                    intent
                )? == native
            );
            let attached = OrdinaryAutoAttachAuthorityV1 {
                trigger: "witness",
                selection: Arc::new(current),
                install_context: ordinary.install_context.clone(),
            };
            assert!(matches!(
                execute_ordinary_router_auto_attach_for_session(
                    &store, &attached, session, OWNER, false, false
                )?
                .execution,
                SessionAutoAttachExecution::NoCandidate {
                    reason: "session_not_detached"
                }
            ));
            assert_eq!(
                ledger,
                capture_post_hsa_auto_attach_ledger_snapshot(
                    &store,
                    &attached.selection.revalidate_current()?.observation
                )?
            );
            eprintln!("C3 verified one input-free router successor and settlement ({mode})");
            Ok(())
        })();
        if status.is_none() {
            helper.kill()?;
            helper.wait()?;
        }
        return check;
    }

    // Exercise the existing producer in isolation. Never dispatch this plan.
    assert_eq!(
        claim_post_hsa_session_auto_attach(&store, session, OWNER, Some(&policy), &context)?,
        SessionAutoAttachClaim::Claimed {
            obligation_id: ID.into(),
            attach_claim_owner: OWNER.into()
        }
    );
    let claimed = snapshot()?;
    assert_eq!(
        claimed.obligations[0].attach_claim_owner.as_deref(),
        Some(OWNER)
    );
    if mode == "revoked" {
        let path = home.join("policy.yaml");
        let mut policy: serde_yaml::Value = serde_yaml::from_slice(&fs::read(&path)?)?;
        policy["agents"]["world_dispatch"]["obligations"]["blocked_allowed"] = false.into();
        fs::write(path, serde_yaml::to_string(&policy)?)?;
        assert!(build_ordinary_auto_attach_launch_plan(&store, &ordinary, ID).is_err());
        assert_eq!(parked, fs::read(root)?);
        assert_eq!(snapshot()?, claimed);
        return Ok(());
    }
    let plan = build_ordinary_auto_attach_launch_plan(&store, &ordinary, ID)?;
    assert!(ordinary.selection.revalidate().is_err());
    let current = std::sync::Arc::new(ordinary.selection.refresh_original_selection()?);
    let intent = &plan.applied_transition;
    assert_eq!(
        intent.caller.kind,
        HostSessionTransitionCallerKindV1::RouterAutoAttach
    );
    assert_eq!(intent.caller.auto_attach_obligation_id.as_deref(), Some(ID));
    assert_eq!(
        intent.caller.auto_attach_claim_owner.as_deref(),
        Some(OWNER)
    );
    assert!(plan.helper_plan.startup_prompt.is_none());
    assert!(
        plan.helper_plan
            .participant
            .internal_uaa_session_id
            .as_ref()
            == Some(&native)
    );
    assert!(control::encode_ordinary_successor_helper_envelope(
        &ordinary.selection,
        &ordinary.install_context,
        &plan,
    )
    .is_err());
    let applied = fs::read(&root)?;
    let encode = |candidate: &AuthorityManagedSuccessorLaunchPlanV1| {
        control::encode_ordinary_successor_helper_envelope(
            &current,
            &ordinary.install_context,
            candidate,
        )
    };
    let Err(refusal) =
        control::authenticate_ordinary_public_helper_run(&current, &plan.helper_plan, Some(intent))
    else {
        anyhow::bail!("manual verifier accepted a router claim")
    };
    assert_eq!(
        refusal.to_string(),
        "selected helper source comparison refused"
    );
    encode(&plan)?;
    // Public refusal alone cannot distinguish a valid router plan from a
    // substitution. Check both against the independent router producer.
    validate_auto_attach_launch_plan(&store, &plan, ID, OWNER)?;
    assert!(validate_auto_attach_launch_plan(&store, &plan, "other", OWNER).is_err());
    assert!(validate_auto_attach_launch_plan(&store, &plan, ID, "other").is_err());
    assert!(ensure_auto_attach_restored_session(
        &store,
        session,
        plan.helper_plan.participant_id(),
        &plan,
        ID,
        OWNER,
    )
    .is_err());
    for case in [
        "caller", "claim", "owner", "session", "native", "fresh", "world", "backend", "prompt",
    ] {
        let mut changed = plan.clone();
        let caller = &mut changed.applied_transition.caller;
        match case {
            "caller" => {
                caller.kind = HostSessionTransitionCallerKindV1::PublicCli;
                caller.auto_attach_claim_owner = None;
                caller.auto_attach_obligation_id = None;
            }
            "claim" => caller.auto_attach_obligation_id = Some("other".into()),
            "owner" => caller.auto_attach_claim_owner = Some("other".into()),
            "native" => {
                changed.helper_plan.participant.internal_uaa_session_id = Some("other".into())
            }
            "prompt" => {
                changed.helper_plan.startup_prompt =
                    Some(control::HiddenOwnerHelperStartupPromptPlan {
                        prompt_text: "must not submit".into(),
                        stream_path: home.join("unused"),
                        request_key_sha256: None,
                        prompt_sha256: None,
                        public_backend_id: None,
                        public_scope: None,
                    })
            }
            "fresh" => changed.helper_plan.participant.internal_uaa_session_id = None,
            "world" => changed.helper_plan.session.world_generation = Some(1),
            "backend" => changed.helper_plan.descriptor.backend_id = "other".into(),
            _ => changed.helper_plan.session.orchestration_session_id = "other".into(),
        }
        assert!(
            validate_auto_attach_launch_plan(&store, &changed, ID, OWNER).is_err(),
            "{case}"
        );
        assert!(encode(&changed).is_err(), "{case}");
    }
    assert_eq!(applied, fs::read(root)?);
    assert!(!home
        .join("runtime-control/durable-start/ordinary-successor-plans-v1")
        .exists());
    let after = capture_post_hsa_auto_attach_ledger_snapshot(
        &store,
        &current.revalidate_current()?.observation,
    )?;
    assert_eq!(after.obligations, claimed.obligations);
    assert_eq!(after.revision_cursor, claimed.revision_cursor);
    // An already applied intent cannot override a later policy change.
    let path = home.join("policy.yaml");
    let original = fs::read(&path)?;
    let mut policy: serde_yaml::Value = serde_yaml::from_slice(&original)?;
    policy["workflow"]["router"]["enabled"] = false.into();
    fs::write(&path, serde_yaml::to_string(&policy)?)?;
    assert!(encode(&plan).is_err());
    fs::write(&path, original)?;
    encode(&plan)?;
    let mut wrong = claimed.obligations[0].clone();
    wrong.attach_claim_owner = Some("another-router".into());
    fs::write(&row_path, serde_json::to_vec_pretty(&wrong)?)?;
    assert!(encode(&plan).is_err());
    eprintln!("C3 router verifier accepted only the exact live claim");
    Ok(())
}

/// Paused by the parent at one exact cut. The inherited directory is the
/// private witness home, never a path supplied by a production command.
#[test]
#[ignore = "driven by the isolated CLI router cases"]
fn test_ordinary_router_contender() -> Result<()> {
    let home = fs::read_link("/proc/self/fd/0")?;
    let parent = home.parent().context("temporary parent")?;
    assert_eq!(
        parent.parent(),
        Some(Path::new(&std::env::var_os("XDG_RUNTIME_DIR").unwrap()))
    );
    assert!(parent
        .file_name()
        .unwrap()
        .as_encoded_bytes()
        .starts_with(b"sac-"));
    assert_eq!(home.file_name().unwrap(), "s");
    assert_eq!(home.canonicalize()?, home);
    let session = std::env::var("SUBSTRATE_TEST_ROUTER_SESSION")?;
    let stage = std::env::var("SUBSTRATE_TEST_ROUTER_PAUSE")?;
    let install_context = install_bootstrap::construct_unix_install_bootstrap_context(
        Some(&home),
        &std::env::args_os().next().unwrap(),
        &std::env::current_exe()?,
        std::env::var_os("PATH").as_deref(),
        &std::env::current_dir()?,
    )?;
    install_bootstrap::install_bootstrap_projections(&install_context)?;
    let ordinary = OrdinaryAutoAttachAuthorityV1 {
        trigger: "witness",
        selection: control::recover_ordinary_public_selection(&install_context, &session)?,
        install_context,
    };
    let child = control::capture_ordinary_router_child(PathBuf::from(
        std::env::var_os("SUBSTRATE_TEST_ROUTER_CLI").unwrap(),
    ));
    if std::env::var_os("SUBSTRATE_TEST_KILL_ROUTER_HELPER").is_some() {
        ROUTER_TEST_HELPER.replace(Some(child));
        ROUTER_TEST_BARRIER.replace(Some((stage.clone(), home.join("resume-contender"))));
        execute_ordinary_router_auto_attach_for_session(
            &AgentRuntimeStateStore::new()?,
            &ordinary,
            &session,
            ORDINARY_ROUTER,
            false,
            false,
        )?;
        anyhow::bail!("expected sender interruption");
    }
    ROUTER_TEST_BARRIER.replace(Some((stage.clone(), home.join("resume-contender"))));
    let result = execute_ordinary_router_auto_attach_for_session(
        &AgentRuntimeStateStore::new()?,
        &ordinary,
        &session,
        ORDINARY_ROUTER,
        false,
        false,
    );
    check_router_effect_attempts();
    if stage == "after_issue" {
        assert!(child.try_recv().is_err(), "stale contender launched");
        assert!(
            result.is_err()
                || matches!(
                    result?.execution,
                    SessionAutoAttachExecution::NoCandidate { .. }
                )
        );
    } else {
        assert!(matches!(
            result?.execution,
            SessionAutoAttachExecution::Attached { .. }
        ));
    }
    Ok(())
}

fn exercise_router_interruption(
    original: &OrdinaryAutoAttachAuthorityV1,
    store: &AgentRuntimeStateStore,
    mode: &str,
) -> Result<()> {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    let session = original.selection.original_session_id();
    let home = store.substrate_home();
    let stage = match mode {
        "partial_settlement" | "later_arrival" | "historical" => "after_target",
        "terminal_failure" | "restart" | "uncertain" => "after_apply",
        "resolution" => "after_reservation",
        "helper_loss" => "after_spawn",
        "accepted_loss" => "after_acceptance",
        "manual_wins" => "after_reservation",
        "manual_during_issue" | "two_routers" => "after_issue",
        "pending_revocation" | "router_wins" => "before_spawn",
        other => other,
    };
    let refresh = || -> Result<OrdinaryAutoAttachAuthorityV1> {
        Ok(OrdinaryAutoAttachAuthorityV1 {
            trigger: "witness",
            selection: control::recover_ordinary_public_selection(
                &original.install_context,
                session,
            )?,
            install_context: original.install_context.clone(),
        })
    };
    let snapshot = || -> Result<_> {
        let selected = refresh()?;
        let current = selected.selection.revalidate_current()?;
        let ledger = capture_post_hsa_auto_attach_ledger_snapshot(store, &current.observation)?;
        Ok((current, ledger))
    };
    let (source, before) = snapshot()?;
    let manual = mode.starts_with("manual_");
    let mut actor = if mode == "manual_first" {
        None
    } else {
        let mut command = Command::new(std::env::current_exe()?);
        if matches!(mode, "helper_loss" | "accepted_loss") {
            command.env("SUBSTRATE_TEST_KILL_ROUTER_HELPER", "1");
        }
        let mut actor = command.args(["execution::agent_runtime::auto_attach::tests::ordinary::test_ordinary_router_contender", "--ignored", "--exact", "--nocapture", "--test-threads=1"])
            .env("SUBSTRATE_TEST_ROUTER_SESSION", session)
            .env("SUBSTRATE_TEST_ROUTER_PAUSE", stage)
            .stdin(fs::File::open(home)?).stdout(Stdio::piped()).spawn()?;
        let mut reader = std::io::BufReader::new(actor.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains(&format!("ROUTER_PAUSED={stage}")) {
            anyhow::ensure!(
                reader.read_line(&mut line)? != 0,
                "contender missed {stage}: {line}"
            );
        }
        // Keep stdout open for resumed libtest processes.
        actor.stdout = Some(reader.into_inner());
        Some(actor)
    };
    if manual || mode == "router_wins" {
        println!("ROUTER_MANUAL_READY");
        std::io::stdout().flush()?;
        let mut done = String::new();
        std::io::stdin().read_line(&mut done)?;
        assert_eq!(done.trim(), session);
    }
    let resume = |actor: std::process::Child| -> Result<()> {
        fs::write(home.join("resume-contender"), "")?;
        let out = actor.wait_with_output()?;
        anyhow::ensure!(
            out.status.success(),
            "contender failed: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        Ok(())
    };
    if mode == "router_wins" || mode == "manual_during_issue" {
        resume(actor.take().unwrap())?;
    } else if mode != "two_routers" {
        if let Some(mut contender) = actor.take() {
            contender.kill()?;
            assert!(!contender.wait()?.success());
        }
    }
    let (cut, interrupted) = snapshot()?;
    if manual {
        // Public completion alone should retire the reservation.
        assert_eq!(
            interrupted.obligations[0].attach_state,
            OrchestrationObligationAttachState::Superseded
        );
    }
    if stage == "after_target" {
        let row = &interrupted.obligations[0];
        assert_eq!(
            row.attach_state,
            OrchestrationObligationAttachState::Satisfied
        );
        assert!(interrupted.obligations[1].is_auto_attach_eligible());
        let dir = home.join("obligation-ledger").join(session);
        assert!(dir.join("auto-attach-preparations/blocker.json").is_file());
        assert!(!dir.join("auto-attach-settlements/blocker.json").exists());
        if mode == "later_arrival" {
            println!("ROUTER_OTHER_START_READY");
            std::io::stdout().flush()?;
            let mut done = String::new();
            std::io::stdin().read_line(&mut done)?;
            assert_eq!(done.trim(), session);
            let advanced = snapshot()?.0.observation;
            assert!(advanced.root_revision > cut.observation.root_revision);
            assert_eq!(
                advanced.authority_revision,
                cut.observation.authority_revision
            );
            seed_router_acceptance(
                store,
                session,
                source.caller.participant_id.clone(),
                source.observation.authority_revision,
                &[("later", OrchestrationObligationKind::Blocked)],
                2,
            );
        }
    }
    let mut stale_plan = None;
    if matches!(
        mode,
        "helper_loss" | "accepted_loss" | "terminal_failure" | "restart"
    ) {
        use crate::execution::agent_runtime::host_session_authority::{
            schema::{HostStartupOwnershipProtocolActorV1, HostStartupOwnershipProtocolEventV1},
            transition::ResolveStartupOwnershipRequestV1,
        };
        let authority = original.selection.held_authority();
        let root = authority.read_a12b_root()?;
        let intent = root
            .successor_transition_intent_map
            .values()
            .next()
            .context("applied intent")?;
        let HostSessionTransitionIntentStateV3::Applied {
            claim_id,
            claimant_attempt_id,
            startup_ownership,
            applied_at,
            ..
        } = &intent.state
        else {
            anyhow::bail!("expected Applied")
        };
        assert!(interrupted.obligations[0].is_auto_attach_claimed());
        if mode == "accepted_loss" {
            assert!(matches!(
                startup_ownership.as_ref(),
                HostSessionStartupOwnershipApplicationV1::Accepted { .. }
            ));
        } else {
            assert!(matches!(
                startup_ownership.as_ref(),
                HostSessionStartupOwnershipApplicationV1::Pending { .. }
            ));
        }
        if mode == "terminal_failure" {
            let selected = refresh()?;
            let lease = read_auto_attach_lease_candidate(store, authority, &root, intent)?;
            let plan = project_applied_auto_attach_launch_plan(
                store,
                authority,
                intent.clone(),
                lease,
                "blocker",
                ORDINARY_ROUTER,
            )?;
            control::encode_ordinary_successor_helper_envelope(
                &selected.selection,
                &selected.install_context,
                &plan,
            )?;
            stale_plan = Some((selected, plan));
            authority.resolve_startup_ownership(&ResolveStartupOwnershipRequestV1 {
                intent_id: intent.intent_id.clone(),
                issuer_request_id: intent.issuer_request_id.clone(),
                payload_commitment: intent.payload_commitment.clone(),
                protocol_actor: HostStartupOwnershipProtocolActorV1::LaunchApplicationClaimant {
                    claim_id: claim_id.clone(),
                    claimant_attempt_id: claimant_attempt_id.clone(),
                },
                protocol_event: HostStartupOwnershipProtocolEventV1::RuntimeCreationRejected {
                    rejection_id: "router-runtime-rejected".into(),
                },
                observed_at: applied_at.clone(),
            })?;
        }
        if mode == "restart" {
            println!("ROUTER_REOPEN_READY");
            std::io::stdout().flush()?;
            let mut done = String::new();
            std::io::stdin().read_line(&mut done)?;
            assert_eq!(done.trim(), session);
            let (current, after) = snapshot()?;
            assert_eq!(current.caller.participant_id, cut.caller.participant_id);
            assert_eq!(
                after.obligations[0].attach_state,
                OrchestrationObligationAttachState::Satisfied
            );
            assert_eq!(after.obligations[0].attach_attempt_count, 1);
            assert!(home
                .join("obligation-ledger")
                .join(session)
                .join("auto-attach-settlements/blocker.json")
                .is_file());
            return Ok(());
        }
    }
    let resolve = |row: &OrchestrationObligationRecord, acceptance: &str| -> Result<()> {
        use crate::execution::agent_runtime::obligation_ledger::{
            OrchestrationObligationReviewState, OrchestrationObligationState,
        };
        assert!(row.is_auto_attach_claimed());
        let mut closed = row.clone();
        closed.state = OrchestrationObligationState::Resolved;
        closed.review_state = OrchestrationObligationReviewState::Resolved;
        closed.attention_required = false;
        closed.updated_at = chrono::Utc::now();
        closed.resolved_at = Some(closed.updated_at);
        closed.validate()?;
        let storage = store.bind_post_hsa_obligation_ledger_storage(&cut.observation)?;
        let mut tx = storage.begin_transaction()?;
        tx.verify_post_hsa_authority_binding(&cut.observation, None)?;
        tx.replace_post_hsa_obligation_ledger_file(
            cut.observation.root_revision,
            session,
            &[
                "acceptances",
                acceptance,
                "obligations",
                &format!("{}.json", row.obligation_id),
            ],
            &serde_json::to_vec_pretty(row)?,
            &serde_json::to_vec_pretty(&closed)?,
        )?;
        tx.finish()?;
        Ok(())
    };
    if mode == "resolution" {
        resolve(
            &interrupted.obligations[0],
            &format!("acceptance-{session}"),
        )?;
    }
    let retry = || {
        execute_ordinary_router_auto_attach_for_session(
            store,
            &refresh()?,
            session,
            ORDINARY_ROUTER,
            false,
            false,
        )
    };
    let launched = control::capture_ordinary_router_child(PathBuf::from(
        std::env::var_os("SUBSTRATE_TEST_ROUTER_CLI").unwrap(),
    ));
    if mode == "pending_revocation" {
        let path = home.join("policy.yaml");
        let bytes = fs::read(&path)?;
        let mut policy: serde_yaml::Value = serde_yaml::from_slice(&bytes)?;
        policy["agents"]["world_dispatch"]["obligations"]["blocked_allowed"] = false.into();
        fs::write(&path, serde_yaml::to_string(&policy)?)?;
        let denied = retry();
        assert!(
            denied.is_err()
                || matches!(
                    denied?.execution,
                    SessionAutoAttachExecution::NoCandidate { .. }
                )
        );
        assert!(launched.try_recv().is_err());
        assert_eq!(snapshot()?.1, interrupted);
        fs::write(path, bytes)?;
    }
    if matches!(mode, "terminal_failure" | "resolution") {
        let expected = if mode == "resolution" {
            "request_resolved"
        } else {
            "startup_terminal_failure"
        };
        let before = snapshot()?.1;
        for pass in 0..2 {
            let result = retry()?.execution;
            if pass == 0 {
                assert_eq!(result.completion_reason(), expected);
            } else {
                assert!(matches!(
                    result,
                    SessionAutoAttachExecution::NoCandidate { .. }
                ));
            }
            assert!(launched.try_recv().is_err());
            let ledger = snapshot()?.1;
            let row = &ledger.obligations[0];
            assert_eq!(
                row.attach_state,
                OrchestrationObligationAttachState::FailedClosed
            );
            assert_eq!(row.review_state, before.obligations[0].review_state);
            assert_eq!(row.attach_attempt_count, 1);
            assert_eq!(row.attach_completion_reason.as_deref(), Some(expected));
            assert!(home
                .join("obligation-ledger")
                .join(session)
                .join("auto-attach-settlements/blocker.json")
                .is_file());
        }
        if mode == "resolution" {
            // A completed failure sorting first must not hide an interrupted one.
            let receipts = home
                .join("obligation-ledger")
                .join(session)
                .join("auto-attach-settlements");
            let earlier = fs::read(receipts.join("blocker.json"))?;
            seed_router_acceptance(
                store,
                session,
                cut.caller.participant_id.clone(),
                cut.observation.authority_revision,
                &[("second", OrchestrationObligationKind::Blocked)],
                2,
            );
            let request = PostHsaAutoAttachClaimRequestV1 {
                expected_ledger: snapshot()?.1,
                obligation_id: "second".into(),
                claim_owner: ORDINARY_ROUTER.into(),
                claimed_at: chrono::Utc::now(),
            };
            assert!(matches!(
                claim_post_hsa_auto_attach_obligation(store, &request, |_| Ok(()))?,
                PostHsaAutoAttachClaimOutcomeV1::Claimed(_)
            ));
            resolve(
                &snapshot()?.1.obligations[1],
                &format!("acceptance-{session}-2"),
            )?;
            inject_auto_attach_producer_fault_for_test("after_target");
            assert!(retry().unwrap_err().to_string().contains("after_target"));
            let partial = snapshot()?.1;
            assert!(!receipts.join("second.json").exists());
            assert_eq!(retry()?.execution.completion_reason(), expected);
            assert!(receipts.join("second.json").is_file());
            assert_eq!(fs::read(receipts.join("blocker.json"))?, earlier);
            assert_eq!(snapshot()?.1, partial);
            assert!(matches!(
                retry()?.execution,
                SessionAutoAttachExecution::NoCandidate { .. }
            ));
            assert!(launched.try_recv().is_err());
        }
        if let Some((selected, plan)) = stale_plan {
            // This is a protocol fixture, not a product fallback to a
            // different conversation. Advance the real authority through
            // issue, claim, apply and ownership acceptance. Then present
            // the old helper plan against both selections.
            use crate::execution::agent_runtime::host_session_authority::{
                schema::{
                    HostStartupOwnershipProtocolActorV1, HostStartupOwnershipProtocolEventV1,
                },
                transition::ResolveStartupOwnershipRequestV1,
            };
            let authority = selected.selection.held_authority();
            let (detached, _) = snapshot()?;
            let id = "newer-owner";
            seed_router_acceptance(
                store,
                session,
                detached.caller.participant_id.clone(),
                detached.observation.authority_revision,
                &[(id, OrchestrationObligationKind::Blocked)],
                2,
            );
            let request = PostHsaAutoAttachClaimRequestV1 {
                expected_ledger: snapshot()?.1,
                obligation_id: id.into(),
                claim_owner: ORDINARY_ROUTER.into(),
                claimed_at: chrono::Utc::now(),
            };
            assert!(matches!(
                claim_post_hsa_auto_attach_obligation(store, &request, |_| Ok(()))?,
                PostHsaAutoAttachClaimOutcomeV1::Claimed(_)
            ));
            let identity = auto_attach_successor_identity(
                selected.selection.authority_store_id(),
                session,
                id,
                ORDINARY_ROUTER,
            );
            let (issued, _) = issue_or_exact_join_auto_attach_successor(
                store,
                authority,
                &detached,
                &authority.read_a12b_root()?,
                &identity,
                AutoAttachClaimBinding {
                    orchestration_session_id: session,
                    obligation_id: id,
                    attach_claim_owner: ORDINARY_ROUTER,
                },
            )?;
            let applied =
                claim_and_apply_auto_attach_successor(authority, &identity, issued, || Ok(()))?;
            let HostSessionTransitionIntentStateV3::Applied { applied_at, .. } = applied.state
            else {
                anyhow::bail!("expected applied successor")
            };
            authority.resolve_startup_ownership(&ResolveStartupOwnershipRequestV1 {
                intent_id: applied.intent_id,
                issuer_request_id: applied.issuer_request_id,
                payload_commitment: applied.payload_commitment,
                protocol_actor:
                    HostStartupOwnershipProtocolActorV1::TargetAuthoritativeParticipant {
                        participant_id: identity.target_participant_id,
                    },
                protocol_event: HostStartupOwnershipProtocolEventV1::OwnershipAccepted {
                    ownership_acknowledgement_id: "newer-owner-accepted".into(),
                },
                observed_at: applied_at,
            })?;
            let (winner, ledger) = snapshot()?;
            assert_ne!(winner.caller.participant_id, cut.caller.participant_id);
            assert_eq!(
                winner.authority.lifecycle_posture,
                HostSessionPostureV1::ActiveAttached
            );
            assert!(control::encode_ordinary_successor_helper_envelope(
                &selected.selection,
                &selected.install_context,
                &plan
            )
            .is_err());
            assert!(control::authenticate_ordinary_helper_runtime(
                &refresh()?.selection,
                &plan.helper_plan,
                Some(&plan.applied_transition)
            )
            .is_err());
            assert_eq!(snapshot()?.1, ledger);
            assert_eq!(snapshot()?.0.observation, winner.observation);
        }
        eprintln!("C35 {mode} confirmed without router launch");
        return Ok(());
    }
    if mode == "uncertain" {
        inject_auto_attach_producer_fault_for_test("after_spawn");
        assert!(retry().is_err());
        let (observed, pending) = snapshot()?;
        assert_eq!(observed.caller.participant_id, cut.caller.participant_id);
        assert_eq!(pending.obligations, interrupted.obligations);
        assert!(pending.obligations[0].is_auto_attach_claimed());
    }
    let outcome = retry()?;
    let mut helper = launched.try_recv().ok();
    if let Some(actor) = actor {
        resume(actor)?;
    }
    let (current, ledger) = snapshot()?;
    let row = &ledger.obligations[0];
    assert_eq!(
        current.authority.lifecycle_posture,
        HostSessionPostureV1::ActiveAttached
    );
    assert_ne!(current.caller.participant_id, source.caller.participant_id);
    if cut.caller.participant_id != source.caller.participant_id {
        assert_eq!(current.caller.participant_id, cut.caller.participant_id);
    }
    assert_eq!(
        row.attach_state,
        if manual {
            OrchestrationObligationAttachState::Superseded
        } else {
            OrchestrationObligationAttachState::Satisfied
        }
    );
    assert_eq!(row.attach_attempt_count, u64::from(mode != "manual_first"));
    assert_eq!(row.review_state, before.obligations[0].review_state);
    assert!(row.is_pending());
    let root = refresh()?.selection.held_authority().read_a12b_root()?;
    let applied = root
        .successor_transition_intent_map
        .values()
        .filter(|intent| {
            matches!(
                intent.state,
                HostSessionTransitionIntentStateV3::Applied { .. }
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(applied.len(), 1);
    let intent = applied[0];
    assert_eq!(
        intent.target_authoritative_participant_id,
        current.caller.participant_id
    );
    assert!(intent.transition_input_ref.is_none());
    assert_eq!(
        intent.caller.kind,
        if manual {
            HostSessionTransitionCallerKindV1::PublicCli
        } else {
            HostSessionTransitionCallerKindV1::RouterAutoAttach
        }
    );
    let receipt_file = home
        .join("obligation-ledger")
        .join(session)
        .join("auto-attach-settlements/blocker.json");
    assert_eq!(
        row.attach_completion_reason.as_deref(),
        Some(if manual {
            MANUAL_REATTACH_ATTACH_RESTORED_REASON
        } else {
            ROUTER_AUTO_ATTACH_RESTORED_REASON
        })
    );
    assert_eq!(receipt_file.is_file(), !manual);
    if stage == "after_target" {
        if mode == "historical" {
            assert_eq!(ledger.obligations[2..], before.obligations[2..]);
        }
        let receipt: serde_json::Value = serde_json::from_slice(&fs::read(&receipt_file)?)?;
        assert_eq!(
            receipt["result"]["superseded_obligation_ids"],
            serde_json::json!(["sibling"])
        );
        let sibling = ledger
            .obligations
            .iter()
            .find(|r| r.obligation_id == "sibling")
            .unwrap();
        if mode == "later_arrival" {
            let later = ledger
                .obligations
                .iter()
                .find(|r| r.obligation_id == "later")
                .unwrap();
            assert!(later.is_auto_attach_eligible());
            assert_eq!(later.attach_attempt_count, 0);
        }
        assert_eq!(
            sibling.attach_state,
            OrchestrationObligationAttachState::Superseded
        );
        assert_eq!(sibling.review_state, before.obligations[1].review_state);
        assert!(sibling.is_pending());
        assert_eq!(sibling.updated_at, row.updated_at);
        if mode == "later_arrival" {
            let original = fs::read(&receipt_file)?;
            assert_eq!(
                receipt["authority_observation"]["root_revision"],
                cut.observation.root_revision
            );
            let mut changed = receipt;
            changed["result"]["superseded_obligation_ids"] = serde_json::json!([]);
            fs::write(&receipt_file, serde_json::to_vec_pretty(&changed)?)?;
            assert!(retry().is_err());
            assert_eq!(snapshot()?.1, ledger);
            fs::write(&receipt_file, original)?;
        }
    }
    if matches!(mode, "after_acceptance" | "accepted_loss") {
        // A once-valid helper plan can no longer pass with a settled claim.
        let selected = refresh()?;
        let authority = selected.selection.held_authority();
        let lease = read_auto_attach_lease_candidate(store, authority, &root, intent)?;
        let plan = project_applied_auto_attach_launch_plan(
            store,
            authority,
            intent.clone(),
            lease,
            "blocker",
            ORDINARY_ROUTER,
        )?;
        assert!(control::encode_ordinary_successor_helper_envelope(
            &selected.selection,
            &selected.install_context,
            &plan,
        )
        .is_err());
    }
    let expect_launch = !manual
        && !matches!(
            mode,
            "after_spawn"
                | "after_acceptance"
                | "after_settlement"
                | "router_wins"
                | "partial_settlement"
                | "later_arrival"
                | "historical"
                | "accepted_loss"
        );
    assert_eq!(helper.is_some(), expect_launch);
    if let Some(ref mut child) = helper {
        let SessionAutoAttachExecution::Attached { receipt, .. } = &outcome.execution else {
            anyhow::bail!("expected recovered launch")
        };
        // Zero is the existing joined-launch receipt, never a second child.
        assert_eq!(
            receipt.helper_pid,
            if mode == "uncertain" { 0 } else { child.id() }
        );
        assert!(child.try_wait()?.is_none());
    }
    assert!(original.selection.revalidate().is_err());
    assert!(matches!(
        retry()?.execution,
        SessionAutoAttachExecution::NoCandidate { .. }
    ));
    assert_eq!(snapshot()?.1, ledger);
    if let Some(mut child) = helper {
        child.kill()?;
        child.wait()?;
    }
    eprintln!("C3.3 verified {mode}, one owner, no repeated launch");
    Ok(())
}
