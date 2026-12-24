use crate::policy::{
    validate_backend_id, validate_dotted_id, validate_snake_case_id,
    validate_world_dispatch_action_id, validate_world_dispatch_mode_id, Policy,
    WorldFsDenyEnforcement, WorldFsDimensionPolicy, WorldFsEnforcement, WorldFsIsolation,
};
use anyhow::{anyhow, Context, Result};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use substrate_common::paths as substrate_paths;
use substrate_common::WorldFsMode;

const WORKSPACE_MARKER_FILENAME: &str = "workspace.yaml";
const WORKSPACE_DISABLED_FILENAME: &str = "workspace.disabled";
const WORKSPACE_POLICY_FILENAME: &str = "policy.yaml";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct PolicyPatch {
    #[serde(skip_serializing_if = "crate::policy::NativeLaneGrantsV1::is_empty")]
    pub native_lanes: crate::policy::NativeLaneGrantsV1,
    #[serde(skip_serializing_if = "crate::policy::WorkspaceAuthorityPolicyV1::is_empty")]
    pub workspace_authority: crate::policy::WorkspaceAuthorityPolicyV1,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "WorldFsPatch::is_empty")]
    pub world_fs: WorldFsPatch,
    #[serde(skip_serializing_if = "LlmPatch::is_empty")]
    pub llm: LlmPatch,
    #[serde(skip_serializing_if = "AgentsPatch::is_empty")]
    pub agents: AgentsPatch,
    #[serde(skip_serializing_if = "WorkflowPatch::is_empty")]
    pub workflow: WorkflowPatch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_allowed: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd_allowed: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd_denied: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd_isolated: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_approval: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_shell_operators: Option<bool>,
    #[serde(skip_serializing_if = "ResourceLimitsPatch::is_empty")]
    pub limits: ResourceLimitsPatch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, String>>,
}

