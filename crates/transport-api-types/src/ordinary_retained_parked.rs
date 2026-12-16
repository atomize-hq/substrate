use serde::{Deserialize, Serialize};

/// Exact accepted turn to inspect at its currently held native owner.
/// This request grants neither execution nor a new turn.
///
/// ```
/// use transport_api_types::OrdinaryRetainedParkedRequestV1;
/// assert!(serde_json::from_str::<OrdinaryRetainedParkedRequestV1>("{}").is_err());
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdinaryRetainedParkedRequestV1 {
    pub schema_version: u32,
    pub authority_store_id: String,
    pub orchestration_session_id: String,
    pub caller_participant_id: String,
    pub target_participant_id: String,
    pub target_backend_id: String,
    pub world_id: String,
    pub world_generation: u64,
    pub acceptance_record_id: String,
    pub active_run_id: String,
    pub message_id: String,
    pub runtime_submission_id: String,
}

impl OrdinaryRetainedParkedRequestV1 {
    /// Reject malformed identity data before inspecting the native owner.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != 1
            || [
                &self.authority_store_id,
                &self.orchestration_session_id,
                &self.caller_participant_id,
                &self.target_participant_id,
                &self.target_backend_id,
                &self.world_id,
                &self.acceptance_record_id,
                &self.active_run_id,
                &self.message_id,
                &self.runtime_submission_id,
            ]
            .iter()
            .any(|value| value.trim().is_empty() || value.len() > 1024)
        {
            return Err("invalid ordinary parked assertion identity");
        }
        Ok(())
    }
}

/// The current native owner either confirms the exact request or refuses it.
/// A decoded response alone does not authenticate the service connection.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum OrdinaryRetainedParkedResponseV1 {
    Parked {
        request: Box<OrdinaryRetainedParkedRequestV1>,
    },
    Unavailable {},
}

/// Internal historical release data; this is not authority for a new turn.
/// A client must authenticate its service connection and independently join
/// these values to the accepted host receipt and immutable policy material.
///
/// ```
/// use transport_api_types::OrdinaryRetainedReleaseWitnessV1;
/// assert!(serde_json::from_str::<OrdinaryRetainedReleaseWitnessV1>("{}").is_err());
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdinaryRetainedReleaseWitnessV1 {
    pub schema_version: u32,
    pub request: OrdinaryRetainedParkedRequestV1,
    pub stream_id: String,
    pub worker_cap_ref: crate::DispatchPolicyCommitmentRefCarrierV1,
    pub worker_cap_created_revision: u64,
    pub worker_cap_application_revision: u64,
    pub policy_snapshot_hash: String,
    pub policy_snapshot_revision: String,
    pub closed_thread_id: Option<String>,
}

impl OrdinaryRetainedReleaseWitnessV1 {
    /// Check representation; it does not authenticate a peer or an acceptance.
    pub fn validate(&self) -> Result<(), &'static str> {
        self.request.validate()?;
        if self.schema_version != 1
            || !self.stream_id.starts_with("rts_")
            || self.stream_id.len() > 1024
            || self.worker_cap_ref.authority_store_id != self.request.authority_store_id
            || self.worker_cap_ref.validate().is_err()
            || self.worker_cap_created_revision == 0
            || self.worker_cap_application_revision == 0
            || self.policy_snapshot_hash.len() != 64
            || !self
                .policy_snapshot_hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            || self.policy_snapshot_revision.trim().is_empty()
            || self.policy_snapshot_revision.len() > 1024
            || self
                .closed_thread_id
                .as_ref()
                .is_some_and(|id| id.trim().is_empty() || id.len() > 1024)
        {
            return Err("invalid ordinary retained release witness");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ordinary_parked_request_accepts_zero_generation_and_rejects_unknown_fields() {
        let request = OrdinaryRetainedParkedRequestV1 {
            schema_version: 1,
            authority_store_id: "authority".into(),
            orchestration_session_id: "session".into(),
            caller_participant_id: "caller".into(),
            target_participant_id: "target".into(),
            target_backend_id: "backend".into(),
            world_id: "world".into(),
            world_generation: 0,
            acceptance_record_id: "acceptance".into(),
            active_run_id: "run".into(),
            message_id: "message".into(),
            runtime_submission_id: "span".into(),
        };
        assert!(request.validate().is_ok());
        let mut value = serde_json::to_value(&request).unwrap();
        value["unrecognized"] = true.into();
        assert!(serde_json::from_value::<OrdinaryRetainedParkedRequestV1>(value).is_err());
    }

    #[test]
    fn test_release_witness_rejects_cross_scope_and_unknown_fields() {
        let request = OrdinaryRetainedParkedRequestV1 {
            schema_version: 1,
            authority_store_id: "authority".into(),
            orchestration_session_id: "session".into(),
            caller_participant_id: "caller".into(),
            target_participant_id: "target".into(),
            target_backend_id: "backend".into(),
            world_id: "world".into(),
            world_generation: 0,
            acceptance_record_id: "acceptance".into(),
            active_run_id: "run".into(),
            message_id: "message".into(),
            runtime_submission_id: "span".into(),
        };
        let mut witness = OrdinaryRetainedReleaseWitnessV1 {
            schema_version: 1,
            request,
            stream_id: "rts_test".into(),
            worker_cap_ref: crate::DispatchPolicyCommitmentRefCarrierV1 {
                authority_store_id: "authority".into(),
                commitment_id: "dpc_018f0f3a-9b2c-7def-8abc-0123456789ad".into(),
                exact_linkage_hash: "a".repeat(64),
            },
            worker_cap_created_revision: 7,
            worker_cap_application_revision: 9,
            policy_snapshot_hash: "b".repeat(64),
            policy_snapshot_revision: "revision".into(),
            closed_thread_id: Some("thread".into()),
        };
        assert!(witness.validate().is_ok());
        let mut value = serde_json::to_value(&witness).unwrap();
        value["unrecognized"] = true.into();
        assert!(serde_json::from_value::<OrdinaryRetainedReleaseWitnessV1>(value).is_err());
        witness.worker_cap_ref.authority_store_id = "other".into();
        assert!(witness.validate().is_err());
    }
}
