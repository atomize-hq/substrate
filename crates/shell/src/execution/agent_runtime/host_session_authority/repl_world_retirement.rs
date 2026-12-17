//! Authenticate the settled exact World before its service owner retires it.

use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use world_api::{SharedWorldBindingSnapshot, SharedWorldBindingState};

use super::{
    repl_world_replacement::pinned_producer_nonce,
    schema::{HostSessionPostureV1, HostSessionTransitionCallerKindV1, WorldBindingV1},
    store_schema::{
        HostSessionStopIntentStateV1, StartTransactionRecordV1, StartTransactionStateV1,
        StateRootV3, VersionedStateRoot,
    },
};
use crate::execution::agent_runtime::{
    dispatch_policy_commitment::{
        decode_world_controller_e2_session_sources, DispatchPolicyCommitmentSubjectV1,
    },
    native_launch_context::AuthenticatedOrdinarySelectionV1,
    retained_worker_runtime::authenticate_world_retirement_worker_sources,
    state_store::authenticate_ordinary_world_work_session_cut_v1,
    world_work_execution_supervisor::decode_ordinary_accepted_observation,
};

#[derive(Clone, Copy)]
enum TerminalWorldRoute<'a> {
    Repl {
        producer_nonce: &'a str,
        policy_hash: &'a str,
    },
    Public,
}

impl StateRootV3 {
    pub(crate) fn is_retained_repl_session(&self, session: &str) -> bool {
        self.repl_bootstrap_worlds.contains_key(session)
    }

    /// A Host selected by the REPL can carry a World binding. It is usable
    /// by a public successor only after the checked attached ledger became
    /// historical and the same installed producer was pinned at Start.
    pub(crate) fn has_settled_repl_handoff(&self, session: &str, world: &WorldBindingV1) -> bool {
        self.attached_repl_turns.contains_key(session)
            && pinned_producer_nonce(self, session, world).is_some()
            && self
                .repl_bootstrap_worlds
                .get(session)
                .and_then(|pin| pin.transaction(self, session).ok())
                .is_some_and(|transaction| {
                    matches!(
                        transaction.state,
                        StartTransactionStateV1::TurnSettledAwaitingResponse { .. }
                            | StartTransactionStateV1::PublicResponseDelivered { .. }
                    )
                })
    }

    pub(crate) fn direct_public_world_start_transaction(
        &self,
        session: &str,
        intent_id: &str,
        world: &WorldBindingV1,
    ) -> Option<&StartTransactionRecordV1> {
        if self.repl_bootstrap_worlds.contains_key(session)
            || self.attached_repl_turns.contains_key(session)
            || self
                .transition_intent_map
                .get(intent_id)?
                .world_binding
                .as_ref()
                != Some(world)
        {
            return None;
        }
        let mut matches = self.start_transaction_map.values().filter(|transaction| {
            transaction.orchestration_session_id == session
                && transaction.start_intent_id == intent_id
                && transaction.public_scope == "world"
                && transaction.world_id.as_deref() == Some(world.world_id.as_str())
                && transaction.world_generation == Some(world.world_generation)
                && matches!(
                    transaction.state,
                    StartTransactionStateV1::PublicResponseDelivered { .. }
                )
        });
        let row = matches.next()?;
        matches.next().is_none().then_some(row)
    }
}

impl AuthenticatedOrdinarySelectionV1 {
    /// A control-only Attach may recover the parked Host on the exact
    /// committed REPL successor. Never infer continuity from generation alone.
    pub(crate) fn has_settled_repl_replacement(&self) -> Result<bool> {
        let current = self.revalidate_current()?;
        let root = self.held_authority().read_a12b_root()?;
        let session = self.original_session_id();
        let (Some(original), Some(world)) = (
            self.context().original_world_binding.clone(),
            current.authority.world_binding.as_ref(),
        ) else {
            return Ok(false);
        };
        Ok(root.authority_store_id == self.authority_store_id()
            && root.root_revision == current.observation.root_revision
            && root.has_settled_repl_handoff(session, world)
            && super::repl_world_replacement::physically_superseded(
                &root, session, &original, world,
            )
            && super::repl_world_replacement::has_reconciled_policy(&root, &current.authority))
    }

    /// Join completed native Stop and settled accepted work to the live
    /// producer's exact World. The synchronous backend effect runs under the
    /// original authority and work-source guards.
    /// ```no_run
    /// # fn finish(selection: &substrate_shell::AuthenticatedOrdinarySelectionV1, world: &world_api::SharedWorldBindingSnapshot, nonce: &str, policy: &str, uid: u32) -> anyhow::Result<bool> {
    /// selection.with_terminal_repl_world_retirement(world, nonce, policy, uid, |_stop| Ok(()))
    /// # }
    /// ```
    pub fn with_terminal_repl_world_retirement(
        &self,
        binding: &SharedWorldBindingSnapshot,
        producer_nonce: &str,
        policy_hash: &str,
        peer_uid: u32,
        retire: impl FnOnce(&str) -> Result<()>,
    ) -> Result<bool> {
        self.with_terminal_world_retirement(
            binding,
            TerminalWorldRoute::Repl {
                producer_nonce,
                policy_hash,
            },
            peer_uid,
            |stop, _, _| retire(stop),
        )
    }

