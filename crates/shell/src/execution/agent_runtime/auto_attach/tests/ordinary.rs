//! The public CLI fixture starts a genuine Host in a home owned by this child.
//! Only a session ID comes back. No caller-supplied authority path is writable.
use super::*;
use crate::execution::{agent_runtime::control, install_bootstrap};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;

#[test]
#[ignore = "driven by test_ordinary_router_attach_boundary in the private Linux fixture"]
fn test_ordinary_router_claim_witness() -> Result<()> {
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
    let selection = control::recover_ordinary_public_selection(&install_context, session)?;
    let ordinary = OrdinaryAutoAttachAuthorityV1 {
        selection,
        install_context,
    };
    control::revalidate_ordinary_public_reattach_permission(&ordinary.selection)?;
    let store = AgentRuntimeStateStore::new()?;
    assert_eq!(state_store_authority_home(&store)?, home);
    let context = resolve_post_hsa_auto_attach_authority_context(&store, session)?
        .context("current HSA session")?;
    assert_eq!(context.posture, HostSessionPostureV1::ParkedResumable);
    assert_eq!(
        context.observation,
        ordinary.selection.revalidate_current()?.observation
    );
    assert!(context.world_binding.is_none());
    seed_participant_auto_attach_ledger(
        &store,
        session,
        context.active_participant_id.clone(),
        context.observation.authority_revision,
        &[(ID, OrchestrationObligationKind::Blocked)],
    );
    let snapshot = || capture_post_hsa_auto_attach_ledger_snapshot(&store, &context.observation);
    let before = snapshot()?;
    assert_eq!(before.obligations.len(), 1);
    let policy = crate::execution::policy_model::resolve_effective_policy_for_bootstrap_home(
        Path::new(&context.workspace_root),
        &ordinary.selection.held_authority().bootstrap_home(),
    )?;
    ensure_router_auto_attach_allowed(&policy, &before.obligations[0])?;
    let root = home.join("authority-v1/state-root-v1.json");
    let parked = fs::read(&root)?;
    let refusal = execute_ordinary_router_auto_attach_for_session(
        &store, &ordinary, session, OWNER, false, false,
    )
    .unwrap_err();
    assert!(refusal
        .to_string()
        .starts_with("ordinary_current_run_verifier_unavailable"));
    assert_eq!(before, snapshot()?);
    assert_eq!(parked, fs::read(&root)?);
    eprintln!("C3 parked opt-in refusal preserved authority and ledger");

    // Only change the local projection. Neither an absent handle nor two
    // matching handles provide evidence for a new conversation.
    let native = {
        let authority = ordinary.selection.held_authority();
        let root = authority
            .read_a12b_root()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut source = ordinary.selection.revalidate_current()?;
        assert!(source.host_attach_contract.capabilities.session_resume);
        let native = exact_settled_auto_attach_start_continuity(authority, &root, &source)?;
        let handles = &mut source.authority.internal_resume_handle_refs;
        handles.extend_from_within(..);
        assert!(exact_settled_auto_attach_start_continuity(authority, &root, &source).is_err());
        source.authority.internal_resume_handle_refs.clear();
        assert!(exact_settled_auto_attach_start_continuity(authority, &root, &source).is_err());
        native
    };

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
    let plan = build_auto_attach_launch_plan(&store, session, ID, OWNER)?;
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
    let Err(refusal) = encode(&plan) else {
        anyhow::bail!("manual verifier accepted a router claim")
    };
    assert_eq!(
        refusal.to_string(),
        "selected helper source comparison refused"
    );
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
        "caller", "claim", "owner", "session", "native", "fresh", "world", "backend",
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
    eprintln!("C3 router intent and substitutions refused before transport");
    Ok(())
}
