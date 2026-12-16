//! Admission of NEW ordinary work population at the existing owner locks.
//! Original selection identity is insufficient after its controller settles.

use super::super::{
    facade::{validate_locked_post_hsa_authority_binding, AuthorityObservationV1},
    schema::{
        HostSessionPostureV1, HostSessionTransitionCallerKindV1, HostSessionTransitionModeV1,
        WorldBindingV1,
    },
    store::{self, BootstrapError},
    store_schema::{
        HostSessionTransitionIntentStateV2, HostSessionTransitionIntentStateV3,
        SessionNamespaceRecordV1, StartTransactionStateV1, VersionedStateRoot,
    },
};
use crate::execution::agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1;
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::path::Path;

/// No serialization or caller-field constructor. This binds a genuine current
/// run observation to its exact locked preimage. It grants no World send and is
/// unnecessary for progress/retry of already-captured independent work.
pub(crate) struct AuthenticatedOrdinaryWorldPublicationV1 {
    observation: AuthorityObservationV1,
    root_bytes: Vec<u8>,
    participant: String,
    intent_id: String,
    run_id: String,
    mode: HostSessionTransitionModeV1,
}

pub(crate) fn authenticate_ordinary_world_publication(
    selection: &AuthenticatedOrdinarySelectionV1,
) -> Result<AuthenticatedOrdinaryWorldPublicationV1> {
    selection.require_ordinary_configured_authority()?;
    authenticate_current_ordinary_world_publication(selection, false)
}

pub(crate) fn authenticate_ordinary_service_task_receiver_publication(
    selection: &AuthenticatedOrdinarySelectionV1,
) -> Result<AuthenticatedOrdinaryWorldPublicationV1> {
    selection.require_ordinary_service_home()?;
    ensure!(
        selection.current_world_binding().is_some(),
        "ordinary Task receiver requires an attached World"
    );
    authenticate_current_ordinary_world_publication(selection, false)
}

// The control-only successor may continue a retained member. It cannot
// use its Attach to enroll a new World, publish a Task, Spawn or Fork.
pub(crate) fn authenticate_ordinary_retained_turn_publication(
    selection: &AuthenticatedOrdinarySelectionV1,
) -> Result<AuthenticatedOrdinaryWorldPublicationV1> {
    selection.require_ordinary_configured_authority()?;
    authenticate_current_ordinary_world_publication(selection, true)
}

fn is_repl_worker_successor(root: &VersionedStateRoot, session: &str, intent_id: &str) -> bool {
    use super::super::store_schema::HostSessionStartupOwnershipApplicationV1;
    let VersionedStateRoot::V3(root) = root else {
        return false;
    };
    root.successor_transition_intent_map.get(intent_id).is_some_and(|intent| {
        intent.orchestration_session_id == session
            && intent.mode == HostSessionTransitionModeV1::Attach
            && intent.caller.kind == HostSessionTransitionCallerKindV1::PublicCli
            && intent.world_binding.as_ref().is_some_and(|world|root.has_settled_repl_handoff(session,world))
            && matches!(&intent.state,HostSessionTransitionIntentStateV3::Applied { startup_ownership,.. }
                if matches!(startup_ownership.as_ref(), HostSessionStartupOwnershipApplicationV1::Accepted { .. }))
            && !root.stop_transaction_map.values().any(|stop|stop.orchestration_session_id==session)
    })
}

