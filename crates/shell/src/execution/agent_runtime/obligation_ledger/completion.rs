use super::*;
use crate::execution::agent_runtime::world_work_execution_supervisor::WorldWorkJournalEntryV1;
use substrate_common::agent_events::RuntimeEventIdentityV1;

pub(super) const SOURCE: &str = "world_work_terminal";
const WORKER_SOURCE: &str = "world_work_execution_supervisor";
pub(crate) const REVIEWED_FORK_REQUEST_PREFIX: &str = "fork-from-obligation-";

#[derive(Serialize)]
pub(crate) struct WorldCompletionInboxRowV1 {
    pub(crate) obligation_id: String,
    kind: OrchestrationObligationKind,
    review_state: OrchestrationObligationReviewState,
    pub(crate) summary: String,
    pub(crate) acceptance_record_id: String,
    accepted_work_identity: AcceptedWorldWorkIdentityV1,
    #[serde(flatten)]
    detail: InboxEventV1,
}

#[derive(Serialize)]
#[serde(untagged)]
enum InboxEventV1 {
    Attention {
        worker_event: RuntimeEventIdentityV1,
    },
    Completion {
        terminal_event: RuntimeEventIdentityV1,
        exit_code: i32,
        answer_event: Option<RuntimeEventIdentityV1>,
    },
    ForkIntent {
        worker_event: RuntimeEventIdentityV1,
        fork_intent: WorkerForkIntentV1,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkerForkIntentV1 {
    reason: String,
    goal: String,
    context_handoff_summary: String,
}

pub(crate) fn read_inbox(
    store: &AgentRuntimeStateStore,
    selection: &crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1,
    authorize: impl Fn(&WorldWorkAcceptanceRecordV1, &str) -> Result<()>,
) -> Result<Vec<WorldCompletionInboxRowV1>> {
    read_selected_inbox(
        store,
        selection,
        None,
        authorize,
        |_, _, obligation, detail| {
            let source = obligation
                .source_journal_event
                .as_ref()
                .context("inbox receipt absent")?;
            Ok(WorldCompletionInboxRowV1 {
                obligation_id: obligation.obligation_id,
                kind: obligation.kind,
                review_state: obligation.review_state,
                summary: obligation.summary,
                acceptance_record_id: source.acceptance_record_id.clone(),
                accepted_work_identity: source.accepted_work_identity.clone(),
                detail,
            })
        },
    )
}

fn read_selected_inbox<T>(
    store: &AgentRuntimeStateStore,
    selection: &crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1,
    obligation_id: Option<&str>,
    authorize: impl Fn(&WorldWorkAcceptanceRecordV1, &str) -> Result<()>,
    project: impl Fn(
        &crate::execution::agent_runtime::host_session_authority::facade::OrdinarySelectionReadSourceV1,
        &crate::execution::agent_runtime::host_session_authority::store::AcceptedWorkAuthorityPhysicalSnapshotV1,
        OrchestrationObligationRecord,
        InboxEventV1,
    ) -> Result<T>,
) -> Result<Vec<T>> {
    use crate::execution::agent_runtime::{
        state_store::authenticate_ordinary_world_work_session_cut_v1,
        world_work_execution_supervisor::decode_ordinary_accepted_observation,
    };
    let session = selection.original_session_id();
    let obligations = store.list_obligations(session)?;
    selection.with_ordinary_inspection_sources_v1(|context, facts| {
        let current = &facts.current;
        let world = current
            .authority
            .world_binding
            .as_ref()
            .context("inbox World binding absent")?;
        anyhow::ensure!(
            context.orchestration_session_id == session
                && context.selections.requested.placement
                    == transport_api_types::AgentSelectionPlacementV1::World
                && context.selections.native.placement
                    == transport_api_types::AgentSelectionPlacementV1::Host
                && current.caller.descriptor.backend_id == context.selections.native.backend_id,
            "World completion inbox requires an exact Host and World session"
        );
        facts.with_accepted_control_sources(|snapshot, supervisor, verify| -> Result<_> {
            let accepted =
                authenticate_ordinary_world_work_session_cut_v1(snapshot, session, world)?;
            let inspect = |receipt: &WorldWorkAcceptanceRecordV1| {
                anyhow::ensure!(
                    current
                        .authority
                        .authoritative_participant_lineage
                        .contains(&receipt.caller_participant_id)
                        && receipt.caller_backend_id == current.caller.descriptor.backend_id
                        && receipt.target_backend_id == context.selections.requested.backend_id,
                    "inbox receipt is outside this Host lineage or selected backend"
                );
                authorize(receipt, &current.caller.participant_id)?;
                decode_ordinary_accepted_observation(snapshot, supervisor, receipt)
            };

            // Full listings must also account for missing rows. Reuse C1's
            // classification, keeping only display details between receipts.
            // Exact replies and Forks remain scoped to their selected record.
            let mut details = std::collections::BTreeMap::new();
            if obligation_id.is_none() {
                let mut stored: std::collections::BTreeMap<_, _> = obligations
                    .iter()
                    .filter(|row| row.has_c1_materialization_identity())
                    .map(|row| (row.obligation_id.as_str(), row))
                    .collect();
                for receipt in accepted.acceptances() {
                    let observation = inspect(receipt)?;
                    let expected = expected_retained_obligation_materialization_from_observation(
                        receipt,
                        &observation,
                    )?;
                    for notice in expected.projected_obligations {
                        let row = stored
                            .remove(notice.obligation_id.as_str())
                            .context("World inbox incomplete: missing ledger obligation")?;
                        anyhow::ensure!(
                            row.matches_c1_materialization_projection(&notice),
                            "World inbox obligation differs from its journal"
                        );
                        // The preview predates inspection custody. Verify mutable review
                        // state here too, including rows the visibility filter hides.
                        store.validate_world_inbox_row(row)?;
                        if is_world_inbox_row(row) {
                            let source = row
                                .source_journal_event
                                .as_ref()
                                .context("inbox receipt absent")?;
                            let detail = checked_inbox_event(row, receipt, &observation, source)?;
                            details.insert(notice.obligation_id, detail);
                        }
                    }
                }
                anyhow::ensure!(
                    stored.is_empty(),
                    "World inbox has unmatched ledger obligations"
                );
            }

            // Preserve ledger order and the recorded review disposition.
            let mut rows = Vec::new();
            for obligation in obligations.into_iter().filter(|obligation| {
                obligation_id.is_none_or(|id| obligation.obligation_id == id)
                    && (is_world_inbox_row(obligation)
                        || (obligation_id.is_some()
                            && !obligation.is_pending()
                            && obligation.ingress_source_kind.as_deref() == Some(WORKER_SOURCE)
                            && matches!(
                                obligation.kind,
                                OrchestrationObligationKind::ApprovalRequired
                                    | OrchestrationObligationKind::FollowUpRequired
                            )))
            }) {
                let detail = if obligation_id.is_some() {
                    let source = obligation
                        .source_journal_event
                        .as_ref()
                        .context("inbox receipt absent")?;
                    let receipt = accepted
                        .acceptances()
                        .iter()
                        .find(|record| record.acceptance_record_id == source.acceptance_record_id)
                        .context("inbox receipt is outside this exact session")?;
                    let review = store.validate_world_inbox_row(&obligation);
                    if obligation.kind == OrchestrationObligationKind::ForkRequest {
                        review.context("canonical worker Fork request is absent or changed")?;
                    } else {
                        review?;
                    }
                    checked_inbox_event(&obligation, receipt, &inspect(receipt)?, source)?
                } else {
                    details
                        .remove(&obligation.obligation_id)
                        .context("inbox notice outside checked ledger")?
                };
                rows.push(project(facts, snapshot, obligation, detail)?);
            }
            verify().map_err(|e| anyhow::anyhow!("World inbox source changed: {e:?}"))?;
            Ok(rows)
        })?
    })
}

// A typed reply is a single B1 submission for one journal-backed obligation.
// A resolution note alone never authorizes replay or a new submission.
pub(crate) fn check_worker_reply(
    store: &AgentRuntimeStateStore,
    selection: &crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1,
    request: &super::super::dispatch_contract::ValidatedWorldDispatchRequestV1,
    accepted: Option<&WorldWorkAcceptanceRecordV1>,
) -> Result<Option<(String, String, bool)>> {
    use super::super::dispatch_contract::{ApprovalResponseDecisionV1, WorldDispatchPayloadV1};
    let (id, thread, kind, disposition) = match &request.payload {
        WorldDispatchPayloadV1::WorkerContinueApprovalResponse(reply) => (
            &reply.approval_obligation_id,
            &reply.thread_id,
            OrchestrationObligationKind::ApprovalRequired,
            Some(match reply.decision {
                ApprovalResponseDecisionV1::Approve => {
                    ApprovalObligationCloseoutDisposition::Resolve
                }
                ApprovalResponseDecisionV1::Deny => ApprovalObligationCloseoutDisposition::Dismiss,
            }),
        ),
        WorldDispatchPayloadV1::WorkerContinueClarificationResponse(reply) => (
            &reply.follow_up_obligation_id,
            &reply.thread_id,
            OrchestrationObligationKind::FollowUpRequired,
            None,
        ),
        _ => return Ok(None),
    };
    let target = request
        .target_participant_id
        .as_deref()
        .context("worker reply target absent")?;
    let mut rows = read_selected_inbox(
        store,
        selection,
        Some(id),
        |receipt, caller| {
            anyhow::ensure!(
                caller == request.caller_participant_id
                    && receipt.caller_participant_id == caller
                    && receipt.target_backend_id == request.target_backend_id
                    && matches!(&receipt.work_identity, AcceptedWorldWorkIdentityV1::RetainedTurn {
                    target_participant_id, ..} if target_participant_id == target),
                "worker reply belongs to another caller or worker"
            );
            Ok(())
        },
        |facts, _, row, detail| {
            let observation = &facts.current.observation;
            let source_thread = row
                .payload
                .as_ref()
                .and_then(|p| p.get("thread_id"))
                .and_then(Value::as_str)
                .context("missing worker reply thread")?
                .to_owned();
            anyhow::ensure!(
                matches!(detail, InboxEventV1::Attention { .. })
                    && row.kind == kind
                    && row.source_participant_id.as_deref() == Some(target)
                    && row.authority_store_id.as_ref() == Some(&observation.authority_store_id)
                    && row.world_id.as_ref() == Some(&request.world_id)
                    && row.world_generation == Some(request.world_generation)
                    && thread.as_ref().is_none_or(|t| t == &source_thread),
                "worker reply does not match its obligation, World or thread"
            );
            Ok((observation.clone(), row, source_thread))
        },
    )?;
    let (observation, mut row, source_thread) =
        rows.pop().context("worker reply obligation absent")?;
    anyhow::ensure!(rows.is_empty(), "ambiguous worker reply obligation");
    let pending = row.is_pending();
    let storage = store.bind_post_hsa_obligation_ledger_storage(&observation)?;
    let mut transaction = storage.begin_transaction()?;
    transaction.verify_post_hsa_authority_binding(&observation, None)?;
    let session = &observation.orchestration_session_id;
    let source = row
        .source_journal_event
        .as_ref()
        .context("missing reply source")?
        .acceptance_record_id
        .clone();
    let filename = format!("{id}.json");
    let path = &["acceptances", source.as_str(), "obligations", &filename];
    let expected = serde_json::to_vec_pretty(&row)?;
    let prefix = "Host reply accepted by ";
    let note = accepted.map(|record| format!("{prefix}{}", record.acceptance_record_id));
    if !pending {
        let previous = row
            .resolution_note
            .as_deref()
            .context("worker obligation already closed")?;
        anyhow::ensure!(
            row.state == OrchestrationObligationState::Resolved
                && row.review_state
                    == disposition.map_or(OrchestrationObligationReviewState::Resolved, |d| d
                        .review_state())
                && !row.attention_required
                && previous.starts_with(prefix)
                && note.as_deref().is_none_or(|value| previous == value),
            "worker obligation already has a different disposition"
        );
    }
    if let Some(note) = note.filter(|_| pending) {
        let now = Utc::now();
        if matches!(
            row.attach_state,
            OrchestrationObligationAttachState::Eligible
                | OrchestrationObligationAttachState::Claimed
        ) {
            row.mark_attach_superseded("Host reply accepted", now);
        }
        match disposition {
            Some(d) => row.mark_approval_response_closed(d, Some(note), now),
            None => row.mark_clarification_response_closed(Some(note), now),
        }
        row.validate()?;
        transaction.replace_post_hsa_obligation_ledger_file(
            observation.root_revision,
            session,
            path,
            &expected,
            &serde_json::to_vec_pretty(&row)?,
        )?;
    } else {
        let actual = transaction.read_post_hsa_obligation_ledger_file(
            observation.root_revision,
            session,
            path,
        )?;
        anyhow::ensure!(
            actual.as_ref() == Some(&expected),
            "worker obligation absent or changed"
        );
    }
    transaction.finish()?;
    Ok(Some((format!("reply-to-{id}"), source_thread, pending)))
}

pub(crate) const REVIEW_NOTE_PREFIX: &str = "Host accepted worker Fork and created ";

pub(crate) fn require_reviewed_fork_source(
    store: &AgentRuntimeStateStore,
    selection: &crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1,
    obligation_id: &str,
    target_participant_id: &str,
) -> Result<()> {
    store.verify_or_settle_worker_fork_request(
        selection,
        obligation_id,
        target_participant_id,
        None,
    )
}

// Resolve the journal event and (for settlement or an exact retry) the registered
// Fork from one original selection. A resolution note is never proof of a child.
pub(crate) fn checked_worker_fork_request(
    store: &AgentRuntimeStateStore,
    selection: &crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1,
    obligation_id: &str,
    source: &str,
    outcome: Option<&crate::execution::agent_runtime::dispatch_contract::ForkWorldWorkerOutcomeV1>,
) -> Result<(AuthorityObservationV1, OrchestrationObligationRecord)> {
    let mut rows = read_selected_inbox(
        store,
        selection,
        Some(obligation_id),
        |_, _| Ok(()),
        |facts, snapshot, row, detail| {
            // list_obligations already validated each record and refused duplicate
            // IDs across the session. The selected row has not been mutated.
            let current = &facts.current;
            let world = current
                .authority
                .world_binding
                .as_ref()
                .context("Fork World absent")?;
            anyhow::ensure!(
                row.kind == OrchestrationObligationKind::ForkRequest
                    && matches!(detail, InboxEventV1::ForkIntent { .. })
                    && row.authority_store_id.as_ref()
                        == Some(&current.observation.authority_store_id)
                    && row.source_participant_id.as_deref() == Some(source)
                    && row.world_id.as_ref() == Some(&world.world_id)
                    && row.world_generation == Some(world.world_generation)
                    && row
                        .source_journal_event
                        .as_ref()
                        .is_some_and(|event| matches!(
                            &event.accepted_work_identity,
                            AcceptedWorldWorkIdentityV1::RetainedTurn { target_participant_id, .. }
                                if target_participant_id == source
                        )),
                "worker Fork obligation belongs to a different source or review"
            );
            let mut child = outcome.map(|fork| fork.child_participant_id.as_str());
            if !row.is_pending() {
                let settled = row
                    .resolution_note
                    .as_deref()
                    .and_then(|s| s.strip_prefix(REVIEW_NOTE_PREFIX))
                    .context("worker Fork review already has a different disposition")?;
                anyhow::ensure!(
                    row.review_state == OrchestrationObligationReviewState::Resolved
                        && !row.attention_required
                        && child.is_none_or(|id| id == settled),
                    "worker Fork review already has a different disposition"
                );
                child = Some(settled);
            }
            if let Some(child) = child {
                use crate::execution::agent_runtime::retained_worker_runtime::{
                    read_ordinary_retained_worker_from_sources_v1, OrdinaryRetainedWorkerReadV1,
                };
                let session = selection.original_session_id();
                use crate::execution::orchestrator_world_dispatch::ordinary_start_selection_carrier;
                let start = ordinary_start_selection_carrier(selection)?;
                facts.with_fork_admission(|admission, keys| -> Result<()> {
                    let worker = read_ordinary_retained_worker_from_sources_v1(
                        snapshot, admission, keys, session, world, child, &start,
                    )?;
                    let OrdinaryRetainedWorkerReadV1::Fork {
                        ref record,
                        registration: Some(ref registration),
                        native_bootstrap_completed: true,
                        ..
                    } = worker
                    else {
                        anyhow::bail!("worker Fork lacks checked completion or registration");
                    };
                    let activation = &record.activation;
                    anyhow::ensure!(
                        activation.request_id
                            == format!("{REVIEWED_FORK_REQUEST_PREFIX}{obligation_id}")
                            && activation.idempotency_key == activation.request_id
                            && activation.source_participant_id.as_deref() == Some(source)
                            && activation.caller_participant_id == current.caller.participant_id
                            && activation.retained_participant_id == child
                            && outcome.is_none_or(|fork| fork.orchestration_session_id == session
                                && fork.orchestrator_participant_id
                                    == activation.caller_participant_id
                                && fork.target_backend_id == activation.target_backend_id
                                && fork.world_id == world.world_id
                                && fork.world_generation == world.world_generation),
                        "worker Fork registration differs from the reviewed request"
                    );
                    let graph =
                        facts.retained_target_graph(&registration.registration_id, child)?;
                    worker.validate_inspected_graph(&graph)?;
                    Ok(())
                })??;
            }
            Ok((current.observation.clone(), row))
        },
    )?;
    let result = rows.pop().context("exact worker Fork obligation absent")?;
    anyhow::ensure!(rows.is_empty(), "ambiguous worker Fork obligation");
    Ok(result)
}

fn is_world_inbox_row(row: &OrchestrationObligationRecord) -> bool {
    row.ingress_source_kind.as_deref() == Some(SOURCE)
        || (row.ingress_source_kind.as_deref() == Some(WORKER_SOURCE)
            && row.attention_required
            && matches!(
                row.kind,
                OrchestrationObligationKind::FollowUpRequired
                    | OrchestrationObligationKind::ApprovalRequired
                    | OrchestrationObligationKind::Blocked
            ))
        || (row.ingress_source_kind.as_deref() == Some(WORKER_SOURCE)
            && matches!(
                row.kind,
                OrchestrationObligationKind::ForkRequest
                    | OrchestrationObligationKind::ForkRecommendation
            )
            && row
                .payload
                .as_ref()
                .and_then(|value| value.pointer("/payload/fork_intent"))
                .is_some())
}

fn checked_inbox_event(
    obligation: &OrchestrationObligationRecord,
    receipt: &WorldWorkAcceptanceRecordV1,
    observation: &WorldWorkExecutionObservationV1,
    source: &SupervisorJournalEventRefV1,
) -> Result<InboxEventV1> {
    let identity = RuntimeEventIdentityV1 {
        event_id: source.event_id.clone(),
        event_sequence: source.event_sequence,
    };
    if obligation.ingress_source_kind.as_deref() == Some(SOURCE) {
        let entry = observation
            .journal
            .last()
            .context("inbox terminal journal absent")?;
        let expected =
            project(receipt, observation, entry)?.context("inbox terminal source unresolved")?;
        anyhow::ensure!(
            obligation.matches_c1_materialization_projection(&expected),
            "World inbox completion differs from its checked source"
        );
        let payload = CompletionPayloadV1::decode(obligation)?;
        return Ok(InboxEventV1::Completion {
            terminal_event: identity,
            exit_code: payload.exit_code,
            answer_event: payload.answer_event,
        });
    }
    let entry = observation
        .journal
        .iter()
        .find(|entry| {
            entry.frame_identity.frame_sequence == source.frame_sequence
                && entry.event_identity.as_ref() == Some(&identity)
        })
        .context("inbox worker message absent from its exact receipt")?;
    let ExecuteStreamFrame::Event { event, .. } = entry.decode_for_c1(&observation.claim)? else {
        anyhow::bail!("World inbox worker message differs from its checked source");
    };
    let expected = materialize_retained_worker_event(
        receipt,
        &observation.claim,
        &entry.frame_identity,
        &identity,
        &event,
    )?
    .projected_obligation
    .context("inbox worker message has no obligation")?;
    anyhow::ensure!(
        obligation.matches_c1_materialization_projection(&expected),
        "World inbox worker message differs from its checked obligation"
    );
    if matches!(
        obligation.kind,
        OrchestrationObligationKind::FollowUpRequired
            | OrchestrationObligationKind::ApprovalRequired
            | OrchestrationObligationKind::Blocked
    ) {
        anyhow::ensure!(
            expected.attention_required
                && (obligation.attention_required || !obligation.is_pending()),
            "worker message is not checked attention"
        );
        return Ok(InboxEventV1::Attention {
            worker_event: identity,
        });
    }
    let worker = event.worker_event.context("inbox worker intent absent")?;
    let fork_intent = serde_json::from_value(
        worker
            .payload
            .get("fork_intent")
            .cloned()
            .context("typed worker Fork intent absent")?,
    )?;
    Ok(InboxEventV1::ForkIntent {
        worker_event: identity,
        fork_intent,
    })
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CompletionPayloadV1 {
    schema_version: u32,
    pub(super) exit_code: i32,
    pub(super) answer_event: Option<RuntimeEventIdentityV1>,
}

impl CompletionPayloadV1 {
    fn kind(&self) -> OrchestrationObligationKind {
        match (self.exit_code, self.answer_event.is_some()) {
            (0, true) => OrchestrationObligationKind::ResultAvailable,
            (0, false) => OrchestrationObligationKind::TaskCompleted,
            _ => OrchestrationObligationKind::TaskFailed,
        }
    }

    pub(super) fn decode(notice: &OrchestrationObligationRecord) -> Result<Self> {
        let source = notice
            .source_journal_event
            .as_ref()
            .context("completion source absent")?;
        let data: Self = serde_json::from_value(
            notice
                .payload
                .as_ref()
                .context("completion payload absent")?
                .clone(),
        )?;
        anyhow::ensure!(
            notice.ingress_source_kind.as_deref() == Some(SOURCE)
                && data.schema_version == 1
                && !notice.attention_required
                && notice.attach_state == OrchestrationObligationAttachState::NotEligible
                && notice.kind == data.kind(),
            "invalid passive World completion projection"
        );
        if let Some(answer) = data.answer_event.as_ref() {
            answer.validate().map_err(anyhow::Error::msg)?;
            anyhow::ensure!(
                data.exit_code == 0 && answer.event_sequence < source.event_sequence,
                "completion answer must precede its successful terminal"
            );
        }
        Ok(data)
    }
}

pub(super) fn record_commitment(
    store: &str,
    session: &str,
    caller: &str,
    source: &SupervisorJournalEventRefV1,
    obligation_id: &str,
    revision: u64,
) -> Result<AuthorityObjectCommitmentV1> {
    Ok(AuthorityObjectCommitmentV1::CanonicalSha256 {
        digest_hex: canonical_sha256(&serde_json::json!({
            "schema_version": 1,
            "kind": SOURCE,
            "authority_store_id": store,
            "orchestration_session_id": session,
            "authoritative_participant_id": caller,
            "source_journal_event": source,
            "obligation_id": obligation_id,
            "obligation_revision": revision,
        }))?,
    })
}

pub(super) fn project(
    acceptance: &WorldWorkAcceptanceRecordV1,
    observation: &WorldWorkExecutionObservationV1,
    terminal_entry: &WorldWorkJournalEntryV1,
) -> Result<Option<OrchestrationObligationRecord>> {
    let Some(terminal) = observation
        .terminal
        .as_ref()
        .filter(|_| observation.interruption.is_none())
    else {
        return Ok(None);
    };
    anyhow::ensure!(
        observation.claim.matches_acceptance(acceptance)
            && terminal_entry.frame_identity == terminal.frame_identity
            && terminal_entry.event_identity.as_ref() == Some(&terminal.event_identity)
            && terminal_entry.terminal_identity.as_ref() == Some(&terminal.terminal_identity)
            && terminal.span_id == observation.claim.runtime_submission_id,
        "completion terminal must join the exact accepted World receipt"
    );
    let ExecuteStreamFrame::Exit { exit, span_id, .. } =
        terminal_entry.decode_for_c1(&observation.claim)?
    else {
        anyhow::bail!("World completion requires a checked terminal frame");
    };
    anyhow::ensure!(
        exit == terminal.exit_code && span_id == terminal.span_id,
        "World completion terminal outcome changed"
    );
    let hash = format!(
        "{:x}",
        Sha256::digest(&terminal_entry.canonical_ndjson_bytes)
    );
    let source = SupervisorJournalEventRefV1 {
        schema_version: 1,
        journal_entry_id: format!(
            "wwje_{}",
            canonical_sha256(&(
                &acceptance.acceptance_record_id,
                &terminal.frame_identity,
                &terminal.event_identity
            ))?
        ),
        acceptance_record_id: acceptance.acceptance_record_id.clone(),
        acceptance_record_revision: acceptance.record_revision,
        accepted_work_identity: acceptance.work_identity.clone(),
        stream_id: terminal.frame_identity.stream_id.clone(),
        frame_sequence: terminal.frame_identity.frame_sequence,
        event_id: terminal.event_identity.event_id.clone(),
        event_sequence: terminal.event_identity.event_sequence,
        transport_event_commitment: AuthorityObjectCommitmentV1::CanonicalSha256 {
            digest_hex: hash,
        },
    };
    let payload = CompletionPayloadV1 {
        schema_version: 1,
        exit_code: terminal.exit_code,
        answer_event: observation
            .completed_answer()?
            .map(|answer| answer.answer_event),
    };
    let family = match &acceptance.work_identity {
        AcceptedWorldWorkIdentityV1::EphemeralTask { .. } => "World task",
        AcceptedWorldWorkIdentityV1::RetainedTurn { .. } => "World worker turn",
    };
    let description = match payload.kind() {
        OrchestrationObligationKind::ResultAvailable => format!("{family} completed with a result"),
        OrchestrationObligationKind::TaskCompleted => format!("{family} completed"),
        _ => format!("{family} ended with status {}", payload.exit_code),
    };
    let id = format!("obl_completion_{}", canonical_sha256(&source)?);
    let mut record = OrchestrationObligationRecord::new(
        &acceptance.orchestration_session_id,
        &id,
        payload.kind(),
        description,
    );
    let recorded = source
        .event_id
        .strip_prefix("evt_")
        .and_then(|value| uuid::Uuid::parse_str(value).ok())
        .and_then(|value| value.get_timestamp())
        .and_then(|value| {
            let (seconds, nanos) = value.to_unix();
            DateTime::from_timestamp(i64::try_from(seconds).ok()?, nanos)
        })
        .unwrap_or(acceptance.runtime_acceptance.observed_at);
    record.created_at = recorded;
    record.updated_at = recorded;
    record.authority_store_id = Some(acceptance.authority_store_id.clone());
    record.authoritative_participant_id = Some(acceptance.caller_participant_id.clone());
    record.obligation_revision = Some(1);
    record.canonical_record_commitment = Some(record_commitment(
        &acceptance.authority_store_id,
        &acceptance.orchestration_session_id,
        &acceptance.caller_participant_id,
        &source,
        &id,
        1,
    )?);
    record.causation_event_id = Some(source.event_id.clone());
    record.causation_request_id = Some(acceptance.request_id.clone());
    if let AcceptedWorldWorkIdentityV1::RetainedTurn {
        target_participant_id,
        message_id,
        ..
    } = &acceptance.work_identity
    {
        record.source_participant_id = Some(target_participant_id.clone());
        record.causation_message_id = Some(message_id.clone());
    }
    record.ingress_source_kind = Some(SOURCE.into());
    record.ingress_source_id = Some(source.journal_entry_id.clone());
    record.ingress_received_at = Some(recorded);
    record.target_backend_id = Some(acceptance.caller_backend_id.clone());
    record.world_id = Some(acceptance.world_id.clone());
    record.world_generation = Some(acceptance.world_generation);
    record.source_journal_event = Some(source);
    let data = serde_json::to_value(payload)?;
    record.payload_commitment = Some(obligation_payload_commitment(&data)?);
    record.payload = Some(data);
    record.validate()?;
    Ok(Some(record))
}

pub(crate) fn authorize_inspection(
    selected: &crate::AuthenticatedOrdinarySelectionV1,
    receipt: &WorldWorkAcceptanceRecordV1,
    caller: &str,
) -> Result<()> {
    use crate::execution::agent_runtime::dispatch_contract::{
        WorkerInspectPayloadV1, WorldDispatchActionV1, WorldDispatchModeV1, WorldDispatchPayloadV1,
        WorldDispatchRequestV1,
    };
    let (mode, task, worker) = match &receipt.work_identity {
        AcceptedWorldWorkIdentityV1::EphemeralTask { task_run_id } => (
            WorldDispatchModeV1::Ephemeral,
            Some(task_run_id.clone()),
            None,
        ),
        AcceptedWorldWorkIdentityV1::RetainedTurn {
            target_participant_id,
            ..
        } => (
            WorldDispatchModeV1::Retained,
            None,
            Some(target_participant_id.clone()),
        ),
    };
    let request = WorldDispatchRequestV1 {
        request_id: Some("world-completion-inbox".into()),
        idempotency_key: Some("world-completion-inbox".into()),
        orchestration_session_id: Some(receipt.orchestration_session_id.clone()),
        caller_participant_id: Some(caller.into()),
        action: WorldDispatchActionV1::InspectWorldWorker,
        mode,
        target_backend_id: Some(receipt.target_backend_id.clone()),
        task_run_id: task,
        target_participant_id: worker,
        world_id: Some(receipt.world_id.clone()),
        world_generation: Some(receipt.world_generation),
        dispatch_policy_narrowing: None,
        payload: WorldDispatchPayloadV1::WorkerInspect(WorkerInspectPayloadV1::default()),
    }
    .validate()?;
    let policy = crate::execution::policy_model::resolve_effective_policy_for_bootstrap_home(
        std::path::Path::new(selected.workspace_root()),
        &selected.held_authority().bootstrap_home(),
    )?;
    crate::execution::orchestrator_world_dispatch::enforce_world_dispatch_read_or_effect_policy(
        &request, &policy,
    )
}

/// Read-only scheduling cut. No choice, message, or unaccepted proposal
/// substitutes for a receipt and its authenticated supervisor observation.
pub(in crate::execution::agent_runtime) fn inspect_continuation_snapshot(
    selection: &crate::AuthenticatedOrdinarySelectionV1,
    assignments: &std::collections::BTreeMap<String, super::super::host_continuation::Binding>,
) -> Result<super::super::host_continuation::Snapshot> {
    use super::super::{
        host_continuation::{Ready, Snapshot},
        state_store::authenticate_ordinary_world_work_session_cut_v1,
        world_work_execution_supervisor::decode_ordinary_accepted_observation,
    };
    let session = selection.original_session_id();
    let store = AgentRuntimeStateStore::new()?;
    let obligations = store.list_obligations(session)?;
    selection.with_ordinary_inspection_sources_v1(|context, facts| {
        let current = &facts.current;
        let world = current.authority.world_binding.as_ref()
            .context("missing continuation World")?;
        use transport_api_types::AgentSelectionPlacementV1::{Host, World};
        anyhow::ensure!(
            context.orchestration_session_id == session
                && selection.original_world_binding() == Some((&world.world_id, world.world_generation))
                && context.selections.native.placement == Host
                && context.selections.requested.placement == World
                && current.caller.descriptor.backend_id == context.selections.native.backend_id,
            "continuation Host or World changed"
        );
        facts.with_accepted_control_sources(|snapshot, supervisor, verify| -> Result<_> {
            let accepted = authenticate_ordinary_world_work_session_cut_v1(snapshot, session, world)?;
            let mut result = Snapshot::default();
            for receipt in accepted.acceptances() {
                let id = &receipt.acceptance_record_id;
                let Some(binding) = assignments.get(id) else {
                    continue;
                };
                anyhow::ensure!(
                    binding.request == receipt.request_id
                        && binding.caller == receipt.caller_participant_id
                        && current
                            .authority
                            .authoritative_participant_lineage
                            .contains(&binding.caller)
                        && receipt.caller_backend_id == current.caller.descriptor.backend_id
                        && receipt.target_backend_id == context.selections.requested.backend_id,
                    "continuation receipt changed"
                );
                let observation = decode_ordinary_accepted_observation(snapshot, supervisor, receipt)?;
                if observation.interruption.is_some() {
                    continue;
                }
                let mut terminal = false;
                for row in &obligations {
                    let Some(source) = row
                        .source_journal_event
                        .as_ref()
                        .filter(|s| s.acceptance_record_id == *id)
                    else {
                        continue;
                    };
                    let urgent = matches!(
                        row.kind,
                        OrchestrationObligationKind::FollowUpRequired
                            | OrchestrationObligationKind::ApprovalRequired
                            | OrchestrationObligationKind::Blocked
                    );
                    if !urgent && row.ingress_source_kind.as_deref() != Some(SOURCE) {
                        continue;
                    }
                    let detail = checked_inbox_event(row, receipt, &observation, source)?;
                    let exit = match &detail {
                        InboxEventV1::Completion { exit_code, .. } => {
                            terminal = true;
                            Some(*exit_code)
                        }
                        InboxEventV1::Attention { .. } => None,
                        _ => continue,
                    };
                    if row.state != OrchestrationObligationState::Pending
                        || row.review_state != OrchestrationObligationReviewState::Unread
                        || !binding.grant.trigger.accepts(exit, urgent)
                    {
                        continue;
                    }
                    authorize_inspection(selection, receipt, &current.caller.participant_id)?;
                    let answer = if urgent {
                        None
                    } else {
                        observation.completed_answer()?
                    };
                    let data = serde_json::json!({
                        "obligation_id":row.obligation_id,"acceptance_record_id":id,
                        "work":receipt.work_identity,"world_id":receipt.world_id,"world_generation":receipt.world_generation,
                        "kind":row.kind,"event":detail,"answer":answer,
                        "attention":if urgent{row.payload.as_ref()}else{None}
                    });
                    result.ready.push(Ready {
                        id: row.obligation_id.clone(),
                        receipt: id.clone(),
                        at: row.created_at.timestamp_millis(),
                        urgent,
                        data,
                    });
                }
                if !terminal {
                    result.pending.insert(id.clone());
                }
            }
            verify().map_err(|e| anyhow::anyhow!("continuation sources changed: {e:?}"))?;
            Ok(result)
        })?
    })
}