    /// Authenticate retirement for a directly created public World.
    /// ```no_run
    /// # fn close(selection: &substrate_shell::AuthenticatedOrdinarySelectionV1, binding: &world_api::SharedWorldBindingSnapshot, uid: u32) -> anyhow::Result<bool> {
    /// selection.with_terminal_public_world_retirement(binding, uid, |_, _| Ok(()))
    /// # }
    /// ```
    pub fn with_terminal_public_world_retirement(
        &self,
        binding: &SharedWorldBindingSnapshot,
        peer_uid: u32,
        retire: impl FnOnce(&str, &std::path::Path) -> Result<()>,
    ) -> Result<bool> {
        self.with_terminal_successor_world_retirement(binding, peer_uid, |stop, path, policy| {
            ensure!(
                policy.is_none(),
                "direct public retirement cannot dispose of a REPL World"
            );
            retire(stop, path)
        })
    }

    /// Authenticate a direct World or a checked REPL handoff. Only the latter
    /// supplies the pinned policy hash for the original REPL overlay.
    /// ```no_run
    /// # fn close(selection: &substrate_shell::AuthenticatedOrdinarySelectionV1, binding: &world_api::SharedWorldBindingSnapshot, uid: u32) -> anyhow::Result<bool> {
    /// selection.with_terminal_successor_world_retirement(binding, uid, |_, _, _| Ok(()))
    /// # }
    /// ```
    pub fn with_terminal_successor_world_retirement(
        &self,
        binding: &SharedWorldBindingSnapshot,
        peer_uid: u32,
        retire: impl FnOnce(&str, &std::path::Path, Option<&str>) -> Result<()>,
    ) -> Result<bool> {
        self.with_terminal_world_retirement(binding, TerminalWorldRoute::Public, peer_uid, retire)
    }

