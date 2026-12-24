//! Broker crate entrypoint for policy evaluation, approvals, and profile detection.

mod api;
mod broker;
mod effective_policy;
mod handle;
mod mode;

mod approval;
mod policy;
mod profile;
mod watcher;

#[cfg(test)]
mod test_utils;

pub use api::{
    allowed_domains, detect_profile, evaluate, init, policy_mode, quick_check, reload_policy,
    resolve_effective_policy_with_explain,
    resolve_effective_policy_with_explain_from_global_source,
    resolve_effective_policy_with_explain_from_sources, set_global_broker, set_observe_only,
    set_policy_mode, world_fs_mode, world_fs_policy,
};
pub use approval::{ApprovalCache, ApprovalContext, ApprovalStatus};
pub use broker::Broker;
pub use effective_policy::{
    resolve_restricted_world_fs_narrowing, AuthenticatedDispatchPolicyNarrowingContextV1,
    DispatchCapabilitySubjectV1, DispatchPolicyNarrowingBindingsV1,
    DispatchWorldFsNarrowingRequestV1, EffectivePolicyResolver, EffectivePolicySources,
    PolicyExplainV1, PolicyReferenceBindingV1, ResolvedDispatchWorldFsNarrowingV1,
    RestrictedWorldFsDimensionPatchV1, RestrictedWorldFsPatchV1, RestrictedWorldFsWritePatchV1,
    WorldBindingRefV1,
};
pub use handle::BrokerHandle;
pub use mode::PolicyMode;
pub use policy::{
    validate_backend_id, validate_dotted_id, validate_snake_case_id,
    validate_world_dispatch_action_id, validate_world_dispatch_mode_id, Decision, Policy,
    Restriction, RestrictionType, WorldDispatchPolicy, WorldFsDenyEnforcement,
    WorldFsDimensionPolicy, WorldFsEnforcement, WorldFsIsolation, WorldFsPolicy,
};
pub use profile::ProfileDetector;
#[cfg(any(test, feature = "policy-watcher"))]
pub use watcher::{spawn_policy_watcher, MultiPolicyWatcher, PolicyWatcher};

#[cfg(test)]
pub(crate) use broker::matches_pattern;

#[cfg(test)]
mod tests;

pub use effective_policy::{
    resolve_workspace_authority_from_sources_v1, WorkspaceAuthorityEffectiveV1,
};
pub use policy::{NativeLaneGrantV1, NativeLaneGrantsV1};
pub use policy::{WorkspaceAuthorityDecisionV1, WorkspaceAuthorityPolicyV1};
