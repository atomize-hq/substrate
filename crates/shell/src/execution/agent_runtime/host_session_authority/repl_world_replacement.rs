//! Revisioned policy reconciliation for an attached REPL's installed World.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

use super::{
    canonical_json,
    hash::canonical_sha256,
    schema::{
        AuthorityObjectCommitmentV1, AuthorityObjectKindV1, AuthorityObjectRefV1,
        HostSessionPostureV1, PolicyObjectHashInputV1, TimestampV1, WorldBindingV1,
    },
    store_schema::{
        authority_record_commitment, DurableSessionAuthorityV1, SessionNamespaceRecordV1,
        StateRootV3,
    },
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplWorldReplacementV1 {
    operation_id: String,
    session_id: String,
    participant_id: String,
    authority_revision_before: u64,
    authority_before: AuthorityObjectCommitmentV1,
    previous: WorldBindingV1,
    previous_nonce_sha256: String,
    previous_policy: AuthorityObjectRefV1,
    previous_policy_revision: String,
    previous_policy_hash: String,
    next: WorldBindingV1,
    next_policy_hash: String,
    next_project_root: String,
    next_fs_mode: substrate_common::WorldFsMode,
    next_isolate_network: bool,
    next_allowed_domains: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior_retained_member: Option<ReplReplacementWorkerV1>,
    state: ReplWorldReplacementStateV1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct ReplReplacementWorkerV1 {
    backend_id: String,
    participant_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", deny_unknown_fields)]
enum ReplWorldReplacementStateV1 {
    Pending,
    Committed {
        next_nonce_sha256: String,
        policy: Box<AuthorityObjectRefV1>,
        authority_after: AuthorityObjectCommitmentV1,
        committed_at: TimestampV1,
    },
}

impl ReplWorldReplacementV1 {
    pub(super) fn completed_for(&self, session: &str, world: &WorldBindingV1) -> bool {
        self.session_id == session
            && &self.next == world
            && matches!(self.state, ReplWorldReplacementStateV1::Committed { .. })
    }

    pub(super) fn next_nonce_sha256(&self) -> Option<&str> {
        match &self.state {
            ReplWorldReplacementStateV1::Committed {
                next_nonce_sha256, ..
            } => Some(next_nonce_sha256),
            ReplWorldReplacementStateV1::Pending => None,
        }
    }

    pub(super) fn session_id(&self) -> &str {
        &self.session_id
    }

    pub(super) fn operation_id(&self) -> &str {
        &self.operation_id
    }

    pub(super) fn is_committed(&self) -> bool {
        matches!(self.state, ReplWorldReplacementStateV1::Committed { .. })
    }

    fn policy_object(&self) -> PolicyObjectHashInputV1 {
        PolicyObjectHashInputV1 {
            schema_version: 1,
            policy_revision: self.operation_id.clone(),
            canonical_policy_snapshot_sha256: self.next_policy_hash.clone(),
        }
    }

    fn verify_predecessor(&self, authority: &DurableSessionAuthorityV1) -> Result<()> {
        ensure!(
            authority.orchestration_session_id == self.session_id
                && authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached
                && authority.active_authoritative_participant_id.as_deref()
                    == Some(&self.participant_id)
                && authority.authority_revision == self.authority_revision_before
                && authority_record_commitment(authority)? == self.authority_before
                && authority.world_binding.as_ref() == Some(&self.previous)
                && authority.current_policy_ref.as_ref() == Some(&self.previous_policy)
                && authority.current_policy_revision.as_ref()
                    == Some(&self.previous_policy_revision),
            "REPL World replacement predecessor changed"
        );
        Ok(())
    }

    fn successor(
        &self,
        authority: &DurableSessionAuthorityV1,
        policy: &AuthorityObjectRefV1,
        committed_at: &TimestampV1,
    ) -> Result<DurableSessionAuthorityV1> {
        self.verify_predecessor(authority)?;
        ensure!(
            committed_at.as_str() >= authority.updated_at.as_str()
                && policy.object_kind == AuthorityObjectKindV1::Policy
                && policy.schema_version == 1
                && policy.commitment
                    == AuthorityObjectCommitmentV1::CanonicalSha256 {
                        digest_hex: canonical_sha256(&self.policy_object())?,
                    },
            "REPL World replacement policy or time differs"
        );
        let mut next = authority.clone();
        next.authority_revision = authority
            .authority_revision
            .checked_add(1)
            .context("REPL World replacement authority revision exhausted")?;
        next.world_binding = Some(self.next.clone());
        next.current_policy_ref = Some(policy.clone());
        next.current_policy_revision = Some(self.operation_id.clone());
        next.updated_at = committed_at.clone();
        Ok(next)
    }

    pub(super) fn predecessor_revision(&self) -> u64 {
        self.authority_revision_before
    }

    pub(super) fn previous_policy(&self) -> (&AuthorityObjectRefV1, &str) {
        (
            &self.previous_policy,
            self.previous_policy_revision.as_str(),
        )
    }

    pub(super) fn reproduce_shaped(
        &self,
        predecessor: &DurableSessionAuthorityV1,
    ) -> Result<Option<(DurableSessionAuthorityV1, &AuthorityObjectCommitmentV1)>> {
        let ReplWorldReplacementStateV1::Committed {
            policy,
            authority_after,
            committed_at,
            ..
        } = &self.state
        else {
            return Ok(None);
        };
        if predecessor.authority_revision != self.authority_revision_before {
            return Ok(None);
        }
        Ok(Some((
            self.successor(predecessor, policy, committed_at)?,
            authority_after,
        )))
    }

    pub(super) fn reproduce(
        &self,
        predecessor: &DurableSessionAuthorityV1,
        read: &mut impl FnMut(&AuthorityObjectRefV1) -> Result<Vec<u8>, String>,
    ) -> Result<Option<(DurableSessionAuthorityV1, &AuthorityObjectCommitmentV1)>> {
        let Some(edge) = self.reproduce_shaped(predecessor)? else {
            return Ok(None);
        };
        let policy = edge
            .0
            .current_policy_ref
            .as_ref()
            .context("replacement omitted successor policy")?;
        let old: PolicyObjectHashInputV1 =
            canonical_json::from_slice(&read(&self.previous_policy).map_err(anyhow::Error::msg)?)?;
        let published: PolicyObjectHashInputV1 =
            canonical_json::from_slice(&read(policy).map_err(anyhow::Error::msg)?)?;
        ensure!(
            old.policy_revision == self.previous_policy_revision
                && old.canonical_policy_snapshot_sha256 == self.previous_policy_hash
                && published == self.policy_object(),
            "REPL World replacement policy objects differ"
        );
        Ok(Some(edge))
    }
}

pub(super) fn committed_replacement<'a>(
    root: &'a StateRootV3,
    session: &str,
    world: &WorldBindingV1,
) -> Option<&'a ReplWorldReplacementV1> {
    root.repl_world_replacements
        .values()
        .find(|entry| entry.completed_for(session, world))
}

pub(super) fn spawn_predecessor<'a>(
    root: &'a StateRootV3,
    session: &str,
    world: &WorldBindingV1,
    backend: &str,
) -> Option<&'a str> {
    let member = committed_replacement(root, session, world)?
        .prior_retained_member
        .as_ref()?;
    (member.backend_id == backend).then_some(member.participant_id.as_str())
}

