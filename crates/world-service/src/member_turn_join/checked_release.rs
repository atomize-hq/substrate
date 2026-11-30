//! Durable storage only. Its caller must prove and coordinate native release;
//! neither a terminal frame nor this module grants authority to release a slot.
use super::*;
use transport_api_types::{
    DispatchPolicyCommitmentRefCarrierV1, OrdinaryGatewayRuntimeIdentityV1,
    OrdinaryRetainedParkedRequestV1, OrdinaryStartSelectionCarrierV1,
};

const WITNESS_DOMAIN: &[u8] = b"substrate.world-service.checked-native-release.v1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckedReleaseNativeIdentityV1 {
    pub(crate) start: OrdinaryStartSelectionCarrierV1,
    pub(crate) runtime: OrdinaryGatewayRuntimeIdentityV1,
    pub(crate) native_session_id: String,
    pub(crate) history_device: u64,
    pub(crate) history_inode: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckedReleaseWitnessV1 {
    pub(crate) schema_version: u32,
    pub(crate) request: OrdinaryRetainedParkedRequestV1,
    pub(crate) record_id: String,
    pub(crate) request_digest_hex: String,
    pub(crate) stream_id: String,
    pub(crate) terminal_frame_sequence: u64,
    pub(crate) frame_chain_sha256: String,
    pub(crate) worker_cap_ref: DispatchPolicyCommitmentRefCarrierV1,
    pub(crate) worker_cap_created_revision: u64,
    pub(crate) worker_cap_application_revision: u64,
    pub(crate) policy_snapshot_hash: String,
    pub(crate) policy_snapshot_revision: String,
    pub(crate) closed_thread_id: Option<String>,
    pub(crate) native: CheckedReleaseNativeIdentityV1,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AuthenticatedWitnessV1 {
    schema_version: u32,
    key_id: String,
    witness: CheckedReleaseWitnessV1,
    mac_hex: String,
}

impl CheckedReleaseWitnessV1 {
    fn validate(&self, record: &MemberTurnJoinRecordV1) -> anyhow::Result<()> {
        self.request.validate().map_err(anyhow::Error::msg)?;
        self.native.start.validate().map_err(anyhow::Error::msg)?;
        self.native.runtime.validate().map_err(anyhow::Error::msg)?;
        let r = &self.request;
        anyhow::ensure!(
            self.schema_version == 1
                && self.record_id == record.record_id
                && self.request_digest_hex == record.request_digest_hex
                && self.stream_id == record.stream_id
                && self.frame_chain_sha256 == record.frame_chain_sha256
                && matches!(record.state, MemberTurnJoinStateV1::Completed { terminal_frame_sequence }
                    if terminal_frame_sequence == self.terminal_frame_sequence)
                && r.authority_store_id == record.stable_key.authority_store_id
                && r.orchestration_session_id == record.stable_key.orchestration_session_id
                && r.target_participant_id == record.stable_key.retained_participant_id
                && r.active_run_id == record.stable_key.active_run_id
                && r.active_run_id == record.stable_key.request_id
                && r.acceptance_record_id == record.acceptance_record_id
                && r.message_id == record.message_id
                && r.runtime_submission_id == record.span_id
                && self.worker_cap_ref.authority_store_id == r.authority_store_id
                && self.worker_cap_created_revision > 0
                && self.worker_cap_application_revision > 0
                && self.policy_snapshot_hash.len() == 64
                && is_lower_hex(&self.policy_snapshot_hash)
                && !self.policy_snapshot_revision.trim().is_empty()
                && self
                    .closed_thread_id
                    .as_ref()
                    .is_none_or(|id| !id.trim().is_empty() && id.len() <= 1024)
                && self.native.start.authority_store_id == r.authority_store_id
                && self.native.start.original_session_id == r.orchestration_session_id
                && !self.native.native_session_id.trim().is_empty()
                && self.native.native_session_id.len() <= 1024
                && self.native.history_inode != 0,
            "checked release witness identity differs from durable reservation"
        );
        anyhow::ensure!(
            matches!(&self.native.runtime,
            OrdinaryGatewayRuntimeIdentityV1::WorldWorker {
                orchestration_session_id, caller_participant_id, participant_id,
                backend_id, run_id, world_id, world_generation,
            } if orchestration_session_id == &r.orchestration_session_id
                && caller_participant_id == &r.caller_participant_id
                && participant_id == &r.target_participant_id
                && backend_id == &r.target_backend_id && run_id == &r.active_run_id
                && world_id == &r.world_id && world_generation == &r.world_generation),
            "checked release native runtime identity differs"
        );
        Ok(())
    }
}

fn revalidate_key(registry: &MemberTurnJoinRegistry) -> anyhow::Result<()> {
    use base64::Engine as _;
    let file = registry.inner.registry.open_file(KEY_FILE)?;
    let envelope: MemberTurnDigestKeyEnvelopeV1 = decode_exact_json(&file.read_all()?)?;
    anyhow::ensure!(
        envelope.schema_version == 1
            && envelope.key_id == registry.inner.key_id
            && envelope.secret_key_base64
                == base64::engine::general_purpose::STANDARD.encode(registry.inner.digest_key),
        "checked release registry key changed or is unavailable"
    );
    Ok(())
}

fn validate_clean_terminal(
    directory: &TrustedDirectory,
    record: &MemberTurnJoinRecordV1,
) -> anyhow::Result<()> {
    let MemberTurnJoinStateV1::Completed {
        terminal_frame_sequence,
    } = record.state
    else {
        anyhow::bail!("checked release requires a completed exact frame journal");
    };
    validate_frame_journal(directory, record)?;
    let bytes = directory
        .open_directory(FRAMES_DIRECTORY)?
        .open_file(&frame_file_name(terminal_frame_sequence))?
        .read_all()?;
    let frame: ExecuteStreamFrame = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        matches!(frame, ExecuteStreamFrame::Exit { exit: 0, span_id, .. } if span_id == record.span_id),
        "checked release requires an exact clean terminal"
    );
    Ok(())
}