fn authenticate_current_ordinary_world_publication(
    selection: &AuthenticatedOrdinarySelectionV1,
    retained_turn: bool,
) -> Result<AuthenticatedOrdinaryWorldPublicationV1> {
    use transport_api_types::AgentSelectionPlacementV1;
    // Both entry points just validated their required home and selection.
    ensure!(
        selection.native_selection().placement == AgentSelectionPlacementV1::Host
            && selection.requested_selection().placement == AgentSelectionPlacementV1::World,
        "new ordinary World work requires its genuine local controller roles"
    );
    let authority = selection.held_authority();
    let current = authority.resolve_current_exact(selection.original_session_id(), None)?;
    ensure!(
        current.caller.participant_id == selection.current_participant_id()
            && current.authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached,
        "new ordinary World work requires the actual active controller"
    );
    // Source capture must never migrate or otherwise publish authority state.
    let root = store::read_opened_root_v2_or_v3(authority.trusted_root())?;
    ensure!(
        current.observation.root_revision == root.root_revision(),
        "World publication authority moved during current-run capture"
    );
    let original = match &root {
        VersionedStateRoot::V2(root) => root
            .transition_intent_map
            .get(selection.original_start_intent_id()),
        VersionedStateRoot::V3(root) => root
            .transition_intent_map
            .get(selection.original_start_intent_id()),
        VersionedStateRoot::V1(_) => None,
    }
    .ok_or_else(|| anyhow::anyhow!("World publication original Start absent"))?;
    let (intent_id, run_id) = if original.target_authoritative_participant_id
        == current.caller.participant_id
    {
        (original.intent_id.clone(), original.run_id.clone())
    } else {
        let VersionedStateRoot::V3(root) = &root else {
            anyhow::bail!("World publication current successor source absent");
        };
        let candidates = root
            .successor_transition_intent_map
            .values()
            .filter(|intent| {
                intent.orchestration_session_id == current.authority.orchestration_session_id
                    && intent.target_authoritative_participant_id == current.caller.participant_id
                    && matches!(
                        intent.state,
                        HostSessionTransitionIntentStateV3::Applied { .. }
                    )
            })
            .collect::<Vec<_>>();
        let [intent] = candidates.as_slice() else {
            anyhow::bail!("World publication current run is absent or ambiguous");
        };
        (intent.intent_id.clone(), intent.run_id.clone())
    };
    let observed = authority.observe_current_host_gateway_run_v1(
        selection.original_session_id(),
        &current.caller.participant_id,
        &selection.native_selection().backend_id,
        &run_id,
    )?;
    let outcome = (|| {
        let run = observed.current_run();
        ensure!(
            run.intent_id() == intent_id
                && run.run_id() == run_id
                && run.original_start_intent_id() == selection.original_start_intent_id()
                && run.authority_store_id() == selection.authority_store_id()
                && (matches!(
                    run.transition_mode(),
                    HostSessionTransitionModeV1::Start | HostSessionTransitionModeV1::ResumeOneTurn
                ) || (retained_turn
                    && run.transition_mode() == HostSessionTransitionModeV1::Attach
                    && is_repl_worker_successor(
                        &root,
                        selection.original_session_id(),
                        &intent_id
                    ))),
            "World publication current issued run differs"
        );
        let fresh = authority.resolve_current_exact(selection.original_session_id(), None)?;
        ensure!(
            fresh.observation == current.observation && fresh.caller == current.caller,
            "World publication current authority changed"
        );
        Ok(AuthenticatedOrdinaryWorldPublicationV1 {
            observation: current.observation,
            root_bytes: root.to_canonical_bytes()?,
            participant: current.caller.participant_id,
            intent_id,
            run_id,
            mode: run.transition_mode(),
        })
    })();
    // Finalizers run on refusals too, without carrying a lock across IPC.
    let current_exit = observed.revalidate();
    let source_exit = selection.revalidate();
    current_exit?;
    source_exit?;
    outcome
}