pub(super) fn origin_replacement<'a>(
    root: &'a StateRootV3,
    session: &str,
    original: Option<&WorldBindingV1>,
) -> Option<&'a ReplWorldReplacementV1> {
    let original = original?;
    root.repl_world_replacements.values().find(|entry| {
        entry.session_id == session && entry.is_committed() && &entry.previous == original
    })
}

/// Recognize a policy whose edge was validated through the complete exact history.
pub(super) fn has_reconciled_policy(
    root: &StateRootV3,
    authority: &DurableSessionAuthorityV1,
) -> bool {
    authority
        .world_binding
        .as_ref()
        .and_then(|world| committed_replacement(root, &authority.orchestration_session_id, world))
        .is_some_and(|entry| {
            matches!(&entry.state, ReplWorldReplacementStateV1::Committed { policy, .. }
            if authority.current_policy_ref.as_ref() == Some(policy.as_ref())
                && authority.current_policy_revision.as_ref() == Some(&entry.operation_id))
        })
}

pub(super) fn pinned_producer_nonce<'a>(
    root: &'a StateRootV3,
    session: &str,
    world: &WorldBindingV1,
) -> Option<&'a str> {
    committed_replacement(root, session, world)
        .and_then(ReplWorldReplacementV1::next_nonce_sha256)
        .or_else(|| {
            root.repl_bootstrap_worlds
                .get(session)?
                .pinned_producer_nonce(world)
        })
}