fn read_witness(
    registry: &MemberTurnJoinRegistry,
    directory: &TrustedDirectory,
    record: &MemberTurnJoinRecordV1,
) -> anyhow::Result<Option<CheckedReleaseWitnessV1>> {
    let Some(file) = directory.open_file_if_present(CHECKED_RELEASE_FILE)? else {
        return Ok(None);
    };
    revalidate_key(registry)?;
    let envelope: AuthenticatedWitnessV1 = decode_exact_json(&file.read_all()?)?;
    anyhow::ensure!(
        envelope.schema_version == 1 && envelope.key_id == registry.inner.key_id,
        "checked release witness key or version differs"
    );
    let bytes = serde_json::to_vec(&envelope.witness)?;
    let expected = decode_lower_hex_32(&envelope.mac_hex)?;
    let mut mac = HmacSha256::new_from_slice(&registry.inner.digest_key)
        .map_err(|_| anyhow::anyhow!("checked release key length invalid"))?;
    mac.update(&(WITNESS_DOMAIN.len() as u64).to_be_bytes());
    mac.update(WITNESS_DOMAIN);
    mac.update(&(bytes.len() as u64).to_be_bytes());
    mac.update(&bytes);
    mac.verify_slice(&expected)
        .map_err(|_| anyhow::anyhow!("checked release witness MAC mismatch"))?;
    envelope.witness.validate(record)?;
    validate_clean_terminal(directory, record)?;
    Ok(Some(envelope.witness))
}

pub(super) fn validate_existing(
    registry: &MemberTurnJoinRegistry,
    directory: &TrustedDirectory,
    record: &MemberTurnJoinRecordV1,
) -> anyhow::Result<Option<String>> {
    if read_witness(registry, directory, record)?.is_none() {
        return Ok(None);
    }
    let bytes = directory.open_file(CHECKED_RELEASE_FILE)?.read_all()?;
    Ok(Some(lowercase_hex(&Sha256::digest(&bytes))))
}