impl AuthenticatedOrdinaryWorldPublicationV1 {
    pub(crate) fn authenticate_repl_start_enrollment(
        selection: &AuthenticatedOrdinarySelectionV1,
    ) -> Result<(Self, WorldBindingV1)> {
        let publication = authenticate_ordinary_world_publication(selection)?;
        let result = (|| {
            let root = store::read_opened_root_v2_or_v3(selection.held_authority().trusted_root())?;
            publication.verify_locked_ordinary_world_publication(&root)?;
            let VersionedStateRoot::V3(root) = root else {
                anyhow::bail!("REPL B1 enrollment requires a typed Start transaction");
            };
            let intent = root
                .transition_intent_map
                .get(&publication.intent_id)
                .ok_or_else(|| anyhow::anyhow!("REPL B1 enrollment requires the original Start"))?;
            let binding = intent
                .world_binding
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("REPL B1 enrollment requires an attached World"))?;
            let exact_world = Some((binding.world_id.as_str(), binding.world_generation));
            ensure!(
                publication.mode == HostSessionTransitionModeV1::Start
                    && intent.caller.kind == HostSessionTransitionCallerKindV1::Repl
                    && selection.original_world_binding() == exact_world
                    && selection.current_world_binding() == exact_world,
                "REPL B1 enrollment requires the original applied REPL Start and exact World"
            );

            let mut transactions = root
                .start_transaction_map
                .values()
                .filter(|transaction| transaction.start_intent_id == intent.intent_id);
            let transaction = transactions.next().ok_or_else(|| {
                anyhow::anyhow!("REPL B1 enrollment requires its Host transaction")
            })?;
            let backend = &selection.native_selection().backend_id;
            ensure!(
                transactions.next().is_none()
                    && transaction.orchestration_session_id == selection.original_session_id()
                    && transaction.authoritative_participant_id == publication.participant
                    && transaction.start_run_id == publication.run_id
                    && transaction.backend_id == *backend
                    && transaction.public_backend_id == *backend
                    && transaction.public_scope == "host"
                    && transaction.world_id.as_deref() == Some(binding.world_id.as_str())
                    && transaction.world_generation == Some(binding.world_generation)
                    && matches!(
                        transaction.state,
                        StartTransactionStateV1::PromptNotSubmitted
                    ),
                "REPL B1 enrollment requires one exact Host transaction before prompt submission"
            );
            Ok(binding.clone())
        })();
        selection.revalidate()?;
        Ok((publication, result?))
    }

    pub(crate) fn verify_locked_ordinary_world_publication(
        &self,
        root: &VersionedStateRoot,
    ) -> Result<(), BootstrapError> {
        let refusal = || BootstrapError::world_controller_source_guard();
        validate_locked_post_hsa_authority_binding(root, &self.observation, None)
            .map_err(|_| refusal())?;
        if root.to_canonical_bytes().map_err(|_| refusal())? != self.root_bytes {
            return Err(refusal());
        }
        let (sessions, starts) = match root {
            VersionedStateRoot::V2(root) => {
                (&root.session_namespace_map, &root.transition_intent_map)
            }
            VersionedStateRoot::V3(root) => {
                (&root.session_namespace_map, &root.transition_intent_map)
            }
            VersionedStateRoot::V1(_) => return Err(refusal()),
        };
        let Some(SessionNamespaceRecordV1::Authority(authority)) =
            sessions.get(&self.observation.orchestration_session_id)
        else {
            return Err(refusal());
        };
        if authority.lifecycle_posture != HostSessionPostureV1::ActiveAttached
            || authority.active_authoritative_participant_id.as_ref() != Some(&self.participant)
        {
            return Err(refusal());
        }
        let active = match self.mode {
            HostSessionTransitionModeV1::Start => {
                starts.get(&self.intent_id).is_some_and(|intent| {
                    intent.run_id == self.run_id
                        && intent.target_authoritative_participant_id == self.participant
                        && matches!(
                            intent.state,
                            HostSessionTransitionIntentStateV2::Applied { .. }
                        )
                })
            }
            HostSessionTransitionModeV1::ResumeOneTurn => match root {
                VersionedStateRoot::V3(root) => root
                    .successor_transition_intent_map
                    .get(&self.intent_id)
                    .is_some_and(|intent| {
                        intent.run_id == self.run_id
                            && intent.target_authoritative_participant_id == self.participant
                            && matches!(
                                intent.state,
                                HostSessionTransitionIntentStateV3::Applied { .. }
                            )
                    }),
                _ => false,
            },
            HostSessionTransitionModeV1::Attach => is_repl_worker_successor(
                root,
                &self.observation.orchestration_session_id,
                &self.intent_id,
            ),
        };
        if !active {
            return Err(refusal());
        }
        Ok(())
    }
}