pub(super) fn physically_superseded(
    root: &StateRootV3,
    session: &str,
    previous: &WorldBindingV1,
    current: &WorldBindingV1,
) -> bool {
    let mut retired = previous;
    while retired.world_generation < current.world_generation {
        let Some(edge) = root.repl_world_replacements.values().find(|edge| {
            edge.session_id == session && &edge.previous == retired && edge.is_committed()
        }) else {
            return false;
        };
        if retired.world_generation.checked_add(1) != Some(edge.next.world_generation) {
            return false;
        }
        retired = &edge.next;
    }
    previous != current && retired == current
}

pub(super) fn validate_records(root: &StateRootV3) -> Result<()> {
    use std::collections::BTreeSet;

    let mut next_worlds = BTreeSet::new();
    let mut superseded_worlds = BTreeSet::new();
    let mut pending_sessions = BTreeSet::new();
    for (operation, entry) in &root.repl_world_replacements {
        ensure!(
            operation == &entry.operation_id
                && uuid_v7(operation)
                && entry
                    .previous
                    .world_id
                    .strip_prefix("wld_")
                    .is_some_and(uuid_v7)
                && entry
                    .next
                    .world_id
                    .strip_prefix("wld_")
                    .is_some_and(uuid_v7)
                && entry.previous.world_id != entry.next.world_id
                && entry.previous.world_generation.checked_add(1)
                    == Some(entry.next.world_generation)
                && entry.authority_revision_before > 1
                && !entry.participant_id.is_empty()
                && std::path::Path::new(&entry.next_project_root).is_absolute()
                && lower_sha256(&entry.previous_nonce_sha256)
                && lower_sha256(&entry.previous_policy_hash)
                && lower_sha256(&entry.next_policy_hash)
                && next_worlds.insert(&entry.next.world_id)
                && superseded_worlds.insert(&entry.previous.world_id)
                && pinned_producer_nonce(root, &entry.session_id, &entry.previous)
                    == Some(entry.previous_nonce_sha256.as_str()),
            "invalid REPL World replacement identity"
        );
        ensure!(
            matches!(
                root.session_namespace_map.get(&entry.session_id),
                Some(SessionNamespaceRecordV1::Authority(_))
            ),
            "REPL World replacement omitted its authority"
        );
        if let Some(member) = &entry.prior_retained_member {
            ensure!(
                substrate_broker::validate_backend_id(&member.backend_id).is_ok()
                    && root
                        .retained_worker_registration_journal
                        .values()
                        .filter(|registration| {
                            registration.orchestration_session_id == entry.session_id
                                && registration.retained_participant_id == member.participant_id
                                && registration.world_binding == entry.previous
                                && registration.authority_revision_after
                                    <= entry.authority_revision_before
                        })
                        .count()
                        == 1,
                "REPL World replacement predecessor member is unregistered"
            );
        }
        match &entry.state {
            ReplWorldReplacementStateV1::Pending => ensure!(
                pending_sessions.insert(&entry.session_id),
                "multiple pending REPL World replacements"
            ),
            ReplWorldReplacementStateV1::Committed {
                next_nonce_sha256,
                policy,
                ..
            } => ensure!(
                lower_sha256(next_nonce_sha256)
                    && root.object_index.get(&policy.ref_id).is_some_and(|index| {
                        index.object_kind == AuthorityObjectKindV1::Policy
                            && index.object_schema_version == 1
                    }),
                "REPL World replacement omitted committed policy or producer"
            ),
        }
    }
    Ok(())
}

