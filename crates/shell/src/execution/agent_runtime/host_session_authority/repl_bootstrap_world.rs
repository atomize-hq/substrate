//! Exact World retirement for a REPL Start with an indeterminate submission.

pub(crate) mod terminal_world_input;

use std::collections::BTreeSet;

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

use super::{
    schema::{
        AuthorityObjectCommitmentV1, HostSessionPostureV1, HostSessionTransitionCallerKindV1,
        HostSessionTransitionModeV1, TimestampV1, WorldBindingV1,
    },
    store_schema::{
        DurableSessionAuthorityV1, HostSessionTransitionIntentStateV2, SessionNamespaceRecordV1,
        StartTransactionRecordV1, StartTransactionStateV1, StateRootV3,
    },
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplBootstrapWorldV1 {
    startup_transaction_id: String,
    world: WorldBindingV1,
    producer_nonce_sha256: String,
    state: BootstrapWorldStateV1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", deny_unknown_fields)]
enum BootstrapWorldStateV1 {
    Pinned,
    Retired {
        authority_before: AuthorityObjectCommitmentV1,
        authority_after: AuthorityObjectCommitmentV1,
        retired_at: TimestampV1,
    },
}

impl ReplBootstrapWorldV1 {
    pub(super) fn is_retired(&self) -> bool {
        matches!(&self.state, BootstrapWorldStateV1::Retired { .. })
    }

    pub(super) fn retires_transaction(&self, transaction: &StartTransactionRecordV1) -> bool {
        self.is_retired() && self.startup_transaction_id == transaction.transaction_id
    }

    /// Reproduce the only allowed authority update from the original Start.
    pub(super) fn reproduce_retirement(
        &self,
        predecessor: &DurableSessionAuthorityV1,
        predecessor_commitment: &AuthorityObjectCommitmentV1,
    ) -> Result<Option<(DurableSessionAuthorityV1, &AuthorityObjectCommitmentV1)>> {
        let BootstrapWorldStateV1::Retired {
            authority_before,
            authority_after,
            retired_at,
        } = &self.state
        else {
            return Ok(None);
        };
        ensure!(
            authority_before == predecessor_commitment,
            "REPL bootstrap retirement predecessor commitment changed"
        );
        let next = self.retired_authority(predecessor, retired_at)?;
        Ok(Some((next, authority_after)))
    }

    fn retired_authority(
        &self,
        predecessor: &DurableSessionAuthorityV1,
        retired_at: &TimestampV1,
    ) -> Result<DurableSessionAuthorityV1> {
        ensure!(
            predecessor.authority_revision == 1
                && predecessor.lifecycle_posture == HostSessionPostureV1::ActiveAttached
                && predecessor.world_binding.as_ref() == Some(&self.world)
                && predecessor.retained_worker_refs.is_empty()
                && predecessor.internal_resume_handle_refs.is_empty()
                && retired_at.as_str() >= predecessor.updated_at.as_str(),
            "REPL bootstrap retirement requires the original unregistered World-bound authority"
        );
        let mut next = predecessor.clone();
        next.authority_revision = 2;
        next.lifecycle_posture = HostSessionPostureV1::Terminal;
        next.world_binding = None;
        next.updated_at = retired_at.clone();
        Ok(next)
    }

    pub(super) fn pinned_producer_nonce(&self, world: &WorldBindingV1) -> Option<&str> {
        (!self.is_retired() && &self.world == world).then_some(&self.producer_nonce_sha256)
    }

    pub(super) fn transaction<'a>(
        &self,
        root: &'a StateRootV3,
        session: &str,
    ) -> Result<&'a StartTransactionRecordV1> {
        let transaction = root
            .start_transaction_map
            .get(&self.startup_transaction_id)
            .context("missing REPL bootstrap Start transaction")?;
        let start = root
            .transition_intent_map
            .get(&transaction.start_intent_id)
            .context("missing REPL bootstrap applied Start intent")?;
        ensure!(
            transaction.orchestration_session_id == session
                && transaction.authority_store_id == root.authority_store_id
                && transaction.start_authority_revision == 1
                && transaction.public_scope == "host"
                && transaction.public_backend_id == transaction.backend_id
                && start.mode == HostSessionTransitionModeV1::Start
                && start.caller.kind == HostSessionTransitionCallerKindV1::Repl
                && start.world_binding.as_ref() == Some(&self.world)
                && transaction.world_id.as_deref() == Some(self.world.world_id.as_str())
                && transaction.world_generation == Some(self.world.world_generation)
                && matches!(
                    &start.state,
                    HostSessionTransitionIntentStateV2::Applied {
                        authority_revision_after: 1,
                        application_result_ref,
                        ..
                    } if application_result_ref == &transaction.start_application_result_ref
                ),
            "REPL bootstrap record does not join the exact applied World-bound Host Start"
        );
        Ok(transaction)
    }
}

