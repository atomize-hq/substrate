//! A durable origin for one explicit REPL World prompt.
//!
//! This identifies an input. Dispatch policy, admission, and send ownership
//! remain independently evaluated by the owners of those effects.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    lower_sha256, StartTransactionRecordV1, StartTransactionStateV1, StateRootV3, WorldBindingV1,
};
use crate::execution::agent_runtime::host_session_authority::schema::{
    AuthorityObjectKindV1, AuthorityObjectRefV1,
};

const REQUEST_PREFIX: &str = "repl-terminal-";

/// The terminal World prompt operations supported by an explicit input.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReplTerminalWorldOperationV1 {
    /// Start the selected World backend.
    Spawn,
    /// Address one exact retained World participant.
    Continue { participant_id: String },
}

impl ReplTerminalWorldOperationV1 {
    fn validate(&self) -> Result<()> {
        if let Self::Continue { participant_id } = self {
            ensure!(
                !participant_id.is_empty()
                    && participant_id.len() <= 256
                    && participant_id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric()
                            || matches!(byte, b'.' | b'_' | b'-')),
                "invalid retained terminal World participant"
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::execution::agent_runtime::host_session_authority) struct ReplTerminalWorldInputRecordV1
{
    command_id: String,
    session_id: String,
    startup_transaction_id: String,
    host_registration_ref: AuthorityObjectRefV1,
    selection_context_sha256: String,
    target_backend_id: String,
    operation: ReplTerminalWorldOperationV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resumed_from_participant_id: Option<String>,
    world: WorldBindingV1,
    producer_nonce_sha256: String,
    policy_sha256: String,
    prompt_sha256: String,
    peer_uid: u32,
}

impl ReplTerminalWorldInputRecordV1 {
    fn transaction<'a>(&self, root: &'a StateRootV3) -> Result<&'a StartTransactionRecordV1> {
        let producer = root
            .repl_bootstrap_worlds
            .get(&self.session_id)
            .context("terminal World input is missing its bootstrap producer")?;
        ensure!(
            !producer.is_retired()
                && producer.startup_transaction_id == self.startup_transaction_id
                && super::super::repl_world_replacement::pinned_producer_nonce(
                    root,
                    &self.session_id,
                    &self.world,
                ) == Some(self.producer_nonce_sha256.as_str()),
            "terminal World input bootstrap producer differs"
        );
        let predecessor = if self.operation == ReplTerminalWorldOperationV1::Spawn {
            super::super::repl_world_replacement::spawn_predecessor(
                root,
                &self.session_id,
                &self.world,
                &self.target_backend_id,
            )
        } else {
            None
        };
        ensure!(
            self.resumed_from_participant_id.as_deref() == predecessor,
            "terminal World replacement predecessor differs"
        );
        producer.transaction(root, &self.session_id)
    }
}

pub(in crate::execution::agent_runtime::host_session_authority) fn validate_records(
    root: &StateRootV3,
) -> Result<()> {
    for (request, record) in &root.repl_terminal_world_inputs {
        ensure!(
            canonical_command_id(&record.command_id)
                && request == &request_id(&record.command_id)
                && lower_sha256(&record.selection_context_sha256)
                && lower_sha256(&record.prompt_sha256)
                && lower_sha256(&record.policy_sha256)
                && record.host_registration_ref.object_kind == AuthorityObjectKindV1::ResumeHandle
                && record.host_registration_ref.schema_version == 2
                && root
                    .object_index
                    .get(&record.host_registration_ref.ref_id)
                    .is_some_and(
                        |entry| entry.object_kind == AuthorityObjectKindV1::ResumeHandle
                            && entry.object_schema_version == 2
                    ),
            "invalid terminal World input identity"
        );
        validate_backend(&record.target_backend_id)?;
        record.operation.validate()?;
        let transaction = record.transaction(root)?;
        ensure!(
            match &transaction.state {
                StartTransactionStateV1::ContinuationRegistered {
                    registration_ref, ..
                } => registration_ref == &record.host_registration_ref,
                StartTransactionStateV1::TurnSettledAwaitingResponse { .. }
                | StartTransactionStateV1::PublicResponseDelivered { .. } => true,
                _ => false,
            },
            "terminal World input registered native source differs"
        );
    }
    Ok(())
}

