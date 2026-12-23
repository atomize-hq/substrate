//! Durable no-replay custody for the exact original Host attached to a REPL.

use std::collections::BTreeMap;

use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

use super::{
    schema::{AuthorityObjectKindV1, AuthorityObjectRefV1, RuntimeBackendKindV1},
    store_schema::{StartTransactionRecordV1, StartTransactionStateV1, StateRootV3},
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AttachedReplTurnLedgerV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) parked_selection_sha256: Option<String>,
    source: RegisteredReplSourceV1,
    inaugural_terminal: CheckedReplTerminalV1,
    inputs: BTreeMap<String, AcceptedReplInputV1>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RegisteredReplSourceV1 {
    transaction_id: String,
    participant_id: String,
    backend_id: String,
    backend_kind: RuntimeBackendKindV1,
    run_id: String,
    application_ref: AuthorityObjectRefV1,
    registration_ref: AuthorityObjectRefV1,
    registration_revision: u64,
    native_session_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct AcceptedReplInputV1 {
    prompt_sha256: String,
    state: ReplInputStateV1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", deny_unknown_fields)]
enum ReplInputStateV1 {
    NoReplay,
    Completed(CheckedReplTerminalV1),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct CheckedReplTerminalV1 {
    turn_id_sha256: String,
    provider_event_kind: String,
    raw_event_sha256: String,
    exit_code: i32,
}

/// Public inputs issued after an input-free Attach have their own history.
/// The original registered REPL Start ledger remains immutable after parking.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AttachPublicInputLedgerV1 {
    session_id: String,
    participant_id: String,
    run_id: String,
    application_ref: AuthorityObjectRefV1,
    startup_result_ref: AuthorityObjectRefV1,
    original_start_intent_id: String,
    backend_kind: RuntimeBackendKindV1,
    native_session_sha256: String,
    selection_sha256: String,
    inputs: BTreeMap<String, AttachPublicInputV1>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct AttachPublicInputV1 {
    prompt_sha256: String,
    state: AttachPublicInputStateV1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", deny_unknown_fields)]
enum AttachPublicInputStateV1 {
    Issued,
    NoReplay,
    Completed(CheckedReplTerminalV1),
}

impl AttachPublicInputLedgerV1 {
    fn same_source(&self, other: &Self) -> bool {
        self.session_id == other.session_id
            && self.participant_id == other.participant_id
            && self.run_id == other.run_id
            && self.application_ref == other.application_ref
            && self.startup_result_ref == other.startup_result_ref
            && self.original_start_intent_id == other.original_start_intent_id
            && self.backend_kind == other.backend_kind
            && self.native_session_sha256 == other.native_session_sha256
            && self.selection_sha256 == other.selection_sha256
    }
}

impl StateRootV3 {
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn has_public_attach_request(&self, request_id: &str) -> bool {
        self.attach_public_inputs
            .values()
            .any(|ledger| ledger.inputs.contains_key(request_id))
    }

    fn has_transition_issuer_request(&self, request_id: &str) -> bool {
        self.issuer_request_index.contains_key(request_id)
            || self.successor_issuer_request_index.contains_key(request_id)
            || self
                .start_transaction_map
                .values()
                .any(|start| start.start_issuer_request_id == request_id)
    }
}

/// Validate append-only custody when an authenticated root is replaced. A
/// checked terminal may close an accepted input, but cannot make it fresh.
pub(super) fn validate_attach_public_ledger_progression(
    current: &StateRootV3,
    proposed: &StateRootV3,
) -> Result<()> {
    for (intent_id, before) in &current.attach_public_inputs {
        let after = proposed
            .attach_public_inputs
            .get(intent_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger removed"))?;
        ensure!(
            before.same_source(after),
            "public Attach input history source changed"
        );
        for (request_id, input) in &before.inputs {
            let next = after
                .inputs
                .get(request_id)
                .ok_or_else(|| anyhow::anyhow!("public Attach input removed"))?;
            ensure!(
                input.prompt_sha256 == next.prompt_sha256
                    && (input.state == next.state
                        || matches!(
                            (&input.state, &next.state),
                            (
                                AttachPublicInputStateV1::Issued,
                                AttachPublicInputStateV1::NoReplay
                            ) | (
                                AttachPublicInputStateV1::NoReplay,
                                AttachPublicInputStateV1::Completed(_)
                            )
                        )),
                "invalid public Attach input history progression"
            );
        }
    }
    for (intent_id, ledger) in &proposed.attach_public_inputs {
        let historical = current
            .attached_repl_turns
            .get(&ledger.session_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach input missing existing REPL history"))?;
        ensure!(
            historical.parked_selection_sha256.is_some()
                && proposed.attached_repl_turns.get(&ledger.session_id) == Some(historical),
            "historical REPL input ledger changed during publication"
        );
        let before = current.attach_public_inputs.get(intent_id);
        for (request_id, input) in &ledger.inputs {
            if !before.is_some_and(|old| old.inputs.contains_key(request_id)) {
                ensure!(
                    matches!(input.state, AttachPublicInputStateV1::Issued),
                    "new public Attach input has no issuance history"
                );
            }
        }
    }
    Ok(())
}

/// Validate the durable structure without furnishing a submission permit.
pub(super) fn validate_attach_public_ledgers(root: &StateRootV3) -> Result<()> {
    use super::{
        schema::{HostSessionTransitionCallerKindV1, HostSessionTransitionModeV1},
        store_schema::{
            HostSessionStartupOwnershipApplicationV1, HostSessionTransitionInputHandoffV1,
            HostSessionTransitionIntentStateV2, HostSessionTransitionIntentStateV3,
        },
    };
    use std::collections::BTreeSet;

    let mut requests = BTreeSet::new();
    let mut unresolved_sessions = BTreeSet::new();
    for (intent_id, ledger) in &root.attach_public_inputs {
        let intent = root
            .successor_transition_intent_map
            .get(intent_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger missing transition"))?;
        let HostSessionTransitionIntentStateV3::Applied {
            active_authoritative_participant_id,
            application_result_ref,
            startup_ownership,
            ..
        } = &intent.state
        else {
            anyhow::bail!("public Attach ledger requires applied ownership");
        };
        let HostSessionStartupOwnershipApplicationV1::Accepted { result_ref, .. } =
            startup_ownership.as_ref()
        else {
            anyhow::bail!("public Attach ledger requires accepted startup ownership");
        };
        let start = root
            .transition_intent_map
            .get(&ledger.original_start_intent_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger missing original Start"))?;
        let parked_repl = root
            .attached_repl_turns
            .get(&ledger.session_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger missing parked REPL history"))?;
        let transaction = root
            .start_transaction_map
            .get(&parked_repl.source.transaction_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger missing Start transaction"))?;
        let world = intent
            .world_binding
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger missing historical World"))?;
        let pin = root
            .repl_bootstrap_worlds
            .get(&ledger.session_id)
            .ok_or_else(|| anyhow::anyhow!("public Attach ledger missing REPL World producer"))?;
        ensure!(
            pin.transaction(root, &ledger.session_id)? == transaction
                && super::repl_world_replacement::pinned_producer_nonce(
                    root,
                    &ledger.session_id,
                    world
                )
                .is_some(),
            "public Attach ledger differs from the settled World producer"
        );
        ensure!(
            intent.mode == HostSessionTransitionModeV1::Attach
                && matches!(
                    intent.caller.kind,
                    HostSessionTransitionCallerKindV1::PublicCli
                        | HostSessionTransitionCallerKindV1::RouterAutoAttach
                )
                && matches!(
                    intent.input_handoff,
                    HostSessionTransitionInputHandoffV1::NotApplicable
                )
                && intent.transition_input_ref.is_none()
                && intent.resume_handle_ref.is_none()
                && intent.post_turn_disposition.is_none()
                && intent.orchestration_session_id == ledger.session_id
                && intent.target_authoritative_participant_id == ledger.participant_id
                && active_authoritative_participant_id == &ledger.participant_id
                && intent.run_id == ledger.run_id
                && application_result_ref == &ledger.application_ref
                && result_ref == &ledger.startup_result_ref
                && start.mode == HostSessionTransitionModeV1::Start
                && matches!(
                    start.state,
                    HostSessionTransitionIntentStateV2::Applied { .. }
                )
                && start.orchestration_session_id == ledger.session_id
                && start.descriptor_ref == intent.descriptor_ref
                && transaction.start_intent_id == ledger.original_start_intent_id
                && matches!(
                    transaction.state,
                    StartTransactionStateV1::TurnSettledAwaitingResponse { .. }
                        | StartTransactionStateV1::PublicResponseDelivered { .. }
                )
                && parked_repl.source.backend_kind == ledger.backend_kind
                && parked_repl.source.native_session_sha256 == ledger.native_session_sha256
                && parked_repl.parked_selection_sha256.as_ref() == Some(&ledger.selection_sha256)
                && lower_sha256(&ledger.native_session_sha256)
                && lower_sha256(&ledger.selection_sha256)
                && !ledger.inputs.is_empty(),
            "public Attach ledger source differs from accepted ownership"
        );
        for (request_id, input) in &ledger.inputs {
            ensure!(
                request_id
                    .strip_prefix("request_")
                    .is_some_and(real_input_id)
                    && requests.insert(request_id)
                    && !root.has_transition_issuer_request(request_id)
                    && lower_sha256(&input.prompt_sha256),
                "invalid public Attach input identity"
            );
            match &input.state {
                AttachPublicInputStateV1::Issued | AttachPublicInputStateV1::NoReplay => ensure!(
                    unresolved_sessions.insert(&ledger.session_id),
                    "multiple unresolved public inputs for one session"
                ),
                AttachPublicInputStateV1::Completed(terminal) => {
                    terminal.validate(ledger.backend_kind)?
                }
            }
        }
    }
    Ok(())
}

pub(super) fn selection_commitment(
    native: &transport_api_types::ResolvedAgentSelectionV1,
    requested: &transport_api_types::ResolvedAgentSelectionV1,
) -> Result<String> {
    Ok(commitment(
        b"substrate.repl-attached.parked-selections.v1",
        &serde_json::to_string(&serde_json::to_value((native, requested))?)?,
    ))
}

impl AttachedReplTurnLedgerV1 {
    // A settled REPL ledger is historical. It cannot admit another input.
    // Rejoin the actual typed objects, including the original native terminal,
    // whenever authority history is reconstructed.
    pub(super) fn verify_parked_start(
        &self,
        reference: &AuthorityObjectRefV1,
        registration: &super::schema::StartContinuationHandleHashInputV2,
        settlement: &super::schema::StartContinuationHandleHashInputV2,
    ) -> Result<()> {
        use super::schema::{StartContinuationHandleStateV2, StartTurnCompletionKindV1};
        let StartContinuationHandleStateV2::Settled {
            thread_id,
            turn_id,
            provider_event_kind,
            evidence_sha256,
            completion_kind: StartTurnCompletionKindV1::ResumableClean,
            ..
        } = &settlement.state
        else {
            anyhow::bail!("attached REPL handoff lacks resumable Start evidence");
        };
        ensure!(
            self.source.registration_ref == *reference
                && self.source.registration_revision == registration.authority_revision_after
                && self.source.native_session_sha256
                    == commitment(b"substrate.repl-attached.native-session.v1", thread_id)
                && &registration.internal_uaa_session_id == thread_id
                && &settlement.internal_uaa_session_id == thread_id
                && self.inaugural_terminal.exit_code == 0
                && self.inaugural_terminal.turn_id_sha256
                    == commitment(b"substrate.repl-attached.turn-id.v1", turn_id)
                && &self.inaugural_terminal.provider_event_kind == provider_event_kind
                && &self.inaugural_terminal.raw_event_sha256 == evidence_sha256,
            "attached REPL handoff differs from checked inaugural terminal"
        );
        Ok(())
    }

    pub(super) fn binds_registration(&self, transaction: &StartTransactionRecordV1) -> bool {
        self.source.binds_registration(transaction)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn idle_for_registration(&self, transaction: &StartTransactionRecordV1) -> bool {
        self.binds_registration(transaction)
            && self
                .inputs
                .values()
                .all(|input| matches!(&input.state, ReplInputStateV1::Completed(_)))
    }

    #[cfg(any(target_os = "linux", test))]
    fn claim_input(&mut self, input_id: &str, prompt_sha256: &str) -> Result<()> {
        ensure!(
            real_input_id(input_id) && lower_sha256(prompt_sha256),
            "invalid typed REPL input"
        );
        if let Some(existing) = self.inputs.get(input_id) {
            ensure!(
                existing.prompt_sha256 == prompt_sha256,
                "attached REPL input changed after admission"
            );
            anyhow::bail!(
                "attached REPL input was already accepted and will not be submitted again"
            );
        }
        ensure!(
            self.inputs
                .values()
                .all(|input| matches!(&input.state, ReplInputStateV1::Completed(_))),
            "submission_outcome_unknown: an attached REPL input still owns this native history"
        );
        self.inputs.insert(
            input_id.to_owned(),
            AcceptedReplInputV1 {
                prompt_sha256: prompt_sha256.to_owned(),
                state: ReplInputStateV1::NoReplay,
            },
        );
        Ok(())
    }
}

impl RegisteredReplSourceV1 {
    fn binds_registration(&self, transaction: &StartTransactionRecordV1) -> bool {
        self.binds_start(transaction)
            && matches!(
                &transaction.state,
                StartTransactionStateV1::ContinuationRegistered {
                    registration_ref,
                    authority_revision_after,
                    ..
                } if registration_ref == &self.registration_ref
                    && *authority_revision_after == self.registration_revision
            )
    }

    fn binds_start(&self, transaction: &StartTransactionRecordV1) -> bool {
        self.transaction_id == transaction.transaction_id
            && self.participant_id == transaction.authoritative_participant_id
            && self.backend_id == transaction.backend_id
            && self.backend_id == transaction.public_backend_id
            && transaction.public_scope == "host"
            && self.run_id == transaction.start_run_id
            && self.application_ref == transaction.start_application_result_ref
            && self.registration_ref.object_kind == AuthorityObjectKindV1::ResumeHandle
            && self.registration_ref.schema_version == 2
    }
}

impl CheckedReplTerminalV1 {
    fn validate(&self, backend: RuntimeBackendKindV1) -> Result<()> {
        ensure!(
            lower_sha256(&self.turn_id_sha256) && lower_sha256(&self.raw_event_sha256),
            "invalid attached REPL native terminal commitments"
        );
        let clean = match (backend, self.provider_event_kind.as_str()) {
            (RuntimeBackendKindV1::Codex, "turn.completed")
            | (RuntimeBackendKindV1::ClaudeCode, "result.success") => true,
            (RuntimeBackendKindV1::Codex, "turn.failed")
            | (RuntimeBackendKindV1::ClaudeCode, "result.error") => false,
            _ => anyhow::bail!("invalid attached REPL native terminal event"),
        };
        ensure!(
            (clean && self.exit_code == 0) || (!clean && self.exit_code > 0),
            "attached REPL terminal event disagrees with checked native exit"
        );
        Ok(())
    }
}

fn lower_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn real_input_id(value: &str) -> bool {
    uuid::Uuid::parse_str(value)
        .is_ok_and(|parsed| parsed.get_version_num() == 7 && parsed.to_string() == value)
}

pub(super) fn validate_ledgers(root: &StateRootV3) -> Result<()> {
    use super::schema::{HostSessionTransitionCallerKindV1, HostSessionTransitionModeV1};

    for (session, ledger) in &root.attached_repl_turns {
        let source = &ledger.source;
        let transaction = root
            .start_transaction_map
            .get(&source.transaction_id)
            .ok_or_else(|| anyhow::anyhow!("attached REPL has no Start transaction"))?;
        let start = root
            .transition_intent_map
            .get(&transaction.start_intent_id)
            .ok_or_else(|| anyhow::anyhow!("attached REPL has no Start intent"))?;
        ensure!(
            transaction.orchestration_session_id == *session
                && (source.binds_registration(transaction)
                    || (source.binds_start(transaction)
                        && matches!(
                            transaction.state,
                            StartTransactionStateV1::TurnSettledAwaitingResponse { .. }
                                | StartTransactionStateV1::PublicResponseDelivered { .. }
                        )
                        && ledger
                            .inputs
                            .values()
                            .all(|input| matches!(input.state, ReplInputStateV1::Completed(_)))))
                && start.mode == HostSessionTransitionModeV1::Start
                && start.caller.kind == HostSessionTransitionCallerKindV1::Repl
                && lower_sha256(&source.native_session_sha256),
            "attached REPL original Start binding differs"
        );
        ledger.inaugural_terminal.validate(source.backend_kind)?;
        ensure!(
            ledger.inaugural_terminal.exit_code == 0,
            "attached REPL inaugural native turn is not clean"
        );
        let mut unresolved = false;
        for (input_id, input) in &ledger.inputs {
            ensure!(
                real_input_id(input_id) && lower_sha256(&input.prompt_sha256),
                "invalid attached REPL input identity"
            );
            match &input.state {
                ReplInputStateV1::NoReplay => {
                    ensure!(
                        !unresolved,
                        "multiple unresolved inputs in one REPL history"
                    );
                    unresolved = true;
                }
                ReplInputStateV1::Completed(terminal) => terminal.validate(source.backend_kind)?,
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) use linux::*;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::execution::agent_runtime::host_session_authority::{
        current_host_run::AuthenticatedCurrentHostRunV1,
        facade::{self, HostSessionAuthority},
        schema::{
            AgentDescriptorV1, AgentExecutionScopeV1, HostSessionTransitionCallerKindV1,
            HostSessionTransitionModeV1, StartContinuationHandleStateV2,
        },
        start_continuity::StartContinuationRegistrationV1,
        start_continuity::{decode_start_continuation_handle, DecodedStartContinuationHandleV1},
        store,
        store_schema::{
            HostSessionTransitionIntentStateV3, HostSessionTransitionIntentV2,
            SessionNamespaceRecordV1, VersionedStateRoot,
        },
        trusted_fs::{TrustedAuthorityRoot, TrustedWorkspaceRoot},
    };
    use crate::execution::prompt_fulfillment::NativeTerminalObservation;
    use anyhow::{Context, Result};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use crate::AuthenticatedOrdinarySelectionV1;

    /// Exact typed terminal evidence from the locally owned native stream.
    pub(crate) struct ReplAttachedNativeTerminalV1 {
        pub(crate) thread_id: String,
        pub(crate) turn_id: String,
        pub(crate) provider_event_kind: String,
        pub(crate) raw_event_sha256: String,
    }

    /// A genuine registered original REPL Host, re-observed at every mutation.
    pub(crate) struct AuthenticatedAttachedReplHostRunV1<'authority> {
        authority: &'authority HostSessionAuthority,
        session: String,
        source: RegisteredReplSourceV1,
        native_session_id: String,
        workspace: TrustedWorkspaceRoot,
    }

    /// Returned only by the first durable no-replay publication of one input.
    pub(crate) struct FreshAttachedReplInputV1<'run, 'authority> {
        run: &'run AuthenticatedAttachedReplHostRunV1<'authority>,
        input_id: String,
        prompt_sha256: String,
    }

    #[derive(Eq, PartialEq)]
    struct PublicAttachedHostSourceV1 {
        intent_id: String,
        backend_id: String,
        native_session_id: String,
        policy_snapshot_sha256: String,
        ledger: AttachPublicInputLedgerV1,
    }

    /// Accepted Attach ownership joined to its original parked native history.
    pub(crate) struct AuthenticatedPublicAttachedHostRunV1<'authority> {
        authority: &'authority HostSessionAuthority,
        selection: Arc<AuthenticatedOrdinarySelectionV1>,
        source: PublicAttachedHostSourceV1,
        workspace: TrustedWorkspaceRoot,
    }

    /// Only the owner which advances the public issuance to NoReplay obtains this permit.
    pub(crate) struct FreshPublicAttachedInputV1<'run, 'authority> {
        run: &'run AuthenticatedPublicAttachedHostRunV1<'authority>,
        request_id: String,
        prompt_sha256: String,
    }

    struct InauguralHostV1<'a> {
        session: &'a str,
        participant: &'a str,
        backend: &'a str,
        run: &'a str,
        registration: &'a StartContinuationRegistrationV1,
    }

    impl HostSessionAuthority {
        /// Read existing V3 authority for Attach pinning without upgrading a
        /// valid older root or establishing any public input authority.
        pub(crate) fn read_existing_v3_root_v1(&self) -> Result<Option<StateRootV3>> {
            match store::read_opened_root_v2_or_v3(self.trusted_root())? {
                VersionedStateRoot::V3(root) => Ok(Some(*root)),
                VersionedStateRoot::V1(_) | VersionedStateRoot::V2(_) => Ok(None),
            }
        }

        pub(crate) fn observe_public_attached_host_run<'authority>(
            &'authority self,
            selection: &Arc<AuthenticatedOrdinarySelectionV1>,
            session: &str,
            participant: &str,
            backend: &str,
            applied_run: &str,
        ) -> Result<AuthenticatedPublicAttachedHostRunV1<'authority>> {
            let (_, source, workspace) = read_public_attached_source(
                self,
                selection,
                session,
                participant,
                backend,
                applied_run,
                true,
            )?;
            Ok(AuthenticatedPublicAttachedHostRunV1 {
                authority: self,
                selection: Arc::clone(selection),
                source,
                workspace,
            })
        }
    }

    impl<'authority> AuthenticatedPublicAttachedHostRunV1<'authority> {
        pub(crate) fn native_session_id(&self) -> &str {
            &self.source.native_session_id
        }

        pub(crate) fn run_id(&self) -> &str {
            &self.source.ledger.run_id
        }

        /// Explicit public Host Turn issuance. A checked terminal may be returned
        /// for the exact completed request without opening any new submission.
        pub(crate) fn issue_input(&self, request_id: &str, prompt: &str) -> Result<Option<i32>> {
            let prompt_sha256 = public_input_commitment(request_id, prompt)?;
            let root = self.read_current(true)?;
            if let Some(existing) = self
                .current_ledger(&root)?
                .and_then(|ledger| ledger.inputs.get(request_id))
            {
                ensure!(
                    existing.prompt_sha256 == prompt_sha256,
                    "public Attach input changed after issuance"
                );
                return match &existing.state {
                    AttachPublicInputStateV1::Issued => {
                        self.require_no_stop(&root)?;
                        Ok(None)
                    }
                    AttachPublicInputStateV1::NoReplay => anyhow::bail!(
                        "public Attach input was already accepted and will not be submitted again"
                    ),
                    AttachPublicInputStateV1::Completed(terminal) => {
                        terminal.validate(self.source.ledger.backend_kind)?;
                        Ok(Some(terminal.exit_code))
                    }
                };
            }
            self.require_no_stop(&root)?;
            // The retained owner view can cut older settled transition rows
            // into the authenticated archive. Check the full history at the
            // same root revision before publishing a new public input.
            let held = self.authority.trusted_root();
            held.revalidate()?;
            let full =
                TrustedAuthorityRoot::open(std::path::Path::new(&held.identity().physical_path))?;
            ensure!(
                full.identity() == held.identity(),
                "public Attach history authority changed"
            );
            let VersionedStateRoot::V3(history) = store::read_opened_root_v2_or_v3(&full)? else {
                anyhow::bail!("public Attach issuer history requires existing V3 authority");
            };
            ensure!(
                history.root_revision == root.root_revision
                    && history.authority_store_id == root.authority_store_id
                    && !history.has_transition_issuer_request(request_id),
                "public Attach request conflicts with durable transition history or authority advanced"
            );
            full.revalidate()?;
            held.revalidate()?;
            ensure!(
                !root.has_public_attach_request(request_id),
                "public Attach request identity already belongs to another application"
            );
            for ledger in root.attach_public_inputs.values() {
                ensure!(
                    ledger.session_id != self.source.ledger.session_id
                        || ledger.inputs.values().all(|input| matches!(input.state, AttachPublicInputStateV1::Completed(_))),
                    "submission_outcome_unknown: a public Attach input still owns this native history"
                );
            }
            let mut next = root.clone();
            next.attach_public_inputs
                .entry(self.source.intent_id.clone())
                .or_insert_with(|| self.source.ledger.clone())
                .inputs
                .insert(
                    request_id.to_owned(),
                    AttachPublicInputV1 {
                        prompt_sha256,
                        state: AttachPublicInputStateV1::Issued,
                    },
                );
            self.publish(&root, next)?;
            Ok(None)
        }

        /// Completed identities are read from the exact current Attach ledger
        /// for response recovery. This grants no delivery or replay authority.
        pub(crate) fn completed_request_ids(&self) -> Result<BTreeSet<String>> {
            let root = self.read_current(true)?;
            let mut completed = BTreeSet::new();
            if let Some(ledger) = self.current_ledger(&root)? {
                for (request_id, input) in &ledger.inputs {
                    if let AttachPublicInputStateV1::Completed(terminal) = &input.state {
                        terminal.validate(ledger.backend_kind)?;
                        completed.insert(request_id.clone());
                    }
                }
            }
            Ok(completed)
        }

        /// Retire only input-free public coordination that never reached HSA.
        /// Known transitions and input identities remain unresolved here.
        pub(crate) fn unissued_manual_observer(
            &self,
            intent_id: &str,
            request_id: &str,
            participant_id: &str,
            run_id: &str,
            claim_id: &str,
            claimant_attempt_id: &str,
        ) -> Result<bool> {
            let root = self.read_current(true)?;
            self.require_no_stop(&root)?;
            // An earlier build may have displaced a completed input's
            // coordinator. This control-only record cannot recover that ID.
            if self
                .current_ledger(&root)?
                .is_some_and(|ledger| !ledger.inputs.is_empty())
            {
                return Ok(false);
            }
            let held = self.authority.trusted_root();
            held.revalidate()?;
            let full =
                TrustedAuthorityRoot::open(std::path::Path::new(&held.identity().physical_path))?;
            ensure!(
                full.identity() == held.identity(),
                "public Attach history authority changed"
            );
            let VersionedStateRoot::V3(history) = store::read_opened_root_v2_or_v3(&full)? else {
                anyhow::bail!("manual observer recovery requires existing V3 authority");
            };
            ensure!(
                history.root_revision == root.root_revision
                    && history.authority_store_id == root.authority_store_id,
                "manual observer history authority advanced"
            );
            let router_owned = history
                .successor_transition_intent_map
                .get(&self.source.intent_id)
                .is_some_and(|intent| {
                    intent.caller.kind == HostSessionTransitionCallerKindV1::RouterAutoAttach
                });
            let known_identity = history.transition_intent_map.contains_key(intent_id)
                || history.has_transition_issuer_request(request_id)
                || history.has_public_attach_request(request_id)
                || history
                    .successor_transition_intent_map
                    .values()
                    .any(|intent| {
                        intent.intent_id == intent_id
                            || intent.target_authoritative_participant_id == participant_id
                            || intent.run_id == run_id
                            || match &intent.state {
                                HostSessionTransitionIntentStateV3::Claimed {
                                    claim_id: existing_claim,
                                    claimant_attempt_id: existing_attempt,
                                    ..
                                }
                                | HostSessionTransitionIntentStateV3::Applied {
                                    claim_id: existing_claim,
                                    claimant_attempt_id: existing_attempt,
                                    ..
                                } => {
                                    existing_claim == claim_id
                                        || existing_attempt == claimant_attempt_id
                                }
                                _ => false,
                            }
                    });
            full.revalidate()?;
            held.revalidate()?;
            let closing = self.read_current(true)?;
            ensure!(
                closing.root_revision == history.root_revision
                    && closing.authority_store_id == history.authority_store_id,
                "manual observer authority changed before coordination recovery"
            );
            Ok(router_owned && !known_identity)
        }

        /// The current owner accepts only an exact, previously issued public
        /// input and publishes the one-way boundary before the native effect.
        pub(crate) fn accept_input<'run>(
            &'run self,
            request_id: &str,
            prompt: &str,
        ) -> Result<FreshPublicAttachedInputV1<'run, 'authority>> {
            let prompt_sha256 = public_input_commitment(request_id, prompt)?;
            let root = self.read_current(true)?;
            self.require_no_stop(&root)?;
            let input = self
                .current_ledger(&root)?
                .and_then(|ledger| ledger.inputs.get(request_id))
                .context("public Attach input has no matching public issuance")?;
            ensure!(
                input.prompt_sha256 == prompt_sha256,
                "public Attach input changed after issuance"
            );
            ensure!(
                matches!(input.state, AttachPublicInputStateV1::Issued),
                "public Attach input was already accepted and will not be submitted again"
            );
            let mut next = root.clone();
            next.attach_public_inputs
                .get_mut(&self.source.intent_id)
                .and_then(|ledger| ledger.inputs.get_mut(request_id))
                .context("issued public Attach input disappeared")?
                .state = AttachPublicInputStateV1::NoReplay;
            self.publish(&root, next)?;
            Ok(FreshPublicAttachedInputV1 {
                run: self,
                request_id: request_id.to_owned(),
                prompt_sha256,
            })
        }

        fn current_ledger<'root>(
            &self,
            root: &'root StateRootV3,
        ) -> Result<Option<&'root AttachPublicInputLedgerV1>> {
            let ledger = root.attach_public_inputs.get(&self.source.intent_id);
            ensure!(
                ledger.is_none_or(|ledger| ledger.same_source(&self.source.ledger)),
                "public Attach input history source changed"
            );
            Ok(ledger)
        }

        fn require_no_stop(&self, root: &StateRootV3) -> Result<()> {
            ensure!(
                !root.stop_transaction_map.values().any(|intent| {
                    intent.orchestration_session_id == self.source.ledger.session_id
                }),
                "public attached Host has an issued Stop"
            );
            Ok(())
        }

        fn read_current(&self, require_permission: bool) -> Result<StateRootV3> {
            self.workspace.revalidate()?;
            let (root, source, workspace) = read_public_attached_source(
                self.authority,
                &self.selection,
                &self.source.ledger.session_id,
                &self.source.ledger.participant_id,
                &self.source.backend_id,
                &self.source.ledger.run_id,
                require_permission,
            )?;
            ensure!(
                source == self.source,
                "public Attach input owner or native history changed"
            );
            workspace.revalidate()?;
            self.workspace.revalidate()?;
            Ok(root)
        }

        fn publish(&self, root: &StateRootV3, mut next: StateRootV3) -> Result<()> {
            next.root_revision = root
                .root_revision
                .checked_add(1)
                .context("public Attach authority root revision exhausted")?;
            facade::validate_v3_schema_with_external_exact_authority_history(&next)?;
            store::commit_v3_root_exact_current_opened(
                self.authority.trusted_root(),
                root,
                &next,
                || {
                    self.workspace.revalidate().map_err(|_| {
                        store::BootstrapError::direct_host_inbox(
                            "public Attach workspace changed before publication",
                        )
                    })
                },
            )?;
            Ok(())
        }
    }

    impl FreshPublicAttachedInputV1<'_, '_> {
        pub(crate) fn revalidate_before_effect(&self) -> Result<()> {
            let root = self.run.read_current(true)?;
            self.run.require_no_stop(&root)?;
            self.require_pending(&root)
        }

        /// Completion records checked settlement. The accepted input remains
        /// non-replayable even if native completion cannot be established.
        pub(crate) async fn complete(
            self,
            observation: &NativeTerminalObservation,
            evidence: ReplAttachedNativeTerminalV1,
        ) -> Result<i32> {
            let backend = self.run.source.ledger.backend_kind;
            validate_native_thread(&evidence, self.run.native_session_id(), backend)?;
            let terminal =
                checked_evidence(evidence, checked_exit_code(observation).await?, backend)?;
            let exit_code = terminal.exit_code;
            // Passive Worker activity can advance the root during settlement.
            // Retry only an exact predecessor conflict, with the same checked
            // terminal and a fresh authentication of the accepted input.
            let mut retries_remaining = 7;
            loop {
                let root = self.run.read_current(false)?;
                self.require_pending(&root)?;
                let mut next = root.clone();
                next.attach_public_inputs
                    .get_mut(&self.run.source.intent_id)
                    .and_then(|ledger| ledger.inputs.get_mut(&self.request_id))
                    .context("accepted public Attach input disappeared")?
                    .state = AttachPublicInputStateV1::Completed(terminal.clone());
                match self.run.publish(&root, next) {
                    Err(error)
                        if retries_remaining > 0
                            && error.downcast_ref::<store::BootstrapError>().is_some_and(
                                |error| {
                                    error.to_string()
                                    == "locked V3 authority root differs from exact observed root"
                                },
                            ) =>
                    {
                        retries_remaining -= 1;
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    }
                    result => {
                        result?;
                        return Ok(exit_code);
                    }
                }
            }
        }

        fn require_pending(&self, root: &StateRootV3) -> Result<()> {
            ensure!(
                self.run
                    .current_ledger(root)?
                    .and_then(|ledger| ledger.inputs.get(&self.request_id))
                    .is_some_and(|input| input.prompt_sha256 == self.prompt_sha256
                        && matches!(input.state, AttachPublicInputStateV1::NoReplay)),
                "public Attach accepted input changed or is no longer pending"
            );
            Ok(())
        }
    }

    fn public_input_commitment(request_id: &str, prompt: &str) -> Result<String> {
        ensure!(
            !prompt.is_empty()
                && request_id
                    .strip_prefix("request_")
                    .is_some_and(real_input_id),
            "invalid public Attach input identity"
        );
        Ok(commitment(b"substrate.public-attach.prompt.v1", prompt))
    }

    fn read_public_attached_source(
        authority: &HostSessionAuthority,
        held_selection: &Arc<AuthenticatedOrdinarySelectionV1>,
        session: &str,
        participant: &str,
        backend: &str,
        applied_run: &str,
        require_permission: bool,
    ) -> Result<(
        StateRootV3,
        PublicAttachedHostSourceV1,
        TrustedWorkspaceRoot,
    )> {
        use super::super::current_host_run::{
            with_fresh_host_gateway_cut, MANAGED_HOST_GATEWAY_REFRESHES,
        };
        with_fresh_host_gateway_cut(MANAGED_HOST_GATEWAY_REFRESHES, || {
            let selection = Arc::new(held_selection.refresh_original_selection()?);
            ensure!(
                selection.original_session_id() == session
                    && selection.current_participant_id() == participant
                    && selection.current_backend_id() == backend
                    && selection.native_selection().backend_id == backend,
                "public Attach input differs from the authenticated selection"
            );
            if require_permission {
                crate::execution::agent_runtime::control::revalidate_ordinary_public_source_permission(&selection)?;
            }
            let current = selection.revalidate_current()?;
            let run = authority.verify_current_host_run_v1(
                session,
                participant,
                backend,
                applied_run,
                &current.observation,
            )?;
            ensure!(
                run.authority_store_id() == selection.authority_store_id()
                    && run.original_start_intent_id() == selection.original_start_intent_id(),
                "public Attach current Host differs from the original selection"
            );
            let (root, native_session_id, startup_result_ref) =
                run.read_accepted_attach_native_session_v1()?;
            let intent = root
                .successor_transition_intent_map
                .get(run.intent_id())
                .context("public Attach current intent disappeared")?;
            let parked = root
                .attached_repl_turns
                .get(session)
                .context("public Attach has no original parked REPL history")?;
            let transaction = root
                .start_transaction_map
                .get(&parked.source.transaction_id)
                .context("public Attach has no original Start transaction")?;
            let original = root
                .transition_intent_map
                .get(run.original_start_intent_id())
                .context("public Attach has no original Start")?;
            let world = intent
                .world_binding
                .as_ref()
                .context("public Attach has no original World binding")?;
            let pin = root
                .repl_bootstrap_worlds
                .get(session)
                .context("public Attach lacks the original World producer")?;
            let native_session_sha256 = commitment(
                b"substrate.repl-attached.native-session.v1",
                &native_session_id,
            );
            let selection_sha256 = selection_commitment(
                selection.native_selection(),
                selection.requested_selection(),
            )?;
            ensure!(
                original.mode == HostSessionTransitionModeV1::Start
                    && original.caller.kind == HostSessionTransitionCallerKindV1::Repl
                    && original.descriptor_ref == intent.descriptor_ref
                    && current.caller.descriptor.execution_scope == AgentExecutionScopeV1::Host
                    && parked.source.binds_start(transaction)
                    && parked.source.backend_id == backend
                    && parked.source.backend_kind == current.caller.descriptor.backend_kind
                    && parked.source.native_session_sha256 == native_session_sha256
                    && parked.parked_selection_sha256.as_ref() == Some(&selection_sha256)
                    && transaction.start_intent_id == run.original_start_intent_id()
                    && matches!(
                        transaction.state,
                        StartTransactionStateV1::TurnSettledAwaitingResponse { .. }
                            | StartTransactionStateV1::PublicResponseDelivered { .. }
                    )
                    && parked
                        .inputs
                        .values()
                        .all(|input| matches!(input.state, ReplInputStateV1::Completed(_)))
                    && pin.transaction(&root, session)? == transaction
                    && super::super::repl_world_replacement::pinned_producer_nonce(
                        &root, session, world
                    )
                    .is_some(),
                "public Attach native source differs from settled original REPL history"
            );
            let source = PublicAttachedHostSourceV1 {
                intent_id: run.intent_id().to_owned(),
                backend_id: backend.to_owned(),
                native_session_id,
                policy_snapshot_sha256: selection.current_policy_snapshot_sha256().to_owned(),
                ledger: AttachPublicInputLedgerV1 {
                    session_id: session.to_owned(),
                    participant_id: participant.to_owned(),
                    run_id: run.run_id().to_owned(),
                    application_ref: run.application_result_ref().clone(),
                    startup_result_ref,
                    original_start_intent_id: run.original_start_intent_id().to_owned(),
                    backend_kind: parked.source.backend_kind,
                    native_session_sha256,
                    selection_sha256,
                    inputs: BTreeMap::new(),
                },
            };
            let workspace = run.into_checked_workspace()?;
            Ok((root, source, workspace))
        })
    }

    impl HostSessionAuthority {
        pub(crate) async fn record_inaugural_terminal(
            &self,
            resolved: &facade::ResolvedCurrentAuthorityV1,
            run: &str,
            registration: &StartContinuationRegistrationV1,
            terminal: &NativeTerminalObservation,
            evidence: ReplAttachedNativeTerminalV1,
        ) -> Result<()> {
            // Never hold authority over a native wait. The original exchange is
            // rejoined below, even if Worker registration advanced the root.
            let exit_code = checked_exit_code(terminal).await?;
            ensure!(exit_code == 0, "attached REPL inaugural turn failed");
            self.record_checked_inaugural_terminal(
                InauguralHostV1 {
                    session: &resolved.authority.orchestration_session_id,
                    participant: &resolved.caller.participant_id,
                    backend: &resolved.caller.descriptor.backend_id,
                    run,
                    registration,
                },
                evidence,
            )
        }

        fn record_checked_inaugural_terminal(
            &self,
            host: InauguralHostV1<'_>,
            evidence: ReplAttachedNativeTerminalV1,
        ) -> Result<()> {
            store::with_inaugural_host_publication(self.trusted_root(), |snapshot| {
                let VersionedStateRoot::V3(root) = snapshot.captured_root() else {
                    anyhow::bail!("attached REPL requires existing V3 authority");
                };
                let (run, descriptor) = self.authenticate_inaugural_host(
                    snapshot,
                    host.session,
                    host.participant,
                    host.backend,
                    host.run,
                )?;
                let start = root
                    .transition_intent_map
                    .get(run.original_start_intent_id())
                    .context("attached REPL original Start disappeared")?;
                validate_original_host(&run, start, &descriptor)?;
                let (source, native_session_id) = registered_source_from_gateway(
                    &run,
                    &descriptor,
                    root,
                    Some(host.registration),
                    |reference| {
                        snapshot
                            .read_typed_object(
                                &root.authority_store_id,
                                root.root_revision,
                                reference,
                                None,
                            )
                            .map_err(|error| {
                                anyhow::anyhow!("attached REPL registration refused: {error:?}")
                            })
                    },
                )?;
                validate_native_thread(&evidence, &native_session_id, source.backend_kind)?;
                let terminal = checked_evidence(evidence, 0, source.backend_kind)?;
                let workspace = run.into_checked_workspace()?;
                if let Some(existing) = root.attached_repl_turns.get(host.session) {
                    ensure!(
                        existing.source == source && existing.inaugural_terminal == terminal,
                        "attached REPL inaugural terminal conflicts with its durable record"
                    );
                    return Ok(None);
                }
                let mut next = root.as_ref().clone();
                next.root_revision = root
                    .root_revision
                    .checked_add(1)
                    .context("REPL authority root revision exhausted")?;
                next.attached_repl_turns.insert(
                    host.session.to_owned(),
                    AttachedReplTurnLedgerV1 {
                        parked_selection_sha256: None,
                        source,
                        inaugural_terminal: terminal,
                        inputs: BTreeMap::new(),
                    },
                );
                facade::validate_v3_schema_with_external_exact_authority_history(&next)?;
                Ok(Some((next, workspace)))
            })
        }

        #[cfg(test)]
        pub(in crate::execution::agent_runtime::host_session_authority) fn inaugural_terminal_for_test(
            &self,
            registration: &StartContinuationRegistrationV1,
            digest: &str,
        ) -> Result<()> {
            self.record_checked_inaugural_terminal(
                InauguralHostV1 {
                    session: "session-start-1",
                    participant: "participant-start-1",
                    backend: "cli:codex",
                    run: "run-start-1",
                    registration,
                },
                ReplAttachedNativeTerminalV1 {
                    thread_id: registration.internal_uaa_session_id.clone(),
                    turn_id: "turn-1".into(),
                    provider_event_kind: "turn.completed".into(),
                    raw_event_sha256: digest.repeat(64),
                },
            )
        }

        pub(crate) fn observe_attached_repl_host_run_v1<'authority>(
            &'authority self,
            session: &str,
            participant: &str,
            backend: &str,
            applied_run: &str,
        ) -> Result<AuthenticatedAttachedReplHostRunV1<'authority>> {
            let (_, source, native_session_id, workspace) =
                read_registered_source(self, session, participant, backend, applied_run)?;
            Ok(AuthenticatedAttachedReplHostRunV1 {
                authority: self,
                session: session.to_owned(),
                source,
                native_session_id,
                workspace,
            })
        }
    }

    impl<'authority> AuthenticatedAttachedReplHostRunV1<'authority> {
        pub(crate) fn native_session_id(&self) -> &str {
            &self.native_session_id
        }

        pub(crate) fn run_id(&self) -> &str {
            &self.source.run_id
        }

        /// Park only the original, idle Host. Independently accepted World
        /// work and its inbox receipts remain live in their own ledgers.
        #[allow(clippy::too_many_arguments)]
        pub(crate) fn park_for_retained_workers(
            &self,
            current: &facade::ResolvedCurrentAuthorityV1,
            selection: &crate::AuthenticatedOrdinarySelectionV1,
            checked_continuation: bool,
            registration: &AuthorityObjectRefV1,
            event_id: String,
            turn_id: &str,
            event_kind: &str,
            digest: &str,
        ) -> Result<()> {
            use super::super::{
                schema::{HostPostTurnProtocolActorV1, TimestampV1},
                start_continuity::{SettleStartTurnRequestV1, StartTurnCompletionKindV1},
            };
            let root = self.read_current()?;
            self.require_no_stop(&root)?;
            let ledger = self.ready_ledger(&root)?;
            let transaction = root
                .repl_bootstrap_worlds
                .get(&self.session)
                .context("retained REPL lost its original World producer")?
                .transaction(&root, &self.session)?;
            let world = current
                .authority
                .world_binding
                .as_ref()
                .context("missing retained World")?;
            ensure!(
                root.root_revision == current.observation.root_revision
                    && current.observation.authority_store_id == root.authority_store_id
                    && current.observation.orchestration_session_id == self.session
                    && current.caller.participant_id == self.source.participant_id
                    // A checked Task can also need a parked successor, with
                    // no retained worker in the roster.
                    && (!current.authority.retained_worker_refs.is_empty()
                        || checked_continuation)
                    && super::super::repl_world_replacement::pinned_producer_nonce(
                        &root,
                        &self.session,
                        world
                    )
                    .is_some()
                    && ledger.idle_for_registration(transaction)
                    && registration == &self.source.registration_ref,
                "retained REPL handoff requires the same idle Host and World"
            );
            ensure!(
                selection.original_session_id() == self.session
                    && selection.authority_store_id() == root.authority_store_id
                    && selection.original_start_intent_id() == transaction.start_intent_id
                    && selection.current_participant_id() == self.source.participant_id
                    // The original selection authenticates the bootstrap Start.
                    // A policy-driven replacement has a different live producer,
                    // verified above against this same session and root revision.
                    && selection.original_world_binding()
                        == transaction.world_id.as_deref().zip(transaction.world_generation)
                    && (selection.original_world_binding()
                        == Some((&world.world_id, world.world_generation))
                        || super::super::repl_world_replacement::has_reconciled_policy(
                            &root, &current.authority,
                        ))
                    && selection.native_selection().backend_id == self.source.backend_id,
                "REPL handoff differs from the authenticated selection"
            );
            let request = SettleStartTurnRequestV1 {
                start_transaction_id: transaction.transaction_id.clone(),
                request_key_sha256: transaction.request_key_sha256.clone(),
                authority_store_id: root.authority_store_id.clone(),
                orchestration_session_id: self.session.clone(),
                intent_id: transaction.start_intent_id.clone(),
                issuer_request_id: transaction.start_issuer_request_id.clone(),
                payload_commitment: transaction.start_payload_commitment.clone(),
                application_result_ref: self.source.application_ref.clone(),
                run_id: self.source.run_id.clone(),
                authoritative_participant_id: self.source.participant_id.clone(),
                backend_id: self.source.backend_id.clone(),
                protocol: transaction.protocol.clone(),
                registered_resume_handle_ref: registration.clone(),
                expected_authority_revision: current.observation.authority_revision,
                protocol_actor: HostPostTurnProtocolActorV1::TargetAuthoritativeParticipant {
                    participant_id: self.source.participant_id.clone(),
                },
                event_id,
                event_sequence: 2,
                provider_event_kind: event_kind.to_owned(),
                thread_id: self.native_session_id.clone(),
                turn_id: turn_id.to_owned(),
                completion_evidence_sha256: digest.to_owned(),
                kind: StartTurnCompletionKindV1::ResumableClean,
                // This completes the inaugural Host turn only. No World
                // acceptance is acknowledged or certified as terminal here.
                obligation_ledger_read: None,
                completed_at: TimestampV1::parse(
                    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
                )?,
            };
            self.authority.settle_repl_handoff(
                &request,
                &root,
                &self.workspace,
                super::selection_commitment(
                    selection.native_selection(),
                    selection.requested_selection(),
                )?,
            )?;
            Ok(())
        }

        pub(crate) fn admit_input<'run>(
            &'run self,
            input_id: &str,
            prompt: &str,
        ) -> Result<FreshAttachedReplInputV1<'run, 'authority>> {
            ensure!(!prompt.is_empty(), "empty typed REPL input");
            let prompt_sha256 = commitment(b"substrate.repl-attached.prompt.v1", prompt);
            let root = self.read_current()?;
            self.require_no_stop(&root)?;
            self.ready_ledger(&root)?;
            let mut next = root.clone();
            next.attached_repl_turns
                .get_mut(&self.session)
                .context("attached REPL ledger disappeared")?
                .claim_input(input_id, &prompt_sha256)?;
            self.publish(&root, next)?;
            Ok(FreshAttachedReplInputV1 {
                run: self,
                input_id: input_id.to_owned(),
                prompt_sha256,
            })
        }

        fn require_no_stop(&self, root: &StateRootV3) -> Result<()> {
            ensure!(
                !root
                    .stop_transaction_map
                    .values()
                    .any(|intent| { intent.orchestration_session_id == self.session }),
                "attached REPL Host has an issued Stop"
            );
            Ok(())
        }

        fn ready_ledger<'root>(
            &self,
            root: &'root StateRootV3,
        ) -> Result<&'root AttachedReplTurnLedgerV1> {
            let ledger = root
                .attached_repl_turns
                .get(&self.session)
                .context("attached REPL inaugural native turn has no checked terminal")?;
            ensure!(ledger.source == self.source, "attached REPL source changed");
            Ok(ledger)
        }

        fn read_current(&self) -> Result<StateRootV3> {
            self.workspace.revalidate()?;
            let (root, source, native_session_id, _) = read_registered_source(
                self.authority,
                &self.session,
                &self.source.participant_id,
                &self.source.backend_id,
                &self.source.run_id,
            )?;
            ensure!(
                source == self.source && native_session_id == self.native_session_id,
                "attached REPL Host or registered native history changed"
            );
            self.workspace.revalidate()?;
            Ok(root)
        }

        fn publish(&self, root: &StateRootV3, mut next: StateRootV3) -> Result<()> {
            next.root_revision = root
                .root_revision
                .checked_add(1)
                .context("REPL authority root revision exhausted")?;
            facade::validate_v3_schema_with_external_exact_authority_history(&next)?;
            store::commit_v3_root_exact_current_opened(
                self.authority.trusted_root(),
                root,
                &next,
                || {
                    self.workspace.revalidate().map_err(|_| {
                        store::BootstrapError::direct_host_inbox(
                            "attached REPL workspace changed before publication",
                        )
                    })
                },
            )?;
            Ok(())
        }

        async fn checked_terminal(
            &self,
            observation: &NativeTerminalObservation,
            evidence: ReplAttachedNativeTerminalV1,
        ) -> Result<CheckedReplTerminalV1> {
            validate_native_thread(&evidence, &self.native_session_id, self.source.backend_kind)?;
            checked_evidence(
                evidence,
                checked_exit_code(observation).await?,
                self.source.backend_kind,
            )
        }
    }

    fn validate_native_thread(
        evidence: &ReplAttachedNativeTerminalV1,
        session: &str,
        backend: RuntimeBackendKindV1,
    ) -> Result<()> {
        ensure!(
            evidence.thread_id == session
                && !evidence.turn_id.is_empty()
                && (backend != RuntimeBackendKindV1::ClaudeCode
                    || evidence.turn_id == evidence.thread_id),
            "attached REPL native terminal substituted its registered continuation"
        );
        Ok(())
    }

    async fn checked_exit_code(observation: &NativeTerminalObservation) -> Result<i32> {
        let observed = observation.wait().await;
        observed.require_checked()?;
        let completion = observed
            .raw
            .as_ref()
            .map_err(|err| anyhow::anyhow!("{err}"))?;
        completion
            .status
            .code()
            .context("attached REPL native status unknown")
    }

    fn checked_evidence(
        evidence: ReplAttachedNativeTerminalV1,
        exit_code: i32,
        backend: RuntimeBackendKindV1,
    ) -> Result<CheckedReplTerminalV1> {
        let terminal = CheckedReplTerminalV1 {
            turn_id_sha256: commitment(b"substrate.repl-attached.turn-id.v1", &evidence.turn_id),
            provider_event_kind: evidence.provider_event_kind,
            raw_event_sha256: evidence.raw_event_sha256,
            exit_code,
        };
        terminal.validate(backend)?;
        Ok(terminal)
    }

    impl FreshAttachedReplInputV1<'_, '_> {
        /// Rejoin the still-pending exact input immediately before its one native effect.
        pub(crate) fn revalidate_before_effect(&self) -> Result<()> {
            let root = self.run.read_current()?;
            self.run.require_no_stop(&root)?;
            self.require_pending(self.run.ready_ledger(&root)?)?;
            Ok(())
        }

        /// Close only after matched native terminal and checked process/gateway settlement.
        /// Dropping this permit leaves the original no-replay boundary unresolved.
        pub(crate) async fn complete(
            self,
            terminal: &NativeTerminalObservation,
            evidence: ReplAttachedNativeTerminalV1,
        ) -> Result<i32> {
            let terminal = self.run.checked_terminal(terminal, evidence).await?;
            let exit_code = terminal.exit_code;
            let root = self.run.read_current()?;
            self.require_pending(self.run.ready_ledger(&root)?)?;
            let mut next = root.clone();
            next.attached_repl_turns
                .get_mut(&self.run.session)
                .and_then(|ledger| ledger.inputs.get_mut(&self.input_id))
                .context("accepted attached REPL input disappeared")?
                .state = ReplInputStateV1::Completed(terminal);
            self.run.publish(&root, next)?;
            Ok(exit_code)
        }

        fn require_pending(&self, ledger: &AttachedReplTurnLedgerV1) -> Result<()> {
            ensure!(
                ledger
                    .inputs
                    .get(&self.input_id)
                    .is_some_and(|input| input.prompt_sha256 == self.prompt_sha256
                        && matches!(&input.state, ReplInputStateV1::NoReplay)),
                "attached REPL accepted input changed or is no longer pending"
            );
            Ok(())
        }
    }

    fn read_registered_source(
        authority: &HostSessionAuthority,
        session: &str,
        participant: &str,
        backend: &str,
        applied_run: &str,
    ) -> Result<(
        StateRootV3,
        RegisteredReplSourceV1,
        String,
        TrustedWorkspaceRoot,
    )> {
        let gateway = authority.observe_current_host_gateway_run_v1(
            session,
            participant,
            backend,
            applied_run,
        )?;
        let run = gateway.current_run();
        let start = gateway.original_start();
        let descriptor = gateway.original_descriptor();
        validate_original_host(run, start, descriptor)?;
        let VersionedStateRoot::V3(root) =
            store::read_opened_root_v2_or_v3(authority.trusted_root())?
        else {
            anyhow::bail!("attached REPL requires an existing V3 authority");
        };
        let (source, native_session_id) =
            registered_source_from_gateway(run, descriptor, &root, None, |reference| {
                Ok(store::read_typed_object_v2_or_v3_opened(
                    authority.trusted_root(),
                    root.root_revision,
                    reference,
                    None,
                )?)
            })?;
        let workspace = TrustedWorkspaceRoot::open_exact(&start.workspace_binding.workspace_root)?;
        gateway.revalidate()?;
        workspace.revalidate()?;
        Ok((*root, source, native_session_id, workspace))
    }

    fn validate_original_host(
        run: &AuthenticatedCurrentHostRunV1<'_>,
        start: &HostSessionTransitionIntentV2,
        descriptor: &AgentDescriptorV1,
    ) -> Result<()> {
        ensure!(
            run.transition_mode() == HostSessionTransitionModeV1::Start
                && run.intent_id() == run.original_start_intent_id()
                && run.application_result_ref() == run.original_start_application_result_ref()
                && run.run_id() == run.original_start_run_id()
                && start.caller.kind == HostSessionTransitionCallerKindV1::Repl
                && descriptor.execution_scope == AgentExecutionScopeV1::Host,
            "follow-up requires the original current attached REPL Host"
        );
        Ok(())
    }

    fn registered_source_from_gateway(
        run: &AuthenticatedCurrentHostRunV1<'_>,
        descriptor: &AgentDescriptorV1,
        root: &StateRootV3,
        original: Option<&StartContinuationRegistrationV1>,
        read: impl FnOnce(&AuthorityObjectRefV1) -> Result<Vec<u8>>,
    ) -> Result<(RegisteredReplSourceV1, String)> {
        let session = run.orchestration_session_id();
        let participant = run.participant_id();
        let backend = run.backend_id();
        let applied_run = run.run_id();
        ensure!(
            run.observation().root_revision == root.root_revision,
            "attached REPL root moved during capture"
        );
        let mut transactions = root
            .start_transaction_map
            .values()
            .filter(|transaction| transaction.start_intent_id == run.intent_id());
        let transaction = transactions
            .next()
            .context("attached REPL has no typed Start registration")?;
        ensure!(
            transactions.next().is_none(),
            "attached REPL typed Start registration is ambiguous"
        );
        let StartTransactionStateV1::ContinuationRegistered {
            registration_ref,
            authority_revision_after,
            registered_at,
        } = &transaction.state
        else {
            anyhow::bail!("attached REPL requires a durable native continuation registration");
        };
        let bytes = read(registration_ref)?;
        let DecodedStartContinuationHandleV1::V2(handle) =
            decode_start_continuation_handle(registration_ref, &bytes)?
        else {
            anyhow::bail!("attached REPL native continuation has the wrong type");
        };
        if let Some(original) = original {
            ensure!(
                registration_ref == &original.resume_handle_ref
                    && *authority_revision_after == original.authority_revision_after
                    && handle.internal_uaa_session_id == original.internal_uaa_session_id
                    && registered_at == &original.registered_at,
                "attached REPL inaugural registration changed"
            );
        }
        let current = match root.session_namespace_map.get(session) {
            Some(SessionNamespaceRecordV1::Authority(record)) => record,
            _ => anyhow::bail!("attached REPL durable owner disappeared"),
        };
        let source = RegisteredReplSourceV1 {
            transaction_id: transaction.transaction_id.clone(),
            participant_id: participant.to_owned(),
            backend_id: backend.to_owned(),
            backend_kind: descriptor.backend_kind,
            run_id: applied_run.to_owned(),
            application_ref: run.application_result_ref().clone(),
            registration_ref: registration_ref.clone(),
            registration_revision: *authority_revision_after,
            native_session_sha256: commitment(
                b"substrate.repl-attached.native-session.v1",
                &handle.internal_uaa_session_id,
            ),
        };
        ensure!(
            source.binds_registration(transaction)
                && handle.authority_store_id == run.authority_store_id()
                && handle.orchestration_session_id == session
                && handle.participant_id == participant
                && handle.backend_id == backend
                && handle.protocol == descriptor.protocol
                && handle.protocol == transaction.protocol
                && handle.start_intent_id == run.intent_id()
                && handle.start_issuer_request_id == run.original_start_issuer_request_id()
                && handle.start_payload_commitment == *run.original_start_payload_commitment()
                && handle.start_application_result_ref == source.application_ref
                && handle.start_run_id == applied_run
                && handle.authority_revision_after == source.registration_revision
                && current.internal_resume_handle_refs.last() == Some(registration_ref)
                && matches!(&handle.state, StartContinuationHandleStateV2::Registered { observed_at, .. }
                    if observed_at == registered_at),
            "attached REPL native registration does not join the exact current Host"
        );
        Ok((source, handle.internal_uaa_session_id))
    }
}