pub(super) fn validate_records(root: &StateRootV3) -> Result<()> {
    let mut worlds = BTreeSet::new();
    for (session, record) in &root.repl_bootstrap_worlds {
        ensure!(
            valid_world_id(&record.world.world_id)
                && lower_sha256(&record.producer_nonce_sha256)
                && worlds.insert(record.world.world_id.as_str()),
            "invalid REPL bootstrap producer identity"
        );
        let transaction = record.transaction(root, session)?;
        if let BootstrapWorldStateV1::Retired { retired_at, .. } = &record.state {
            let Some(SessionNamespaceRecordV1::Authority(authority)) =
                root.session_namespace_map.get(session)
            else {
                anyhow::bail!("retired REPL bootstrap current authority is missing");
            };
            ensure!(
                matches!(
                    &transaction.state,
                    StartTransactionStateV1::PromptSubmissionIndeterminate {
                        barrier_committed_at,
                        declared_at,
                    } if barrier_committed_at.as_str() <= declared_at.as_str()
                        && retired_at.as_str() >= declared_at.as_str()
                ) && authority.authority_revision == 2
                    && authority.lifecycle_posture == HostSessionPostureV1::Terminal
                    && authority.world_binding.is_none()
                    && authority.internal_resume_handle_refs.is_empty()
                    && authority.retained_worker_refs.is_empty()
                    && !root.attached_repl_turns.contains_key(session),
                "retired REPL bootstrap did not preserve its indeterminate Start"
            );
        }
    }
    Ok(())
}

fn valid_world_id(world_id: &str) -> bool {
    world_id.strip_prefix("wld_").is_some_and(|value| {
        uuid::Uuid::parse_str(value)
            .is_ok_and(|uuid| uuid.get_version_num() == 7 && uuid.to_string() == value)
    })
}