fn authenticate_repl_custody_receiver(
    selection: &AuthenticatedOrdinarySelectionV1,
) -> Result<(
    AuthenticatedOrdinaryWorldPublicationV1,
    WorldBindingV1,
    String,
)> {
    use transport_api_types::AgentSelectionPlacementV1;

    selection.require_ordinary_service_home()?;
    let authority = selection.held_authority();
    let current = authority.resolve_current_exact(selection.original_session_id(), None)?;
    let world = current
        .authority
        .world_binding
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("REPL World custody is missing its binding"))?;
    let exact_world = Some((world.world_id.as_str(), world.world_generation));
    ensure!(
        selection.native_selection().placement == AgentSelectionPlacementV1::Host
            && selection.requested_selection().placement == AgentSelectionPlacementV1::World
            && selection.current_world_binding() == exact_world
            && current.caller.participant_id == selection.current_participant_id()
            && current.authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached,
        "REPL World custody requires the exact active Host and selected World"
    );
    let frozen = store::read_opened_root_v2_or_v3(authority.trusted_root())?;
    let VersionedStateRoot::V3(root) = &frozen else {
        anyhow::bail!("REPL World custody requires a registered typed Start");
    };
    let operation_id = if selection.original_world_binding() == exact_world {
        selection.original_start_intent_id().to_owned()
    } else {
        super::super::repl_world_replacement::committed_replacement(
            root,
            selection.original_session_id(),
            world,
        )
        .ok_or_else(|| anyhow::anyhow!("REPL World has no committed replacement"))?
        .operation_id()
        .to_owned()
    };
    let original = root
        .transition_intent_map
        .get(selection.original_start_intent_id())
        .ok_or_else(|| anyhow::anyhow!("REPL World custody original Start absent"))?;
    ensure!(
        original.mode == HostSessionTransitionModeV1::Start
            && original.caller.kind == HostSessionTransitionCallerKindV1::Repl
            && original
                .world_binding
                .as_ref()
                .map(|binding| { (binding.world_id.as_str(), binding.world_generation) })
                == selection.original_world_binding()
            && original.target_authoritative_participant_id == current.caller.participant_id,
        "REPL World custody requires the original applied REPL Start"
    );
    let observed = authority.observe_current_host_gateway_run_v1(
        selection.original_session_id(),
        &current.caller.participant_id,
        &selection.native_selection().backend_id,
        &original.run_id,
    )?;
    let result = (|| {
        let proof = observed.current_run();
        ensure!(
            proof.intent_id() == original.intent_id
                && proof.run_id() == original.run_id
                && proof.transition_mode() == HostSessionTransitionModeV1::Start
                && proof.authority_store_id() == selection.authority_store_id(),
            "REPL World custody changed the native Host run"
        );
        let mut transactions = root
            .start_transaction_map
            .values()
            .filter(|transaction| transaction.start_intent_id == original.intent_id);
        let registered = transactions
            .next()
            .ok_or_else(|| anyhow::anyhow!("REPL World custody has no typed Host transaction"))?;
        ensure!(
            transactions.next().is_none()
                && registered.orchestration_session_id == selection.original_session_id()
                && registered.authoritative_participant_id == current.caller.participant_id
                && registered.start_run_id == original.run_id
                && registered.public_scope == "host"
                && registered.public_backend_id == selection.native_selection().backend_id
                && original.world_binding.as_ref().is_some_and(|binding| {
                    registered.world_id.as_deref() == Some(binding.world_id.as_str())
                        && registered.world_generation == Some(binding.world_generation)
                })
                && matches!(
                    registered.state,
                    StartTransactionStateV1::ContinuationRegistered { .. }
                ),
            "REPL World custody requires one exact registered Host continuation"
        );
        let publication = AuthenticatedOrdinaryWorldPublicationV1 {
            observation: current.observation,
            root_bytes: frozen.to_canonical_bytes()?,
            participant: current.caller.participant_id,
            intent_id: original.intent_id.clone(),
            run_id: original.run_id.clone(),
            mode: HostSessionTransitionModeV1::Start,
        };
        publication.verify_locked_ordinary_world_publication(&frozen)?;
        Ok((publication, world.clone(), operation_id))
    })();
    observed.revalidate()?;
    selection.revalidate()?;
    result
}