fn anchor_witness(
    directory: &TrustedDirectory,
    record: &mut MemberTurnJoinRecordV1,
) -> anyhow::Result<()> {
    let bytes = directory.open_file(CHECKED_RELEASE_FILE)?.read_all()?;
    let digest = lowercase_hex(&Sha256::digest(&bytes));
    if let Some(expected) = &record.checked_release_sha256 {
        anyhow::ensure!(
            *expected == digest,
            "checked release record commitment differs"
        );
        return Ok(());
    }
    record.checked_release_sha256 = Some(digest);
    record.record_revision = record
        .record_revision
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("member-turn record revision exhausted"))?;
    record.validate(&record.record_id)?;
    replace_json(directory, RECORD_FILE, record)?;
    Ok(())
}

impl MemberTurnJoinRegistry {
    /// Storage primitive only: the producer must hold the coordinated native
    /// owner cut and prove checked release before calling this method.
    #[allow(dead_code)]
    pub(crate) fn publish_checked_release(
        &self,
        reservation: &MemberTurnJoinReservation,
        submit: &MemberTurnSubmitRequestV1,
        native: CheckedReleaseNativeIdentityV1,
        closed_thread_id: Option<String>,
    ) -> Result<CheckedReleaseWitnessV1, MemberTurnJoinError> {
        self.ensure_owned_reservation(reservation)?;
        submit
            .validate_ordinary_representation()
            .map_err(join_unsafe)?;
        let stable_key =
            MemberTurnStableKeyV1::from_validated_request(submit).map_err(join_unsafe)?;
        let canonical = canonical_validated_request_bytes(submit).map_err(join_unsafe)?;
        let carrier = submit
            .policy_snapshot_carrier
            .as_ref()
            .ok_or_else(|| join_unsafe("missing carrier"))?;
        let acceptance = submit
            .acceptance_context
            .as_ref()
            .ok_or_else(|| join_unsafe("missing acceptance"))?;
        let lock = self
            .inner
            .registry
            .open_file(REGISTRY_LOCK_FILE)
            .map_err(join_unsafe)?;
        let _held = lock.lock_exclusive().map_err(join_unsafe)?;
        self.revalidate_root().map_err(join_unsafe)?;
        revalidate_key(self).map_err(join_unsafe)?;
        let directory = self
            .open_record_directory(reservation.record_id())
            .map_err(join_unsafe)?;
        reconcile_record_directory_temps(&directory).map_err(join_unsafe)?;
        let mut record = read_record(&directory, reservation.record_id()).map_err(join_unsafe)?;
        verify_request_digest(
            &self.inner.digest_key,
            &canonical,
            &record.request_digest_hex,
        )?;
        if record.stable_key != stable_key {
            return Err(MemberTurnJoinError::RequestConflict);
        }
        let witness = CheckedReleaseWitnessV1 {
            schema_version: 1,
            request: OrdinaryRetainedParkedRequestV1 {
                schema_version: 1,
                authority_store_id: carrier.immutable_worker_cap_ref.authority_store_id.clone(),
                orchestration_session_id: submit.orchestration_session_id.clone(),
                caller_participant_id: submit.orchestrator_participant_id.clone(),
                target_participant_id: submit.participant_id.clone(),
                target_backend_id: submit.backend_id.clone(),
                world_id: submit.world_id.clone(),
                world_generation: submit.world_generation,
                acceptance_record_id: acceptance.proposed_acceptance_record_id.clone(),
                active_run_id: carrier.subject.active_run_id.clone(),
                message_id: acceptance
                    .message_id
                    .clone()
                    .ok_or_else(|| join_unsafe("missing message"))?,
                runtime_submission_id: record.span_id.clone(),
            },
            record_id: record.record_id.clone(),
            request_digest_hex: record.request_digest_hex.clone(),
            stream_id: record.stream_id.clone(),
            terminal_frame_sequence: record.last_frame_sequence,
            frame_chain_sha256: record.frame_chain_sha256.clone(),
            worker_cap_ref: carrier.immutable_worker_cap_ref.clone(),
            worker_cap_created_revision: carrier.immutable_worker_cap_created_revision,
            worker_cap_application_revision: carrier.immutable_worker_cap_application_revision,
            policy_snapshot_hash: carrier.policy_snapshot_hash.clone(),
            policy_snapshot_revision: carrier.policy_snapshot_revision.clone(),
            closed_thread_id,
            native,
        };
        witness.validate(&record).map_err(join_unsafe)?;
        validate_clean_terminal(&directory, &record).map_err(join_unsafe)?;
        if let Some(existing) = read_witness(self, &directory, &record).map_err(join_unsafe)? {
            if existing != witness {
                return Err(MemberTurnJoinError::RequestConflict);
            }
            anchor_witness(&directory, &mut record).map_err(join_unsafe)?;
            self.revalidate_root().map_err(join_unsafe)?;
            return Ok(existing);
        }
        let bytes = serde_json::to_vec(&witness).map_err(join_unsafe)?;
        let mac_hex = lowercase_hex(
            &domain_separated_hmac(&self.inner.digest_key, WITNESS_DOMAIN, &bytes)
                .map_err(join_unsafe)?,
        );
        let envelope = AuthenticatedWitnessV1 {
            schema_version: 1,
            key_id: self.inner.key_id.clone(),
            witness: witness.clone(),
            mac_hex,
        };
        publish_json_no_replace(&directory, CHECKED_RELEASE_FILE, &envelope)
            .map_err(join_unsafe)?;
        self.revalidate_root().map_err(join_unsafe)?;
        if read_witness(self, &directory, &record).map_err(join_unsafe)? != Some(witness.clone()) {
            return Err(join_unsafe("checked release witness readback differs"));
        }
        anchor_witness(&directory, &mut record).map_err(join_unsafe)?;
        self.revalidate_root().map_err(join_unsafe)?;
        let anchored = read_record(&directory, reservation.record_id()).map_err(join_unsafe)?;
        if anchored.checked_release_sha256 != record.checked_release_sha256 {
            return Err(join_unsafe(
                "checked release record commitment readback differs",
            ));
        }
        Ok(witness)
    }