fn lower_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::execution::{
        agent_runtime::host_session_authority::{
            facade::{self, AuthorityObservationV1, HostSessionAuthority},
            schema::{AgentExecutionScopeV1, DurableSessionAuthorityOriginV1},
            store,
            store_schema::{authority_record_commitment, VersionedStateRoot},
            trusted_fs::TrustedWorkspaceRoot,
        },
        routing::ConfirmedReplBootstrapWorldRetirementV1,
    };

    impl HostSessionAuthority {
        pub(crate) fn pin_repl_bootstrap_world(
            &self,
            expected: &AuthorityObservationV1,
            world_id: &str,
            world_generation: u64,
            producer_nonce_sha256: &str,
        ) -> Result<()> {
            ensure!(
                valid_world_id(world_id) && lower_sha256(producer_nonce_sha256),
                "invalid installed REPL World producer identity"
            );
            let session = &expected.orchestration_session_id;
            let root = read_root(self)?;
            ensure!(
                root.root_revision == expected.root_revision,
                "REPL bootstrap authority moved before producer pin"
            );
            let workspace = self.with_workspace_current_actor_nonreconciling_v1(
                session,
                expected,
                |current| {
                    Ok((|| -> Result<_> {
                        ensure!(
                            current.authority.authority_revision == 1
                                && current.authority.lifecycle_posture
                                    == HostSessionPostureV1::ActiveAttached
                                && current.authority.internal_resume_handle_refs.is_empty()
                                && current.authority.retained_worker_refs.is_empty()
                                && current.caller.descriptor.execution_scope
                                    == AgentExecutionScopeV1::Host
                                && current
                                    .authority
                                    .world_binding
                                    .as_ref()
                                    .is_some_and(|binding| binding.world_id == world_id
                                        && binding.world_generation == world_generation),
                            "World producer pin requires the original active World-bound REPL Host"
                        );
                        Ok(TrustedWorkspaceRoot::open_exact(
                            &current.authority.workspace_binding.workspace_root,
                        )?)
                    })())
                },
            )??;
            let Some(SessionNamespaceRecordV1::Authority(current)) =
                root.session_namespace_map.get(session)
            else {
                anyhow::bail!("original REPL Host authority disappeared");
            };
            let DurableSessionAuthorityOriginV1::StartIntent { intent_id, .. } = &current.origin;
            let mut transactions = root
                .start_transaction_map
                .values()
                .filter(|transaction| transaction.start_intent_id == *intent_id);
            let transaction = transactions
                .next()
                .context("missing typed REPL bootstrap Start")?;
            ensure!(
                transactions.next().is_none(),
                "REPL bootstrap Start is ambiguous"
            );
            let record = ReplBootstrapWorldV1 {
                startup_transaction_id: transaction.transaction_id.clone(),
                world: WorldBindingV1 {
                    world_id: world_id.into(),
                    world_generation,
                },
                producer_nonce_sha256: producer_nonce_sha256.into(),
                state: BootstrapWorldStateV1::Pinned,
            };
            record.transaction(&root, session)?;
            if let Some(existing) = root.repl_bootstrap_worlds.get(session) {
                ensure!(existing == &record, "REPL bootstrap producer pin conflicts");
                return Ok(());
            }
            ensure!(
                matches!(
                    &transaction.state,
                    StartTransactionStateV1::PromptNotSubmitted
                ),
                "REPL bootstrap World must be pinned before native submission"
            );
            let mut next = root.clone();
            next.repl_bootstrap_worlds
                .insert(session.to_owned(), record);
            publish(self, &workspace, &root, next, || {
                // Closeout snapshots the home's top-level entries under this same
                // authority lock. Prepare the private parent before a continuation
                // can race closeout. The publication guard may run more than once.
                self.trusted_root()
                    .directory()
                    .create_directory("runtime-control")
                    .map(|_| ())
                    .map_err(|_| {
                        store::BootstrapError::direct_host_inbox(
                            "could not prepare private REPL runtime-control directory",
                        )
                    })
            })
        }

        pub(crate) fn retire_indeterminate_repl_bootstrap_world(
            &self,
            session: &str,
            proof: &ConfirmedReplBootstrapWorldRetirementV1,
        ) -> Result<()> {
            let root = read_root(self)?;
            let record = root
                .repl_bootstrap_worlds
                .get(session)
                .context("REPL bootstrap World producer was not pinned")?;
            ensure!(
                proof.world_id() == record.world.world_id
                    && proof.world_generation() == record.world.world_generation
                    && proof.producer_nonce_sha256() == record.producer_nonce_sha256,
                "REPL World retirement does not match the pinned producer"
            );
            let transaction = record.transaction(&root, session)?;
            let StartTransactionStateV1::PromptSubmissionIndeterminate { declared_at, .. } =
                &transaction.state
            else {
                anyhow::bail!("REPL World retirement requires an indeterminate, unaccepted Start");
            };
            if record.is_retired() {
                return verify_retired_history(self, &root, session);
            }
            let gateway = self.observe_current_host_gateway_run_v1(
                session,
                &transaction.authoritative_participant_id,
                &transaction.backend_id,
                &transaction.start_run_id,
            )?;
            let run = gateway.current_run();
            ensure!(
                run.observation().root_revision == root.root_revision
                    && run.transition_mode() == HostSessionTransitionModeV1::Start
                    && run.original_start_intent_id() == transaction.start_intent_id
                    && run.application_result_ref() == &transaction.start_application_result_ref
                    && gateway.original_descriptor().execution_scope == AgentExecutionScopeV1::Host,
                "original REPL World-bound Host moved before retirement"
            );
            let Some(SessionNamespaceRecordV1::Authority(current)) =
                root.session_namespace_map.get(session)
            else {
                anyhow::bail!("original REPL Host authority disappeared");
            };
            let retired_at = TimestampV1::parse(
                chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
            )?;
            ensure!(
                retired_at.as_str() >= declared_at.as_str(),
                "REPL retirement time regressed"
            );
            let terminal = record.retired_authority(current, &retired_at)?;
            let workspace =
                TrustedWorkspaceRoot::open_exact(&current.workspace_binding.workspace_root)?;
            gateway.revalidate()?;

            let mut next = root.clone();
            next.session_namespace_map.insert(
                session.into(),
                SessionNamespaceRecordV1::Authority(Box::new(terminal.clone())),
            );
            next.repl_bootstrap_worlds
                .get_mut(session)
                .context("REPL World producer pin disappeared")?
                .state = BootstrapWorldStateV1::Retired {
                authority_before: run.observation().authority_record_commitment.clone(),
                authority_after: authority_record_commitment(&terminal)?,
                retired_at,
            };
            publish(self, &workspace, &root, next, || Ok(()))
        }
    }

    fn read_root(authority: &HostSessionAuthority) -> Result<StateRootV3> {
        store::with_existing_current_host_run_snapshot_opened(
            authority.trusted_root(),
            |snapshot| {
                Ok(match snapshot.captured_root() {
                    VersionedStateRoot::V3(root) => Ok(root.as_ref().clone()),
                    _ => Err(anyhow::anyhow!(
                        "REPL bootstrap requires existing V3 authority"
                    )),
                })
            },
        )?
    }

    fn verify_retired_history(
        authority: &HostSessionAuthority,
        root: &StateRootV3,
        session: &str,
    ) -> Result<()> {
        store::with_existing_current_host_run_snapshot_opened(
            authority.trusted_root(),
            |snapshot| {
                Ok((|| {
                    ensure!(
                        matches!(snapshot.captured_root(), VersionedStateRoot::V3(captured)
                            if captured.as_ref() == root),
                        "REPL retirement authority moved"
                    );
                    facade::exact_v3_authority_history_with_reader(root, session, |reference| {
                        snapshot
                            .read_typed_object(
                                &root.authority_store_id,
                                root.root_revision,
                                reference,
                                None,
                            )
                            .map_err(|error| format!("{error:?}"))
                    })?;
                    Ok(())
                })())
            },
        )?
    }

    fn publish(
        authority: &HostSessionAuthority,
        workspace: &TrustedWorkspaceRoot,
        current: &StateRootV3,
        mut next: StateRootV3,
        mut publication_guard: impl FnMut() -> Result<(), store::BootstrapError>,
    ) -> Result<()> {
        next.root_revision = current
            .root_revision
            .checked_add(1)
            .context("REPL bootstrap authority revision exhausted")?;
        facade::validate_v3_schema_with_external_exact_authority_history(&next)?;
        store::commit_v3_root_exact_current_opened(
            authority.trusted_root(),
            current,
            &next,
            || {
                workspace.revalidate().map_err(|_| {
                    store::BootstrapError::direct_host_inbox(
                        "REPL bootstrap workspace changed before publication",
                    )
                })?;
                publication_guard()
            },
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::agent_runtime::host_session_authority::{
        schema::{
            CanonicalDirectoryV1, DirectoryPhysicalIdentityV1, DurableSessionAuthorityOriginV1,
            WorkspaceBindingV1,
        },
        store_schema::authority_record_commitment,
    };

    #[test]
    fn repl_bootstrap_retirement_reconstructs_only_the_pinned_world_edge() {
        let world = WorldBindingV1 {
            world_id: format!("wld_{}", uuid::Uuid::now_v7()),
            world_generation: 3,
        };
        let before_time = TimestampV1::parse("2026-11-25T01:00:00.000000000Z").unwrap();
        let retired_at = TimestampV1::parse("2026-11-25T01:00:01.000000000Z").unwrap();
        let initial = DurableSessionAuthorityV1 {
            schema_version: 1,
            orchestration_session_id: "session".into(),
            shell_trace_session_id: "trace".into(),
            authority_revision: 1,
            origin: DurableSessionAuthorityOriginV1::StartIntent {
                intent_id: "intent".into(),
                issuer_request_id: "request".into(),
                payload_commitment: AuthorityObjectCommitmentV1::CanonicalSha256 {
                    digest_hex: "a".repeat(64),
                },
            },
            authoritative_participant_lineage: vec!["owner".into()],
            active_authoritative_participant_id: Some("owner".into()),
            workspace_binding: WorkspaceBindingV1 {
                authority_store_id: format!("as_{}", "c".repeat(32)),
                workspace_root: CanonicalDirectoryV1 {
                    physical_path: "/project".into(),
                    physical_identity: DirectoryPhysicalIdentityV1::Linux {
                        device_id: 1,
                        inode: 2,
                    },
                },
                authority_store_root: CanonicalDirectoryV1 {
                    physical_path: "/authority".into(),
                    physical_identity: DirectoryPhysicalIdentityV1::Linux {
                        device_id: 1,
                        inode: 3,
                    },
                },
            },
            world_binding: Some(world.clone()),
            host_attach_contract_ref: None,
            retained_worker_refs: Vec::new(),
            internal_resume_handle_refs: Vec::new(),
            lifecycle_posture: HostSessionPostureV1::ActiveAttached,
            current_policy_ref: None,
            current_policy_revision: None,
            updated_at: before_time,
        };
        let mut record = ReplBootstrapWorldV1 {
            startup_transaction_id: "transaction".into(),
            world,
            producer_nonce_sha256: "b".repeat(64),
            state: BootstrapWorldStateV1::Pinned,
        };
        let before = authority_record_commitment(&initial).unwrap();
        assert!(record
            .reproduce_retirement(&initial, &before)
            .unwrap()
            .is_none());
        let expected = record.retired_authority(&initial, &retired_at).unwrap();
        let after = authority_record_commitment(&expected).unwrap();
        record.state = BootstrapWorldStateV1::Retired {
            authority_before: before.clone(),
            authority_after: after.clone(),
            retired_at,
        };
        let reconstructed: ReplBootstrapWorldV1 =
            serde_json::from_slice(&serde_json::to_vec(&record).unwrap()).unwrap();
        let (terminal, commitment) = reconstructed
            .reproduce_retirement(&initial, &before)
            .unwrap()
            .unwrap();
        assert_eq!(terminal, expected);
        assert_eq!(terminal.authority_revision, 2);
        assert_eq!(terminal.lifecycle_posture, HostSessionPostureV1::Terminal);
        assert_eq!(terminal.world_binding, None);
        assert_eq!(terminal.origin, initial.origin);
        assert_eq!(
            terminal.authoritative_participant_lineage,
            initial.authoritative_participant_lineage
        );
        assert_eq!(commitment, &after);
        assert!(reconstructed
            .reproduce_retirement(&initial, &after)
            .is_err());

        let mut moved = initial;
        moved.world_binding.as_mut().unwrap().world_generation += 1;
        assert!(reconstructed.reproduce_retirement(&moved, &before).is_err());
    }
}