fn commitment(domain: &[u8], value: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(domain);
    hash.update([0]);
    hash.update(value.as_bytes());
    format!("{:x}", hash.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectCommitmentV1;

    #[test]
    fn attached_repl_no_replay_survives_reload_and_duplicate_text_gets_new_input() {
        let reference = |kind| AuthorityObjectRefV1 {
            schema_version: 2,
            ref_id: "exact-test".into(),
            object_kind: kind,
            commitment: AuthorityObjectCommitmentV1::CanonicalSha256 {
                digest_hex: "0".repeat(64),
            },
        };
        let terminal = CheckedReplTerminalV1 {
            turn_id_sha256: "1".repeat(64),
            raw_event_sha256: "2".repeat(64),
            provider_event_kind: "result.success".into(),
            exit_code: 0,
        };
        let mut ledger = AttachedReplTurnLedgerV1 {
            parked_selection_sha256: None,
            source: RegisteredReplSourceV1 {
                transaction_id: "start-tx".into(),
                participant_id: "participant".into(),
                backend_id: "cli:claude_code-host".into(),
                backend_kind: RuntimeBackendKindV1::ClaudeCode,
                run_id: "start-run".into(),
                application_ref: reference(AuthorityObjectKindV1::ApplicationResult),
                registration_ref: reference(AuthorityObjectKindV1::ResumeHandle),
                registration_revision: 2,
                native_session_sha256: "3".repeat(64),
            },
            inaugural_terminal: terminal.clone(),
            inputs: BTreeMap::new(),
        };
        let first = uuid::Uuid::now_v7().to_string();
        let second = uuid::Uuid::now_v7().to_string();
        let prompt = "4".repeat(64);
        ledger.claim_input(&first, &prompt).unwrap();
        let persisted = serde_json::to_vec(&ledger).unwrap();
        let mut loaded: AttachedReplTurnLedgerV1 = serde_json::from_slice(&persisted).unwrap();

        assert!(loaded.claim_input(&first, &prompt).is_err());
        assert!(loaded.claim_input(&first, &"5".repeat(64)).is_err());
        assert!(loaded.claim_input(&second, &prompt).is_err());
        assert_eq!(loaded, ledger);

        loaded.inputs.get_mut(&first).unwrap().state = ReplInputStateV1::Completed(terminal);
        assert!(loaded.claim_input(&first, &prompt).is_err());
        loaded.claim_input(&second, &prompt).unwrap();
    }
}