fn validate_backend(backend: &str) -> Result<()> {
    ensure!(
        backend == backend.trim() && substrate_broker::validate_backend_id(backend).is_ok(),
        "invalid selected terminal World backend"
    );
    Ok(())
}

fn canonical_command_id(command_id: &str) -> bool {
    Uuid::parse_str(command_id)
        .is_ok_and(|uuid| uuid.get_version_num() == 7 && uuid.to_string() == command_id)
}

fn request_id(command_id: &str) -> String {
    format!("{REQUEST_PREFIX}{command_id}")
}

#[cfg(target_os = "linux")]
fn idempotency_key(command_id: &str) -> String {
    format!("repl-terminal-input-{command_id}")
}

#[cfg(target_os = "linux")]
fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

#[cfg(target_os = "linux")]
#[allow(unused_imports)] // The REPL actor is a separate consumer.
pub(crate) use linux::LocalReplTerminalWorldInputV1;
#[cfg(target_os = "linux")]
pub use linux::{
    ReplTerminalWorldInputLookupV1, ReplTerminalWorldInputProofV1,
    ReplTerminalWorldProducerIdentityV1,
};

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::execution::{
        agent_runtime::{
            host_session_authority::{
                facade::OrdinarySelectionReadSourceV1,
                schema::{
                    AgentExecutionScopeV1, HostSessionPostureV1, HostSessionTransitionCallerKindV1,
                    StartContinuationHandleStateV2,
                },
                start_continuity::{
                    decode_start_continuation_handle, DecodedStartContinuationHandleV1,
                },
                store,
                store_schema::{HostSessionTransitionIntentStateV3, VersionedStateRoot},
                trusted_fs::TrustedWorkspaceRoot,
            },
            native_launch_context::AuthenticatedOrdinarySelectionV1,
        },
        routing::ReplPersistentSessionClient,
    };
    use transport_api_types::{AgentSelectionPlacementV1, PlatformPrincipalV1};

    /// Input from the accepted local REPL line, after exact route selection.
    #[allow(dead_code)] // The REPL actor is a separate consumer.
    pub(crate) struct LocalReplTerminalWorldInputV1<'a> {
        command_id: &'a str,
        target_backend_id: &'a str,
        prompt: &'a str,
        operation: ReplTerminalWorldOperationV1,
    }

    impl<'a> LocalReplTerminalWorldInputV1<'a> {
        #[allow(dead_code)] // The REPL actor is a separate consumer.
        pub(crate) fn from_accepted_line(
            command_id: &'a str,
            target_backend_id: &'a str,
            prompt: &'a str,
            operation: ReplTerminalWorldOperationV1,
        ) -> Result<Self> {
            ensure!(
                canonical_command_id(command_id),
                "invalid accepted REPL command ID"
            );
            ensure!(!prompt.trim().is_empty(), "terminal World prompt is empty");
            validate_backend(target_backend_id)?;
            operation.validate()?;
            Ok(Self {
                command_id,
                target_backend_id,
                prompt,
                operation,
            })
        }
    }

    /// Exact dispatch values used to join an existing terminal input.
    pub struct ReplTerminalWorldInputLookupV1<'a> {
        pub request_id: &'a str,
        pub idempotency_key: &'a str,
        pub orchestration_session_id: &'a str,
        pub caller_participant_id: &'a str,
        pub world_id: &'a str,
        pub world_generation: u64,
        pub operation: &'a ReplTerminalWorldOperationV1,
        pub target_backend_id: &'a str,
        pub prompt: &'a str,
    }

    impl ReplTerminalWorldInputLookupV1<'_> {
        /// Select strict terminal-origin verification for this reserved namespace.
        pub fn is_terminal_request_id(request_id: &str) -> bool {
            request_id.starts_with(REQUEST_PREFIX)
        }
    }

    /// Identity the installed service must join to a live, adopted producer.
    pub struct ReplTerminalWorldProducerIdentityV1<'a> {
        pub peer_uid: u32,
        pub world_id: &'a str,
        pub world_generation: u64,
        pub producer_nonce_sha256: &'a str,
        pub policy_sha256: &'a str,
        pub workspace_root: &'a str,
    }

    /// Verified terminal origin. Only separate dispatch effect owners grant sends.
    pub struct ReplTerminalWorldInputProofV1 {
        record: ReplTerminalWorldInputRecordV1,
        request_id: String,
        idempotency_key: String,
        is_new_record: bool,
    }

    impl ReplTerminalWorldInputProofV1 {
        fn from_record(record: ReplTerminalWorldInputRecordV1, is_new_record: bool) -> Self {
            Self {
                request_id: request_id(&record.command_id),
                idempotency_key: idempotency_key(&record.command_id),
                record,
                is_new_record,
            }
        }

        pub fn request_id(&self) -> &str {
            &self.request_id
        }

        pub fn idempotency_key(&self) -> &str {
            &self.idempotency_key
        }

        pub fn is_new_record(&self) -> bool {
            self.is_new_record
        }

        pub fn operation(&self) -> &ReplTerminalWorldOperationV1 {
            &self.record.operation
        }

        pub fn target_backend_id(&self) -> &str {
            &self.record.target_backend_id
        }
    }

    impl AuthenticatedOrdinarySelectionV1 {
        /// Record the local REPL input before asking any dispatch-effect owner.
        #[allow(dead_code)] // The REPL actor is a separate consumer.
        pub(crate) fn record_repl_terminal_world_input_v1(
            &self,
            input: &LocalReplTerminalWorldInputV1<'_>,
            producer: &ReplPersistentSessionClient,
        ) -> Result<ReplTerminalWorldInputProofV1> {
            self.require_ordinary_configured_authority()?;
            ensure!(
                producer.uses_installed_service(),
                "terminal World input requires an installed REPL producer"
            );
            let ready = producer.ready();
            let nonce = digest(&ready.session_nonce);
            let (current, workspace, record) =
                self.with_ordinary_inspection_sources_v1(|_, source| {
                    let root = terminal_world_root(source)?;
                    let pin = root
                        .repl_bootstrap_worlds
                        .get(self.original_session_id())
                        .context("terminal World input has no pinned installed producer")?;
                    let world = source
                        .current
                        .authority
                        .world_binding
                        .as_ref()
                        .context("terminal World input has no current World")?;
                    let expected_nonce =
                        super::super::super::repl_world_replacement::pinned_producer_nonce(
                            root,
                            self.original_session_id(),
                            world,
                        );
                    ensure!(
                        world.world_id == ready.world_id && expected_nonce == Some(nonce.as_str()),
                        "terminal World input disagrees with the installed Ready producer"
                    );
                    let transaction = pin.transaction(root, self.original_session_id())?;
                    let StartTransactionStateV1::ContinuationRegistered {
                        registration_ref, ..
                    } = &transaction.state
                    else {
                        anyhow::bail!("terminal World input requires a registered REPL Host");
                    };
                    let PlatformPrincipalV1::Unix { uid, .. } = self.native_principal() else {
                        anyhow::bail!("terminal World input requires a Unix REPL principal");
                    };
                    let record = ReplTerminalWorldInputRecordV1 {
                        command_id: input.command_id.to_owned(),
                        session_id: self.original_session_id().to_owned(),
                        startup_transaction_id: transaction.transaction_id.clone(),
                        host_registration_ref: registration_ref.clone(),
                        selection_context_sha256: self.context_sha256()?,
                        target_backend_id: input.target_backend_id.to_owned(),
                        operation: input.operation.clone(),
                        resumed_from_participant_id: if input.operation
                            == ReplTerminalWorldOperationV1::Spawn
                        {
                            super::super::super::repl_world_replacement::spawn_predecessor(
                                root,
                                self.original_session_id(),
                                world,
                                input.target_backend_id,
                            )
                            .map(str::to_owned)
                        } else {
                            None
                        },
                        world: world.clone(),
                        producer_nonce_sha256: nonce,
                        policy_sha256: source
                            .current
                            .current_policy
                            .canonical_policy_snapshot_sha256
                            .clone(),
                        prompt_sha256: digest(input.prompt),
                        peer_uid: *uid,
                    };
                    record.verify_live_source(self, source, root)?;
                    let workspace = TrustedWorkspaceRoot::open_exact(
                        &source.current.authority.workspace_binding.workspace_root,
                    )?;
                    Ok((root.clone(), workspace, record))
                })?;
            let request = request_id(&record.command_id);
            if let Some(existing) = current.repl_terminal_world_inputs.get(&request) {
                ensure!(
                    existing == &record,
                    "terminal World command identity already differs"
                );
                return Ok(ReplTerminalWorldInputProofV1::from_record(record, false));
            }
            let mut next = current.clone();
            next.root_revision = current
                .root_revision
                .checked_add(1)
                .context("terminal World input authority revision exhausted")?;
            next.repl_terminal_world_inputs
                .insert(request, record.clone());
            let history = self.open_native_history()?;
            workspace.revalidate()?;
            store::commit_v3_root_exact_current_opened(
                self.held_authority().trusted_root(),
                &current,
                &next,
                || {
                    let sources = self.with_original_start_context_for_helper_comparison_v1(|_| {
                        workspace.revalidate()?;
                        history.metadata()?;
                        self.open_native_history()?;
                        Ok(())
                    });
                    sources.map_err(|_| {
                        store::BootstrapError::direct_host_inbox(
                            "terminal World input sources changed before publication",
                        )
                    })
                },
            )?;
            Ok(ReplTerminalWorldInputProofV1::from_record(record, true))
        }

        /// Join the exact originating input in the ordinary configured actor.
        #[allow(dead_code)] // The configured dispatch family is a separate consumer.
        pub(crate) fn read_repl_terminal_world_input_v1(
            &self,
            lookup: ReplTerminalWorldInputLookupV1<'_>,
        ) -> Result<ReplTerminalWorldInputProofV1> {
            self.require_ordinary_configured_authority()?;
            self.join_repl_terminal_world_input(lookup, |_| Ok(()))
        }

        /// Verify the exact terminal input and its adopted live producer.
        ///
        /// The synchronous verifier must independently join the authenticated
        /// connection peer and active producer. A failure returns no origin.
        ///
        /// ```no_run
        /// # fn verify(
        /// #     selection: &substrate_shell::AuthenticatedOrdinarySelectionV1,
        /// #     lookup: substrate_shell::ReplTerminalWorldInputLookupV1<'_>,
        /// #     live: impl FnOnce(substrate_shell::ReplTerminalWorldProducerIdentityV1<'_>) -> anyhow::Result<()>,
        /// # ) -> anyhow::Result<()> {
        /// let proof = selection.with_installed_repl_terminal_world_input_v1(lookup, live)?;
        /// assert!(!proof.is_new_record());
        /// # Ok(()) }
        /// ```
        pub fn with_installed_repl_terminal_world_input_v1(
            &self,
            lookup: ReplTerminalWorldInputLookupV1<'_>,
            verify_producer: impl FnOnce(ReplTerminalWorldProducerIdentityV1<'_>) -> Result<()>,
        ) -> Result<ReplTerminalWorldInputProofV1> {
            self.require_ordinary_service_home()?;
            self.join_repl_terminal_world_input(lookup, verify_producer)
        }

        fn join_repl_terminal_world_input(
            &self,
            lookup: ReplTerminalWorldInputLookupV1<'_>,
            check: impl FnOnce(ReplTerminalWorldProducerIdentityV1<'_>) -> Result<()>,
        ) -> Result<ReplTerminalWorldInputProofV1> {
            let record = self.with_ordinary_inspection_sources_v1(|_, source| {
                let root = terminal_world_root(source)?;
                let record = root
                    .repl_terminal_world_inputs
                    .get(lookup.request_id)
                    .context("terminal World dispatch has no accepted input")?;
                ensure!(
                    record.matches_lookup(&source.current.caller.participant_id, &lookup),
                    "terminal World dispatch differs from the accepted input"
                );
                record.verify_live_source(self, source, root)?;
                check(ReplTerminalWorldProducerIdentityV1 {
                    peer_uid: record.peer_uid,
                    world_id: &record.world.world_id,
                    world_generation: record.world.world_generation,
                    producer_nonce_sha256: &record.producer_nonce_sha256,
                    policy_sha256: &record.policy_sha256,
                    workspace_root: self.workspace_root(),
                })?;
                Ok(record.clone())
            })?;
            Ok(ReplTerminalWorldInputProofV1::from_record(record, false))
        }
    }

    fn terminal_world_root<'a>(
        source: &'a OrdinarySelectionReadSourceV1<'_, '_>,
    ) -> Result<&'a StateRootV3> {
        let VersionedStateRoot::V3(root) = source.source.captured_root() else {
            anyhow::bail!("terminal World input requires existing V3 authority");
        };
        Ok(root)
    }

    impl ReplTerminalWorldInputRecordV1 {
        fn matches_lookup(
            &self,
            caller_participant_id: &str,
            lookup: &ReplTerminalWorldInputLookupV1<'_>,
        ) -> bool {
            request_id(&self.command_id) == lookup.request_id
                && idempotency_key(&self.command_id) == lookup.idempotency_key
                && self.session_id == lookup.orchestration_session_id
                && caller_participant_id == lookup.caller_participant_id
                && self.world.world_id == lookup.world_id
                && self.world.world_generation == lookup.world_generation
                && &self.operation == lookup.operation
                && self.target_backend_id == lookup.target_backend_id
                && self.prompt_sha256 == digest(lookup.prompt)
        }

        fn verify_live_source(
            &self,
            selection: &AuthenticatedOrdinarySelectionV1,
            source: &OrdinarySelectionReadSourceV1,
            root: &StateRootV3,
        ) -> Result<()> {
            let transaction = self.transaction(root)?;
            let current = &source.current;
            let original = &source.original_start;
            let requested = selection.requested_selection();
            let native = selection.native_selection();
            ensure!(
                self.session_id == selection.original_session_id()
                    && self.selection_context_sha256 == selection.context_sha256()?
                    && matches!(selection.native_principal(), PlatformPrincipalV1::Unix { uid, .. } if *uid == self.peer_uid)
                    && matches!(selection.requested_principal(), PlatformPrincipalV1::Unix { uid, .. } if *uid == self.peer_uid)
                    && native.placement == AgentSelectionPlacementV1::Host
                    && requested.placement == AgentSelectionPlacementV1::World
                    && requested.backend_id == self.target_backend_id
                    && self.startup_transaction_id == transaction.transaction_id
                    && transaction.backend_id == native.backend_id
                    && transaction.start_intent_id == original.intent_id
                    && original.caller.kind == HostSessionTransitionCallerKindV1::Repl
                    && original.target_authoritative_participant_id
                        == current.caller.participant_id
                    && !root.successor_transition_intent_map.values().any(|intent| {
                        intent.orchestration_session_id == self.session_id
                            && intent.target_authoritative_participant_id
                                == current.caller.participant_id
                            && matches!(
                                intent.state,
                                HostSessionTransitionIntentStateV3::Applied { .. }
                            )
                    })
                    && current.caller.descriptor.backend_id == native.backend_id
                    && current.caller.descriptor.execution_scope == AgentExecutionScopeV1::Host
                    && current.authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached
                    && current
                        .authority
                        .active_authoritative_participant_id
                        .as_deref()
                        == Some(transaction.authoritative_participant_id.as_str())
                    && current.authority.world_binding.as_ref() == Some(&self.world)
                    && current.current_policy.canonical_policy_snapshot_sha256
                        == self.policy_sha256,
                "terminal World input is outside its exact active original REPL Start"
            );
            let StartTransactionStateV1::ContinuationRegistered {
                registration_ref,
                authority_revision_after,
                registered_at,
            } = &transaction.state
            else {
                anyhow::bail!("terminal World input requires a live registered Host");
            };
            ensure!(
                registration_ref == &self.host_registration_ref
                    && current.authority.internal_resume_handle_refs.last()
                        == Some(registration_ref),
                "terminal World input native Host registration moved"
            );
            let bytes = source
                .source
                .read_typed_object(
                    &root.authority_store_id,
                    root.root_revision,
                    registration_ref,
                    None,
                )
                .map_err(|error| {
                    anyhow::anyhow!("terminal World input typed registration refused: {error:?}")
                })?;
            let DecodedStartContinuationHandleV1::V2(handle) =
                decode_start_continuation_handle(registration_ref, &bytes)?
            else {
                anyhow::bail!("terminal World input requires a typed native continuation");
            };
            ensure!(
                handle.authority_store_id == root.authority_store_id
                    && handle.orchestration_session_id == self.session_id
                    && handle.participant_id == current.caller.participant_id
                    && handle.backend_id == native.backend_id
                    && handle.protocol == transaction.protocol
                    && handle.start_intent_id == transaction.start_intent_id
                    && handle.start_issuer_request_id == transaction.start_issuer_request_id
                    && handle.start_payload_commitment == transaction.start_payload_commitment
                    && handle.start_application_result_ref
                        == transaction.start_application_result_ref
                    && handle.start_run_id == transaction.start_run_id
                    && handle.authority_revision_after == *authority_revision_after
                    && matches!(&handle.state, StartContinuationHandleStateV2::Registered { observed_at, .. }
                        if observed_at == registered_at),
                "terminal World input does not join the original registered native run"
            );
            if let ReplTerminalWorldOperationV1::Continue { participant_id } = &self.operation {
                let mut registrations =
                    root.retained_worker_registration_journal
                        .values()
                        .filter(|entry| {
                            entry.orchestration_session_id == self.session_id
                                && entry.retained_participant_id == *participant_id
                                && entry.world_binding == self.world
                                && current
                                    .authority
                                    .retained_worker_refs
                                    .contains(&entry.retained_worker_ref)
                        });
                let registration = registrations
                    .next()
                    .context("terminal World Continue target is missing")?;
                ensure!(
                    registrations.next().is_none(),
                    "terminal World Continue target is ambiguous"
                );
                let target =
                    source.retained_target_graph(&registration.registration_id, participant_id)?;
                ensure!(
                    target.descriptor.backend_id == self.target_backend_id,
                    "terminal World Continue target backend differs"
                );
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectCommitmentV1;

        #[test]
        fn terminal_world_origin_requires_exact_dispatch_subject() {
            let command_id = Uuid::now_v7().to_string();
            let request = request_id(&command_id);
            let key = idempotency_key(&command_id);
            let operation = ReplTerminalWorldOperationV1::Continue {
                participant_id: "worker-1".into(),
            };
            let prompt = "keep this exact UTF-8 prompt: λ ";
            let input = LocalReplTerminalWorldInputV1::from_accepted_line(
                &command_id,
                "codex:member",
                prompt,
                operation.clone(),
            )
            .unwrap();
            let record = ReplTerminalWorldInputRecordV1 {
                command_id: input.command_id.into(),
                session_id: "session-1".into(),
                startup_transaction_id: "typed-start".into(),
                host_registration_ref: AuthorityObjectRefV1 {
                    ref_id: "original-registered-resume-handle".into(),
                    object_kind: AuthorityObjectKindV1::ResumeHandle,
                    schema_version: 2,
                    commitment: AuthorityObjectCommitmentV1::CanonicalSha256 {
                        digest_hex: "e".repeat(64),
                    },
                },
                selection_context_sha256: "a".repeat(64),
                target_backend_id: input.target_backend_id.into(),
                operation: input.operation,
                resumed_from_participant_id: None,
                world: WorldBindingV1 {
                    world_id: format!("wld_{}", Uuid::now_v7()),
                    world_generation: 3,
                },
                producer_nonce_sha256: "b".repeat(64),
                policy_sha256: "c".repeat(64),
                prompt_sha256: digest(input.prompt),
                peer_uid: 1000,
            };
            let bytes = serde_json::to_string(&record).unwrap();
            assert!(!bytes.contains(prompt));
            let record: ReplTerminalWorldInputRecordV1 = serde_json::from_str(&bytes).unwrap();
            let mut lookup = ReplTerminalWorldInputLookupV1 {
                request_id: &request,
                idempotency_key: &key,
                orchestration_session_id: "session-1",
                caller_participant_id: "original-host",
                world_id: &record.world.world_id,
                world_generation: 3,
                operation: &operation,
                target_backend_id: "codex:member",
                prompt,
            };
            assert!(ReplTerminalWorldInputLookupV1::is_terminal_request_id(
                &request
            ));
            assert!(record.matches_lookup("original-host", &lookup));
            assert!(!record.matches_lookup("another-host", &lookup));
            lookup.world_generation = 4;
            assert!(!record.matches_lookup("original-host", &lookup));
            lookup.world_generation = 3;
            lookup.prompt = prompt.trim();
            assert!(!record.matches_lookup("original-host", &lookup));
            lookup.prompt = prompt;
            lookup.operation = &ReplTerminalWorldOperationV1::Spawn;
            assert!(!record.matches_lookup("original-host", &lookup));
            lookup.operation = &operation;
            lookup.idempotency_key = "different";
            assert!(!record.matches_lookup("original-host", &lookup));
        }
    }
}

impl ReplTerminalWorldInputRecordV1 {
    pub(in crate::execution::agent_runtime::host_session_authority) fn owns_settlement_session(
        &self,
        session: &str,
    ) -> bool {
        self.session_id == session
    }
}