impl PolicyPatch {
    #[allow(dead_code)]
    pub(crate) fn is_empty(&self) -> bool {
        self.native_lanes.is_empty()
            && self.workspace_authority.is_empty()
            && self.id.is_none()
            && self.name.is_none()
            && self.world_fs.is_empty()
            && self.llm.is_empty()
            && self.agents.is_empty()
            && self.workflow.is_empty()
            && self.net_allowed.is_none()
            && self.cmd_allowed.is_none()
            && self.cmd_denied.is_none()
            && self.cmd_isolated.is_none()
            && self.require_approval.is_none()
            && self.allow_shell_operators.is_none()
            && self.limits.is_empty()
            && self.metadata.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LlmPatch {
    #[serde(skip_serializing_if = "LlmFailClosedPatch::is_empty")]
    pub fail_closed: LlmFailClosedPatch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_approval: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_backends: Option<Vec<String>>,
    #[serde(skip_serializing_if = "LlmConstraintsPatch::is_empty")]
    pub constraints: LlmConstraintsPatch,
    #[serde(skip_serializing_if = "LlmSecretsPatch::is_empty")]
    pub secrets: LlmSecretsPatch,
}

impl LlmPatch {
    fn is_empty(&self) -> bool {
        self.fail_closed.is_empty()
            && self.require_approval.is_none()
            && self.allowed_backends.is_none()
            && self.constraints.is_empty()
            && self.secrets.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LlmFailClosedPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<bool>,
}

impl LlmFailClosedPatch {
    fn is_empty(&self) -> bool {
        self.routing.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LlmSecretsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env_allowed: Option<Vec<String>>,
}

impl LlmSecretsPatch {
    fn is_empty(&self) -> bool {
        self.env_allowed.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LlmConstraintsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub providers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocols: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_authorities: Option<Vec<String>>,
}

impl LlmConstraintsPatch {
    fn is_empty(&self) -> bool {
        self.routers.is_none()
            && self.providers.is_none()
            && self.protocols.is_none()
            && self.auth_authorities.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_backends: Option<Vec<String>>,
    #[serde(skip_serializing_if = "AgentsFailClosedPatch::is_empty")]
    pub fail_closed: AgentsFailClosedPatch,
    #[serde(skip_serializing_if = "AgentsHostCredentialsPatch::is_empty")]
    pub host_credentials: AgentsHostCredentialsPatch,
    #[serde(skip_serializing_if = "AgentsWorldDispatchPatch::is_empty")]
    pub world_dispatch: AgentsWorldDispatchPatch,
}

impl AgentsPatch {
    fn is_empty(&self) -> bool {
        self.allowed_backends.is_none()
            && self.fail_closed.is_empty()
            && self.host_credentials.is_empty()
            && self.world_dispatch.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsFailClosedPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<bool>,
}

impl AgentsFailClosedPatch {
    fn is_empty(&self) -> bool {
        self.routing.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsHostCredentialsPatch {
    #[serde(skip_serializing_if = "AgentsHostCredentialsReadPatch::is_empty")]
    pub read: AgentsHostCredentialsReadPatch,
}

impl AgentsHostCredentialsPatch {
    fn is_empty(&self) -> bool {
        self.read.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsHostCredentialsReadPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_backends: Option<Vec<String>>,
}

impl AgentsHostCredentialsReadPatch {
    fn is_empty(&self) -> bool {
        self.allowed_backends.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsWorldDispatchPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_backends: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_actions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_modes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_session_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_world_binding_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_capability_narrowing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_live_retained_workers: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_concurrent_ephemeral: Option<u32>,
    #[serde(skip_serializing_if = "AgentsWorldDispatchForkPatch::is_empty")]
    pub fork: AgentsWorldDispatchForkPatch,
    #[serde(skip_serializing_if = "AgentsWorldDispatchControlPatch::is_empty")]
    pub control: AgentsWorldDispatchControlPatch,
    #[serde(skip_serializing_if = "AgentsWorldDispatchObligationsPatch::is_empty")]
    pub obligations: AgentsWorldDispatchObligationsPatch,
}

impl AgentsWorldDispatchPatch {
    fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.allowed_backends.is_none()
            && self.allowed_actions.is_none()
            && self.allowed_modes.is_none()
            && self.same_session_only.is_none()
            && self.same_world_binding_only.is_none()
            && self.allow_capability_narrowing.is_none()
            && self.max_live_retained_workers.is_none()
            && self.max_concurrent_ephemeral.is_none()
            && self.fork.is_empty()
            && self.control.is_empty()
            && self.obligations.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsWorldDispatchForkPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommendations_allowed: Option<bool>,
}

impl AgentsWorldDispatchForkPatch {
    fn is_empty(&self) -> bool {
        self.commands_allowed.is_none()
            && self.requests_allowed.is_none()
            && self.recommendations_allowed.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsWorldDispatchControlPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_directives_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress_acks_allowed: Option<bool>,
}

impl AgentsWorldDispatchControlPatch {
    fn is_empty(&self) -> bool {
        self.control_directives_allowed.is_none() && self.progress_acks_allowed.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentsWorldDispatchObligationsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_response_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clarification_response_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_allowed: Option<bool>,
}

impl AgentsWorldDispatchObligationsPatch {
    fn is_empty(&self) -> bool {
        self.approval_allowed.is_none()
            && self.approval_response_allowed.is_none()
            && self.clarification_response_allowed.is_none()
            && self.follow_up_allowed.is_none()
            && self.blocked_allowed.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkflowPatch {
    #[serde(skip_serializing_if = "WorkflowRouterPatch::is_empty")]
    pub router: WorkflowRouterPatch,
}

impl WorkflowPatch {
    fn is_empty(&self) -> bool {
        self.router.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkflowRouterPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_cross_workspace: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_rule_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_workflow_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_target_workspace_ids: Option<Vec<String>>,
}

impl WorkflowRouterPatch {
    fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.allow_cross_workspace.is_none()
            && self.allowed_rule_ids.is_none()
            && self.allowed_workflow_ids.is_none()
            && self.allowed_target_workspace_ids.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorldFsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_visible: Option<bool>,
    #[serde(skip_serializing_if = "WorldFsFailClosedPatch::is_empty")]
    pub fail_closed: WorldFsFailClosedPatch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deny_enforcement: Option<WorldFsDenyEnforcement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caged_required: Option<bool>,
    #[serde(skip_serializing_if = "WorldFsDimensionPatch::is_empty")]
    pub discover: WorldFsDimensionPatch,
    #[serde(skip_serializing_if = "WorldFsDimensionPatch::is_empty")]
    pub read: WorldFsDimensionPatch,
    #[serde(skip_serializing_if = "WorldFsWritePatch::is_empty")]
    pub write: WorldFsWritePatch,
}

impl WorldFsPatch {
    fn is_empty(&self) -> bool {
        self.host_visible.is_none()
            && self.fail_closed.is_empty()
            && self.deny_enforcement.is_none()
            && self.caged_required.is_none()
            && self.discover.is_empty()
            && self.read.is_empty()
            && self.write.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorldFsFailClosedPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<bool>,
}

impl WorldFsFailClosedPatch {
    fn is_empty(&self) -> bool {
        self.routing.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorldFsDimensionPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_list: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deny_list: Option<Vec<String>>,
}

impl WorldFsDimensionPatch {
    fn is_empty(&self) -> bool {
        self.allow_list.is_none() && self.deny_list.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorldFsWritePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_list: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deny_list: Option<Vec<String>>,
}

/// Broker-owned, world-fs-only narrowing material used by dispatch and inventory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestrictedWorldFsPatchV1 {
    pub host_visible: Option<bool>,
    pub fail_closed_routing: Option<bool>,
    pub deny_enforcement: Option<WorldFsDenyEnforcement>,
    pub caged_required: Option<bool>,
    pub discover: Option<RestrictedWorldFsDimensionPatchV1>,
    pub read: Option<RestrictedWorldFsDimensionPatchV1>,
    pub write: Option<RestrictedWorldFsWritePatchV1>,
}

impl RestrictedWorldFsPatchV1 {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestrictedWorldFsDimensionPatchV1 {
    pub allow_list: Option<Vec<String>>,
    pub deny_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestrictedWorldFsWritePatchV1 {
    pub enabled: Option<bool>,
    pub allow_list: Option<Vec<String>>,
    pub deny_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldBindingRefV1 {
    pub world_id: String,
    pub world_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchCapabilitySubjectV1 {
    EphemeralTask,
    RetainedWorkerSpawn,
    RetainedWorkerTurn { retained_participant_id: String },
    RetainedWorkerFork { source_participant_id: String },
}

#[derive(Clone, PartialEq, Eq)]
pub struct PolicyReferenceBindingV1 {
    pub ref_id: String,
    pub object_kind: String,
    pub schema_version: u32,
    /// Exact canonical serialization of the opaque commitment.
    pub commitment: String,
}

impl std::fmt::Debug for PolicyReferenceBindingV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PolicyReferenceBindingV1")
            .field("ref_id", &self.ref_id)
            .field("object_kind", &self.object_kind)
            .field("schema_version", &self.schema_version)
            .field("commitment", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchPolicyNarrowingBindingsV1 {
    pub schema_version: u32,
    pub request_id: String,
    pub orchestration_session_id: String,
    pub caller_participant_id: String,
    pub target_backend_id: String,
    pub target_world: WorldBindingRefV1,
    pub applies_to: DispatchCapabilitySubjectV1,
    pub parent_policy_ref: PolicyReferenceBindingV1,
    pub parent_policy_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchWorldFsNarrowingRequestV1 {
    pub bindings: DispatchPolicyNarrowingBindingsV1,
    pub world_fs: Option<RestrictedWorldFsPatchV1>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedDispatchPolicyNarrowingContextV1 {
    pub bindings: DispatchPolicyNarrowingBindingsV1,
}

#[derive(Debug, Clone)]
pub struct ResolvedDispatchWorldFsNarrowingV1 {
    pub policy: Policy,
    pub bindings: DispatchPolicyNarrowingBindingsV1,
    pub reason: Option<String>,
}

/// Canonical broker authority for additive effective-policy resolution.
pub struct EffectivePolicyResolver;

impl EffectivePolicyResolver {
    pub fn resolve_dispatch_world_fs_narrowing(
        parent: &Policy,
        request: &DispatchWorldFsNarrowingRequestV1,
        authenticated: &AuthenticatedDispatchPolicyNarrowingContextV1,
        world_root: &Path,
    ) -> Result<ResolvedDispatchWorldFsNarrowingV1> {
        validate_dispatch_narrowing_bindings(&request.bindings)?;
        validate_dispatch_narrowing_bindings(&authenticated.bindings)?;
        if request.bindings != authenticated.bindings {
            return Err(anyhow!(
                "dispatch narrowing identity does not match authenticated request context"
            ));
        }
        if request.reason.as_ref().is_some_and(|reason| {
            reason.is_empty() || reason.trim() != reason || reason.contains('\0')
        }) {
            return Err(anyhow!("dispatch narrowing reason is not canonical"));
        }

        let policy = match request.world_fs.as_ref() {
            None => parent.clone(),
            Some(patch) if patch.is_empty() => parent.clone(),
            Some(patch) => {
                if !parent.agents_world_dispatch_allow_capability_narrowing {
                    return Err(anyhow!(
                        "agents.world_dispatch.allow_capability_narrowing is disabled"
                    ));
                }
                resolve_restricted_world_fs_narrowing(parent, patch, world_root)?
            }
        };

        Ok(ResolvedDispatchWorldFsNarrowingV1 {
            policy,
            bindings: request.bindings.clone(),
            reason: request.reason.clone(),
        })
    }
    /// Resolve ordinary Task/turn representation after the caller authenticates
    /// its configured issuer, held selection and current policy. No authority is
    /// inferred from generation zero or from this entrypoint's name.
    ///
    /// ```
    /// use substrate_broker::{EffectivePolicyResolver, Policy,
    ///     DispatchWorldFsNarrowingRequestV1, AuthenticatedDispatchPolicyNarrowingContextV1};
    /// fn resolve(parent: &Policy, request: &DispatchWorldFsNarrowingRequestV1,
    ///     authenticated: &AuthenticatedDispatchPolicyNarrowingContextV1,
    ///     root: &std::path::Path) -> anyhow::Result<()> {
    ///     EffectivePolicyResolver::resolve_ordinary_dispatch_world_fs_narrowing(
    ///         parent, request, authenticated, root)?;
    ///     Ok(())
    /// }
    /// ```
    pub fn resolve_ordinary_dispatch_world_fs_narrowing(
        parent: &Policy,
        request: &DispatchWorldFsNarrowingRequestV1,
        authenticated: &AuthenticatedDispatchPolicyNarrowingContextV1,
        world_root: &Path,
    ) -> Result<ResolvedDispatchWorldFsNarrowingV1> {
        validate_ordinary_dispatch_narrowing_bindings(&request.bindings)?;
        validate_ordinary_dispatch_narrowing_bindings(&authenticated.bindings)?;
        if request.bindings != authenticated.bindings {
            return Err(anyhow!(
                "dispatch narrowing identity does not match authenticated request context"
            ));
        }
        if request.reason.as_ref().is_some_and(|reason| {
            reason.is_empty() || reason.trim() != reason || reason.contains('\0')
        }) {
            return Err(anyhow!("dispatch narrowing reason is not canonical"));
        }

        let policy = match request.world_fs.as_ref() {
            None => parent.clone(),
            Some(patch) if patch.is_empty() => parent.clone(),
            Some(patch) => {
                if !parent.agents_world_dispatch_allow_capability_narrowing {
                    return Err(anyhow!(
                        "agents.world_dispatch.allow_capability_narrowing is disabled"
                    ));
                }
                resolve_restricted_world_fs_narrowing(parent, patch, world_root)?
            }
        };

        Ok(ResolvedDispatchWorldFsNarrowingV1 {
            policy,
            bindings: request.bindings.clone(),
            reason: request.reason.clone(),
        })
    }
}

fn validate_dispatch_narrowing_bindings(
    bindings: &DispatchPolicyNarrowingBindingsV1,
) -> Result<()> {
    if bindings.schema_version != 1 {
        return Err(anyhow!(
            "unsupported dispatch narrowing schema_version {}",
            bindings.schema_version
        ));
    }
    for (name, value) in [
        ("request_id", bindings.request_id.as_str()),
        (
            "orchestration_session_id",
            bindings.orchestration_session_id.as_str(),
        ),
        (
            "caller_participant_id",
            bindings.caller_participant_id.as_str(),
        ),
        ("target_backend_id", bindings.target_backend_id.as_str()),
        (
            "target_world.world_id",
            bindings.target_world.world_id.as_str(),
        ),
        (
            "parent_policy_ref.ref_id",
            bindings.parent_policy_ref.ref_id.as_str(),
        ),
        (
            "parent_policy_ref.commitment",
            bindings.parent_policy_ref.commitment.as_str(),
        ),
        (
            "parent_policy_revision",
            bindings.parent_policy_revision.as_str(),
        ),
    ] {
        if value.is_empty()
            || value.trim() != value
            || value.contains('\0')
            || value.chars().any(char::is_control)
        {
            return Err(anyhow!("{name} is not a canonical identity"));
        }
    }
    if bindings.target_world.world_generation == 0 {
        return Err(anyhow!("target_world.world_generation must be positive"));
    }
    if bindings.parent_policy_ref.object_kind != "policy"
        || bindings.parent_policy_ref.schema_version == 0
    {
        return Err(anyhow!(
            "parent_policy_ref is not an exact policy reference"
        ));
    }
    match &bindings.applies_to {
        DispatchCapabilitySubjectV1::RetainedWorkerTurn {
            retained_participant_id,
        } if retained_participant_id.is_empty()
            || retained_participant_id.trim() != retained_participant_id =>
        {
            return Err(anyhow!("retained participant identity is not canonical"));
        }
        DispatchCapabilitySubjectV1::RetainedWorkerFork {
            source_participant_id,
        } if source_participant_id.is_empty()
            || source_participant_id.trim() != source_participant_id =>
        {
            return Err(anyhow!("source participant identity is not canonical"));
        }
        _ => {}
    }
    Ok(())
}

impl WorldFsWritePatch {
    fn is_empty(&self) -> bool {
        self.enabled.is_none() && self.allow_list.is_none() && self.deny_list.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ResourceLimitsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_memory_mb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cpu_percent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_runtime_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_egress_bytes: Option<u64>,
}

impl ResourceLimitsPatch {
    fn is_empty(&self) -> bool {
        self.max_memory_mb.is_none()
            && self.max_cpu_percent.is_none()
            && self.max_runtime_ms.is_none()
            && self.max_egress_bytes.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct EffectivePolicySources {
    pub global_patch_path: Option<PathBuf>,
    pub workspace_patch_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PolicyExplainV1 {
    pub kind: String,
    pub keys: OrderedExplainKeys,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PolicyExplainKey {
    pub merge_strategy: String,
    pub sources: Vec<PolicyExplainSource>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PolicyExplainSource {
    pub layer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderedExplainKeys(BTreeMap<String, PolicyExplainKey>);

impl OrderedExplainKeys {
    fn insert(&mut self, key: String, value: PolicyExplainKey) {
        self.0.insert(key, value);
    }
}

impl Serialize for OrderedExplainKeys {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut entries: Vec<_> = self.0.iter().collect();
        entries.sort_by(|(a_key, a_val), (b_key, b_val)| {
            explain_key_rank(a_val)
                .cmp(&explain_key_rank(b_val))
                .then_with(|| a_key.cmp(b_key))
        });

        let mut map = serializer.serialize_map(Some(entries.len()))?;
        for (key, value) in entries {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

fn explain_key_rank(key: &PolicyExplainKey) -> u8 {
    key.sources
        .iter()
        .map(|source| match source.layer.as_str() {
            "global_patch" => 0,
            "default" => 1,
            "workspace_patch" => 2,
            _ => 5,
        })
        .min()
        .unwrap_or(5)
}

pub(crate) fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    let mut start = start;
    if start.is_file() {
        start = start.parent()?;
    }
    let start = start.canonicalize().unwrap_or_else(|_| start.to_path_buf());

    for dir in start.ancestors() {
        let substrate_dir = dir.join(substrate_paths::SUBSTRATE_DIR_NAME);
        let marker = substrate_dir.join(WORKSPACE_MARKER_FILENAME);
        let disabled = substrate_dir.join(WORKSPACE_DISABLED_FILENAME);
        if marker.is_file() && !disabled.exists() {
            return Some(dir.to_path_buf());
        }
    }
    None
}

pub fn parse_policy_patch_yaml(path: &Path, raw: &str) -> Result<PolicyPatch> {
    let value: serde_yaml::Value = serde_yaml::from_str(raw).map_err(|err| {
        anyhow!(
            "invalid YAML in {}: {}",
            path.display(),
            err.to_string().trim()
        )
    })?;

    match &value {
        serde_yaml::Value::Null => return Ok(PolicyPatch::default()),
        serde_yaml::Value::Mapping(map) if map.is_empty() => return Ok(PolicyPatch::default()),
        _ => {}
    }

    let parsed: PolicyPatch = serde_yaml::from_value(value).map_err(|err| {
        anyhow!(
            "invalid YAML in {}: {}",
            path.display(),
            err.to_string().trim()
        )
    })?;
    validate_policy_patch(&parsed)
        .map_err(|message| anyhow!("invalid YAML in {}: {}", path.display(), message))?;

    Ok(parsed)
}

fn validate_policy_patch(patch: &PolicyPatch) -> std::result::Result<(), String> {
    validate_backend_id_list_opt(&patch.llm.allowed_backends, "llm.allowed_backends")?;
    validate_snake_case_id_list_opt(&patch.llm.constraints.routers, "llm.constraints.routers")?;
    validate_snake_case_id_list_opt(
        &patch.llm.constraints.providers,
        "llm.constraints.providers",
    )?;
    validate_dotted_id_list_opt(
        &patch.llm.constraints.protocols,
        "llm.constraints.protocols",
    )?;
    validate_snake_case_id_list_opt(
        &patch.llm.constraints.auth_authorities,
        "llm.constraints.auth_authorities",
    )?;
    validate_backend_id_list_opt(&patch.agents.allowed_backends, "agents.allowed_backends")?;
    validate_backend_id_list_opt(
        &patch.agents.host_credentials.read.allowed_backends,
        "agents.host_credentials.read.allowed_backends",
    )?;
    validate_backend_id_list_opt(
        &patch.agents.world_dispatch.allowed_backends,
        "agents.world_dispatch.allowed_backends",
    )?;
    validate_world_dispatch_action_list_opt(
        &patch.agents.world_dispatch.allowed_actions,
        "agents.world_dispatch.allowed_actions",
    )?;
    validate_world_dispatch_mode_list_opt(
        &patch.agents.world_dispatch.allowed_modes,
        "agents.world_dispatch.allowed_modes",
    )?;
    Ok(())
}

fn validate_backend_id_list_opt(
    values: &Option<Vec<String>>,
    key: &str,
) -> std::result::Result<(), String> {
    let Some(values) = values else {
        return Ok(());
    };
    for value in values {
        validate_backend_id(value).map_err(|_| {
            format!(
                "invalid {} entry '{}'; expected <kind>:<name> with kind [a-z0-9_]+ and name [a-z0-9_-]+",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_snake_case_id_list_opt(
    values: &Option<Vec<String>>,
    key: &str,
) -> std::result::Result<(), String> {
    let Some(values) = values else {
        return Ok(());
    };
    for value in values {
        validate_snake_case_id(value).map_err(|_| {
            format!(
                "invalid {} entry '{}'; expected lowercase snake_case id",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_dotted_id_list_opt(
    values: &Option<Vec<String>>,
    key: &str,
) -> std::result::Result<(), String> {
    let Some(values) = values else {
        return Ok(());
    };
    for value in values {
        validate_dotted_id(value).map_err(|_| {
            format!(
                "invalid {} entry '{}'; expected lowercase dotted id",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_world_dispatch_action_list_opt(
    values: &Option<Vec<String>>,
    key: &str,
) -> std::result::Result<(), String> {
    let Some(values) = values else {
        return Ok(());
    };
    for value in values {
        validate_world_dispatch_action_id(value).map_err(|_| {
            format!(
                "invalid {} entry '{}'; expected one of run_world_task, spawn_world_worker, fork_world_worker, continue_world_worker, inspect_world_worker, cancel_world_work, stop_world_worker",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_world_dispatch_mode_list_opt(
    values: &Option<Vec<String>>,
    key: &str,
) -> std::result::Result<(), String> {
    let Some(values) = values else {
        return Ok(());
    };
    for value in values {
        validate_world_dispatch_mode_id(value).map_err(|_| {
            format!(
                "invalid {} entry '{}'; expected one of ephemeral, retained",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

pub fn read_policy_patch_or_empty(path: &Path) -> Result<(PolicyPatch, bool)> {
    match fs::read_to_string(path) {
        Ok(raw) => Ok((parse_policy_patch_yaml(path, &raw)?, true)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok((PolicyPatch::default(), false)),
        Err(err) => Err(anyhow!("failed to read {}: {err}", path.display())),
    }
}

pub fn load_policy_from_path(path: &Path) -> Result<Policy> {
    let raw =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let patch = parse_policy_patch_yaml(path, &raw)?;

    let mut policy = Policy::default();
    apply_policy_patch_over(&mut policy, &patch);
    validate_and_finalize_effective_policy(&mut policy)?;
    Ok(policy)
}

pub fn load_effective_policy_for_cwd(cwd: &Path) -> Result<(Policy, EffectivePolicySources)> {
    let global_path = substrate_paths::policy_file()?;
    let (global_patch, global_exists) = read_policy_patch_or_empty(&global_path)?;

    let workspace_root = find_workspace_root(cwd);
    let workspace_layer = if let Some(root) = &workspace_root {
        let path = root
            .join(substrate_paths::SUBSTRATE_DIR_NAME)
            .join(WORKSPACE_POLICY_FILENAME);
        match fs::read_to_string(&path) {
            Ok(raw) => Some((parse_policy_patch_yaml(&path, &raw)?, path)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(anyhow!("failed to read {}: {err}", path.display())),
        }
    } else {
        None
    };

    let mut policy = Policy::default();
    apply_policy_patch_over(&mut policy, &global_patch);
    if let Some((workspace_patch, _path)) = &workspace_layer {
        apply_policy_patch_over(&mut policy, workspace_patch);
    }
    validate_and_finalize_effective_policy(&mut policy)?;

    Ok((
        policy,
        EffectivePolicySources {
            global_patch_path: global_exists.then_some(global_path),
            workspace_patch_path: workspace_layer.as_ref().map(|(_, p)| p.clone()),
        },
    ))
}

pub fn resolve_effective_policy_with_explain(
    cwd: &Path,
    explain: bool,
) -> Result<(Policy, Option<PolicyExplainV1>)> {
    let global_path = substrate_paths::policy_file()?;
    let (global_patch, _global_exists) = read_policy_patch_or_empty(&global_path)?;
    resolve_effective_policy_with_explain_from_global_patch(cwd, global_path, global_patch, explain)
}

pub fn resolve_effective_policy_with_explain_from_global_source(
    cwd: &Path,
    global_path: &Path,
    global_bytes: Option<&[u8]>,
    explain: bool,
) -> Result<(Policy, Option<PolicyExplainV1>)> {
    let global_patch = match global_bytes {
        Some(bytes) => {
            let raw = std::str::from_utf8(bytes).map_err(|_| {
                anyhow!(
                    "failed to read {}: stream did not contain valid UTF-8",
                    global_path.display()
                )
            })?;
            parse_policy_patch_yaml(global_path, raw)?
        }
        None => PolicyPatch::default(),
    };
    resolve_effective_policy_with_explain_from_global_patch(
        cwd,
        global_path.to_path_buf(),
        global_patch,
        explain,
    )
}

fn resolve_effective_policy_with_explain_from_global_patch(
    cwd: &Path,
    global_path: PathBuf,
    global_patch: PolicyPatch,
    explain: bool,
) -> Result<(Policy, Option<PolicyExplainV1>)> {
    let workspace_root = find_workspace_root(cwd);
    let workspace_layer = if let Some(root) = &workspace_root {
        let path = root
            .join(substrate_paths::SUBSTRATE_DIR_NAME)
            .join(WORKSPACE_POLICY_FILENAME);
        match fs::read_to_string(&path) {
            Ok(raw) => Some((parse_policy_patch_yaml(&path, &raw)?, path)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(anyhow!("failed to read {}: {err}", path.display())),
        }
    } else {
        None
    };

    compose_effective_policy(global_path, global_patch, workspace_layer, explain)
}

/// Compose only the supplied policy inputs, without filesystem discovery or caches.
/// Source validation and precedence are shared with the existing discovery resolver.
pub fn resolve_effective_policy_with_explain_from_sources(
    global_path: &Path,
    global_bytes: Option<&[u8]>,
    workspace_source: Option<(&Path, &[u8])>,
    explain: bool,
) -> Result<(Policy, Option<PolicyExplainV1>)> {
    fn parse(path: &Path, bytes: &[u8]) -> Result<PolicyPatch> {
        let raw = std::str::from_utf8(bytes)
            .with_context(|| format!("invalid UTF-8 in {}", path.display()))?;
        parse_policy_patch_yaml(path, raw)
    }
    let global_patch = global_bytes
        .map(|bytes| parse(global_path, bytes))
        .transpose()?
        .unwrap_or_default();
    let workspace_layer = workspace_source
        .map(|(path, bytes)| Ok::<_, anyhow::Error>((parse(path, bytes)?, path.to_path_buf())))
        .transpose()?;
    compose_effective_policy(
        global_path.to_path_buf(),
        global_patch,
        workspace_layer,
        explain,
    )
}

fn compose_effective_policy(
    global_path: PathBuf,
    global_patch: PolicyPatch,
    workspace_layer: Option<(PolicyPatch, PathBuf)>,
    explain: bool,
) -> Result<(Policy, Option<PolicyExplainV1>)> {
    let workspace_enabled = workspace_layer.is_some();
    let workspace_path = workspace_layer.as_ref().map(|(_, p)| p.as_path());
    let workspace_patch = workspace_layer.as_ref().map(|(p, _)| p);

    #[derive(Clone, Copy)]
    enum ReplaceSource {
        WorkspacePatch,
        GlobalPatch,
        Default,
    }

    fn explain_source(
        source: ReplaceSource,
        global_path: &Path,
        workspace_path: Option<&Path>,
    ) -> PolicyExplainSource {
        match source {
            ReplaceSource::WorkspacePatch => PolicyExplainSource {
                layer: "workspace_patch".to_string(),
                path: workspace_path.map(|p| p.display().to_string()),
            },
            ReplaceSource::GlobalPatch => PolicyExplainSource {
                layer: "global_patch".to_string(),
                path: Some(global_path.display().to_string()),
            },
            ReplaceSource::Default => PolicyExplainSource {
                layer: "default".to_string(),
                path: None,
            },
        }
    }

    fn resolve_replace<T: Clone>(
        default: T,
        global: Option<T>,
        workspace: Option<T>,
        workspace_enabled: bool,
    ) -> (T, ReplaceSource) {
        let (value, source) =
            resolve_policy_replacement_v1(default, global, workspace, workspace_enabled);
        (
            value,
            match source {
                2 => ReplaceSource::WorkspacePatch,
                1 => ReplaceSource::GlobalPatch,
                _ => ReplaceSource::Default,
            },
        )
    }

    fn resolve_replace_opt<T: Clone>(
        default: Option<T>,
        global: Option<T>,
        workspace: Option<T>,
        workspace_enabled: bool,
    ) -> (Option<T>, ReplaceSource) {
        if workspace_enabled && workspace.is_some() {
            return (workspace, ReplaceSource::WorkspacePatch);
        }
        if global.is_some() {
            return (global, ReplaceSource::GlobalPatch);
        }
        (default, ReplaceSource::Default)
    }

    let mut effective = Policy::default();
    let mut explain_keys = if explain {
        Some(OrderedExplainKeys::default())
    } else {
        None
    };

    let (id, id_src) = resolve_replace(
        effective.id.clone(),
        global_patch.id.clone(),
        workspace_patch.and_then(|p| p.id.clone()),
        workspace_enabled,
    );
    effective.id = id;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "id".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(id_src, &global_path, workspace_path)],
            },
        );
    }

    let (name, name_src) = resolve_replace(
        effective.name.clone(),
        global_patch.name.clone(),
        workspace_patch.and_then(|p| p.name.clone()),
        workspace_enabled,
    );
    effective.name = name;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "name".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(name_src, &global_path, workspace_path)],
            },
        );
    }

    let (host_visible, host_visible_src) = resolve_replace(
        effective.world_fs_host_visible,
        global_patch.world_fs.host_visible,
        workspace_patch.and_then(|p| p.world_fs.host_visible),
        workspace_enabled,
    );
    effective.world_fs_host_visible = host_visible;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "world_fs.host_visible".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    host_visible_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (fail_closed_routing, fail_closed_routing_src) = resolve_replace(
        effective.world_fs_fail_closed_routing,
        global_patch.world_fs.fail_closed.routing,
        workspace_patch.and_then(|p| p.world_fs.fail_closed.routing),
        workspace_enabled,
    );
    effective.world_fs_fail_closed_routing = fail_closed_routing;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "world_fs.fail_closed.routing".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    fail_closed_routing_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (deny_enforcement, deny_enforcement_src) = resolve_replace_opt(
        effective.world_fs_deny_enforcement,
        global_patch.world_fs.deny_enforcement,
        workspace_patch.and_then(|p| p.world_fs.deny_enforcement),
        workspace_enabled,
    );
    effective.world_fs_deny_enforcement = deny_enforcement;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "world_fs.deny_enforcement".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    deny_enforcement_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (caged_required, caged_required_src) = resolve_replace(
        effective.world_fs_caged_required,
        global_patch.world_fs.caged_required,
        workspace_patch.and_then(|p| p.world_fs.caged_required),
        workspace_enabled,
    );
    effective.world_fs_caged_required = caged_required;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "world_fs.caged_required".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    caged_required_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (write_enabled, write_enabled_src) = resolve_replace(
        effective.world_fs_write_enabled,
        global_patch.world_fs.write.enabled,
        workspace_patch.and_then(|p| p.world_fs.write.enabled),
        workspace_enabled,
    );
    effective.world_fs_write_enabled = write_enabled;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "world_fs.write.enabled".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    write_enabled_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let mut resolve_string_list =
        |key: &str,
         default: Option<Vec<String>>,
         global: Option<Vec<String>>,
         workspace: Option<Vec<String>>| {
            let (value, src) = resolve_replace_opt(default, global, workspace, workspace_enabled);
            if let Some(keys) = &mut explain_keys {
                keys.insert(
                    key.to_string(),
                    PolicyExplainKey {
                        merge_strategy: "replace".to_string(),
                        sources: vec![explain_source(src, &global_path, workspace_path)],
                    },
                );
            }
            value
        };

    let read_default_allow = effective
        .world_fs_read
        .as_ref()
        .map(|d| d.allow_list.clone());
    let read_default_deny = effective
        .world_fs_read
        .as_ref()
        .map(|d| d.deny_list.clone());
    let read_allow = resolve_string_list(
        "world_fs.read.allow_list",
        read_default_allow,
        global_patch.world_fs.read.allow_list.clone(),
        workspace_patch.and_then(|p| p.world_fs.read.allow_list.clone()),
    );
    let read_deny = resolve_string_list(
        "world_fs.read.deny_list",
        read_default_deny,
        global_patch.world_fs.read.deny_list.clone(),
        workspace_patch.and_then(|p| p.world_fs.read.deny_list.clone()),
    );
    effective.world_fs_read = if read_allow.is_none() && read_deny.is_none() {
        None
    } else {
        Some(WorldFsDimensionPolicy {
            allow_list: read_allow.unwrap_or_default(),
            deny_list: read_deny.unwrap_or_default(),
        })
    };

    let discover_default_allow = effective
        .world_fs_discover
        .as_ref()
        .map(|d| d.allow_list.clone());
    let discover_default_deny = effective
        .world_fs_discover
        .as_ref()
        .map(|d| d.deny_list.clone());
    let discover_allow = resolve_string_list(
        "world_fs.discover.allow_list",
        discover_default_allow,
        global_patch.world_fs.discover.allow_list.clone(),
        workspace_patch.and_then(|p| p.world_fs.discover.allow_list.clone()),
    );
    let discover_deny = resolve_string_list(
        "world_fs.discover.deny_list",
        discover_default_deny,
        global_patch.world_fs.discover.deny_list.clone(),
        workspace_patch.and_then(|p| p.world_fs.discover.deny_list.clone()),
    );
    effective.world_fs_discover = if discover_allow.is_none() && discover_deny.is_none() {
        None
    } else {
        Some(WorldFsDimensionPolicy {
            allow_list: discover_allow.unwrap_or_default(),
            deny_list: discover_deny.unwrap_or_default(),
        })
    };

    let write_default_allow = effective
        .world_fs_write
        .as_ref()
        .map(|d| d.allow_list.clone());
    let write_default_deny = effective
        .world_fs_write
        .as_ref()
        .map(|d| d.deny_list.clone());
    let write_allow = resolve_string_list(
        "world_fs.write.allow_list",
        write_default_allow,
        global_patch.world_fs.write.allow_list.clone(),
        workspace_patch.and_then(|p| p.world_fs.write.allow_list.clone()),
    );
    let write_deny = resolve_string_list(
        "world_fs.write.deny_list",
        write_default_deny,
        global_patch.world_fs.write.deny_list.clone(),
        workspace_patch.and_then(|p| p.world_fs.write.deny_list.clone()),
    );
    effective.world_fs_write = if write_allow.is_none() && write_deny.is_none() {
        None
    } else {
        Some(WorldFsDimensionPolicy {
            allow_list: write_allow.unwrap_or_default(),
            deny_list: write_deny.unwrap_or_default(),
        })
    };

    let (llm_fail_closed_routing, llm_fail_closed_routing_src) = resolve_replace(
        effective.llm_fail_closed_routing,
        global_patch.llm.fail_closed.routing,
        workspace_patch.and_then(|p| p.llm.fail_closed.routing),
        workspace_enabled,
    );
    effective.llm_fail_closed_routing = llm_fail_closed_routing;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.fail_closed.routing".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_fail_closed_routing_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_require_approval, llm_require_approval_src) = resolve_replace(
        effective.llm_require_approval,
        global_patch.llm.require_approval,
        workspace_patch.and_then(|p| p.llm.require_approval),
        workspace_enabled,
    );
    effective.llm_require_approval = llm_require_approval;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.require_approval".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_require_approval_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_allowed_backends, llm_allowed_backends_src) = resolve_replace(
        effective.llm_allowed_backends.clone(),
        global_patch.llm.allowed_backends.clone(),
        workspace_patch.and_then(|p| p.llm.allowed_backends.clone()),
        workspace_enabled,
    );
    effective.llm_allowed_backends = llm_allowed_backends;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.allowed_backends".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_allowed_backends_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_constraints_routers, llm_constraints_routers_src) = resolve_replace(
        effective.llm_constraints_routers.clone(),
        global_patch.llm.constraints.routers.clone(),
        workspace_patch.and_then(|p| p.llm.constraints.routers.clone()),
        workspace_enabled,
    );
    effective.llm_constraints_routers = llm_constraints_routers;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.constraints.routers".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_constraints_routers_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_constraints_providers, llm_constraints_providers_src) = resolve_replace(
        effective.llm_constraints_providers.clone(),
        global_patch.llm.constraints.providers.clone(),
        workspace_patch.and_then(|p| p.llm.constraints.providers.clone()),
        workspace_enabled,
    );
    effective.llm_constraints_providers = llm_constraints_providers;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.constraints.providers".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_constraints_providers_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_constraints_protocols, llm_constraints_protocols_src) = resolve_replace(
        effective.llm_constraints_protocols.clone(),
        global_patch.llm.constraints.protocols.clone(),
        workspace_patch.and_then(|p| p.llm.constraints.protocols.clone()),
        workspace_enabled,
    );
    effective.llm_constraints_protocols = llm_constraints_protocols;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.constraints.protocols".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_constraints_protocols_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_constraints_auth_authorities, llm_constraints_auth_authorities_src) = resolve_replace(
        effective.llm_constraints_auth_authorities.clone(),
        global_patch.llm.constraints.auth_authorities.clone(),
        workspace_patch.and_then(|p| p.llm.constraints.auth_authorities.clone()),
        workspace_enabled,
    );
    effective.llm_constraints_auth_authorities = llm_constraints_auth_authorities;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.constraints.auth_authorities".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_constraints_auth_authorities_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (llm_secrets_env_allowed, llm_secrets_env_allowed_src) = resolve_replace(
        effective.llm_secrets_env_allowed.clone(),
        global_patch.llm.secrets.env_allowed.clone(),
        workspace_patch.and_then(|p| p.llm.secrets.env_allowed.clone()),
        workspace_enabled,
    );
    effective.llm_secrets_env_allowed = llm_secrets_env_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "llm.secrets.env_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    llm_secrets_env_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_allowed_backends, agents_allowed_backends_src) = resolve_replace(
        effective.agents_allowed_backends.clone(),
        global_patch.agents.allowed_backends.clone(),
        workspace_patch.and_then(|p| p.agents.allowed_backends.clone()),
        workspace_enabled,
    );
    effective.agents_allowed_backends = agents_allowed_backends;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.allowed_backends".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_allowed_backends_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_fail_closed_routing, agents_fail_closed_routing_src) = resolve_replace(
        effective.agents_fail_closed_routing,
        global_patch.agents.fail_closed.routing,
        workspace_patch.and_then(|p| p.agents.fail_closed.routing),
        workspace_enabled,
    );
    effective.agents_fail_closed_routing = agents_fail_closed_routing;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.fail_closed.routing".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_fail_closed_routing_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_host_credentials_read_allowed_backends,
        agents_host_credentials_read_allowed_backends_src,
    ) = resolve_replace(
        effective
            .agents_host_credentials_read_allowed_backends
            .clone(),
        global_patch
            .agents
            .host_credentials
            .read
            .allowed_backends
            .clone(),
        workspace_patch.and_then(|p| p.agents.host_credentials.read.allowed_backends.clone()),
        workspace_enabled,
    );
    effective.agents_host_credentials_read_allowed_backends =
        agents_host_credentials_read_allowed_backends;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.host_credentials.read.allowed_backends".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_host_credentials_read_allowed_backends_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_world_dispatch_enabled, agents_world_dispatch_enabled_src) = resolve_replace(
        effective.agents_world_dispatch_enabled,
        global_patch.agents.world_dispatch.enabled,
        workspace_patch.and_then(|p| p.agents.world_dispatch.enabled),
        workspace_enabled,
    );
    effective.agents_world_dispatch_enabled = agents_world_dispatch_enabled;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.enabled".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_enabled_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_world_dispatch_allowed_backends, agents_world_dispatch_allowed_backends_src) =
        resolve_replace(
            effective.agents_world_dispatch_allowed_backends.clone(),
            global_patch.agents.world_dispatch.allowed_backends.clone(),
            workspace_patch.and_then(|p| p.agents.world_dispatch.allowed_backends.clone()),
            workspace_enabled,
        );
    effective.agents_world_dispatch_allowed_backends = agents_world_dispatch_allowed_backends;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.allowed_backends".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_allowed_backends_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_world_dispatch_allowed_actions, agents_world_dispatch_allowed_actions_src) =
        resolve_replace(
            effective.agents_world_dispatch_allowed_actions.clone(),
            global_patch.agents.world_dispatch.allowed_actions.clone(),
            workspace_patch.and_then(|p| p.agents.world_dispatch.allowed_actions.clone()),
            workspace_enabled,
        );
    effective.agents_world_dispatch_allowed_actions = agents_world_dispatch_allowed_actions;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.allowed_actions".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_allowed_actions_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_world_dispatch_allowed_modes, agents_world_dispatch_allowed_modes_src) =
        resolve_replace(
            effective.agents_world_dispatch_allowed_modes.clone(),
            global_patch.agents.world_dispatch.allowed_modes.clone(),
            workspace_patch.and_then(|p| p.agents.world_dispatch.allowed_modes.clone()),
            workspace_enabled,
        );
    effective.agents_world_dispatch_allowed_modes = agents_world_dispatch_allowed_modes;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.allowed_modes".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_allowed_modes_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (agents_world_dispatch_same_session_only, agents_world_dispatch_same_session_only_src) =
        resolve_replace(
            effective.agents_world_dispatch_same_session_only,
            global_patch.agents.world_dispatch.same_session_only,
            workspace_patch.and_then(|p| p.agents.world_dispatch.same_session_only),
            workspace_enabled,
        );
    effective.agents_world_dispatch_same_session_only = agents_world_dispatch_same_session_only;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.same_session_only".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_same_session_only_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_same_world_binding_only,
        agents_world_dispatch_same_world_binding_only_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_same_world_binding_only,
        global_patch.agents.world_dispatch.same_world_binding_only,
        workspace_patch.and_then(|p| p.agents.world_dispatch.same_world_binding_only),
        workspace_enabled,
    );
    effective.agents_world_dispatch_same_world_binding_only =
        agents_world_dispatch_same_world_binding_only;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.same_world_binding_only".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_same_world_binding_only_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_allow_capability_narrowing,
        agents_world_dispatch_allow_capability_narrowing_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_allow_capability_narrowing,
        global_patch
            .agents
            .world_dispatch
            .allow_capability_narrowing,
        workspace_patch.and_then(|p| p.agents.world_dispatch.allow_capability_narrowing),
        workspace_enabled,
    );
    effective.agents_world_dispatch_allow_capability_narrowing =
        agents_world_dispatch_allow_capability_narrowing;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.allow_capability_narrowing".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_allow_capability_narrowing_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_max_live_retained_workers,
        agents_world_dispatch_max_live_retained_workers_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_max_live_retained_workers,
        global_patch.agents.world_dispatch.max_live_retained_workers,
        workspace_patch.and_then(|p| p.agents.world_dispatch.max_live_retained_workers),
        workspace_enabled,
    );
    effective.agents_world_dispatch_max_live_retained_workers =
        agents_world_dispatch_max_live_retained_workers;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.max_live_retained_workers".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_max_live_retained_workers_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_max_concurrent_ephemeral,
        agents_world_dispatch_max_concurrent_ephemeral_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_max_concurrent_ephemeral,
        global_patch.agents.world_dispatch.max_concurrent_ephemeral,
        workspace_patch.and_then(|p| p.agents.world_dispatch.max_concurrent_ephemeral),
        workspace_enabled,
    );
    effective.agents_world_dispatch_max_concurrent_ephemeral =
        agents_world_dispatch_max_concurrent_ephemeral;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.max_concurrent_ephemeral".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_max_concurrent_ephemeral_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_fork_commands_allowed,
        agents_world_dispatch_fork_commands_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_fork_commands_allowed,
        global_patch.agents.world_dispatch.fork.commands_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.fork.commands_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_fork_commands_allowed =
        agents_world_dispatch_fork_commands_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.fork.commands_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_fork_commands_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_fork_requests_allowed,
        agents_world_dispatch_fork_requests_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_fork_requests_allowed,
        global_patch.agents.world_dispatch.fork.requests_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.fork.requests_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_fork_requests_allowed =
        agents_world_dispatch_fork_requests_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.fork.requests_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_fork_requests_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_fork_recommendations_allowed,
        agents_world_dispatch_fork_recommendations_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_fork_recommendations_allowed,
        global_patch
            .agents
            .world_dispatch
            .fork
            .recommendations_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.fork.recommendations_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_fork_recommendations_allowed =
        agents_world_dispatch_fork_recommendations_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.fork.recommendations_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_fork_recommendations_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_obligations_approval_allowed,
        agents_world_dispatch_obligations_approval_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_obligations_approval_allowed,
        global_patch
            .agents
            .world_dispatch
            .obligations
            .approval_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.obligations.approval_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_obligations_approval_allowed =
        agents_world_dispatch_obligations_approval_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.obligations.approval_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_obligations_approval_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_obligations_approval_response_allowed,
        agents_world_dispatch_obligations_approval_response_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_obligations_approval_response_allowed,
        global_patch
            .agents
            .world_dispatch
            .obligations
            .approval_response_allowed,
        workspace_patch.and_then(|p| {
            p.agents
                .world_dispatch
                .obligations
                .approval_response_allowed
        }),
        workspace_enabled,
    );
    effective.agents_world_dispatch_obligations_approval_response_allowed =
        agents_world_dispatch_obligations_approval_response_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.obligations.approval_response_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_obligations_approval_response_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_obligations_clarification_response_allowed,
        agents_world_dispatch_obligations_clarification_response_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_obligations_clarification_response_allowed,
        global_patch
            .agents
            .world_dispatch
            .obligations
            .clarification_response_allowed,
        workspace_patch.and_then(|p| {
            p.agents
                .world_dispatch
                .obligations
                .clarification_response_allowed
        }),
        workspace_enabled,
    );
    effective.agents_world_dispatch_obligations_clarification_response_allowed =
        agents_world_dispatch_obligations_clarification_response_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.obligations.clarification_response_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_obligations_clarification_response_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_control_directives_allowed,
        agents_world_dispatch_control_directives_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_control_directives_allowed,
        global_patch
            .agents
            .world_dispatch
            .control
            .control_directives_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.control.control_directives_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_control_directives_allowed =
        agents_world_dispatch_control_directives_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.control.control_directives_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_control_directives_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_control_progress_acks_allowed,
        agents_world_dispatch_control_progress_acks_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_control_progress_acks_allowed,
        global_patch
            .agents
            .world_dispatch
            .control
            .progress_acks_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.control.progress_acks_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_control_progress_acks_allowed =
        agents_world_dispatch_control_progress_acks_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.control.progress_acks_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_control_progress_acks_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_obligations_follow_up_allowed,
        agents_world_dispatch_obligations_follow_up_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_obligations_follow_up_allowed,
        global_patch
            .agents
            .world_dispatch
            .obligations
            .follow_up_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.obligations.follow_up_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_obligations_follow_up_allowed =
        agents_world_dispatch_obligations_follow_up_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.obligations.follow_up_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_obligations_follow_up_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        agents_world_dispatch_obligations_blocked_allowed,
        agents_world_dispatch_obligations_blocked_allowed_src,
    ) = resolve_replace(
        effective.agents_world_dispatch_obligations_blocked_allowed,
        global_patch
            .agents
            .world_dispatch
            .obligations
            .blocked_allowed,
        workspace_patch.and_then(|p| p.agents.world_dispatch.obligations.blocked_allowed),
        workspace_enabled,
    );
    effective.agents_world_dispatch_obligations_blocked_allowed =
        agents_world_dispatch_obligations_blocked_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "agents.world_dispatch.obligations.blocked_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    agents_world_dispatch_obligations_blocked_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (workflow_router_enabled, workflow_router_enabled_src) = resolve_replace(
        effective.workflow_router_enabled,
        global_patch.workflow.router.enabled,
        workspace_patch.and_then(|p| p.workflow.router.enabled),
        workspace_enabled,
    );
    effective.workflow_router_enabled = workflow_router_enabled;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "workflow.router.enabled".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    workflow_router_enabled_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (workflow_router_allow_cross_workspace, workflow_router_allow_cross_workspace_src) =
        resolve_replace(
            effective.workflow_router_allow_cross_workspace,
            global_patch.workflow.router.allow_cross_workspace,
            workspace_patch.and_then(|p| p.workflow.router.allow_cross_workspace),
            workspace_enabled,
        );
    effective.workflow_router_allow_cross_workspace = workflow_router_allow_cross_workspace;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "workflow.router.allow_cross_workspace".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    workflow_router_allow_cross_workspace_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (workflow_router_allowed_rule_ids, workflow_router_allowed_rule_ids_src) = resolve_replace(
        effective.workflow_router_allowed_rule_ids.clone(),
        global_patch.workflow.router.allowed_rule_ids.clone(),
        workspace_patch.and_then(|p| p.workflow.router.allowed_rule_ids.clone()),
        workspace_enabled,
    );
    effective.workflow_router_allowed_rule_ids = workflow_router_allowed_rule_ids;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "workflow.router.allowed_rule_ids".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    workflow_router_allowed_rule_ids_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (workflow_router_allowed_workflow_ids, workflow_router_allowed_workflow_ids_src) =
        resolve_replace(
            effective.workflow_router_allowed_workflow_ids.clone(),
            global_patch.workflow.router.allowed_workflow_ids.clone(),
            workspace_patch.and_then(|p| p.workflow.router.allowed_workflow_ids.clone()),
            workspace_enabled,
        );
    effective.workflow_router_allowed_workflow_ids = workflow_router_allowed_workflow_ids;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "workflow.router.allowed_workflow_ids".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    workflow_router_allowed_workflow_ids_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (
        workflow_router_allowed_target_workspace_ids,
        workflow_router_allowed_target_workspace_ids_src,
    ) = resolve_replace(
        effective
            .workflow_router_allowed_target_workspace_ids
            .clone(),
        global_patch
            .workflow
            .router
            .allowed_target_workspace_ids
            .clone(),
        workspace_patch.and_then(|p| p.workflow.router.allowed_target_workspace_ids.clone()),
        workspace_enabled,
    );
    effective.workflow_router_allowed_target_workspace_ids =
        workflow_router_allowed_target_workspace_ids;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "workflow.router.allowed_target_workspace_ids".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    workflow_router_allowed_target_workspace_ids_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (net_allowed, net_allowed_src) = resolve_replace(
        effective.net_allowed.clone(),
        global_patch.net_allowed.clone(),
        workspace_patch.and_then(|p| p.net_allowed.clone()),
        workspace_enabled,
    );
    effective.net_allowed = net_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "net_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    net_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (cmd_allowed, cmd_allowed_src) = resolve_replace(
        effective.cmd_allowed.clone(),
        global_patch.cmd_allowed.clone(),
        workspace_patch.and_then(|p| p.cmd_allowed.clone()),
        workspace_enabled,
    );
    effective.cmd_allowed = cmd_allowed;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "cmd_allowed".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    cmd_allowed_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (cmd_denied, cmd_denied_src) = resolve_replace(
        effective.cmd_denied.clone(),
        global_patch.cmd_denied.clone(),
        workspace_patch.and_then(|p| p.cmd_denied.clone()),
        workspace_enabled,
    );
    effective.cmd_denied = cmd_denied;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "cmd_denied".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(cmd_denied_src, &global_path, workspace_path)],
            },
        );
    }

    let (cmd_isolated, cmd_isolated_src) = resolve_replace(
        effective.cmd_isolated.clone(),
        global_patch.cmd_isolated.clone(),
        workspace_patch.and_then(|p| p.cmd_isolated.clone()),
        workspace_enabled,
    );
    effective.cmd_isolated = cmd_isolated;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "cmd_isolated".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    cmd_isolated_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (require_approval, require_approval_src) = resolve_replace(
        effective.require_approval,
        global_patch.require_approval,
        workspace_patch.and_then(|p| p.require_approval),
        workspace_enabled,
    );
    effective.require_approval = require_approval;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "require_approval".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    require_approval_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (allow_shell_operators, allow_shell_operators_src) = resolve_replace(
        effective.allow_shell_operators,
        global_patch.allow_shell_operators,
        workspace_patch.and_then(|p| p.allow_shell_operators),
        workspace_enabled,
    );
    effective.allow_shell_operators = allow_shell_operators;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "allow_shell_operators".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    allow_shell_operators_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (max_memory_mb, max_memory_mb_src) = resolve_replace_opt(
        effective.limits.max_memory_mb,
        global_patch.limits.max_memory_mb,
        workspace_patch.and_then(|p| p.limits.max_memory_mb),
        workspace_enabled,
    );
    effective.limits.max_memory_mb = max_memory_mb;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "limits.max_memory_mb".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    max_memory_mb_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (max_cpu_percent, max_cpu_percent_src) = resolve_replace_opt(
        effective.limits.max_cpu_percent,
        global_patch.limits.max_cpu_percent,
        workspace_patch.and_then(|p| p.limits.max_cpu_percent),
        workspace_enabled,
    );
    effective.limits.max_cpu_percent = max_cpu_percent;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "limits.max_cpu_percent".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    max_cpu_percent_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (max_runtime_ms, max_runtime_ms_src) = resolve_replace_opt(
        effective.limits.max_runtime_ms,
        global_patch.limits.max_runtime_ms,
        workspace_patch.and_then(|p| p.limits.max_runtime_ms),
        workspace_enabled,
    );
    effective.limits.max_runtime_ms = max_runtime_ms;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "limits.max_runtime_ms".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    max_runtime_ms_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (max_egress_bytes, max_egress_bytes_src) = resolve_replace_opt(
        effective.limits.max_egress_bytes,
        global_patch.limits.max_egress_bytes,
        workspace_patch.and_then(|p| p.limits.max_egress_bytes),
        workspace_enabled,
    );
    effective.limits.max_egress_bytes = max_egress_bytes;
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "limits.max_egress_bytes".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(
                    max_egress_bytes_src,
                    &global_path,
                    workspace_path,
                )],
            },
        );
    }

    let (metadata, metadata_src) = resolve_replace_opt(
        if effective.metadata.is_empty() {
            None
        } else {
            Some(hashmap_to_btree(&effective.metadata))
        },
        global_patch.metadata.clone(),
        workspace_patch.and_then(|p| p.metadata.clone()),
        workspace_enabled,
    );
    effective.metadata = metadata.as_ref().map(btree_to_hashmap).unwrap_or_default();
    if let Some(keys) = &mut explain_keys {
        keys.insert(
            "metadata".to_string(),
            PolicyExplainKey {
                merge_strategy: "replace".to_string(),
                sources: vec![explain_source(metadata_src, &global_path, workspace_path)],
            },
        );
    }

    validate_and_finalize_effective_policy(&mut effective)?;

    let explain = explain_keys.map(|keys| PolicyExplainV1 {
        kind: "substrate.policy.explain.v1".to_string(),
        keys,
    });

    Ok((effective, explain))
}

fn apply_policy_patch_over(target: &mut Policy, patch: &PolicyPatch) {
    if let Some(v) = &patch.id {
        target.id = v.clone();
    }
    if let Some(v) = &patch.name {
        target.name = v.clone();
    }
    if let Some(v) = patch.world_fs.host_visible {
        target.world_fs_host_visible = v;
    }
    if let Some(v) = patch.world_fs.fail_closed.routing {
        target.world_fs_fail_closed_routing = v;
    }
    if let Some(v) = patch.world_fs.deny_enforcement {
        target.world_fs_deny_enforcement = Some(v);
    }
    if let Some(v) = patch.world_fs.caged_required {
        target.world_fs_caged_required = v;
    }
    if let Some(v) = patch.world_fs.write.enabled {
        target.world_fs_write_enabled = v;
    }

    apply_world_fs_dimension_patch(&mut target.world_fs_discover, &patch.world_fs.discover);
    apply_world_fs_dimension_patch(&mut target.world_fs_read, &patch.world_fs.read);
    apply_world_fs_write_allow_deny_patch(target, &patch.world_fs.write);
    if let Some(v) = patch.llm.fail_closed.routing {
        target.llm_fail_closed_routing = v;
    }
    if let Some(v) = patch.llm.require_approval {
        target.llm_require_approval = v;
    }
    if let Some(v) = &patch.llm.allowed_backends {
        target.llm_allowed_backends = v.clone();
    }
    if let Some(v) = &patch.llm.constraints.routers {
        target.llm_constraints_routers = v.clone();
    }
    if let Some(v) = &patch.llm.constraints.providers {
        target.llm_constraints_providers = v.clone();
    }
    if let Some(v) = &patch.llm.constraints.protocols {
        target.llm_constraints_protocols = v.clone();
    }
    if let Some(v) = &patch.llm.constraints.auth_authorities {
        target.llm_constraints_auth_authorities = v.clone();
    }
    if let Some(v) = &patch.llm.secrets.env_allowed {
        target.llm_secrets_env_allowed = v.clone();
    }
    if let Some(v) = &patch.agents.allowed_backends {
        target.agents_allowed_backends = v.clone();
    }
    if let Some(v) = patch.agents.fail_closed.routing {
        target.agents_fail_closed_routing = v;
    }
    if let Some(v) = &patch.agents.host_credentials.read.allowed_backends {
        target.agents_host_credentials_read_allowed_backends = v.clone();
    }
    if let Some(v) = patch.agents.world_dispatch.enabled {
        target.agents_world_dispatch_enabled = v;
    }
    if let Some(v) = &patch.agents.world_dispatch.allowed_backends {
        target.agents_world_dispatch_allowed_backends = v.clone();
    }
    if let Some(v) = &patch.agents.world_dispatch.allowed_actions {
        target.agents_world_dispatch_allowed_actions = v.clone();
    }
    if let Some(v) = &patch.agents.world_dispatch.allowed_modes {
        target.agents_world_dispatch_allowed_modes = v.clone();
    }
    if let Some(v) = patch.agents.world_dispatch.same_session_only {
        target.agents_world_dispatch_same_session_only = v;
    }
    if let Some(v) = patch.agents.world_dispatch.same_world_binding_only {
        target.agents_world_dispatch_same_world_binding_only = v;
    }
    if let Some(v) = patch.agents.world_dispatch.allow_capability_narrowing {
        target.agents_world_dispatch_allow_capability_narrowing = v;
    }
    if let Some(v) = patch.agents.world_dispatch.max_live_retained_workers {
        target.agents_world_dispatch_max_live_retained_workers = v;
    }
    if let Some(v) = patch.agents.world_dispatch.max_concurrent_ephemeral {
        target.agents_world_dispatch_max_concurrent_ephemeral = v;
    }
    if let Some(v) = patch.agents.world_dispatch.fork.requests_allowed {
        target.agents_world_dispatch_fork_requests_allowed = v;
    }
    if let Some(v) = patch.agents.world_dispatch.fork.commands_allowed {
        target.agents_world_dispatch_fork_commands_allowed = v;
    }
    if let Some(v) = patch.agents.world_dispatch.fork.recommendations_allowed {
        target.agents_world_dispatch_fork_recommendations_allowed = v;
    }
    if let Some(v) = patch.agents.world_dispatch.obligations.approval_allowed {
        target.agents_world_dispatch_obligations_approval_allowed = v;
    }
    if let Some(v) = patch
        .agents
        .world_dispatch
        .obligations
        .approval_response_allowed
    {
        target.agents_world_dispatch_obligations_approval_response_allowed = v;
    }
    if let Some(v) = patch
        .agents
        .world_dispatch
        .obligations
        .clarification_response_allowed
    {
        target.agents_world_dispatch_obligations_clarification_response_allowed = v;
    }
    if let Some(v) = patch
        .agents
        .world_dispatch
        .control
        .control_directives_allowed
    {
        target.agents_world_dispatch_control_directives_allowed = v;
    }
    if let Some(v) = patch.agents.world_dispatch.control.progress_acks_allowed {
        target.agents_world_dispatch_control_progress_acks_allowed = v;
    }
    if let Some(v) = patch.agents.world_dispatch.obligations.follow_up_allowed {
        target.agents_world_dispatch_obligations_follow_up_allowed = v;
    }
    if let Some(v) = patch.agents.world_dispatch.obligations.blocked_allowed {
        target.agents_world_dispatch_obligations_blocked_allowed = v;
    }
    if let Some(v) = patch.workflow.router.enabled {
        target.workflow_router_enabled = v;
    }
    if let Some(v) = patch.workflow.router.allow_cross_workspace {
        target.workflow_router_allow_cross_workspace = v;
    }
    if let Some(v) = &patch.workflow.router.allowed_rule_ids {
        target.workflow_router_allowed_rule_ids = v.clone();
    }
    if let Some(v) = &patch.workflow.router.allowed_workflow_ids {
        target.workflow_router_allowed_workflow_ids = v.clone();
    }
    if let Some(v) = &patch.workflow.router.allowed_target_workspace_ids {
        target.workflow_router_allowed_target_workspace_ids = v.clone();
    }

    if let Some(v) = &patch.net_allowed {
        target.net_allowed = v.clone();
    }
    if let Some(v) = &patch.cmd_allowed {
        target.cmd_allowed = v.clone();
    }
    if let Some(v) = &patch.cmd_denied {
        target.cmd_denied = v.clone();
    }
    if let Some(v) = &patch.cmd_isolated {
        target.cmd_isolated = v.clone();
    }
    if let Some(v) = patch.require_approval {
        target.require_approval = v;
    }
    if let Some(v) = patch.allow_shell_operators {
        target.allow_shell_operators = v;
    }
    if let Some(v) = patch.limits.max_memory_mb {
        target.limits.max_memory_mb = Some(v);
    }
    if let Some(v) = patch.limits.max_cpu_percent {
        target.limits.max_cpu_percent = Some(v);
    }
    if let Some(v) = patch.limits.max_runtime_ms {
        target.limits.max_runtime_ms = Some(v);
    }
    if let Some(v) = patch.limits.max_egress_bytes {
        target.limits.max_egress_bytes = Some(v);
    }
    if let Some(v) = &patch.metadata {
        target.metadata = btree_to_hashmap(v);
    }
}

fn apply_world_fs_write_allow_deny_patch(target: &mut Policy, patch: &WorldFsWritePatch) {
    let allow_list = patch.allow_list.as_ref();
    let deny_list = patch.deny_list.as_ref();
    if allow_list.is_none() && deny_list.is_none() {
        return;
    }

    if target.world_fs_write.is_none() {
        target.world_fs_write = Some(WorldFsDimensionPolicy {
            allow_list: Vec::new(),
            deny_list: Vec::new(),
        });
    }

    let Some(target_dim) = target.world_fs_write.as_mut() else {
        return;
    };

    if let Some(v) = allow_list {
        target_dim.allow_list = v.clone();
    }
    if let Some(v) = deny_list {
        target_dim.deny_list = v.clone();
    }
}

fn apply_world_fs_dimension_patch(
    target: &mut Option<WorldFsDimensionPolicy>,
    patch: &WorldFsDimensionPatch,
) {
    if patch.is_empty() {
        return;
    }

    if target.is_none() {
        *target = Some(WorldFsDimensionPolicy {
            allow_list: Vec::new(),
            deny_list: Vec::new(),
        });
    }

    let Some(target) = target.as_mut() else {
        return;
    };

    if let Some(v) = &patch.allow_list {
        target.allow_list = v.clone();
    }
    if let Some(v) = &patch.deny_list {
        target.deny_list = v.clone();
    }
}

/// Resolve `parent ∧ patch` with the same broker-owned containment rules used by dispatch and
/// inventory. The parent is borrowed and never mutated.
pub fn resolve_restricted_world_fs_narrowing(
    parent: &Policy,
    patch: &RestrictedWorldFsPatchV1,
    world_root: &Path,
) -> Result<Policy> {
    let canonical_root = fs::canonicalize(world_root)
        .with_context(|| format!("canonicalize world root {}", world_root.display()))?;
    if !canonical_root.is_dir() {
        return Err(anyhow!(
            "world root {} is not a directory",
            world_root.display()
        ));
    }

    let mut narrowed = parent.clone();
    if let Some(requested) = patch.host_visible {
        if requested && !parent.world_fs_host_visible {
            return Err(anyhow!("world_fs.host_visible would broaden authority"));
        }
        narrowed.world_fs_host_visible = requested;
    }
    if let Some(requested) = patch.fail_closed_routing {
        if !requested && parent.world_fs_fail_closed_routing {
            return Err(anyhow!(
                "world_fs.fail_closed.routing would broaden authority"
            ));
        }
        narrowed.world_fs_fail_closed_routing = requested;
    }
    if let Some(requested) = patch.caged_required {
        if !requested && parent.world_fs_caged_required {
            return Err(anyhow!("world_fs.caged_required would broaden authority"));
        }
        narrowed.world_fs_caged_required = requested;
    }
    if let Some(requested) = patch.deny_enforcement {
        if deny_enforcement_rank(Some(requested))
            < deny_enforcement_rank(parent.world_fs_deny_enforcement)
        {
            return Err(anyhow!("world_fs.deny_enforcement would weaken denial"));
        }
        narrowed.world_fs_deny_enforcement = Some(requested);
    }

    if patch
        .write
        .as_ref()
        .is_some_and(|write| write.enabled == Some(true))
        && !parent.world_fs_write_enabled
    {
        return Err(anyhow!("world_fs.write.enabled would broaden authority"));
    }

    let has_path_material =
        patch.discover.as_ref().is_some_and(|dimension| {
            dimension.allow_list.is_some() || dimension.deny_list.is_some()
        }) || patch.read.as_ref().is_some_and(|dimension| {
            dimension.allow_list.is_some() || dimension.deny_list.is_some()
        }) || patch
            .write
            .as_ref()
            .is_some_and(|write| write.allow_list.is_some() || write.deny_list.is_some());
    if narrowed.world_fs_host_visible && has_path_material {
        return Err(anyhow!(
            "world_fs containment is unprovable while host_visible remains true"
        ));
    }

    if !narrowed.world_fs_host_visible {
        let parent_read = effective_parent_dimension(parent, parent.world_fs_read.as_ref());
        let parent_discover = effective_parent_dimension(
            parent,
            parent
                .world_fs_discover
                .as_ref()
                .or(parent.world_fs_read.as_ref()),
        );
        let parent_write = effective_parent_dimension(parent, parent.world_fs_write.as_ref());

        narrowed.world_fs_read = Some(resolve_dimension_narrowing(
            "world_fs.read",
            &parent_read,
            patch.read.as_ref(),
            &canonical_root,
        )?);
        narrowed.world_fs_discover = Some(resolve_dimension_narrowing(
            "world_fs.discover",
            &parent_discover,
            patch.discover.as_ref(),
            &canonical_root,
        )?);

        let requested_write_enabled = patch
            .write
            .as_ref()
            .and_then(|write| write.enabled)
            .unwrap_or(parent.world_fs_write_enabled);
        if requested_write_enabled && !parent.world_fs_write_enabled {
            return Err(anyhow!("world_fs.write.enabled would broaden authority"));
        }
        narrowed.world_fs_write_enabled = requested_write_enabled;
        if requested_write_enabled {
            narrowed.world_fs_write = Some(resolve_write_narrowing(
                &parent_write,
                patch.write.as_ref(),
                &canonical_root,
            )?);
        } else {
            if patch
                .write
                .as_ref()
                .is_some_and(|write| write.allow_list.is_some() || write.deny_list.is_some())
            {
                return Err(anyhow!(
                    "world_fs.write lists are ambiguous when write.enabled=false"
                ));
            }
            narrowed.world_fs_write = None;
        }
    } else if let Some(write) = &patch.write {
        if write.enabled == Some(false) {
            narrowed.world_fs_write_enabled = false;
        }
    }

    validate_and_finalize_effective_policy(&mut narrowed)?;
    canonicalize_policy_world_fs_lists(&mut narrowed);
    Ok(narrowed)
}

fn effective_parent_dimension(
    parent: &Policy,
    dimension: Option<&WorldFsDimensionPolicy>,
) -> WorldFsDimensionPolicy {
    if parent.world_fs_host_visible {
        WorldFsDimensionPolicy {
            allow_list: vec![".".to_string()],
            deny_list: Vec::new(),
        }
    } else {
        dimension.cloned().unwrap_or(WorldFsDimensionPolicy {
            allow_list: vec![".".to_string()],
            deny_list: Vec::new(),
        })
    }
}

fn resolve_write_narrowing(
    parent: &WorldFsDimensionPolicy,
    patch: Option<&RestrictedWorldFsWritePatchV1>,
    canonical_root: &Path,
) -> Result<WorldFsDimensionPolicy> {
    let dimension_patch = patch.map(|patch| RestrictedWorldFsDimensionPatchV1 {
        allow_list: patch.allow_list.clone(),
        deny_list: patch.deny_list.clone(),
    });
    resolve_dimension_narrowing(
        "world_fs.write",
        parent,
        dimension_patch.as_ref(),
        canonical_root,
    )
}

fn resolve_dimension_narrowing(
    key: &str,
    parent: &WorldFsDimensionPolicy,
    patch: Option<&RestrictedWorldFsDimensionPatchV1>,
    canonical_root: &Path,
) -> Result<WorldFsDimensionPolicy> {
    let parent_allow = normalize_and_prove_allow_list(
        &format!("{key}.parent.allow_list"),
        &parent.allow_list,
        canonical_root,
    )?;
    let parent_deny = normalize_and_prove_deny_list(
        &format!("{key}.parent.deny_list"),
        &parent.deny_list,
        canonical_root,
    )?;
    let Some(patch) = patch else {
        return Ok(WorldFsDimensionPolicy {
            allow_list: parent_allow,
            deny_list: parent_deny,
        });
    };

    let allow_list = if let Some(requested) = &patch.allow_list {
        if requested.is_empty() {
            return Err(anyhow!("{key}.allow_list must be non-empty"));
        }
        let requested = normalize_and_prove_allow_list(
            &format!("{key}.allow_list"),
            requested,
            canonical_root,
        )?;
        for child in &requested {
            if !parent_allow.iter().any(|parent| {
                path_authority_contains(canonical_root, parent, child).unwrap_or(false)
            }) {
                return Err(anyhow!(
                    "{key}.allow_list entry '{child}' broadens beyond parent authority"
                ));
            }
        }
        requested
    } else {
        parent_allow
    };

    let deny_list = if let Some(requested) = &patch.deny_list {
        let requested =
            normalize_and_prove_deny_list(&format!("{key}.deny_list"), requested, canonical_root)?;
        if parent_deny.iter().any(|denial| !requested.contains(denial)) {
            return Err(anyhow!("{key}.deny_list removes a parent denial"));
        }
        requested
    } else {
        parent_deny
    };

    Ok(WorldFsDimensionPolicy {
        allow_list,
        deny_list,
    })
}

fn normalize_and_prove_allow_list(
    key: &str,
    values: &[String],
    canonical_root: &Path,
) -> Result<Vec<String>> {
    let mut normalized = Vec::with_capacity(values.len());
    for raw in values {
        let value =
            normalize_restricted_path(raw, false).map_err(|error| anyhow!("{key}: {error}"))?;
        prove_relative_path(canonical_root, &value)?;
        normalized.push(value);
    }
    normalized.sort();
    normalized.dedup();
    Ok(normalized)
}

fn normalize_and_prove_deny_list(
    key: &str,
    values: &[String],
    canonical_root: &Path,
) -> Result<Vec<String>> {
    let mut normalized = Vec::with_capacity(values.len());
    for raw in values {
        let value =
            normalize_restricted_path(raw, true).map_err(|error| anyhow!("{key}: {error}"))?;
        let static_prefix = value
            .split('/')
            .take_while(|segment| !segment.contains('*'))
            .collect::<Vec<_>>()
            .join("/");
        prove_relative_path(
            canonical_root,
            if static_prefix.is_empty() {
                "."
            } else {
                &static_prefix
            },
        )?;
        normalized.push(value);
    }
    normalized.sort();
    normalized.dedup();
    Ok(normalized)
}

fn normalize_restricted_path(raw: &str, deny: bool) -> Result<String, String> {
    if raw.is_empty() || raw.trim() != raw {
        return Err(
            "path must be nonempty and must not contain surrounding whitespace".to_string(),
        );
    }
    if raw.contains('\0') {
        return Err("path must not contain NUL".to_string());
    }
    if raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.as_bytes().get(1) == Some(&b':')
        || Path::new(raw).is_absolute()
    {
        return Err("absolute paths, including Windows absolute paths, are invalid".to_string());
    }
    if raw.contains('\\') {
        return Err("backslash path separators are unsupported".to_string());
    }

    let mut segments = Vec::new();
    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err("path traversal is invalid".to_string());
        }
        if segment.contains(['?', '[', ']']) || (!deny && segment.contains('*')) {
            return Err("unsupported glob syntax".to_string());
        }
        segments.push(segment);
    }
    let normalized = if segments.is_empty() {
        ".".to_string()
    } else {
        segments.join("/")
    };
    if deny {
        validate_deny_wildcards(&normalized)?;
    }
    Ok(normalized)
}

#[derive(Debug)]
struct ProvenRelativePath {
    normalized: String,
    resolved: PathBuf,
    exists: bool,
    is_file: bool,
}

fn prove_relative_path(canonical_root: &Path, normalized: &str) -> Result<ProvenRelativePath> {
    let mut resolved = canonical_root.to_path_buf();
    let mut exists = true;
    let mut is_file = false;
    if normalized != "." {
        for segment in normalized.split('/') {
            let next = resolved.join(segment);
            if exists {
                match fs::symlink_metadata(&next) {
                    Ok(_) => {
                        let canonical = fs::canonicalize(&next)
                            .with_context(|| format!("resolve world_fs path {}", next.display()))?;
                        if !canonical.starts_with(canonical_root) {
                            return Err(anyhow!(
                                "world_fs path '{}' escapes the world root through a symlink",
                                normalized
                            ));
                        }
                        let metadata = fs::metadata(&canonical).with_context(|| {
                            format!("stat world_fs path {}", canonical.display())
                        })?;
                        resolved = canonical;
                        is_file = metadata.is_file();
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        exists = false;
                        is_file = false;
                        resolved = next;
                    }
                    Err(error) => {
                        return Err(error)
                            .with_context(|| format!("inspect world_fs path {}", next.display()));
                    }
                }
            } else {
                resolved.push(segment);
            }
        }
    }
    if !resolved.starts_with(canonical_root) {
        return Err(anyhow!(
            "world_fs path '{normalized}' escapes the world root"
        ));
    }
    Ok(ProvenRelativePath {
        normalized: normalized.to_string(),
        resolved,
        exists,
        is_file,
    })
}

fn path_authority_contains(canonical_root: &Path, parent: &str, child: &str) -> Result<bool> {
    let parent = prove_relative_path(canonical_root, parent)?;
    let child = prove_relative_path(canonical_root, child)?;
    if parent.normalized == "." {
        return Ok(true);
    }
    if parent.exists && parent.is_file {
        return Ok(child.exists
            && child.is_file
            && child.resolved == parent.resolved
            && child.normalized == parent.normalized);
    }
    if parent.exists {
        return Ok(child.resolved.starts_with(&parent.resolved));
    }
    let parent_components = parent.normalized.split('/').collect::<Vec<_>>();
    let child_components = child.normalized.split('/').collect::<Vec<_>>();
    Ok(child_components.starts_with(&parent_components))
}

fn deny_enforcement_rank(value: Option<WorldFsDenyEnforcement>) -> u8 {
    match value {
        Some(WorldFsDenyEnforcement::Strict) => 3,
        Some(WorldFsDenyEnforcement::PreferStrict) => 2,
        Some(WorldFsDenyEnforcement::Weak) => 1,
        None => 0,
    }
}

fn canonicalize_policy_world_fs_lists(policy: &mut Policy) {
    for dimension in [
        policy.world_fs_read.as_mut(),
        policy.world_fs_discover.as_mut(),
        policy.world_fs_write.as_mut(),
    ]
    .into_iter()
    .flatten()
    {
        dimension.allow_list.sort();
        dimension.allow_list.dedup();
        dimension.deny_list.sort();
        dimension.deny_list.dedup();
    }
    policy.fs_read = policy
        .world_fs_read
        .as_ref()
        .map(|dimension| dimension.allow_list.clone())
        .unwrap_or_default();
    policy.fs_write = policy
        .world_fs_write
        .as_ref()
        .map(|dimension| dimension.allow_list.clone())
        .unwrap_or_default();
}

fn validate_and_finalize_effective_policy(policy: &mut Policy) -> Result<()> {
    // Derive legacy V2 fields from V3 intent keys.
    policy.world_fs_isolation = if policy.world_fs_host_visible {
        WorldFsIsolation::Workspace
    } else {
        WorldFsIsolation::Full
    };
    policy.world_fs_mode = if policy.world_fs_write_enabled {
        WorldFsMode::Writable
    } else {
        WorldFsMode::ReadOnly
    };

    // Appendix A (V3) validation invariants.
    if !policy.world_fs_write_enabled && !policy.world_fs_fail_closed_routing {
        return Err(anyhow!(
            "world_fs.write.enabled=false requires world_fs.fail_closed.routing=true"
        ));
    }

    if policy.world_fs_host_visible {
        if policy.world_fs_read.is_some() {
            return Err(anyhow!(
                "world_fs.read must be omitted when world_fs.host_visible=true"
            ));
        }
        if policy.world_fs_discover.is_some() {
            return Err(anyhow!(
                "world_fs.discover must be omitted when world_fs.host_visible=true"
            ));
        }
        if policy.world_fs_write.is_some() {
            return Err(anyhow!(
                "world_fs.write.allow_list and world_fs.write.deny_list must be omitted when world_fs.host_visible=true"
            ));
        }
    } else {
        // Full isolation defaults.
        if policy.world_fs_read.is_none() {
            policy.world_fs_read = Some(WorldFsDimensionPolicy {
                allow_list: vec![".".to_string()],
                deny_list: Vec::new(),
            });
        } else if let Some(read) = policy.world_fs_read.as_mut() {
            if read.allow_list.is_empty() {
                read.allow_list = vec![".".to_string()];
            }
        }

        if policy.world_fs_write_enabled {
            if policy.world_fs_write.is_none() {
                policy.world_fs_write = Some(WorldFsDimensionPolicy {
                    allow_list: vec![".".to_string()],
                    deny_list: Vec::new(),
                });
            } else if let Some(write) = policy.world_fs_write.as_mut() {
                if write.allow_list.is_empty() {
                    write.allow_list = vec![".".to_string()];
                }
            }
        } else {
            // Match V2 behavior for read-only mode: omit write dimension.
            policy.world_fs_write = None;
        }

        // If discover is omitted in full isolation, default to read (same allow/deny).
        if policy.world_fs_discover.is_none() {
            let Some(read) = policy.world_fs_read.as_ref() else {
                return Err(anyhow!(
                    "world_fs.read was unexpectedly missing after defaulting"
                ));
            };
            policy.world_fs_discover = Some(read.clone());
        }

        if let Some(dimension) = policy.world_fs_read.as_mut() {
            normalize_and_validate_dimension("world_fs.read", dimension)?;
        }
        if let Some(dimension) = policy.world_fs_discover.as_mut() {
            normalize_and_validate_dimension("world_fs.discover", dimension)?;
        }
        if policy.world_fs_write_enabled {
            if let Some(dimension) = policy.world_fs_write.as_mut() {
                normalize_and_validate_dimension("world_fs.write", dimension)?;
            }
        }
    }

    let any_deny = policy
        .world_fs_read
        .as_ref()
        .is_some_and(|d| !d.deny_list.is_empty())
        || policy
            .world_fs_discover
            .as_ref()
            .is_some_and(|d| !d.deny_list.is_empty())
        || (policy.world_fs_write_enabled
            && policy
                .world_fs_write
                .as_ref()
                .is_some_and(|d| !d.deny_list.is_empty()));

    if any_deny {
        let deny_enforcement = policy.world_fs_deny_enforcement.ok_or_else(|| {
            anyhow!("world_fs.deny_enforcement must be present when any deny_list is non-empty")
        })?;
        policy.world_fs_enforcement = Some(match deny_enforcement {
            WorldFsDenyEnforcement::Strict => WorldFsEnforcement::Strict,
            WorldFsDenyEnforcement::PreferStrict | WorldFsDenyEnforcement::Weak => {
                WorldFsEnforcement::BestEffort
            }
        });
    } else {
        policy.world_fs_enforcement = None;
    }

    // Preserve existing routing behavior for now: derived "requires world" stays true for full
    // isolation, read-only, deny_list usage, or explicit routing fail-closed.
    policy.world_fs_require_world = policy.world_fs_fail_closed_routing
        || !policy.world_fs_host_visible
        || !policy.world_fs_write_enabled
        || any_deny;

    // Compatibility: callers currently consume fs_read/fs_write as the effective read/write allow
    // lists. Under V2, those are sourced from read/write.allow_list.
    if let Some(dimension) = policy.world_fs_read.as_ref() {
        policy.fs_read = dimension.allow_list.clone();
    }
    if let Some(dimension) = policy.world_fs_write.as_ref() {
        policy.fs_write = dimension.allow_list.clone();
    }

    validate_backend_id_list(&policy.llm_allowed_backends, "llm.allowed_backends")?;
    validate_snake_case_id_list(&policy.llm_constraints_routers, "llm.constraints.routers")?;
    validate_snake_case_id_list(
        &policy.llm_constraints_providers,
        "llm.constraints.providers",
    )?;
    validate_dotted_id_list(
        &policy.llm_constraints_protocols,
        "llm.constraints.protocols",
    )?;
    validate_snake_case_id_list(
        &policy.llm_constraints_auth_authorities,
        "llm.constraints.auth_authorities",
    )?;
    validate_backend_id_list(&policy.agents_allowed_backends, "agents.allowed_backends")?;
    validate_backend_id_list(
        &policy.agents_host_credentials_read_allowed_backends,
        "agents.host_credentials.read.allowed_backends",
    )?;
    validate_backend_id_list(
        &policy.agents_world_dispatch_allowed_backends,
        "agents.world_dispatch.allowed_backends",
    )?;
    validate_world_dispatch_action_list(
        &policy.agents_world_dispatch_allowed_actions,
        "agents.world_dispatch.allowed_actions",
    )?;
    validate_world_dispatch_mode_list(
        &policy.agents_world_dispatch_allowed_modes,
        "agents.world_dispatch.allowed_modes",
    )?;

    Ok(())
}

fn validate_backend_id_list(values: &[String], key: &str) -> Result<()> {
    for value in values {
        validate_backend_id(value).map_err(|_| {
            anyhow!(
                "invalid {} entry '{}'; expected <kind>:<name> with kind [a-z0-9_]+ and name [a-z0-9_-]+",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_snake_case_id_list(values: &[String], key: &str) -> Result<()> {
    for value in values {
        validate_snake_case_id(value).map_err(|_| {
            anyhow!(
                "invalid {} entry '{}'; expected lowercase snake_case id",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_dotted_id_list(values: &[String], key: &str) -> Result<()> {
    for value in values {
        validate_dotted_id(value).map_err(|_| {
            anyhow!(
                "invalid {} entry '{}'; expected lowercase dotted id",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_world_dispatch_action_list(values: &[String], key: &str) -> Result<()> {
    for value in values {
        validate_world_dispatch_action_id(value).map_err(|_| {
            anyhow!(
                "invalid {} entry '{}'; expected one of run_world_task, spawn_world_worker, fork_world_worker, continue_world_worker, inspect_world_worker, cancel_world_work, stop_world_worker",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn validate_world_dispatch_mode_list(values: &[String], key: &str) -> Result<()> {
    for value in values {
        validate_world_dispatch_mode_id(value).map_err(|_| {
            anyhow!(
                "invalid {} entry '{}'; expected one of ephemeral, retained",
                key,
                value.trim()
            )
        })?;
    }
    Ok(())
}

fn normalize_and_validate_dimension(
    prefix: &str,
    dimension: &mut WorldFsDimensionPolicy,
) -> Result<()> {
    if dimension.allow_list.is_empty() {
        return Err(anyhow!("{prefix}.allow_list must be non-empty"));
    }

    let mut allow_out = Vec::with_capacity(dimension.allow_list.len());
    for raw in &dimension.allow_list {
        let normalized =
            normalize_project_pattern(raw).map_err(|e| anyhow!("{prefix}.allow_list: {e}"))?;
        if normalized.contains(['*', '?', '[', ']']) {
            return Err(anyhow!(
                "{prefix}.allow_list contains glob metacharacters; wildcards are not supported in allow_list"
            ));
        }
        allow_out.push(normalized);
    }
    dimension.allow_list = allow_out;

    let mut deny_out = Vec::with_capacity(dimension.deny_list.len());
    for raw in &dimension.deny_list {
        let normalized =
            normalize_project_pattern(raw).map_err(|e| anyhow!("{prefix}.deny_list: {e}"))?;
        if normalized.contains(['?', '[', ']']) {
            return Err(anyhow!(
                "{prefix}.deny_list contains unsupported glob metacharacters ('?' or character classes)"
            ));
        }
        validate_deny_wildcards(&normalized).map_err(|e| anyhow!("{prefix}.deny_list: {e}"))?;
        deny_out.push(normalized);
    }
    dimension.deny_list = deny_out;
    Ok(())
}

fn validate_deny_wildcards(pattern: &str) -> Result<(), String> {
    let mut run = 0usize;
    for ch in pattern.chars() {
        if ch == '*' {
            run += 1;
            if run > 2 {
                return Err(
                    "deny_list wildcard runs must be '*' or '**' (no '***' or longer)".to_string(),
                );
            }
        } else {
            run = 0;
        }
    }
    Ok(())
}

fn normalize_project_pattern(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("pattern must not be empty".to_string());
    }

    if raw.starts_with('/') {
        return Err("absolute patterns are invalid".to_string());
    }

    // Split on '/', drop empty segments and '.' segments, and reject '..'.
    let mut segments: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        let seg = seg.trim();
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err("pattern must not contain '..' segments".to_string());
        }
        segments.push(seg);
    }

    let normalized = if segments.is_empty() {
        ".".to_string()
    } else {
        segments.join("/")
    };
    Ok(normalized)
}

fn btree_to_hashmap(map: &BTreeMap<String, String>) -> HashMap<String, String> {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn hashmap_to_btree(map: &HashMap<String, String>) -> BTreeMap<String, String> {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn validate_ordinary_dispatch_narrowing_bindings(
    bindings: &DispatchPolicyNarrowingBindingsV1,
) -> Result<()> {
    if bindings.schema_version != 1 {
        return Err(anyhow!(
            "unsupported dispatch narrowing schema_version {}",
            bindings.schema_version
        ));
    }
    for (name, value) in [
        ("request_id", bindings.request_id.as_str()),
        (
            "orchestration_session_id",
            bindings.orchestration_session_id.as_str(),
        ),
        (
            "caller_participant_id",
            bindings.caller_participant_id.as_str(),
        ),
        ("target_backend_id", bindings.target_backend_id.as_str()),
        (
            "target_world.world_id",
            bindings.target_world.world_id.as_str(),
        ),
        (
            "parent_policy_ref.ref_id",
            bindings.parent_policy_ref.ref_id.as_str(),
        ),
        (
            "parent_policy_ref.commitment",
            bindings.parent_policy_ref.commitment.as_str(),
        ),
        (
            "parent_policy_revision",
            bindings.parent_policy_revision.as_str(),
        ),
    ] {
        if value.is_empty()
            || value.trim() != value
            || value.contains('\0')
            || value.chars().any(char::is_control)
        {
            return Err(anyhow!("{name} is not a canonical identity"));
        }
    }
    if bindings.parent_policy_ref.object_kind != "policy"
        || bindings.parent_policy_ref.schema_version == 0
    {
        return Err(anyhow!(
            "parent_policy_ref is not an exact policy reference"
        ));
    }
    if !matches!(
        &bindings.applies_to,
        DispatchCapabilitySubjectV1::EphemeralTask
            | DispatchCapabilitySubjectV1::RetainedWorkerTurn { .. }
    ) {
        return Err(anyhow!("ordinary narrowing requires Task or retained turn"));
    }
    match &bindings.applies_to {
        DispatchCapabilitySubjectV1::RetainedWorkerTurn {
            retained_participant_id,
        } if retained_participant_id.is_empty()
            || retained_participant_id.trim() != retained_participant_id =>
        {
            return Err(anyhow!("retained participant identity is not canonical"));
        }
        DispatchCapabilitySubjectV1::RetainedWorkerFork {
            source_participant_id,
        } if source_participant_id.is_empty()
            || source_participant_id.trim() != source_participant_id =>
        {
            return Err(anyhow!("source participant identity is not canonical"));
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_settings_policy_explicit_layers_preserve_values_and_provenance() {
        let global = Path::new("/explicit-home/policy.yaml");
        let workspace = Path::new("/explicit-workspace/.substrate/policy.yaml");
        let (policy, explain) = resolve_effective_policy_with_explain_from_sources(
            global,
            Some(b"id: global\ncmd_allowed: [global]\nnet_allowed: [example.com]\n"),
            Some((workspace, b"id: workspace\ncmd_allowed: []\n")),
            true,
        )
        .unwrap();
        assert_eq!(policy.id, "workspace");
        assert!(policy.cmd_allowed.is_empty());
        assert_eq!(policy.net_allowed, vec!["example.com"]);
        let explain = explain.unwrap();
        assert_eq!(explain.keys.0["id"].sources[0].layer, "workspace_patch");
        assert_eq!(
            explain.keys.0["id"].sources[0].path.as_deref(),
            workspace.to_str()
        );
        assert_eq!(
            explain.keys.0["net_allowed"].sources[0].layer,
            "global_patch"
        );
    }

    #[test]
    fn workspace_settings_policy_explicit_missing_patch_inherits_defaults() {
        let global = Path::new("/explicit-home/policy.yaml");
        for bytes in [None, Some(b"id: global\n".as_slice())] {
            let (policy, explain) =
                resolve_effective_policy_with_explain_from_sources(global, bytes, None, true)
                    .unwrap();
            let mut expected = Policy::default();
            if bytes.is_some() {
                expected.id = "global".into();
            }
            validate_and_finalize_effective_policy(&mut expected).unwrap();
            assert_eq!(
                serde_json::to_value(policy).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
            let explain = explain.unwrap();
            let source = &explain.keys.0["id"].sources[0].layer;
            assert_eq!(
                source,
                if bytes.is_some() {
                    "global_patch"
                } else {
                    "default"
                }
            );
        }
    }

    #[test]
    fn workspace_settings_policy_explicit_sources_reject_parse_and_validation_errors() {
        let global = Path::new("/explicit-home/policy.yaml");
        let workspace = Path::new("/explicit-workspace/.substrate/policy.yaml");
        for invalid in [
            b"unknown: true\n".as_slice(),
            b"[broken",
            b"world_fs:\n  write:\n    enabled: false\n  fail_closed:\n    routing: false\n",
        ] {
            assert!(resolve_effective_policy_with_explain_from_sources(
                global,
                Some(invalid),
                None,
                true
            )
            .is_err());
            assert!(resolve_effective_policy_with_explain_from_sources(
                global,
                None,
                Some((workspace, invalid)),
                true
            )
            .is_err());
        }
    }

    fn restricted_parent(root: &Path) -> Policy {
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/lib.rs"), "lib").unwrap();
        fs::write(root.join("src/sibling.rs"), "sibling").unwrap();
        Policy {
            agents_world_dispatch_allow_capability_narrowing: true,
            world_fs_host_visible: false,
            world_fs_fail_closed_routing: true,
            world_fs_caged_required: false,
            world_fs_write_enabled: true,
            world_fs_deny_enforcement: Some(WorldFsDenyEnforcement::Weak),
            world_fs_read: Some(WorldFsDimensionPolicy {
                allow_list: vec!["src".to_string()],
                deny_list: vec!["src/private/**".to_string()],
            }),
            world_fs_discover: Some(WorldFsDimensionPolicy {
                allow_list: vec!["src".to_string()],
                deny_list: vec!["src/private/**".to_string()],
            }),
            world_fs_write: Some(WorldFsDimensionPolicy {
                allow_list: vec!["src".to_string()],
                deny_list: vec!["src/private/**".to_string()],
            }),
            ..Default::default()
        }
    }

    fn bindings() -> DispatchPolicyNarrowingBindingsV1 {
        DispatchPolicyNarrowingBindingsV1 {
            schema_version: 1,
            request_id: "req_e1_0001".to_string(),
            orchestration_session_id: "session_e1_0001".to_string(),
            caller_participant_id: "participant_e1_caller".to_string(),
            target_backend_id: "codex".to_string(),
            target_world: WorldBindingRefV1 {
                world_id: "world_e1_0001".to_string(),
                world_generation: 7,
            },
            applies_to: DispatchCapabilitySubjectV1::EphemeralTask,
            parent_policy_ref: PolicyReferenceBindingV1 {
                ref_id: "ao_0123456789abcdef0123456789abcdef".to_string(),
                object_kind: "policy".to_string(),
                schema_version: 1,
                commitment: "canonical-sha256:0123456789abcdef".to_string(),
            },
            parent_policy_revision: "policy-revision-e1-0001".to_string(),
        }
    }

    #[test]
    fn e1_omitted_patch_is_identity_and_gate_off_rejects_nonempty_patch() {
        let root = tempfile::tempdir().unwrap();
        let mut parent = restricted_parent(root.path());
        parent.agents_world_dispatch_allow_capability_narrowing = false;
        let request = DispatchWorldFsNarrowingRequestV1 {
            bindings: bindings(),
            world_fs: None,
            reason: Some("identity".to_string()),
        };
        let resolved = EffectivePolicyResolver::resolve_dispatch_world_fs_narrowing(
            &parent,
            &request,
            &AuthenticatedDispatchPolicyNarrowingContextV1 {
                bindings: bindings(),
            },
            root.path(),
        )
        .unwrap();
        assert_eq!(
            resolved.policy.world_fs_read.as_ref().unwrap().allow_list,
            parent.world_fs_read.as_ref().unwrap().allow_list
        );

        let mut request = request;
        request.world_fs = Some(RestrictedWorldFsPatchV1 {
            host_visible: Some(false),
            ..Default::default()
        });
        assert!(
            EffectivePolicyResolver::resolve_dispatch_world_fs_narrowing(
                &parent,
                &request,
                &AuthenticatedDispatchPolicyNarrowingContextV1 {
                    bindings: bindings(),
                },
                root.path(),
            )
            .is_err()
        );
    }

    #[test]
    fn e1_authentication_binds_every_identity_parent_revision_world_and_subject() {
        let root = tempfile::tempdir().unwrap();
        let parent = restricted_parent(root.path());
        let request = DispatchWorldFsNarrowingRequestV1 {
            bindings: bindings(),
            world_fs: Some(RestrictedWorldFsPatchV1 {
                read: Some(RestrictedWorldFsDimensionPatchV1 {
                    allow_list: Some(vec!["src/lib.rs".to_string()]),
                    deny_list: None,
                }),
                ..Default::default()
            }),
            reason: Some("child file".to_string()),
        };
        for mutate in 0..8 {
            let mut authenticated = bindings();
            match mutate {
                0 => authenticated.request_id.push('x'),
                1 => authenticated.orchestration_session_id.push('x'),
                2 => authenticated.caller_participant_id.push('x'),
                3 => authenticated.target_backend_id.push('x'),
                4 => authenticated.target_world.world_id.push('x'),
                5 => authenticated.target_world.world_generation += 1,
                6 => authenticated.parent_policy_revision.push('x'),
                _ => authenticated.applies_to = DispatchCapabilitySubjectV1::RetainedWorkerSpawn,
            }
            assert!(
                EffectivePolicyResolver::resolve_dispatch_world_fs_narrowing(
                    &parent,
                    &request,
                    &AuthenticatedDispatchPolicyNarrowingContextV1 {
                        bindings: authenticated,
                    },
                    root.path(),
                )
                .is_err()
            );
        }
    }

    #[test]
    fn e1_gate_table_allows_only_monotonic_boolean_rank_and_list_composition() {
        let root = tempfile::tempdir().unwrap();
        let parent = restricted_parent(root.path());
        let narrowed = resolve_restricted_world_fs_narrowing(
            &parent,
            &RestrictedWorldFsPatchV1 {
                host_visible: Some(false),
                fail_closed_routing: Some(true),
                deny_enforcement: Some(WorldFsDenyEnforcement::Strict),
                caged_required: Some(true),
                discover: Some(RestrictedWorldFsDimensionPatchV1 {
                    allow_list: Some(vec!["src/lib.rs".to_string()]),
                    deny_list: Some(vec![
                        "src/private/**".to_string(),
                        "src/generated/**".to_string(),
                    ]),
                }),
                read: Some(RestrictedWorldFsDimensionPatchV1 {
                    allow_list: Some(vec!["src/lib.rs".to_string()]),
                    deny_list: Some(vec!["src/private/**".to_string()]),
                }),
                write: Some(RestrictedWorldFsWritePatchV1 {
                    enabled: Some(false),
                    allow_list: None,
                    deny_list: None,
                }),
            },
            root.path(),
        )
        .unwrap();
        assert!(narrowed.world_fs_caged_required);
        assert!(!narrowed.world_fs_write_enabled);
        assert_eq!(
            narrowed.world_fs_read.unwrap().allow_list,
            vec!["src/lib.rs"]
        );

        let broadenings = [
            RestrictedWorldFsPatchV1 {
                fail_closed_routing: Some(false),
                ..Default::default()
            },
            RestrictedWorldFsPatchV1 {
                read: Some(RestrictedWorldFsDimensionPatchV1 {
                    allow_list: Some(vec!["outside".to_string()]),
                    deny_list: None,
                }),
                ..Default::default()
            },
            RestrictedWorldFsPatchV1 {
                read: Some(RestrictedWorldFsDimensionPatchV1 {
                    allow_list: None,
                    deny_list: Some(Vec::new()),
                }),
                ..Default::default()
            },
        ];
        for patch in broadenings {
            assert!(resolve_restricted_world_fs_narrowing(&parent, &patch, root.path()).is_err());
        }

        let mut strict_parent = parent.clone();
        strict_parent.world_fs_deny_enforcement = Some(WorldFsDenyEnforcement::Strict);
        assert!(resolve_restricted_world_fs_narrowing(
            &strict_parent,
            &RestrictedWorldFsPatchV1 {
                deny_enforcement: Some(WorldFsDenyEnforcement::Weak),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        let mut caged_parent = parent.clone();
        caged_parent.world_fs_caged_required = true;
        assert!(resolve_restricted_world_fs_narrowing(
            &caged_parent,
            &RestrictedWorldFsPatchV1 {
                caged_required: Some(false),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        let mut read_only_parent = parent.clone();
        read_only_parent.world_fs_write_enabled = false;
        read_only_parent.world_fs_write = None;
        assert!(resolve_restricted_world_fs_narrowing(
            &read_only_parent,
            &RestrictedWorldFsPatchV1 {
                write: Some(RestrictedWorldFsWritePatchV1 {
                    enabled: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        assert!(resolve_restricted_world_fs_narrowing(
            &parent,
            &RestrictedWorldFsPatchV1 {
                host_visible: Some(true),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        for (parent_rank, requested_rank, allowed) in [
            (
                WorldFsDenyEnforcement::Weak,
                WorldFsDenyEnforcement::Weak,
                true,
            ),
            (
                WorldFsDenyEnforcement::Weak,
                WorldFsDenyEnforcement::PreferStrict,
                true,
            ),
            (
                WorldFsDenyEnforcement::PreferStrict,
                WorldFsDenyEnforcement::Strict,
                true,
            ),
            (
                WorldFsDenyEnforcement::Strict,
                WorldFsDenyEnforcement::PreferStrict,
                false,
            ),
            (
                WorldFsDenyEnforcement::PreferStrict,
                WorldFsDenyEnforcement::Weak,
                false,
            ),
        ] {
            let mut ranked_parent = parent.clone();
            ranked_parent.world_fs_deny_enforcement = Some(parent_rank);
            assert_eq!(
                resolve_restricted_world_fs_narrowing(
                    &ranked_parent,
                    &RestrictedWorldFsPatchV1 {
                        deny_enforcement: Some(requested_rank),
                        ..Default::default()
                    },
                    root.path(),
                )
                .is_ok(),
                allowed,
                "unexpected rank row {parent_rank:?} -> {requested_rank:?}"
            );
        }
    }

    #[test]
    fn e1_host_visible_relationships_fail_closed_unless_full_isolation_is_bound() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/lib.rs"), "lib").unwrap();
        let host_visible_parent = Policy {
            agents_world_dispatch_allow_capability_narrowing: true,
            ..Default::default()
        };
        let path_patch = RestrictedWorldFsPatchV1 {
            read: Some(RestrictedWorldFsDimensionPatchV1 {
                allow_list: Some(vec!["src/lib.rs".to_string()]),
                deny_list: None,
            }),
            ..Default::default()
        };
        assert!(resolve_restricted_world_fs_narrowing(
            &host_visible_parent,
            &path_patch,
            root.path(),
        )
        .is_err());

        let isolated_patch = RestrictedWorldFsPatchV1 {
            host_visible: Some(false),
            ..path_patch
        };
        assert!(resolve_restricted_world_fs_narrowing(
            &host_visible_parent,
            &isolated_patch,
            root.path(),
        )
        .is_ok());
    }

    #[test]
    fn e1_host_visible_boolean_gate_rows_are_monotonic() {
        let root = tempfile::tempdir().unwrap();
        let host_visible_parent = Policy {
            agents_world_dispatch_allow_capability_narrowing: true,
            world_fs_host_visible: true,
            world_fs_fail_closed_routing: false,
            world_fs_caged_required: false,
            world_fs_write_enabled: true,
            ..Default::default()
        };

        let narrowed = resolve_restricted_world_fs_narrowing(
            &host_visible_parent,
            &RestrictedWorldFsPatchV1 {
                host_visible: Some(true),
                fail_closed_routing: Some(true),
                caged_required: Some(true),
                write: Some(RestrictedWorldFsWritePatchV1 {
                    enabled: Some(false),
                    allow_list: None,
                    deny_list: None,
                }),
                ..Default::default()
            },
            root.path(),
        )
        .expect("valid host-visible boolean narrowing");
        assert!(narrowed.world_fs_host_visible);
        assert!(narrowed.world_fs_fail_closed_routing);
        assert!(narrowed.world_fs_caged_required);
        assert!(!narrowed.world_fs_write_enabled);

        let mut isolated_parent = host_visible_parent.clone();
        isolated_parent.world_fs_host_visible = false;
        assert!(resolve_restricted_world_fs_narrowing(
            &isolated_parent,
            &RestrictedWorldFsPatchV1 {
                host_visible: Some(true),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        let mut fail_closed_parent = host_visible_parent.clone();
        fail_closed_parent.world_fs_fail_closed_routing = true;
        assert!(resolve_restricted_world_fs_narrowing(
            &fail_closed_parent,
            &RestrictedWorldFsPatchV1 {
                fail_closed_routing: Some(false),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        let mut caged_parent = host_visible_parent.clone();
        caged_parent.world_fs_caged_required = true;
        assert!(resolve_restricted_world_fs_narrowing(
            &caged_parent,
            &RestrictedWorldFsPatchV1 {
                caged_required: Some(false),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());

        let mut read_only_parent = host_visible_parent;
        read_only_parent.world_fs_write_enabled = false;
        assert!(resolve_restricted_world_fs_narrowing(
            &read_only_parent,
            &RestrictedWorldFsPatchV1 {
                write: Some(RestrictedWorldFsWritePatchV1 {
                    enabled: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            },
            root.path(),
        )
        .is_err());
    }

    #[test]
    fn e1_containment_accepts_directory_child_and_limits_file_authority_exactly() {
        let root = tempfile::tempdir().unwrap();
        let parent = restricted_parent(root.path());
        let child = RestrictedWorldFsPatchV1 {
            read: Some(RestrictedWorldFsDimensionPatchV1 {
                allow_list: Some(vec!["src/lib.rs".to_string()]),
                deny_list: None,
            }),
            ..Default::default()
        };
        assert!(resolve_restricted_world_fs_narrowing(&parent, &child, root.path()).is_ok());

        let mut file_parent = parent.clone();
        file_parent.world_fs_read.as_mut().unwrap().allow_list = vec!["src/lib.rs".to_string()];
        assert!(resolve_restricted_world_fs_narrowing(&file_parent, &child, root.path()).is_ok());
        let sibling = RestrictedWorldFsPatchV1 {
            read: Some(RestrictedWorldFsDimensionPatchV1 {
                allow_list: Some(vec!["src/sibling.rs".to_string()]),
                deny_list: None,
            }),
            ..Default::default()
        };
        assert!(
            resolve_restricted_world_fs_narrowing(&file_parent, &sibling, root.path()).is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn e1_paths_fail_closed_and_nonexistent_lexical_child_is_provable() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let parent = restricted_parent(root.path());
        symlink(outside.path(), root.path().join("src/escape")).unwrap();

        for path in [
            "/etc/passwd",
            "C:/Windows/System32",
            "\\\\server\\share",
            "src/../outside",
            "src/a\0b",
            "src/[abc]",
            "src/escape/secret",
        ] {
            let patch = RestrictedWorldFsPatchV1 {
                read: Some(RestrictedWorldFsDimensionPatchV1 {
                    allow_list: Some(vec![path.to_string()]),
                    deny_list: None,
                }),
                ..Default::default()
            };
            assert!(
                resolve_restricted_world_fs_narrowing(&parent, &patch, root.path()).is_err(),
                "accepted {path:?}"
            );
        }

        let lexical = RestrictedWorldFsPatchV1 {
            read: Some(RestrictedWorldFsDimensionPatchV1 {
                allow_list: Some(vec!["src/future/generated.rs".to_string()]),
                deny_list: None,
            }),
            ..Default::default()
        };
        assert!(resolve_restricted_world_fs_narrowing(&parent, &lexical, root.path()).is_ok());
    }

    #[test]
    fn e1_parent_is_not_mutated_and_result_is_deterministic() {
        let root = tempfile::tempdir().unwrap();
        let parent = restricted_parent(root.path());
        let original_allow = parent.world_fs_read.as_ref().unwrap().allow_list.clone();
        let patch = RestrictedWorldFsPatchV1 {
            read: Some(RestrictedWorldFsDimensionPatchV1 {
                allow_list: Some(vec!["src/lib.rs".to_string(), "src/lib.rs".to_string()]),
                deny_list: Some(vec!["src/private/**".to_string()]),
            }),
            ..Default::default()
        };
        let first = resolve_restricted_world_fs_narrowing(&parent, &patch, root.path()).unwrap();
        let second = resolve_restricted_world_fs_narrowing(&parent, &patch, root.path()).unwrap();
        assert_eq!(
            first.world_fs_read.as_ref().unwrap().allow_list,
            second.world_fs_read.as_ref().unwrap().allow_list
        );
        assert_eq!(
            first.world_fs_read.as_ref().unwrap().allow_list,
            vec!["src/lib.rs"]
        );
        assert_eq!(
            parent.world_fs_read.as_ref().unwrap().allow_list,
            original_allow
        );
    }

    #[test]
    fn packet_one_router_auto_attach_gates_apply_to_effective_policy() {
        let patch = parse_policy_patch_yaml(
            Path::new("policy.yaml"),
            r#"
agents:
  world_dispatch:
    fork:
      requests_allowed: true
    obligations:
      approval_allowed: true
      follow_up_allowed: false
      blocked_allowed: true
workflow:
  router:
    enabled: true
"#,
        )
        .expect("packet-one router auto-attach gates should parse");

        let mut effective = Policy::default();
        apply_policy_patch_over(&mut effective, &patch);

        assert!(effective.workflow_router_enabled);
        assert!(effective.agents_world_dispatch_fork_requests_allowed);
        assert!(effective.agents_world_dispatch_obligations_approval_allowed);
        assert!(!effective.agents_world_dispatch_obligations_follow_up_allowed);
        assert!(effective.agents_world_dispatch_obligations_blocked_allowed);
    }

    #[test]
    fn test_ordinary_zero_narrowing_never_opens_default_broker_admission() {
        let root = tempfile::tempdir().unwrap();
        let mut parent = restricted_parent(root.path());
        let mut scope = bindings();
        scope.target_world.world_generation = 0;
        let request = DispatchWorldFsNarrowingRequestV1 {
            bindings: scope.clone(),
            world_fs: Some(RestrictedWorldFsPatchV1 {
                host_visible: Some(false),
                ..Default::default()
            }),
            reason: None,
        };
        let authenticated = AuthenticatedDispatchPolicyNarrowingContextV1 { bindings: scope };
        assert!(
            EffectivePolicyResolver::resolve_dispatch_world_fs_narrowing(
                &parent,
                &request,
                &authenticated,
                root.path()
            )
            .is_err()
        );
        let resolved = EffectivePolicyResolver::resolve_ordinary_dispatch_world_fs_narrowing(
            &parent,
            &request,
            &authenticated,
            root.path(),
        )
        .unwrap();
        assert_eq!(resolved.bindings.target_world.world_generation, 0);
        let mut forged = authenticated.clone();
        forged.bindings.caller_participant_id = "forged".into();
        assert!(
            EffectivePolicyResolver::resolve_ordinary_dispatch_world_fs_narrowing(
                &parent,
                &request,
                &forged,
                root.path()
            )
            .is_err()
        );
        parent.agents_world_dispatch_allow_capability_narrowing = false;
        assert!(
            EffectivePolicyResolver::resolve_ordinary_dispatch_world_fs_narrowing(
                &parent,
                &request,
                &authenticated,
                root.path()
            )
            .is_err()
        );
    }
}

fn resolve_policy_replacement_v1<T>(
    default: T,
    global: Option<T>,
    workspace: Option<T>,
    enabled: bool,
) -> (T, u8) {
    if enabled {
        if let Some(value) = workspace {
            return (value, 2);
        }
    }
    if let Some(value) = global {
        return (value, 1);
    }
    (default, 0)
}

/// Source-bound decisions and provenance for the two native Workspace operations.
/// Kept outside `Policy` so existing execution snapshots and serialization stay unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceAuthorityEffectiveV1 {
    pub decisions: crate::policy::WorkspaceAuthorityPolicyV1,
    pub read_source: Option<PathBuf>,
    pub publish_source: Option<PathBuf>,
    pub initialize_source: Option<PathBuf>,
    pub load_source: Option<PathBuf>,
}

/// Resolve only supplied bytes; no profile is opened or permission activated.
///
/// ```
/// let value = substrate_broker::resolve_workspace_authority_from_sources_v1(
///     std::path::Path::new("/private/policy.yaml"), None, None).unwrap();
/// assert_eq!(value.decisions.current_actor_read, None);
/// assert_eq!(value.decisions.association_publish, None);
/// ```
pub fn resolve_workspace_authority_from_sources_v1(
    global_path: &Path,
    global_bytes: Option<&[u8]>,
    workspace_source: Option<(&Path, &[u8])>,
) -> Result<WorkspaceAuthorityEffectiveV1> {
    // Same strict full-source validation and precedence as ordinary policy resolution.
    resolve_effective_policy_with_explain_from_sources(
        global_path,
        global_bytes,
        workspace_source,
        false,
    )?;
    let parse = |path: &Path, bytes: &[u8]| -> Result<PolicyPatch> {
        parse_policy_patch_yaml(path, std::str::from_utf8(bytes)?)
    };
    let global = global_bytes
        .map(|bytes| parse(global_path, bytes))
        .transpose()?
        .unwrap_or_default();
    let workspace = workspace_source
        .map(|(path, bytes)| parse(path, bytes))
        .transpose()?;
    let (workspace_load, load_source) = resolve_policy_replacement_v1(
        None,
        global.workspace_authority.workspace_load.map(Some),
        workspace
            .as_ref()
            .and_then(|p| p.workspace_authority.workspace_load)
            .map(Some),
        workspace.is_some(),
    );
    let (read, read_source) = resolve_policy_replacement_v1(
        None,
        global.workspace_authority.current_actor_read.map(Some),
        workspace
            .as_ref()
            .and_then(|p| p.workspace_authority.current_actor_read)
            .map(Some),
        workspace.is_some(),
    );
    let (publish, publish_source) = resolve_policy_replacement_v1(
        None,
        global.workspace_authority.association_publish.map(Some),
        workspace
            .as_ref()
            .and_then(|p| p.workspace_authority.association_publish)
            .map(Some),
        workspace.is_some(),
    );
    let (initialize, initialize_source) = resolve_policy_replacement_v1(
        None,
        global.workspace_authority.initialize.map(Some),
        workspace
            .as_ref()
            .and_then(|p| p.workspace_authority.initialize)
            .map(Some),
        workspace.is_some(),
    );
    let source = |value| match value {
        1 => Some(global_path.to_path_buf()),
        2 => workspace_source.map(|(path, _)| path.to_path_buf()),
        _ => None,
    };
    Ok(WorkspaceAuthorityEffectiveV1 {
        decisions: crate::policy::WorkspaceAuthorityPolicyV1 {
            workspace_load,
            current_actor_read: read,
            association_publish: publish,
            initialize,
        },
        load_source: source(load_source),
        read_source: source(read_source),
        publish_source: source(publish_source),
        initialize_source: source(initialize_source),
    })
}

#[cfg(test)]
mod workspace_authority_operation_tests {
    use super::*;
    use crate::policy::WorkspaceAuthorityDecisionV1::{Allow, Deny};
    #[test]
    fn test_workspace_authority_defaults_precedence_removal_and_execution_bytes() {
        let global = Path::new("/private/home/policy.yaml");
        let workspace = Path::new("/private/work/.substrate/policy.yaml");
        let base = resolve_effective_policy_with_explain_from_sources(global, None, None, false)
            .unwrap()
            .0;
        let baseline = serde_json::to_vec(&base).unwrap();
        for operation in [
            "current_actor_read",
            "workspace_load",
            "association_publish",
            "initialize",
        ] {
            let allow = format!("workspace_authority:\n  {operation}: allow\n");
            let deny = format!("workspace_authority:\n  {operation}: deny\n");
            let decisions = |g: Option<&[u8]>, w: Option<&[u8]>| {
                resolve_workspace_authority_from_sources_v1(
                    global,
                    g,
                    w.map(|bytes| (workspace, bytes)),
                )
                .unwrap()
            };
            let select = |p: WorkspaceAuthorityEffectiveV1| match operation {
                "current_actor_read" => p.decisions.current_actor_read,
                "workspace_load" => p.decisions.workspace_load,
                "initialize" => p.decisions.initialize,
                _ => p.decisions.association_publish,
            };
            assert_eq!(select(decisions(None, None)), None);
            assert_eq!(select(decisions(Some(allow.as_bytes()), None)), Some(Allow));
            assert_eq!(
                select(decisions(Some(allow.as_bytes()), Some(deny.as_bytes()))),
                Some(Deny)
            );
            assert_eq!(
                select(decisions(Some(deny.as_bytes()), Some(allow.as_bytes()))),
                Some(Allow)
            );
            assert_eq!(
                select(decisions(Some(allow.as_bytes()), Some(b"{}\n"))),
                Some(Allow)
            );
            assert_eq!(select(decisions(None, Some(b"{}\n"))), None);
            let parsed = resolve_effective_policy_with_explain_from_sources(
                global,
                Some(allow.as_bytes()),
                None,
                false,
            )
            .unwrap()
            .0;
            assert_eq!(
                serde_json::to_vec(&parsed).unwrap(),
                baseline,
                "independent operation changed execution bytes"
            );
        }
        assert!(resolve_workspace_authority_from_sources_v1(
            global,
            Some(b"workspace_authority: { current_actor_read: unknown }"),
            None
        )
        .is_err());
    }
}

#[cfg(test)]
mod workspace_initialize_authority_tests {
    use super::*;
    #[test]
    fn test_workspace_authority_load_and_actor_read_are_independent() {
        use crate::policy::WorkspaceAuthorityDecisionV1::Allow;
        let global = Path::new("/private/policy.yaml");
        let base = serde_json::to_vec(
            &resolve_effective_policy_with_explain_from_sources(global, None, None, false)
                .unwrap()
                .0,
        )
        .unwrap();
        for operation in ["workspace_load", "current_actor_read"] {
            let bytes = format!("workspace_authority: {{{operation}: allow}}\n");
            let current =
                resolve_workspace_authority_from_sources_v1(global, Some(bytes.as_bytes()), None)
                    .unwrap();
            assert_eq!(
                current.decisions.workspace_load,
                (operation == "workspace_load").then_some(Allow)
            );
            assert_eq!(
                current.decisions.current_actor_read,
                (operation == "current_actor_read").then_some(Allow)
            );
            assert_eq!(current.decisions.initialize, None);
            assert_eq!(current.decisions.association_publish, None);
            assert_eq!(
                serde_json::to_vec(
                    &resolve_effective_policy_with_explain_from_sources(
                        global,
                        Some(bytes.as_bytes()),
                        None,
                        false
                    )
                    .unwrap()
                    .0
                )
                .unwrap(),
                base
            );
        }
    }

    #[test]
    fn test_workspace_authority_initialize_is_independent_and_execution_schema_unchanged() {
        use crate::policy::WorkspaceAuthorityDecisionV1::{Allow, Deny};
        let path = Path::new("/private/policy.yaml");
        let bytes=b"workspace_authority: {initialize: allow, current_actor_read: deny, association_publish: deny}\n";
        let value = resolve_workspace_authority_from_sources_v1(path, Some(bytes), None).unwrap();
        assert_eq!(value.decisions.initialize, Some(Allow));
        assert_eq!(value.decisions.current_actor_read, Some(Deny));
        assert_eq!(value.decisions.association_publish, Some(Deny));
        let baseline = resolve_effective_policy_with_explain_from_sources(path, None, None, false)
            .unwrap()
            .0;
        let current =
            resolve_effective_policy_with_explain_from_sources(path, Some(bytes), None, false)
                .unwrap()
                .0;
        assert_eq!(
            serde_json::to_vec(&baseline).unwrap(),
            serde_json::to_vec(&current).unwrap()
        );
        assert_eq!(
            resolve_workspace_authority_from_sources_v1(path, None, None)
                .unwrap()
                .decisions
                .initialize,
            None
        );
    }
}

#[cfg(test)]
mod stage51_native_lane_policy_tests {
    use super::*;

    #[test]
    fn test_stage51_native_lane_grant_is_strict_and_separate_from_execution() {
        let path = Path::new("/private/policy.yaml");
        let source = format!("native_lanes:\n  - workspace_ref: ws_{}\n    workspace_incarnation: wsi_{}\n    read: allow\n    create: allow\n    update: deny\n", "a".repeat(64), "b".repeat(64));
        let parsed = parse_policy_patch_yaml(path, &source)
            .expect("explicit native Lane grants must have their own strict policy schema");
        assert_eq!(
            serde_json::to_value(parsed).unwrap()["native_lanes"][0]["read"],
            "allow"
        );
        let baseline = resolve_effective_policy_with_explain_from_sources(path, None, None, false)
            .unwrap()
            .0;
        let with_native_grant = resolve_effective_policy_with_explain_from_sources(
            path,
            Some(source.as_bytes()),
            None,
            false,
        )
        .unwrap()
        .0;
        assert_eq!(
            serde_json::to_vec(&baseline).unwrap(),
            serde_json::to_vec(&with_native_grant).unwrap()
        );
        assert!(
            parse_policy_patch_yaml(path, &source.replace("read: allow", "read: true")).is_err()
        );
        assert!(parse_policy_patch_yaml(
            path,
            &source.replace("read: allow", "read: allow\n    unknown: allow")
        )
        .is_err());
    }
}