fn lower_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn uuid_v7(value: &str) -> bool {
    uuid::Uuid::parse_str(value)
        .is_ok_and(|id| id.get_version_num() == 7 && id.to_string() == value)
}

#[cfg(target_os = "linux")]
pub use linux::OrdinaryReplWorldReplacementSourceV1;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::execution::{
        agent_runtime::native_launch_context::AuthenticatedOrdinarySelectionV1, policy_model,
        policy_snapshot, routing::ReplPersistentSessionClient,
    };
    use sha2::{Digest, Sha256};
    use transport_api_types::{AgentSelectionPlacementV1, OrdinaryReplWorldReplacementRequestV1};

    use crate::execution::agent_runtime::host_session_authority::{
        facade::OrdinarySelectionReadSourceV1,
        hash::{canonical_object_bytes, CanonicalObjectHashInputV1},
        store,
        store_schema::VersionedStateRoot,
        trusted_fs::TrustedWorkspaceRoot,
    };

    /// Exact independently evaluated successor spec under the pending HSA read.
    pub struct OrdinaryReplWorldReplacementSourceV1<'a> {
        pub session_id: &'a str,
        pub previous_policy_hash: &'a str,
        pub next_policy_hash: &'a str,
        pub workspace_root: &'a str,
        pub next_fs_mode: substrate_common::WorldFsMode,
        pub next_isolate_network: bool,
        pub next_allowed_domains: &'a [String],
    }

    type Wire = OrdinaryReplWorldReplacementRequestV1;

    impl AuthenticatedOrdinarySelectionV1 {
        pub(crate) fn begin_installed_repl_world_replacement(
            &self,
            previous: &ReplPersistentSessionClient,
            next_policy_hash: &str,
        ) -> Result<Wire> {
            ensure!(
                previous.uses_installed_service(),
                "REPL World replacement requires installed custody"
            );
            let selected = self.refresh_original_selection()?;
            let (policy_hash, spec) = current_world_spec(&selected)?;
            ensure!(
                policy_hash == next_policy_hash,
                "REPL World replacement policy changed before staging"
            );
            let start =
                crate::execution::orchestrator_world_dispatch::ordinary_start_selection_carrier(
                    &selected,
                )?;
            let ready = previous.ready();
            let (world_id, generation) = selected
                .current_world_binding()
                .context("REPL World replacement needs a current binding")?;
            ensure!(
                world_id == ready.world_id,
                "REPL World replacement producer differs"
            );
            let wire = Wire {
                start,
                operation_id: uuid::Uuid::now_v7().to_string(),
                previous_world_id: world_id.to_owned(),
                previous_world_generation: generation,
                previous_session_nonce: ready.session_nonce.clone(),
                next_world_id: format!("wld_{}", uuid::Uuid::now_v7()),
                next_world_generation: generation
                    .checked_add(1)
                    .context("REPL World generation exhausted")?,
            };
            wire.validate().map_err(anyhow::Error::msg)?;
            use crate::execution::agent_runtime::retained_worker_runtime::{
                RetainedWorkerRuntime, WorldLanePublicTurnTargetObservationV1,
            };
            let target = &selected.requested_selection().backend_id;
            let prior_retained_member = match RetainedWorkerRuntime
                .resolve_ordinary_public_turn_target_by_backend(&selected, target)
            {
                WorldLanePublicTurnTargetObservationV1::Unique { participant } => {
                    Some(ReplReplacementWorkerV1 {
                        backend_id: target.clone(),
                        participant_id: participant,
                    })
                }
                _ => None,
            };
            let (root, record) = selected.with_ordinary_inspection_sources_v1(|_, facts| {
                let root = root(facts)?;
                ensure!(
                    !root.repl_world_replacements.values().any(|entry| {
                        entry.session_id == selected.original_session_id() && !entry.is_committed()
                    }),
                    "REPL World replacement is unresolved"
                );
                let current = &facts.current;
                let previous = current
                    .authority
                    .world_binding
                    .as_ref()
                    .context("REPL World binding absent")?;
                let producer_nonce = digest(&wire.previous_session_nonce);
                verify_active_owner(&selected, facts, root, previous, &producer_nonce)?;
                let record = ReplWorldReplacementV1 {
                    operation_id: wire.operation_id.clone(),
                    session_id: selected.original_session_id().to_owned(),
                    participant_id: current.caller.participant_id.clone(),
                    authority_revision_before: current.authority.authority_revision,
                    authority_before: current.observation.authority_record_commitment.clone(),
                    previous: previous.clone(),
                    previous_nonce_sha256: producer_nonce,
                    previous_policy: current
                        .authority
                        .current_policy_ref
                        .clone()
                        .context("REPL World policy absent")?,
                    previous_policy_revision: current.current_policy.policy_revision.clone(),
                    previous_policy_hash: current
                        .current_policy
                        .canonical_policy_snapshot_sha256
                        .clone(),
                    next: WorldBindingV1 {
                        world_id: wire.next_world_id.clone(),
                        world_generation: wire.next_world_generation,
                    },
                    next_policy_hash: policy_hash,
                    next_project_root: spec
                        .project_dir
                        .to_str()
                        .context("non-UTF-8 REPL World project")?
                        .to_owned(),
                    next_fs_mode: spec.fs_mode,
                    next_isolate_network: spec.isolate_network,
                    next_allowed_domains: spec.allowed_domains,
                    prior_retained_member,
                    state: ReplWorldReplacementStateV1::Pending,
                };
                record.verify_predecessor(&current.authority)?;
                Ok((root.clone(), record))
            })?;
            let mut next = root.clone();
            next.repl_world_replacements
                .insert(wire.operation_id.clone(), record);
            publish(&selected, &root, next, || Ok(()))?;
            Ok(wire)
        }

        /// Hold the authenticated pending authority and independently resolved
        /// spec through the installed service's exact physical preparation.
        ///
        /// ```no_run
        /// # use substrate_shell::AuthenticatedOrdinarySelectionV1;
        /// # fn check(owner: &AuthenticatedOrdinarySelectionV1, wire: &transport_api_types::OrdinaryReplWorldReplacementRequestV1) -> anyhow::Result<()> {
        /// owner.with_installed_ordinary_repl_world_replacement_v1(wire, |_source| Ok(()))
        /// # }
        /// ```
        pub fn with_installed_ordinary_repl_world_replacement_v1<T>(
            &self,
            wire: &Wire,
            verify: impl FnOnce(OrdinaryReplWorldReplacementSourceV1<'_>) -> Result<T>,
        ) -> Result<T> {
            self.require_ordinary_service_home()?;
            wire.validate().map_err(anyhow::Error::msg)?;
            ensure!(
                crate::execution::orchestrator_world_dispatch::ordinary_start_selection_carrier(
                    self
                )? == wire.start,
                "REPL World replacement changed its original Start"
            );
            let (policy_hash, spec) = current_world_spec(self)?;
            self.with_ordinary_inspection_sources_v1(|_, facts| {
                let root = root(facts)?;
                let pending = read_pending(wire, facts, root)?;
                verify_active_owner(
                    self,
                    facts,
                    root,
                    &pending.previous,
                    &pending.previous_nonce_sha256,
                )?;
                ensure!(
                    pending.next_policy_hash == policy_hash
                        && spec.project_dir.to_str() == Some(pending.next_project_root.as_str())
                        && pending.next_fs_mode == spec.fs_mode
                        && pending.next_isolate_network == spec.isolate_network
                        && pending.next_allowed_domains == spec.allowed_domains,
                    "installed REPL World replacement spec differs"
                );
                verify(OrdinaryReplWorldReplacementSourceV1 {
                    session_id: &pending.session_id,
                    previous_policy_hash: &pending.previous_policy_hash,
                    next_policy_hash: &pending.next_policy_hash,
                    workspace_root: &pending.next_project_root,
                    next_fs_mode: pending.next_fs_mode,
                    next_isolate_network: pending.next_isolate_network,
                    next_allowed_domains: &pending.next_allowed_domains,
                })
            })
        }

        pub(crate) fn commit_installed_repl_world_replacement(
            &self,
            wire: &Wire,
            successor: &ReplPersistentSessionClient,
        ) -> Result<()> {
            let next_nonce = successor.confirmed_repl_world_replacement(wire)?;
            let (current, record, authority) =
                self.with_ordinary_inspection_sources_v1(|_, facts| {
                    let root = root(facts)?;
                    let record = read_pending(wire, facts, root)?;
                    Ok((
                        root.clone(),
                        record.clone(),
                        facts.current.authority.clone(),
                    ))
                })?;
            let (current_policy_hash, _) = current_world_spec(self)?;
            ensure!(
                record.next_policy_hash == current_policy_hash,
                "REPL World replacement policy changed before commit"
            );
            let policy = record.policy_object();
            let bytes = canonical_object_bytes(
                AuthorityObjectKindV1::Policy,
                CanonicalObjectHashInputV1::Policy(&policy),
            )?;
            let generated = store::prepare_generated_object_v3_opened(
                self.held_authority().trusted_root(),
                current.root_revision,
                AuthorityObjectKindV1::Policy,
                &bytes,
                None,
            )?;
            let reference = generated.reference;
            let committed_at = TimestampV1::parse(
                chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
            )?;
            let after = record.successor(&authority, &reference, &committed_at)?;
            let mut next = current.clone();
            next.repl_world_replacements
                .get_mut(&record.operation_id)
                .context("REPL World replacement disappeared")?
                .state = ReplWorldReplacementStateV1::Committed {
                next_nonce_sha256: digest(next_nonce),
                policy: Box::new(reference.clone()),
                authority_after: authority_record_commitment(&after)?,
                committed_at,
            };
            next.session_namespace_map.insert(
                record.session_id,
                SessionNamespaceRecordV1::Authority(Box::new(after)),
            );
            super::super::start_continuity::insert_present(&mut next, &reference, bytes.len())
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            publish(self, &current, next, || {
                ensure!(
                    successor.confirmed_repl_world_replacement(wire)? == next_nonce,
                    "REPL replacement physical readiness changed before publication"
                );
                Ok(())
            })
        }
    }

    fn verify_active_owner(
        selection: &AuthenticatedOrdinarySelectionV1,
        facts: &OrdinarySelectionReadSourceV1<'_, '_>,
        root: &StateRootV3,
        previous: &WorldBindingV1,
        nonce: &str,
    ) -> Result<()> {
        use super::super::schema::HostSessionTransitionCallerKindV1;

        let current = &facts.current;
        let bootstrap = root
            .repl_bootstrap_worlds
            .get(selection.original_session_id())
            .context("REPL World replacement requires its original producer")?;
        let transaction = bootstrap.transaction(root, selection.original_session_id())?;
        let producer = pinned_producer_nonce(root, selection.original_session_id(), previous);
        ensure!(
            selection.native_selection().placement == AgentSelectionPlacementV1::Host
                && selection.requested_selection().placement == AgentSelectionPlacementV1::World
                && facts.original_start.caller.kind == HostSessionTransitionCallerKindV1::Repl
                && facts.original_start.target_authoritative_participant_id
                    == current.caller.participant_id
                && current.authority.lifecycle_posture == HostSessionPostureV1::ActiveAttached
                && current.authority.world_binding.as_ref() == Some(previous)
                && producer == Some(nonce)
                && matches!(
                    transaction.state,
                    super::super::store_schema::StartTransactionStateV1::ContinuationRegistered { .. }
                )
                && root
                    .attached_repl_turns
                    .get(selection.original_session_id())
                    .is_none_or(|ledger| ledger.idle_for_registration(transaction)),
            "REPL World replacement requires the exact registered Host and live producer"
        );
        Ok(())
    }

    fn read_pending<'a>(
        wire: &Wire,
        facts: &OrdinarySelectionReadSourceV1<'_, '_>,
        root: &'a StateRootV3,
    ) -> Result<&'a ReplWorldReplacementV1> {
        let record = root
            .repl_world_replacements
            .get(&wire.operation_id)
            .context("REPL World replacement was not staged")?;
        ensure!(
            !record.is_committed()
                && wire.previous_world_id == record.previous.world_id
                && wire.previous_world_generation == record.previous.world_generation
                && digest(&wire.previous_session_nonce) == record.previous_nonce_sha256
                && wire.next_world_id == record.next.world_id
                && wire.next_world_generation == record.next.world_generation,
            "REPL World replacement differs from pending authority"
        );
        record.verify_predecessor(&facts.current.authority)?;
        Ok(record)
    }

    fn current_world_spec(
        selection: &AuthenticatedOrdinarySelectionV1,
    ) -> Result<(String, world_api::WorldSpec)> {
        let home = selection.held_authority().bootstrap_home();
        let workspace = std::path::Path::new(selection.workspace_root());
        let effective =
            policy_model::resolve_effective_policy_for_bootstrap_home(workspace, &home)?;
        let network = policy_snapshot::resolve_world_network_policy_for_bootstrap_home(
            workspace,
            &home,
            &selection.captured_effective_config(),
        )?;
        let hash = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&network.snapshot)?)
        );
        let spec = policy_snapshot::world_spec_for_network_policy(
            workspace.to_path_buf(),
            effective.world_fs_mode,
            &network,
        );
        Ok((hash, spec))
    }

    fn root<'a>(facts: &'a OrdinarySelectionReadSourceV1<'_, '_>) -> Result<&'a StateRootV3> {
        let VersionedStateRoot::V3(root) = facts.source.captured_root() else {
            anyhow::bail!("REPL World replacement requires typed V3 authority");
        };
        Ok(root)
    }

    fn publish(
        selection: &AuthenticatedOrdinarySelectionV1,
        current: &StateRootV3,
        mut next: StateRootV3,
        physical_ready: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let workspace = selection.with_ordinary_inspection_sources_v1(|context, _| {
            Ok(TrustedWorkspaceRoot::open_exact(
                &context.workspace_binding.workspace_root,
            )?)
        })?;
        next.root_revision = current
            .root_revision
            .checked_add(1)
            .context("REPL World replacement root revision exhausted")?;
        store::commit_v3_root_exact_current_opened(
            selection.held_authority().trusted_root(),
            current,
            &next,
            || {
                workspace.revalidate().map_err(|_| {
                    store::BootstrapError::direct_host_inbox(
                        "REPL World replacement workspace changed before publication",
                    )
                })?;
                physical_ready().map_err(|_| {
                    store::BootstrapError::direct_host_inbox(
                        "REPL World replacement physical readiness changed before publication",
                    )
                })
            },
        )?;
        Ok(())
    }

    fn digest(value: &str) -> String {
        format!("{:x}", Sha256::digest(value.as_bytes()))
    }
}

impl ReplWorldReplacementV1 {
    pub(in crate::execution::agent_runtime::host_session_authority) fn owns_settlement_session(
        &self,
        session: &str,
    ) -> bool {
        self.session_id == session
    }
}