fn require_repl_adoption_observation(
    captured: &AuthorityObservationV1,
    current: &AuthorityObservationV1,
    world_matches: bool,
) -> Result<()> {
    ensure!(
        world_matches,
        "REPL World custody authority changed before adoption"
    );
    if current.root_revision > captured.root_revision {
        let mut expected = captured.clone();
        expected.root_revision = current.root_revision;
        if *current == expected {
            return Err(store::CurrentHostRunCutAdvancedV1.into());
        }
    }
    ensure!(
        current == captured,
        "REPL World custody authority changed before adoption"
    );
    Ok(())
}

/// Exact policy and identity of an applied World-attached REPL Start.
pub struct OrdinaryReplWorldCustodyV1 {
    pub session_id: String,
    pub participant_id: String,
    pub world_id: String,
    pub world_generation: u64,
    pub policy_ref_id: String,
    pub policy_hash: String,
    pub operation_id: String,
    pub world_spec: world_api::WorldSpec,
}

impl AuthenticatedOrdinarySelectionV1 {
    /// Hold the exact registered REPL Start while the installed service adopts
    /// its existing World. The callback is synchronous and must join actual
    /// physical custody independently.
    ///
    /// ```no_run
    /// # fn check(selection: &substrate_shell::AuthenticatedOrdinarySelectionV1) -> anyhow::Result<()> {
    /// selection.with_ordinary_repl_world_custody(|source| {
    ///     assert!(!source.world_id.is_empty());
    ///     Ok(())
    /// })?;
    /// # Ok(()) }
    /// ```
    pub fn with_ordinary_repl_world_custody<T>(
        &self,
        adopt: impl FnOnce(&OrdinaryReplWorldCustodyV1) -> Result<T>,
    ) -> Result<T> {
        use crate::execution::{policy_model, policy_snapshot};

        let authority = self.held_authority();
        let mut adopt = Some(adopt);
        // An inaugural Host terminal can publish while we acquire the lock.
        // Reacquire the complete proof once for that pre-effect race only.
        let outcome = super::super::current_host_run::with_fresh_host_gateway_cut(1, || {
            let (publication, world, operation_id) = authenticate_repl_custody_receiver(self)?;
            let current = authority.resolve_current_exact(self.original_session_id(), None)?;
            require_repl_adoption_observation(
                &publication.observation,
                &current.observation,
                current.authority.world_binding.as_ref() == Some(&world),
            )?;
            let policy_ref = current
                .authority
                .current_policy_ref
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("REPL World custody omitted current policy"))?;
            let home = authority.bootstrap_home();
            let workspace = Path::new(self.workspace_root());
            let effective =
                policy_model::resolve_effective_policy_for_bootstrap_home(workspace, &home)?;
            let network = policy_snapshot::resolve_world_network_policy_for_bootstrap_home(
                workspace,
                &home,
                &self.captured_effective_config(),
            )?;
            let policy_hash = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&network.snapshot)?)
            );
            ensure!(
                policy_hash == current.current_policy.canonical_policy_snapshot_sha256
                    && current.authority.current_policy_revision.as_ref()
                        == Some(&current.current_policy.policy_revision),
                "REPL World custody policy changed before adoption"
            );
            let source = OrdinaryReplWorldCustodyV1 {
                session_id: current.authority.orchestration_session_id,
                participant_id: current.caller.participant_id,
                world_id: world.world_id,
                world_generation: world.world_generation,
                policy_ref_id: policy_ref.ref_id.clone(),
                policy_hash,
                operation_id,
                world_spec: policy_snapshot::world_spec_for_network_policy(
                    workspace.to_path_buf(),
                    effective.world_fs_mode,
                    &network,
                ),
            };
            self.revalidate()?;
            store::with_existing_ordinary_selection_snapshot_opened(
                authority.trusted_root(),
                |transaction| {
                    let locked = transaction.captured_root();
                    Ok((|| -> Result<Result<T>> {
                        if let Err(refusal) =
                            publication.verify_locked_ordinary_world_publication(locked)
                        {
                            let mut latest = publication.observation.clone();
                            latest.root_revision = locked.root_revision();
                            if latest.root_revision > publication.observation.root_revision
                                && validate_locked_post_hsa_authority_binding(locked, &latest, None)
                                    .is_ok()
                            {
                                tracing::debug!(
                                    stage = "locked_world_publication",
                                    "REPL World authority advanced before adoption"
                                );
                                return Err(store::CurrentHostRunCutAdvancedV1.into());
                            }
                            return Err(refusal.into());
                        }
                        let adopt = adopt.take().ok_or_else(|| {
                            anyhow::anyhow!("REPL World adoption callback was already consumed")
                        })?;
                        // Keep the effect outcome outside the retry decision.
                        Ok(adopt(&source))
                    })())
                },
            )
            .map_err(|error| anyhow::anyhow!("REPL World custody HSA snapshot failed: {error:?}"))?
        })
        .inspect_err(|error| {
            tracing::warn!(
                root_cut_advanced = error.is::<store::CurrentHostRunCutAdvancedV1>(),
                "REPL World custody admission refused"
            );
        })?;
        self.revalidate()?;
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::agent_runtime::host_session_authority::schema::{
        AuthorityObjectCommitmentV1, CanonicalDirectoryV1, DirectoryPhysicalIdentityV1,
    };

    #[test]
    fn test_repl_adoption_retries_only_root_advance_before_effect() {
        use crate::execution::agent_runtime::host_session_authority::current_host_run::with_fresh_host_gateway_cut;

        let captured = AuthorityObservationV1 {
            authority_store_id: "store".into(),
            bootstrap_home: CanonicalDirectoryV1 {
                physical_path: "/test".into(),
                physical_identity: DirectoryPhysicalIdentityV1::Linux {
                    device_id: 1,
                    inode: 2,
                },
            },
            orchestration_session_id: "session".into(),
            root_revision: 4,
            authority_revision: 1,
            authority_record_commitment: AuthorityObjectCommitmentV1::CanonicalSha256 {
                digest_hex: "a".repeat(64),
            },
            authoritative_lineage_commitment: AuthorityObjectCommitmentV1::CanonicalSha256 {
                digest_hex: "b".repeat(64),
            },
        };
        let mut advanced = captured.clone();
        advanced.root_revision += 1;
        let mut attempts = 0;
        with_fresh_host_gateway_cut(1, || {
            attempts += 1;
            let proof = if attempts == 1 { &captured } else { &advanced };
            require_repl_adoption_observation(proof, &advanced, true)
        })
        .unwrap();
        assert_eq!(attempts, 2);

        let wrong_world =
            require_repl_adoption_observation(&captured, &advanced, false).unwrap_err();
        assert!(!wrong_world.is::<store::CurrentHostRunCutAdvancedV1>());

        let mut different_lineage = advanced;
        different_lineage.authority_revision += 1;
        let refusal =
            require_repl_adoption_observation(&captured, &different_lineage, true).unwrap_err();
        assert!(!refusal.is::<store::CurrentHostRunCutAdvancedV1>());
    }
}