    fn with_terminal_world_retirement(
        &self,
        binding: &SharedWorldBindingSnapshot,
        route: TerminalWorldRoute<'_>,
        peer_uid: u32,
        retire: impl FnOnce(&str, &std::path::Path, Option<&str>) -> Result<()>,
    ) -> Result<bool> {
        self.require_ordinary_service_home()?;
        let world = WorldBindingV1 {
            world_id: binding.world_id.clone(),
            world_generation: binding.world_generation,
        };
        self.with_ordinary_inspection_sources_v1(|_, facts| {
            let current = &facts.current;
            if current.authority.lifecycle_posture != HostSessionPostureV1::Terminal {
                return Ok(false);
            }
            let session = self.original_session_id();
            ensure!(
                binding.binding_state == SharedWorldBindingState::Active
                    && binding.orchestration_session_id == session
                    && current.authority.world_binding.as_ref() == Some(&world)
                    && matches!(self.native_principal(), transport_api_types::PlatformPrincipalV1::Unix { uid, .. } if *uid == peer_uid && peer_uid != 0),
                "World retirement differs from the exact stopped World"
            );
            facts.with_retained_sources(|snapshot, admission, keys, supervisor| -> Result<bool> {
                let VersionedStateRoot::V3(root) = facts.source.captured_root() else {
                    anyhow::bail!("World retirement requires the exact V3 authority");
                };
                let handoff = root.has_settled_repl_handoff(session, &world);
                match route {
                    TerminalWorldRoute::Repl { producer_nonce, policy_hash } => {
                        let nonce_hash = format!("{:x}", Sha256::digest(producer_nonce.as_bytes()));
                        ensure!(
                            facts.original_start.caller.kind == HostSessionTransitionCallerKindV1::Repl
                                && facts.original_start.target_authoritative_participant_id == current.caller.participant_id
                                && current.current_policy.canonical_policy_snapshot_sha256 == policy_hash
                                && pinned_producer_nonce(root, session, &world) == Some(nonce_hash.as_str()),
                            "World retirement differs from original live REPL producer"
                        );
                    }
                    TerminalWorldRoute::Public if handoff => ensure!(
                        facts.original_start.caller.kind == HostSessionTransitionCallerKindV1::Repl
                            && current.caller.participant_id != facts.original_start.target_authoritative_participant_id
                            && self.requested_selection().placement == transport_api_types::AgentSelectionPlacementV1::World,
                        "handoff retirement requires the exact REPL successor"
                    ),
                    TerminalWorldRoute::Public => ensure!(
                        self.requested_selection().placement == transport_api_types::AgentSelectionPlacementV1::World
                            && root.direct_public_world_start_transaction(session, &facts.original_start.intent_id, &world)
                                .is_some_and(|transaction| transaction.public_backend_id == self.requested_selection().backend_id),
                        "World retirement differs from original public World Start"
                    ),
                }
                let mut stops = root.stop_transaction_map.values().filter(|stop| {
                    stop.orchestration_session_id == session
                });
                let stop = stops.next().context("World retirement requires an exact completed Stop")?;
                // A completed one-turn successor has already relinquished
                // native ownership. Only a matching settled edge can stand
                // in for delivery to a live attached owner.
                use super::store_schema::{HostSessionTransitionIntentStateV3,HostSessionPostTurnApplicationV2};
                let settled_resume=handoff && root.successor_transition_intent_map.values().any(|intent|{
                    intent.orchestration_session_id==session
                        && intent.world_binding.as_ref()==Some(&world)
                        && intent.target_authoritative_participant_id==stop.authoritative_participant_id
                        && intent.mode==super::schema::HostSessionTransitionModeV1::ResumeOneTurn
                        && matches!(&intent.state,HostSessionTransitionIntentStateV3::Applied{post_turn,..}
                            if matches!(post_turn.as_ref(),HostSessionPostTurnApplicationV2::Applied{
                                authority_revision_after,resulting_posture,completion_ref,..
                            } if completion_ref.schema_version==4 && *authority_revision_after==stop.authority_before.authority_revision
                            && *resulting_posture==stop.authority_before.lifecycle_posture))
                });
                // The current store can archive a completed transition and
                // expose its signed dependency claim instead of the full row.
                let settled_resume=settled_resume || (handoff && root.current_v31.claims.get(session).is_some_and(|claim|{
                    claim.actor==stop.authoritative_participant_id && claim.world.as_ref()==Some(&world)
                        && claim.endpoints.contains(stop.authority_before.as_ref())
                        && claim.producer.post_turn_application.as_ref().is_some_and(|post|{
                            post.completion_ref.schema_version==4 && post.authority_revision_after==stop.authority_before.authority_revision &&
                            post.authority_record_commitment==stop.authority_record_commitment_before
                        })
                }));
                ensure!(
                    stops.next().is_none()
                        && stop.authority_before.world_binding.as_ref() == Some(&world)
                        && stop.authoritative_participant_id == current.caller.participant_id
                        && matches!(&stop.state, HostSessionStopIntentStateV1::Completed {
                            delivery_acceptance_id,
                            authority_revision_after,
                            authority_record_commitment_after,
                            ..
                        } if *authority_revision_after == current.observation.authority_revision
                            && authority_record_commitment_after == &current.observation.authority_record_commitment
                            && (delivery_acceptance_id.is_some()
                                || ((!handoff || settled_resume) && matches!(route, TerminalWorldRoute::Public)
                                    && stop.authority_before.lifecycle_posture != HostSessionPostureV1::ActiveAttached))),
                    "World retirement has no exact native Stop closeout"
                );

                let retired = authenticate_world_retirement_worker_sources(snapshot, admission, keys, session, &world)?;
                let work = authenticate_ordinary_world_work_session_cut_v1(snapshot, session, &world)?;
                let settled = work.acceptances();
                ensure!(
                    work.proposals().len() == settled.len()
                        && work.proposals().iter().all(|proposal| settled.iter().any(|receipt| {
                            receipt.acceptance_record_id == proposal.acceptance_context.proposed_acceptance_record_id
                        })),
                    "World retirement has unresolved accepted work proposals"
                );
                for receipt in settled {
                    let checked = decode_ordinary_accepted_observation(snapshot, supervisor, receipt)?;
                    ensure!(
                        checked.interruption.is_none() && checked.terminal.is_some(),
                        "World retirement requires checked terminal work"
                    );
                }
                let (reservations, commitments) = decode_world_controller_e2_session_sources(snapshot, session, &world)?;
                ensure!(
                    reservations.iter().all(|reservation| retired.iter().any(|activation| {
                        activation.reservation_ref.as_ref().is_some_and(|reference| {
                            reference.reservation_id == reservation.reservation_id
                                && reference.reservation_hash == reservation.reservation_hash
                                && activation.commitment_ref.commitment_id == reservation.proposed_commitment_id
                        })
                    })) && commitments.iter().all(|commitment| {
                        match &commitment.subject {
                            DispatchPolicyCommitmentSubjectV1::RetainedWorkerLaunch { .. }
                            | DispatchPolicyCommitmentSubjectV1::RetainedWorkerFork { .. } => retired.iter().any(|activation| {
                                activation.commitment_ref.commitment_id == commitment.commitment_id
                            }),
                            DispatchPolicyCommitmentSubjectV1::EphemeralWork { .. }
                            | DispatchPolicyCommitmentSubjectV1::RetainedWorkerTurn { .. } => settled.iter().any(|receipt| {
                                receipt.request_id == commitment.request_id
                            }),
                        }
                    }),
                    "World retirement has unresolved E2 work"
                );
                retire(&stop.intent_id, std::path::Path::new(
                    &current.authority.workspace_binding.workspace_root.physical_path,
                ), handoff.then_some(current.current_policy.canonical_policy_snapshot_sha256.as_str()))?;
                Ok(true)
            })?
        })
    }
}