    /// Read-only storage join. The caller must separately authenticate HSA and
    /// the service connection; absence never establishes an active turn.
    #[allow(dead_code)]
    pub(crate) fn read_checked_release(
        &self,
        request: &OrdinaryRetainedParkedRequestV1,
    ) -> Result<Option<CheckedReleaseWitnessV1>, MemberTurnJoinError> {
        request.validate().map_err(join_unsafe)?;
        let lock = self
            .inner
            .registry
            .open_file(REGISTRY_LOCK_FILE)
            .map_err(join_unsafe)?;
        let _held = lock.lock_exclusive().map_err(join_unsafe)?;
        self.revalidate_root().map_err(join_unsafe)?;
        revalidate_key(self).map_err(join_unsafe)?;
        let Some(record) = self
            .record_by_acceptance_locked(&request.acceptance_record_id)
            .map_err(join_unsafe)?
        else {
            return Ok(None);
        };
        let directory = self
            .open_record_directory(&record.record_id)
            .map_err(join_unsafe)?;
        let result = read_witness(self, &directory, &record).map_err(join_unsafe)?;
        if result.is_some() && record.checked_release_sha256.is_none() {
            return Err(join_unsafe("checked release publication is not committed"));
        }
        if result
            .as_ref()
            .is_some_and(|witness| witness.request != *request)
        {
            return Err(MemberTurnJoinError::RequestConflict);
        }
        self.revalidate_root().map_err(join_unsafe)?;
        Ok(result)
    }
}
