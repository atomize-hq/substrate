use std::fmt;
use std::path::Path;

use super::schema::{CanonicalDirectoryV1, TimestampV1};
use super::store_schema::{StateRootV1, StateRootV2, StateRootV3, VersionedStateRoot};
use super::trusted_fs::TrustedAuthorityRoot;
#[cfg(target_os = "linux")]
use crate::execution::agent_runtime::dispatch_policy_commitment::ReadOnlyAuthoritySnapshotErrorV1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BootstrapClassificationV1 {
    FreshAbsent,
    InitializationPending,
    ValidExisting,
    UnsupportedLegacyState,
    CorruptOrUnsupported,
}

#[cfg(test)]
pub(crate) fn classify(path: &Path) -> BootstrapClassificationV1 {
    platform::classify(path)
}

pub(super) fn classify_opened(root: &TrustedAuthorityRoot) -> BootstrapClassificationV1 {
    platform::classify_opened(root)
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) fn reconcile_existing_v3_fixture_for_test(
    path: &Path,
) -> Result<StateRootV3, BootstrapError> {
    let root = TrustedAuthorityRoot::open(path)
        .map_err(|_| BootstrapError("open existing V3 fixture physical root"))?;
    platform::reconcile_existing_v3_fixture_opened_for_test(&root)
}

#[cfg(target_os = "linux")]
pub(crate) use platform::{DirectHostInboxStorageAreaV1, DirectHostInboxTransactionV1};

/// Construct a bounded protocol/storage refusal without exposing storage error fields.
#[cfg(target_os = "linux")]
impl BootstrapError {
    pub(crate) fn ordinary_control_source_guard() -> Self {
        Self("ordinary cancellation source guard refused")
    }

    pub(super) fn world_controller_source_guard() -> Self {
        Self("World controller physical source publication guard failed")
    }

    pub(crate) fn direct_host_inbox(reason: &'static str) -> Self {
        Self(reason)
    }
}

/// Inspect only an already activated physical root. This route never initializes
/// a missing home/layout/lock, reconciles temps, or grants mutation authority.
#[cfg(target_os = "linux")]
pub(crate) fn with_existing_direct_host_inbox_snapshot<T>(
    path: &Path,
    operation: impl FnOnce(&mut DirectHostInboxTransactionV1<'_, '_>) -> Result<T, BootstrapError>,
) -> Result<T, BootstrapError> {
    let root = TrustedAuthorityRoot::open(path)
        .map_err(|_| BootstrapError("open existing direct-host snapshot physical root"))?;
    platform::with_existing_direct_host_inbox_snapshot_opened(&root, operation)
}

/// Existing-root committed recovery is authority-only. It never initializes a
/// home or layout, reads keys, reconciles objects, or inspects current ingress.
#[cfg(target_os = "linux")]
pub(in crate::execution::agent_runtime::host_session_authority) use platform::DirectHostResumeRecoveryReadV1;

#[cfg(target_os = "linux")]
pub(in crate::execution::agent_runtime::host_session_authority) fn with_direct_host_resume_recovery<
    T,
>(
    root: &TrustedAuthorityRoot,
    committed: impl FnOnce(&mut DirectHostResumeRecoveryReadV1<'_>) -> Result<Option<T>, BootstrapError>,
    active: impl FnOnce(&mut DirectHostInboxTransactionV1<'_, '_>) -> Result<T, BootstrapError>,
) -> Result<T, BootstrapError> {
    platform::with_direct_host_resume_recovery_opened(root, committed, active)
}

/// Serialize admitted raw ingress, canonical source publication and HSA
/// settlement on the same retained physical-root lock. A missing source is
/// never evidence that its historical prefix was complete.
#[cfg(target_os = "linux")]
pub(crate) fn with_locked_direct_host_inbox_transaction<T>(
    path: &Path,
    expected_home: Option<&CanonicalDirectoryV1>,
    operation: impl FnOnce(&mut DirectHostInboxTransactionV1<'_, '_>) -> Result<T, BootstrapError>,
) -> Result<T, BootstrapError> {
    // A bound caller already possesses an exact physical-home identity.
    // Refuse absence/replacement without creating a substitute directory.
    let root = if expected_home.is_some() {
        TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open existing bound direct-host inbox physical root"))?
    } else {
        super::trusted_fs::ensure_private_substrate_home(path, unsafe { libc::geteuid() })
            .map_err(|_| BootstrapError("open or initialize direct-host inbox physical root"))?
    };
    if expected_home.is_some_and(|expected| expected != root.identity()) {
        return Err(BootstrapError(
            "direct-host inbox bootstrap identity changed",
        ));
    }
    platform::with_locked_direct_host_inbox_transaction_opened(&root, operation)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use platform::DispatchPolicyCommitmentStorageTransactionV1;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use platform::DispatchPolicyCommitmentStorageV1;
pub(crate) use platform::RetainedWorkerAdmissionStorageV1;

#[cfg(all(test, target_os = "linux"))]
pub(crate) use platform::set_e2_rm_before_final_verify_hook;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use platform::set_ordinary_supervisor_before_publication_hook;
#[cfg(target_os = "linux")]
pub(crate) use platform::{
    DispatchPolicyCommitmentPhysicalReadV1, DispatchPolicyCommitmentPhysicalSnapshotV1,
    WorldWorkReceiptRegistryPhysicalReadV1,
};

#[cfg(target_os = "linux")]
pub(super) use platform::ReadOnlyVersionedAuthorityTransactionV1;

/// Keep semantic refusal distinct from a failure to finalize captured custody.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub(super) enum CurrentAuthoritySnapshotErrorV1 {
    Semantic(BootstrapError),
    Custody(ReadOnlyAuthoritySnapshotErrorV1),
}

#[cfg(target_os = "linux")]
impl From<ReadOnlyAuthoritySnapshotErrorV1> for CurrentAuthoritySnapshotErrorV1 {
    fn from(error: ReadOnlyAuthoritySnapshotErrorV1) -> Self {
        Self::Custody(error)
    }
}

#[cfg(target_os = "linux")]
pub(super) use platform::{with_matching_history_root, with_selected_history_root};

/// Existing reconciling current-authority admission followed by one guarded
/// typed-object scope. No snapshot or freshness permission escapes the callback.
#[cfg(target_os = "linux")]
pub(super) fn with_existing_reconciling_current_snapshot_opened<T>(
    opened: &TrustedAuthorityRoot,
    operation: impl FnOnce(
        &ReadOnlyVersionedAuthorityTransactionV1<'_>,
    ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1>,
) -> Result<T, CurrentAuthoritySnapshotErrorV1> {
    platform::with_existing_reconciling_current_snapshot_opened(opened, operation)
}

#[cfg(all(test, target_os = "linux"))]
pub(super) use platform::{
    semantic_preflight_count_for_test, set_reconciling_current_before_final_verify_hook,
};

#[cfg(all(test, target_os = "linux"))]
pub(super) use platform::{set_current_host_run_read_hook, CurrentHostRunReadPhaseV1};
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn before_world_publication_finalize_for_test(hook: impl FnOnce() + 'static) {
    set_current_host_run_read_hook(CurrentHostRunReadPhaseV1::BeforeCustodyFinalize, hook);
}
#[cfg(target_os = "linux")]
pub(super) use platform::{
    with_existing_current_host_run_snapshot_classified_opened,
    with_existing_current_host_run_snapshot_opened, with_inaugural_host_publication,
    with_locked_world_publication_snapshot, CurrentHostRunReadViewV1,
};

/// Hold the existing authority root lock while HSA authenticates typed objects.
///
/// Each read binds the caller's frozen store ID and root revision to the held
/// snapshot. Returned bytes stay internal to HSA; callers must establish which
/// reference is the current authority graph edge and where its context came from.
/// Every captured file and namespace is revalidated on success and error exits.
#[cfg(target_os = "linux")]
#[allow(
    dead_code,
    reason = "TASK10 storage component precedes the current-exact resolver"
)]
pub(super) fn with_existing_typed_object_snapshot_opened<T>(
    opened: &TrustedAuthorityRoot,
    operation: impl FnOnce(
        &ReadOnlyVersionedAuthorityTransactionV1<'_>,
    ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1>,
) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::with_existing_typed_object_snapshot_opened(opened, operation)
}

/// Original ordinary-selection inspection has its own complete-history reader.
/// The generic finite typed reader above retains its supported schema contract.
#[cfg(target_os = "linux")]
pub(super) fn with_existing_ordinary_selection_snapshot_opened<T>(
    opened: &TrustedAuthorityRoot,
    operation: impl FnOnce(
        &ReadOnlyVersionedAuthorityTransactionV1<'_>,
    ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1>,
) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::with_existing_ordinary_selection_snapshot_opened(opened, operation)
}

#[cfg(target_os = "linux")]
pub(super) fn with_existing_ordinary_retained_inspection_snapshot<T>(
    snapshot: &ReadOnlyVersionedAuthorityTransactionV1<'_>,
    operation: impl FnOnce(
        &AcceptedWorkAuthorityPhysicalSnapshotV1,
        Option<&[u8]>,
        Vec<(String, Vec<u8>)>,
        Option<&[u8]>,
    ) -> T,
) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::with_existing_ordinary_retained_inspection_snapshot(snapshot, operation)
}

#[cfg(target_os = "linux")]
pub(super) fn with_existing_ordinary_accepted_control_snapshot<T>(
    snapshot: &ReadOnlyVersionedAuthorityTransactionV1<'_>,
    operation: impl FnOnce(
        &AcceptedWorkAuthorityPhysicalSnapshotV1,
        Option<&[u8]>,
        &dyn Fn() -> Result<(), ReadOnlyAuthoritySnapshotErrorV1>,
    ) -> T,
) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::with_existing_ordinary_accepted_control_snapshot(snapshot, operation)
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AcceptedWorkAuthorityPhysicalSnapshotV1 {
    authority_root_identity: CanonicalDirectoryV1,
    authority_store_id: String,
    hsa_state_root_bytes: Vec<u8>,
    hsa_root_revision_at_read: u64,
    e2: DispatchPolicyCommitmentPhysicalReadV1,
    b1: WorldWorkReceiptRegistryPhysicalReadV1,
}

#[cfg(target_os = "linux")]
impl AcceptedWorkAuthorityPhysicalSnapshotV1 {
    pub(crate) fn authority_root_identity(&self) -> &CanonicalDirectoryV1 {
        &self.authority_root_identity
    }

    pub(crate) fn authority_store_id(&self) -> &str {
        &self.authority_store_id
    }

    pub(crate) fn hsa_state_root_bytes(&self) -> &[u8] {
        &self.hsa_state_root_bytes
    }

    pub(crate) fn hsa_root_revision_at_read(&self) -> u64 {
        self.hsa_root_revision_at_read
    }

    pub(crate) fn e2(&self) -> &DispatchPolicyCommitmentPhysicalReadV1 {
        &self.e2
    }

    pub(crate) fn b1(&self) -> &WorldWorkReceiptRegistryPhysicalReadV1 {
        &self.b1
    }
}

#[cfg(target_os = "linux")]
pub(crate) use platform::HeldAcceptedWorkAuthorityPhysicalSnapshotV1;
#[cfg(target_os = "linux")]
pub(crate) use platform::HeldRetainedAdmissionAuthorityControlSourcesV1;
#[cfg(target_os = "linux")]
pub(crate) use platform::HeldSupervisorAuthorityControlSourcesV1;
#[cfg(target_os = "linux")]
pub(crate) use platform::HeldWorldControllerCompletionPhysicalSourcesV1;
#[cfg(target_os = "linux")]
pub(crate) use platform::WorldWorkReceiptRegistryTransactionV1;

/// Retain the actual physical E2/B1 source guards from one existing HSA read.
/// This does not grant a commit or classify a controller/work population. The
/// committing owner must exact-join snapshot HSA bytes and verify the held
/// sources at its commit boundary; missing B1 remains missing source coverage.
#[cfg(target_os = "linux")]
pub(crate) fn hold_existing_accepted_work_authority_snapshot(
    authority: &super::facade::HostSessionAuthority,
) -> Result<HeldAcceptedWorkAuthorityPhysicalSnapshotV1, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::hold_existing_accepted_work_authority_snapshot_opened(authority.trusted_root())
}

#[cfg(target_os = "linux")]
pub(super) fn hold_existing_supervisor_control_sources_with<R>(
    authority: &super::facade::HostSessionAuthority,
    operation: impl FnOnce(&ReadOnlyVersionedAuthorityTransactionV1<'_>) -> R,
) -> Result<(HeldSupervisorAuthorityControlSourcesV1, R), ReadOnlyAuthoritySnapshotErrorV1> {
    platform::hold_existing_supervisor_control_sources_opened(authority.trusted_root(), operation)
}

#[cfg(target_os = "linux")]
pub(super) fn hold_existing_retained_admission_control_sources_with<R>(
    authority: &super::facade::HostSessionAuthority,
    operation: impl FnOnce(&ReadOnlyVersionedAuthorityTransactionV1<'_>) -> R,
) -> Result<(HeldRetainedAdmissionAuthorityControlSourcesV1, R), ReadOnlyAuthoritySnapshotErrorV1> {
    platform::hold_existing_retained_admission_control_sources_opened(
        authority.trusted_root(),
        operation,
    )
}

#[cfg(target_os = "linux")]
pub(super) fn with_existing_ordinary_world_observation_sources<R>(
    authority: &super::facade::HostSessionAuthority,
    operation: impl FnOnce(&AcceptedWorkAuthorityPhysicalSnapshotV1, Option<&[u8]>) -> R,
) -> Result<R, ReadOnlyAuthoritySnapshotErrorV1> {
    with_existing_ordinary_selection_snapshot_opened(authority.trusted_root(), |transaction| {
        with_existing_ordinary_retained_inspection_snapshot(
            transaction,
            |snapshot, _, _, supervisor| operation(snapshot, supervisor),
        )
    })
}

#[cfg(target_os = "linux")]
#[allow(
    dead_code,
    reason = "E2-RM is intentionally unintegrated until the separate B2.2 admission"
)]
pub(crate) fn read_existing_accepted_work_authority_snapshot(
    authority: &super::facade::HostSessionAuthority,
) -> Result<AcceptedWorkAuthorityPhysicalSnapshotV1, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::read_existing_accepted_work_authority_snapshot_opened(authority.trusted_root())
}

#[cfg(target_os = "linux")]
pub(super) fn with_config_projection_hsa_parent(
    root: &TrustedAuthorityRoot,
    operation: &mut dyn for<'fd> FnMut(
        std::os::fd::BorrowedFd<'fd>,
    )
        -> Result<(), config_projection::ConfigProjectionFailureV1>,
) -> Result<(), config_projection::ConfigProjectionFailureV1> {
    platform::with_opened_config_projection_hsa_parent(root, operation)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn dispatch_policy_commitment_storage_for_authority(
    authority: &super::facade::HostSessionAuthority,
) -> Result<DispatchPolicyCommitmentStorageV1, BootstrapError> {
    platform::dispatch_policy_commitment_storage_opened(authority.trusted_root())
}

#[cfg(target_os = "linux")]
pub(crate) fn with_effect_cap<T>(
    authority: &super::facade::HostSessionAuthority,
    turn_target: Option<(&str, &str)>,
    operation: impl FnOnce(
        &str,
        &DispatchPolicyCommitmentPhysicalSnapshotV1,
    ) -> Result<T, BootstrapError>,
) -> Result<T, BootstrapError> {
    platform::with_effect_cap(authority.trusted_root(), turn_target, operation)
}

#[cfg(target_os = "linux")]
pub(crate) fn dispatch_policy_commitment_storage_for_ordinary_publication(
    authority: &super::facade::HostSessionAuthority,
    publication: super::world_bound_controller::AuthenticatedOrdinaryWorldPublicationV1,
) -> Result<DispatchPolicyCommitmentStorageV1, BootstrapError> {
    platform::dispatch_policy_commitment_storage_opened_with_publication(
        authority.trusted_root(),
        Some(publication),
    )
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn dispatch_policy_commitment_registry_exists_for_authority(
    authority: &super::facade::HostSessionAuthority,
) -> Result<bool, BootstrapError> {
    platform::dispatch_policy_commitment_registry_exists_opened(authority.trusted_root())
}

pub(crate) fn retained_worker_admission_storage_for_authority(
    authority: &super::facade::HostSessionAuthority,
) -> Result<RetainedWorkerAdmissionStorageV1, BootstrapError> {
    platform::retained_worker_admission_storage_opened(authority.trusted_root())
}

/// Existing-only storage for an independently authorized lifecycle publisher.
/// Acquiring it neither reconciles state nor grants operation permission.
#[cfg(all(target_os = "linux", test))]
pub(crate) fn retained_worker_admission_storage_existing_for_authority(
    authority: &super::facade::HostSessionAuthority,
) -> Result<RetainedWorkerAdmissionStorageV1, BootstrapError> {
    platform::retained_worker_admission_storage_existing_opened(authority.trusted_root())
}

/// Read existing admission bytes and keys under the existing root and physical
/// namespace guards. Absence remains absence; partial publication refuses.
/// The callback receives source facts only, with no creating/writing storage.
#[cfg(target_os = "linux")]
pub(crate) fn with_existing_retained_worker_admission_read<T>(
    authority: &super::facade::HostSessionAuthority,
    operation: impl FnOnce(&VersionedStateRoot, Option<&[u8]>, Vec<(String, Vec<u8>)>) -> T,
) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
    platform::with_existing_retained_worker_admission_read_opened(
        authority.trusted_root(),
        operation,
    )
}

#[cfg(test)]
pub(crate) fn bootstrap(path: &Path) -> Result<StateRootV1, BootstrapError> {
    platform::bootstrap(path)
}

pub(super) fn bootstrap_opened(root: &TrustedAuthorityRoot) -> Result<StateRootV1, BootstrapError> {
    platform::bootstrap_opened(root)
}

pub(super) fn upgrade_greenfield_root_opened(
    root: &TrustedAuthorityRoot,
) -> Result<RootUpgradeOutcomeV1, BootstrapError> {
    platform::upgrade_greenfield_root_opened(root)
}

#[cfg(test)]
pub(super) fn encode_authority_test_root(
    opened: &TrustedAuthorityRoot,
    root: &VersionedStateRoot,
) -> Vec<u8> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        platform::encode_authority_fixture(opened, root)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = opened;
        root.to_canonical_bytes().unwrap()
    }
}

#[cfg(test)]
pub(super) fn upgrade_v2_root_to_v3_test(
    path: &Path,
    exact_current: &StateRootV2,
) -> Result<StateRootV3, BootstrapError> {
    platform::upgrade_v2_root_to_v3_test(path, exact_current)
}

pub(super) fn read_opened_root_v2(
    root: &TrustedAuthorityRoot,
) -> Result<StateRootV2, BootstrapError> {
    platform::read_opened_root_v2(root)
}

pub(super) fn read_opened_root_v2_or_v3(
    root: &TrustedAuthorityRoot,
) -> Result<VersionedStateRoot, BootstrapError> {
    platform::read_opened_root_v2_or_v3(root)
}

pub(super) fn prepare_generated_object_v2_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    object_kind: crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectKindV1,
    bytes: &[u8],
    context: Option<&ObjectVerificationContextV1>,
) -> Result<GeneratedObjectV1, BootstrapError> {
    platform::prepare_generated_object_v2_opened(
        root,
        expected_root_revision,
        object_kind,
        bytes,
        context,
    )
}

pub(super) fn prepare_generated_object_v3_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    object_kind: crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectKindV1,
    bytes: &[u8],
    context: Option<&ObjectVerificationContextV1>,
) -> Result<GeneratedObjectV1, BootstrapError> {
    platform::prepare_generated_object_v3_opened(
        root,
        expected_root_revision,
        object_kind,
        bytes,
        context,
    )
}

pub(super) fn allocate_sensitive_object_ref_v2_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    object_kind: crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectKindV1,
    bytes: &[u8],
    context: &ObjectVerificationContextV1,
) -> Result<
    crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    BootstrapError,
> {
    platform::allocate_sensitive_object_ref_v2_opened(
        root,
        expected_root_revision,
        object_kind,
        bytes,
        context,
    )
}

pub(super) fn allocate_sensitive_object_ref_v3_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    object_kind: crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectKindV1,
    bytes: &[u8],
    context: &ObjectVerificationContextV1,
) -> Result<
    crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    BootstrapError,
> {
    platform::allocate_sensitive_object_ref_v3_opened(
        root,
        expected_root_revision,
        object_kind,
        bytes,
        context,
    )
}

pub(super) fn prepare_typed_object_v2_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    bytes: &[u8],
    context: Option<&ObjectVerificationContextV1>,
) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
    platform::prepare_typed_object_v2_opened(
        root,
        expected_root_revision,
        reference,
        bytes,
        context,
    )
}

pub(super) fn prepare_typed_object_v3_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    bytes: &[u8],
    context: Option<&ObjectVerificationContextV1>,
) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
    platform::prepare_typed_object_v3_opened(
        root,
        expected_root_revision,
        reference,
        bytes,
        context,
    )
}

pub(super) fn read_typed_object_v2_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    context: Option<&ObjectVerificationContextV1>,
) -> Result<Vec<u8>, BootstrapError> {
    platform::read_typed_object_v2_opened(root, expected_root_revision, reference, context)
}

pub(super) fn read_typed_object_v2_or_v3_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    context: Option<&ObjectVerificationContextV1>,
) -> Result<Vec<u8>, BootstrapError> {
    platform::read_typed_object_v2_or_v3_opened(root, expected_root_revision, reference, context)
}

pub(super) fn commit_v2_root_exact_current_opened(
    root: &TrustedAuthorityRoot,
    exact_current: &StateRootV2,
    proposed: &StateRootV2,
    publication_guard: impl FnMut() -> Result<(), BootstrapError>,
) -> Result<StateRootV2, BootstrapError> {
    platform::commit_v2_root_exact_current_opened(root, exact_current, proposed, publication_guard)
}

pub(super) fn commit_v3_root_exact_current_opened(
    root: &TrustedAuthorityRoot,
    exact_current: &StateRootV3,
    proposed: &StateRootV3,
    publication_guard: impl FnMut() -> Result<(), BootstrapError>,
) -> Result<StateRootV3, BootstrapError> {
    platform::commit_v3_root_exact_current_opened(root, exact_current, proposed, publication_guard)
}

pub(super) fn upgrade_v2_root_to_v3_exact_current_opened(
    root: &TrustedAuthorityRoot,
    exact_current: &StateRootV2,
    publication_guard: impl FnMut() -> Result<(), BootstrapError>,
) -> Result<StateRootV3, BootstrapError> {
    platform::upgrade_v2_root_to_v3_exact_current_opened(root, exact_current, publication_guard)
}

pub(super) fn reserve_retained_worker_registration_opened(
    root: &TrustedAuthorityRoot,
    input: &RetainedWorkerReservationInputV1,
    build_worker: impl Fn(
        &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
        &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
        &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
        &crate::execution::agent_runtime::host_session_authority::schema::WorldBindingV1,
    ) -> Result<Vec<u8>, &'static str>,
) -> Result<RetainedWorkerReservationV1, BootstrapError> {
    platform::reserve_retained_worker_registration_opened(root, input, build_worker)
}

pub(super) fn publish_reserved_retained_object_opened(
    root: &TrustedAuthorityRoot,
    reserved: &RetainedWorkerReservationV1,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    bytes: &[u8],
) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
    platform::publish_reserved_retained_object_opened(root, reserved, reference, bytes)
}

pub(super) fn apply_reserved_retained_worker_registration_opened(
    root: &TrustedAuthorityRoot,
    reserved: &RetainedWorkerReservationV1,
) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
    platform::apply_reserved_retained_worker_registration_opened(root, reserved)
}

#[cfg(test)]
pub(super) fn apply_reserved_retained_worker_registration_with_crash_point_opened(
    root: &TrustedAuthorityRoot,
    reserved: &RetainedWorkerReservationV1,
    crash_point: RetainedApplicationCrashPointV1,
) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
    platform::apply_reserved_retained_worker_registration_with_crash_point_opened(
        root,
        reserved,
        crash_point,
    )
}

#[cfg(test)]
pub(super) fn reserve_retained_worker_registration_at_opened(
    root: &TrustedAuthorityRoot,
    input: &RetainedWorkerReservationInputV1,
    registered_at: crate::execution::agent_runtime::host_session_authority::schema::TimestampV1,
    crash_point: Option<RetainedReservationCrashPointV1>,
    build_worker: impl Fn(
        &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
        &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
        &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
        &crate::execution::agent_runtime::host_session_authority::schema::WorldBindingV1,
    ) -> Result<Vec<u8>, &'static str>,
) -> Result<RetainedWorkerReservationV1, BootstrapError> {
    platform::reserve_retained_worker_registration_at_opened(
        root,
        input,
        registered_at,
        crash_point,
        build_worker,
    )
}

#[cfg(test)]
pub(crate) fn rotate_commitment_key(
    path: &Path,
    expected_root_revision: u64,
) -> Result<StateRootV1, BootstrapError> {
    platform::rotate_commitment_key(path, expected_root_revision)
}

#[cfg(test)]
pub(crate) fn retire_commitment_key(
    path: &Path,
    key_id: &str,
    expected_root_revision: u64,
) -> Result<StateRootV1, BootstrapError> {
    platform::retire_commitment_key(path, key_id, expected_root_revision)
}

#[cfg(test)]
pub(crate) fn prepare_typed_object(
    path: &Path,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    bytes: &[u8],
    context: Option<&ObjectVerificationContextV1>,
) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
    platform::prepare_typed_object(path, expected_root_revision, reference, bytes, context)
}

#[cfg(test)]
pub(crate) fn reserved_object_ref_id_is_globally_absent_test(
    path: &Path,
    ref_id: &str,
) -> Result<bool, BootstrapError> {
    platform::reserved_object_ref_id_is_globally_absent_test(path, ref_id)
}

#[cfg(test)]
pub(crate) fn prepare_typed_object_v2_test(
    path: &Path,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    bytes: &[u8],
) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
    let root = TrustedAuthorityRoot::open(path)
        .map_err(|_| BootstrapError("open strict V2 object test root"))?;
    platform::prepare_typed_object_v2_opened(&root, expected_root_revision, reference, bytes, None)
}

#[cfg(test)]
pub(crate) fn retained_reservation_authority_matches_test(
    root: &StateRootV2,
    orchestration_session_id: &str,
    expected_authority_store_id: &str,
    expected_authority_revision: u64,
    expected_authority_commitment: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectCommitmentV1,
) -> Result<(), BootstrapError> {
    platform::retained_reservation_authority_matches_test(
        root,
        orchestration_session_id,
        expected_authority_store_id,
        expected_authority_revision,
        expected_authority_commitment,
    )
}

pub(super) fn prepare_typed_object_opened(
    root: &TrustedAuthorityRoot,
    expected_root_revision: u64,
    reference: &crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    bytes: &[u8],
    context: Option<&ObjectVerificationContextV1>,
) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
    platform::prepare_typed_object_opened(root, expected_root_revision, reference, bytes, context)
}

#[cfg(test)]
pub(crate) fn read_root(path: &Path) -> Result<StateRootV1, BootstrapError> {
    platform::read_root(path)
}

pub(super) fn read_opened_root(root: &TrustedAuthorityRoot) -> Result<StateRootV1, BootstrapError> {
    platform::read_opened_root(root)
}

#[cfg(test)]
pub(crate) fn compare_and_swap_root(
    path: &Path,
    expected: &ExpectedRevisionsV1,
    proposed: &StateRootV1,
) -> Result<TransactionCommitOutcomeV1, BootstrapError> {
    platform::compare_and_swap_root(path, expected, proposed)
}

pub(super) fn compare_and_swap_opened_root(
    root: &TrustedAuthorityRoot,
    expected: &ExpectedRevisionsV1,
    proposed: &StateRootV1,
) -> Result<TransactionCommitOutcomeV1, BootstrapError> {
    platform::compare_and_swap_opened_root(root, expected, proposed)
}

pub(super) fn compare_and_swap_opened_root_exact_current(
    root: &TrustedAuthorityRoot,
    exact_current: &StateRootV1,
    expected: &ExpectedRevisionsV1,
    proposed: &StateRootV1,
) -> Result<TransactionCommitOutcomeV1, BootstrapError> {
    platform::compare_and_swap_opened_root_exact_current(root, exact_current, expected, proposed)
}

pub(crate) fn legacy_writer_guard(path: &Path) -> Result<LegacyWriterGuard, BootstrapError> {
    begin_legacy_state_store_transaction(path)
}

pub(crate) fn legacy_writer_guard_for_identity(
    path: &Path,
    expected: &CanonicalDirectoryV1,
) -> Result<LegacyWriterGuard, BootstrapError> {
    platform::begin_legacy_state_store_transaction_for_identity(path, expected)
}

pub(crate) fn begin_legacy_state_store_transaction(
    path: &Path,
) -> Result<LegacyStateStoreTransactionV1, BootstrapError> {
    platform::begin_legacy_state_store_transaction(path)
}

pub(crate) fn bind_world_work_receipt_registry_storage(
    path: &Path,
    expected_root: &CanonicalDirectoryV1,
    expected_authority_store_id: &str,
) -> Result<WorldWorkReceiptRegistryStorageV1, BootstrapError> {
    WorldWorkReceiptRegistryStorageV1::bind(path, expected_root, expected_authority_store_id)
}

#[cfg(target_os = "linux")]
pub(crate) fn begin_ordinary_service_task_receiver_transaction<'source>(
    selection: &'source super::super::native_launch_context::AuthenticatedOrdinarySelectionV1,
    publication: &super::world_bound_controller::AuthenticatedOrdinaryWorldPublicationV1,
) -> Result<WorldWorkReceiptRegistryTransactionV1<'source>, BootstrapError> {
    selection
        .require_ordinary_service_home()
        .map_err(|_| BootstrapError("authenticate installed B1 Task receiver custody"))?;
    WorldWorkReceiptRegistryStorageV1::begin_service_task_receiver_transaction(
        selection.held_authority().trusted_root(),
        selection.authority_store_id(),
        publication,
    )
}

pub(crate) fn bind_world_work_execution_supervisor_storage(
    path: &Path,
    expected_root: &CanonicalDirectoryV1,
    expected_authority_store_id: &str,
) -> Result<WorldWorkExecutionSupervisorStorageV1, BootstrapError> {
    WorldWorkExecutionSupervisorStorageV1::bind(path, expected_root, expected_authority_store_id)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn legacy_transaction_admission_handoff_test(
    path: &Path,
    after_classification: impl FnOnce(),
) -> Result<(), BootstrapError> {
    platform::legacy_transaction_admission_handoff_test(path, after_classification)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn begin_legacy_transaction_for_identity_test(
    path: &Path,
    expected: &CanonicalDirectoryV1,
) -> Result<LegacyStateStoreTransactionV1, BootstrapError> {
    platform::begin_legacy_state_store_transaction_for_identity(path, expected)
}

pub(crate) use platform::{
    LegacyStateStoreTransactionV1, WorldWorkExecutionSupervisorStorageV1,
    WorldWorkReceiptRegistryStorageV1,
};
pub(crate) type LegacyWriterGuard = LegacyStateStoreTransactionV1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LegacyStateStoreCollectionV1 {
    Sessions,
    Participants,
    Handles,
    HostInbox,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LegacyStateStoreDirectoryEntryV1 {
    pub(crate) name: String,
    pub(crate) is_directory: bool,
    pub(crate) bytes: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ExpectedAuthorityRevisionV1 {
    pub(crate) orchestration_session_id: String,
    pub(crate) authority_revision: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ExpectedRevisionsV1 {
    pub(crate) root_revision: u64,
    pub(crate) authority: Option<ExpectedAuthorityRevisionV1>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TransactionCommitOutcomeV1 {
    Committed(StateRootV1),
    JoinedExact(StateRootV1),
}

#[derive(Clone)]
struct InitializationMaterialV1 {
    store_entropy: [u8; 16],
    key_entropy: [u8; 16],
    marker_nonce: [u8; 16],
    key_nonce: [u8; 16],
    root_nonce: [u8; 16],
    secret_key: [u8; 32],
    created_at: TimestampV1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InitializationCrashPointV1 {
    Marker,
    Key,
    Root,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum KeyLifecycleCrashPointV1 {
    Reconciled,
    KeyPublished,
    RootPublished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GreenfieldUpgradeCrashPointV1 {
    BeforeRootPublication,
    FinalRevalidationMismatch,
    AfterRootPublication,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum RootUpgradeOutcomeV1 {
    Upgraded(super::store_schema::StateRootV2),
    JoinedExact(super::store_schema::StateRootV2),
}

#[derive(Clone, Copy)]
enum LegacyMutationV1 {
    ReplaceSessions,
    CreateMissingSessions,
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
pub(crate) struct CurrentHostRunCutAdvancedV1;

#[cfg(target_os = "linux")]
impl fmt::Display for CurrentHostRunCutAdvancedV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("current Host run custody refused (authority root advanced)")
    }
}

#[cfg(target_os = "linux")]
impl std::error::Error for CurrentHostRunCutAdvancedV1 {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BootstrapError(&'static str);

impl fmt::Display for BootstrapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for BootstrapError {}

impl BootstrapError {
    pub(super) fn transition_guard() -> Self {
        Self("transition publication guard failed")
    }

    pub(crate) fn retained_admission_semantic() -> Self {
        Self("retained admission semantic validation failed")
    }

    pub(crate) fn retained_admission_crash() -> Self {
        Self("injected retained admission initialization crash")
    }

    pub(crate) fn dispatch_policy_commitment_semantic() -> Self {
        Self("dispatch policy commitment semantic validation failed")
    }

    #[cfg(test)]
    pub(crate) fn dispatch_policy_commitment_crash() -> Self {
        Self("injected dispatch policy commitment crash")
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ObjectVerificationContextV1 {
    pub(crate) intent_id: String,
    pub(crate) run_id: String,
    pub(crate) parent_intent: Option<VersionedObjectVerificationParentIntentV1>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum VersionedObjectVerificationParentIntentV1 {
    V1(
        Box<
            crate::execution::agent_runtime::host_session_authority::store_schema::HostSessionTransitionIntentV1,
        >,
    ),
    V2(
        Box<
            crate::execution::agent_runtime::host_session_authority::store_schema::HostSessionTransitionIntentV2,
        >,
    ),
    V3(
        Box<
            crate::execution::agent_runtime::host_session_authority::store_schema::HostSessionTransitionIntentV3,
        >,
    ),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ObjectPublicationOutcomeV1 {
    PublishedOrphan,
    JoinedExactOrphan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GeneratedObjectV1 {
    pub(super) reference:
        crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    pub(super) byte_length: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct RetainedWorkerReservationInputV1 {
    pub(super) issuer_request_id: String,
    pub(super) orchestration_session_id: String,
    pub(super) expected_authority_store_id: String,
    pub(super) expected_authority_revision: u64,
    pub(super) expected_authority_commitment:
        crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectCommitmentV1,
    pub(super) retained_participant_id: String,
    pub(super) descriptor_bytes: Vec<u8>,
    pub(super) resume_handle_bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RetainedReservationCrashPointV1 {
    BeforeRootPublication,
    AfterRootPublication,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) enum RetainedApplicationCrashPointV1 {
    BeforeRootPublication,
    AfterRootPublication,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct RetainedWorkerReservationV1 {
    pub(super) request: crate::execution::agent_runtime::host_session_authority::store_schema::RetainedWorkerAuthorityRegistrationRequestV1,
    pub(super) descriptor_ref:
        crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    pub(super) resume_handle_ref:
        crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    pub(super) retained_worker_ref:
        crate::execution::agent_runtime::host_session_authority::schema::AuthorityObjectRefV1,
    pub(super) descriptor_bytes: Vec<u8>,
    pub(super) resume_handle_bytes: Vec<u8>,
    pub(super) retained_worker_bytes: Vec<u8>,
    pub(super) joined: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct RetainedWorkerApplicationV1 {
    pub(super) registration: crate::execution::agent_runtime::host_session_authority::store_schema::RetainedWorkerAuthorityRegistrationV1,
    pub(super) joined: bool,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use std::borrow::Cow;
    use std::fmt;

    use rand::RngCore;

    #[cfg(test)]
    use super::LegacyMutationV1;
    #[cfg(target_os = "linux")]
    use super::{
        AcceptedWorkAuthorityPhysicalSnapshotV1, CurrentAuthoritySnapshotErrorV1,
        ReadOnlyAuthoritySnapshotErrorV1,
    };
    use super::{
        BootstrapClassificationV1, BootstrapError, ExpectedRevisionsV1, GeneratedObjectV1,
        GreenfieldUpgradeCrashPointV1, InitializationCrashPointV1, InitializationMaterialV1,
        KeyLifecycleCrashPointV1, LegacyStateStoreCollectionV1, ObjectPublicationOutcomeV1,
        ObjectVerificationContextV1, RetainedApplicationCrashPointV1,
        RetainedReservationCrashPointV1, RetainedWorkerApplicationV1,
        RetainedWorkerReservationInputV1, RetainedWorkerReservationV1, RootUpgradeOutcomeV1,
        TransactionCommitOutcomeV1, VersionedObjectVerificationParentIntentV1,
    };
    use crate::execution::agent_runtime::host_session_authority::canonical_json;
    use crate::execution::agent_runtime::host_session_authority::hash::{
        canonical_sha256, store_hmac_sha256, validate_object_commitment_rule, SensitiveDomainV1,
    };
    use crate::execution::agent_runtime::host_session_authority::schema::{
        AgentDescriptorHashInputV1, AgentExecutionScopeV1, ApplicationResultHashInputV1,
        AuthoritativeLineageHashInputV1, AuthorityObjectCommitmentV1, AuthorityObjectKindV1,
        AuthorityObjectRefV1, CanonicalDirectoryV1, DurableSessionAuthorityHashInputV1,
        HostAttachContractHashInputV1, InputAcceptanceHashInputV1, PolicyObjectHashInputV1,
        PostTurnCompletionHashInputV1, ResumeHandleHashInputV1, RetainedWorkerObjectHashInputV1,
        StartContinuationHandleHashInputV2, TerminalHandoffHashInputV1, TerminalHandoffStateV1,
        TimestampV1,
    };
    use crate::execution::agent_runtime::host_session_authority::store_format::{
        key_id, nonce, object_ref_id, store_id, validate_key_id, validate_ref_id,
        AuthorityStoreCommitmentKeyFileV1, TempNameV1,
    };
    use crate::execution::agent_runtime::host_session_authority::store_schema::{
        AuthorityObjectIndexEntryV1, AuthorityObjectStorageStateV1,
        AuthorityStoreCommitmentAlgorithmV1, AuthorityStoreCommitmentKeyStateV1,
        AuthorityStoreCommitmentKeyV1, AuthorityStoreInitializationV1,
        GreenfieldNamespaceCertificateV1, HostSessionPostTurnApplicationV1,
        HostSessionStartupOwnershipApplicationV1, HostSessionTransitionInputHandoffV1,
        HostSessionTransitionIntentStateV1, HostSessionTransitionIntentStateV2,
        HostSessionTransitionIntentV1, HostSessionTransitionIntentV2,
        HostSessionTransitionTransportPayloadStateV1,
        RetainedWorkerAuthorityRegistrationRequestStateV1,
        RetainedWorkerAuthorityRegistrationRequestV1, RetainedWorkerAuthorityRegistrationV1,
        SessionNamespaceRecordV1, StateRootV1, StateRootV2, StateRootV3, VersionedStateRoot,
    };
    #[cfg(target_os = "linux")]
    use crate::execution::agent_runtime::host_session_authority::trusted_fs::TrustedEntryMetadataV1;
    use crate::execution::agent_runtime::host_session_authority::trusted_fs::{
        DirectoryEntry, EntryKind, TrustedAuthorityRoot, TrustedDirectory, TrustedFile,
        TrustedOwnedFileLock,
    };
    use crate::execution::agent_runtime::host_session_authority::validation::CanonicalHashInputV1;

    const AUTHORITY_DIRECTORY: &str = "authority-v1";
    const ROOT_FILE: &str = "state-root-v1.json";
    const INIT_FILE: &str = "init-v1.json";
    const ROOT_LOCK_FILE: &str = "root.lock";
    const RETAINED_ADMISSION_DIRECTORY: &str = "retained-worker-admission-v1";
    const RETAINED_ADMISSION_REGISTRY_FILE: &str = "registry-v1.json";
    const RETAINED_ADMISSION_KEYS_DIRECTORY: &str = "keys";
    const RETAINED_ADMISSION_TEMP_DIRECTORY: &str = "tmp";

    #[path = "legacy.rs"]
    mod legacy;
    use legacy::LegacyObservation;
    #[path = "layout.rs"]
    mod layout;
    #[cfg(test)]
    use layout::{create_or_join_lock, validate_resume_identity};
    use layout::{LockedClassification, StoreLayout, StoreLayoutLockScope};
    #[path = "key_lifecycle.rs"]
    mod key_lifecycle;
    #[cfg(test)]
    use key_lifecycle::{
        retire_commitment_key_versioned_with, rotate_commitment_key_versioned_with,
    };
    use key_lifecycle::{retire_commitment_key_with, rotate_commitment_key_with};
    #[path = "object_persistence.rs"]
    mod object_persistence;
    use object_persistence::validate_orphan_candidate;
    use object_persistence::verify_object_bytes;
    use object_persistence::{
        canonical_digest, publish_or_join_orphan, reserved_object_ref_id_is_globally_absent,
        sensitive_domain,
    };
    #[path = "reachability.rs"]
    mod reachability;
    use reachability::{add_expected_ref, collect_reachable_objects, collect_reachable_objects_v2};
    #[path = "dispatch_policy_commitment.rs"]
    mod dispatch_policy_commitment;
    #[path = "transaction.rs"]
    mod transaction;
    #[cfg(target_os = "linux")]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::{
        with_matching_history_root, with_selected_history_root,
    };

    #[cfg(target_os = "linux")]
    use dispatch_policy_commitment::DispatchPolicyCommitmentReadCapabilityV1;
    pub(crate) use dispatch_policy_commitment::DispatchPolicyCommitmentStorageTransactionV1;
    pub(crate) use dispatch_policy_commitment::DispatchPolicyCommitmentStorageV1;
    pub(super) use dispatch_policy_commitment::{
        dispatch_policy_commitment_registry_exists_opened,
        dispatch_policy_commitment_storage_opened,
    };
    #[cfg(target_os = "linux")]
    pub(super) use dispatch_policy_commitment::{
        dispatch_policy_commitment_storage_opened_with_publication, with_effect_cap,
    };
    #[cfg(target_os = "linux")]
    pub(crate) use dispatch_policy_commitment::{
        DispatchPolicyCommitmentPhysicalReadV1, DispatchPolicyCommitmentPhysicalSnapshotV1,
    };
    #[cfg(target_os = "linux")]
    pub(super) use transaction::hold_existing_accepted_work_authority_snapshot_opened;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::hold_existing_retained_admission_control_sources_opened;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::hold_existing_supervisor_control_sources_opened;
    #[cfg(test)]
    use transaction::retain_classified_legacy_directories_test;
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) use transaction::set_e2_rm_before_final_verify_hook;
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) use transaction::set_ordinary_supervisor_before_publication_hook;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::with_direct_host_resume_recovery_opened;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::with_existing_direct_host_inbox_snapshot_opened;
    #[cfg(target_os = "linux")]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::with_existing_ordinary_accepted_control_snapshot;
    #[cfg(target_os = "linux")]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::with_existing_ordinary_retained_inspection_snapshot;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::with_existing_retained_worker_admission_read_opened;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::with_locked_direct_host_inbox_transaction_opened;
    #[cfg(target_os = "linux")]
    pub(super) use transaction::with_opened_config_projection_hsa_parent;
    #[cfg(target_os = "linux")]
    use transaction::with_opened_existing_versioned_read_only_snapshot;
    #[cfg(target_os = "linux")]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::DirectHostResumeRecoveryReadV1;
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::HeldAcceptedWorkAuthorityPhysicalSnapshotV1;
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::HeldRetainedAdmissionAuthorityControlSourcesV1;
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::HeldSupervisorAuthorityControlSourcesV1;
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::HeldWorldControllerCompletionPhysicalSourcesV1;
    #[cfg(target_os = "linux")]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::ReadOnlyVersionedAuthorityTransactionV1;
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::WorldWorkReceiptRegistryTransactionV1;
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::{
        set_current_host_run_read_hook, CurrentHostRunReadPhaseV1,
    };
    #[cfg(target_os = "linux")]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::{
        with_existing_current_host_run_snapshot_classified_opened,
        with_existing_current_host_run_snapshot_opened, with_inaugural_host_publication,
        with_locked_world_publication_snapshot, CurrentHostRunReadViewV1,
    };
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::{DirectHostInboxStorageAreaV1, DirectHostInboxTransactionV1};

    #[cfg(target_os = "linux")]
    pub(super) fn with_existing_typed_object_snapshot_opened<T>(
        opened: &TrustedAuthorityRoot,
        operation: impl FnOnce(
            &ReadOnlyVersionedAuthorityTransactionV1<'_>,
        ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1>,
    ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
        with_opened_existing_versioned_read_only_snapshot(opened, |transaction| {
            // This generic reader retains its original supported schema shape.
            // Accepted-work/B1 source readers authenticate complete V3 history
            // separately; their facts do not extend this consumer's contract.
            transaction
                .captured_root()
                .validate()
                .map_err(|_| ReadOnlyAuthoritySnapshotErrorV1::AuthorityRootEncodingInvalid)?;
            operation(transaction)
        })
    }

    #[cfg(target_os = "linux")]
    pub(super) fn with_existing_ordinary_selection_snapshot_opened<T>(
        opened: &TrustedAuthorityRoot,
        operation: impl FnOnce(
            &ReadOnlyVersionedAuthorityTransactionV1<'_>,
        ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1>,
    ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1> {
        // The existing raw read owner authenticates complete typed V3 history
        // and always finalizes its original captures, including semantic refusal.
        transaction::with_opened_existing_versioned_read_only_snapshot(opened, operation)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn with_existing_reconciling_current_snapshot_opened<T>(
        opened: &TrustedAuthorityRoot,
        operation: impl FnOnce(
            &ReadOnlyVersionedAuthorityTransactionV1<'_>,
        ) -> Result<T, ReadOnlyAuthoritySnapshotErrorV1>,
    ) -> Result<T, CurrentAuthoritySnapshotErrorV1> {
        transaction::with_opened_existing_versioned_reconciling_current_snapshot(opened, operation)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::execution::agent_runtime::host_session_authority) use transaction::{
        semantic_preflight_count_for_test, set_reconciling_current_before_final_verify_hook,
    };

    #[cfg(test)]
    use transaction::with_semantic_preflight;
    #[cfg(target_os = "linux")]
    pub(crate) use transaction::WorldWorkReceiptRegistryPhysicalReadV1;
    use transaction::{
        begin_legacy_state_store_transaction as begin_legacy_transaction,
        begin_legacy_state_store_transaction_for_identity as begin_legacy_transaction_for_identity,
        compare_and_swap_opened_root_with, compare_and_swap_opened_root_with_exact_current,
        compare_and_swap_root_with, with_existing_semantic_preflight,
        with_existing_versioned_semantic_preflight, with_opened_existing_semantic_preflight,
        with_opened_existing_versioned_semantic_preflight, with_opened_semantic_preflight,
        SemanticPreflightMode, VersionedSemanticTransaction,
    };
    pub(crate) use transaction::{
        LegacyStateStoreTransactionV1, WorldWorkExecutionSupervisorStorageV1,
        WorldWorkReceiptRegistryStorageV1,
    };

    #[cfg(target_os = "linux")]
    pub(super) fn read_existing_accepted_work_authority_snapshot_opened(
        opened: &TrustedAuthorityRoot,
    ) -> Result<AcceptedWorkAuthorityPhysicalSnapshotV1, ReadOnlyAuthoritySnapshotErrorV1> {
        with_opened_existing_versioned_read_only_snapshot(opened, |transaction| {
            let e2 = DispatchPolicyCommitmentReadCapabilityV1::from_transaction(transaction)
                .read_existing_snapshot()?;
            let b1 = transaction.read_world_work_receipt_registry_snapshot()?;
            Ok(AcceptedWorkAuthorityPhysicalSnapshotV1 {
                authority_root_identity: transaction.authority_root_identity().clone(),
                authority_store_id: transaction.authority_store_id().to_owned(),
                hsa_state_root_bytes: transaction.root_bytes()?,
                hsa_root_revision_at_read: transaction.root_revision(),
                e2,
                b1,
            })
        })
    }

    pub(crate) struct RetainedWorkerAdmissionStorageV1 {
        root: TrustedAuthorityRoot,
        authority_store_id: String,
    }

    pub(crate) struct RetainedWorkerAdmissionStorageTransactionV1<'guard> {
        authority: &'guard TrustedDirectory,
        authority_root: VersionedStateRoot,
        admission: TrustedDirectory,
        keys: TrustedDirectory,
        tmp: TrustedDirectory,
    }

    impl RetainedWorkerAdmissionStorageV1 {
        /// Join the existing writer to the already-authenticated original
        /// authority. Each effect still enters the locked control transaction
        /// and verifies its full source cut and exact admission preimage.
        #[cfg(target_os = "linux")]
        pub(crate) fn from_held_control_sources(
            authority: &super::super::facade::HostSessionAuthority,
            source: &HeldRetainedAdmissionAuthorityControlSourcesV1,
        ) -> Result<Self, BootstrapError> {
            source
                .verify_before_publication(None)
                .map_err(|_| BootstrapError::ordinary_control_source_guard())?;
            let root = authority
                .trusted_root()
                .reopen_for_dispatch_policy_commitment_storage()
                .map_err(|_| BootstrapError("open exact held admission authority root"))?;
            let snapshot = source.snapshot();
            if root.identity() != snapshot.authority_root_identity() {
                return Err(BootstrapError("held admission authority identity differs"));
            }
            Ok(Self {
                root,
                authority_store_id: snapshot.authority_store_id().to_owned(),
            })
        }
        #[cfg(target_os = "linux")]
        pub(crate) fn transaction_existing_control<T>(
            &self,
            verify_sources: &dyn Fn() -> Result<(), BootstrapError>,
            operation: impl FnOnce(
                &mut RetainedWorkerAdmissionStorageTransactionV1<'_>,
            ) -> Result<T, BootstrapError>,
        ) -> Result<T, BootstrapError> {
            verify_sources()?;
            transaction::with_opened_existing_versioned_control_preflight(
                &self.root,
                |transaction| {
                    verify_sources()?;
                    if transaction.root.authority_store_id() != self.authority_store_id {
                        return Err(BootstrapError("existing control admission store changed"));
                    }
                    let mut storage = open_existing_retained_admission_control_transaction(
                        transaction.layout,
                        &transaction.root,
                    )?;
                    verify_sources()?;
                    operation(&mut storage)
                },
            )
        }

        pub(crate) fn authority_store_id(&self) -> &str {
            &self.authority_store_id
        }

        pub(crate) fn transaction<T>(
            &self,
            operation: impl FnOnce(
                &mut RetainedWorkerAdmissionStorageTransactionV1<'_>,
            ) -> Result<T, BootstrapError>,
        ) -> Result<T, BootstrapError> {
            with_opened_existing_versioned_semantic_preflight(&self.root, |transaction| {
                transaction.reconcile()?;
                if transaction.root.authority_store_id() != self.authority_store_id {
                    return Err(BootstrapError(
                        "retained admission capability authority store changed",
                    ));
                }
                let mut storage =
                    open_retained_admission_transaction(transaction.layout, &transaction.root)?;
                operation(&mut storage)
            })
        }
    }

    impl RetainedWorkerAdmissionStorageTransactionV1<'_> {
        #[cfg(target_os = "linux")]
        pub(crate) fn with_existing_e2_population_source<T>(
            &self,
            operation: impl FnOnce(
                &DispatchPolicyCommitmentPhysicalReadV1,
                &dyn Fn() -> Result<(), BootstrapError>,
            ) -> Result<T, BootstrapError>,
        ) -> Result<T, BootstrapError> {
            dispatch_policy_commitment::with_existing_e2_source_in_locked_authority(
                self.authority,
                operation,
            )
        }

        pub(crate) fn authority_root(&self) -> &VersionedStateRoot {
            &self.authority_root
        }

        pub(crate) fn read_registry(&self) -> Result<Option<Vec<u8>>, BootstrapError> {
            match self
                .admission
                .entry_kind(RETAINED_ADMISSION_REGISTRY_FILE)
                .map_err(|_| BootstrapError("inspect retained admission registry"))?
            {
                None => Ok(None),
                Some(EntryKind::RegularFile) => self
                    .admission
                    .open_file(RETAINED_ADMISSION_REGISTRY_FILE)
                    .and_then(|file| file.read_all())
                    .map(Some)
                    .map_err(|_| BootstrapError("read retained admission registry")),
                Some(_) => Err(BootstrapError("retained admission registry is unsafe")),
            }
        }

        pub(crate) fn read_keys(&self) -> Result<Vec<(String, Vec<u8>)>, BootstrapError> {
            let mut keys = Vec::new();
            for entry in self
                .keys
                .entries()
                .map_err(|_| BootstrapError("enumerate retained admission keys"))?
            {
                if entry.kind != EntryKind::RegularFile || !admission_key_file_name(&entry.name) {
                    return Err(BootstrapError("retained admission key layout is invalid"));
                }
                self.keys
                    .revalidate_entry(&entry)
                    .map_err(|_| BootstrapError("retained admission key changed"))?;
                let bytes = self
                    .keys
                    .open_file_entry(&entry)
                    .and_then(|file| file.read_all())
                    .map_err(|_| BootstrapError("read retained admission key"))?;
                keys.push((entry.name, bytes));
            }
            Ok(keys)
        }

        pub(crate) fn stage_key_temp(
            &self,
            temp_name: &str,
            bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            if !admission_key_temp_file_name(temp_name) {
                return Err(BootstrapError(
                    "retained admission key temp name is invalid",
                ));
            }
            let mut temp = self
                .keys
                .create_file(temp_name)
                .map_err(|_| BootstrapError("create retained admission key temp"))?;
            temp.write_all(bytes)
                .map_err(|_| BootstrapError("write retained admission key temp"))?;
            temp.sync()
                .map_err(|_| BootstrapError("sync retained admission key temp"))?;
            self.keys
                .sync()
                .map_err(|_| BootstrapError("sync retained admission key directory"))
        }

        pub(crate) fn publish_staged_key_no_replace(
            &self,
            temp_name: &str,
            key_name: &str,
        ) -> Result<(), BootstrapError> {
            if !admission_key_temp_file_name(temp_name) || !admission_key_file_name(key_name) {
                return Err(BootstrapError(
                    "retained admission key publication name is invalid",
                ));
            }
            let temp = self
                .keys
                .open_file(temp_name)
                .map_err(|_| BootstrapError("open retained admission key temp"))?;
            self.keys
                .rename_no_replace(temp_name, temp, &self.keys, key_name)
                .map_err(|_| {
                    BootstrapError("publish retained admission key without replacement")
                })?;
            self.keys
                .sync()
                .map_err(|_| BootstrapError("sync retained admission key directory"))
        }

        pub(crate) fn remove_key(&self, key_name: &str) -> Result<(), BootstrapError> {
            if !admission_key_file_name(key_name) {
                return Err(BootstrapError(
                    "retained admission orphan key name is invalid",
                ));
            }
            self.keys
                .unlink_file(key_name)
                .map_err(|_| BootstrapError("remove retained admission orphan key"))?;
            self.keys
                .sync()
                .map_err(|_| BootstrapError("sync retained admission key directory"))
        }

        pub(crate) fn publish_registry_no_replace(
            &self,
            temp_name: &str,
            bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            self.publish_registry(temp_name, bytes, false)
        }

        pub(crate) fn replace_registry(
            &self,
            temp_name: &str,
            bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            self.publish_registry(temp_name, bytes, true)
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn replace_registry_with_source_guard(
            &self,
            temp_name: &str,
            bytes: &[u8],
            verify: &dyn Fn() -> Result<(), BootstrapError>,
        ) -> Result<(), BootstrapError> {
            verify()?;
            if !admission_temp_file_name(temp_name) {
                return Err(BootstrapError(
                    "retained admission registry temp name is invalid",
                ));
            }
            let previous = self.read_registry()?;
            let keys = self.read_keys()?;
            if previous.is_none() {
                return Err(BootstrapError("admission publication existence changed"));
            }
            let signed =
                crate::execution::agent_runtime::retained_worker_runtime::seal_claim_publication(
                    self.authority_root.authority_store_id(),
                    previous.as_deref(),
                    &keys,
                    bytes,
                )
                .map_err(|_| BootstrapError("admission predecessor or claim seal invalid"))?;
            let bytes = signed.as_slice();
            let mut temp = self
                .tmp
                .create_admission_registry_temp(temp_name)
                .map_err(|_| BootstrapError("create retained admission registry temp"))?;
            let staged = (|| {
                temp.write_all(bytes)
                    .map_err(|_| BootstrapError("write retained admission registry temp"))?;
                temp.sync()
                    .map_err(|_| BootstrapError("sync retained admission registry temp"))?;
                #[cfg(all(test, target_os = "linux"))]
                crate::execution::agent_runtime::retained_worker_runtime::run_ordinary_population_before_publication_hook();
                if self.read_registry()? != previous || self.read_keys()? != keys {
                    return Err(BootstrapError(
                        "admission registry or key changed during staging",
                    ));
                }
                verify()
            })();
            if let Err(error) = staged {
                self.tmp.unlink_owned_file(temp_name, temp).map_err(|_| {
                    BootstrapError("retained admission rejected candidate cleanup is unresolved")
                })?;
                return Err(error);
            }
            self.tmp
                .rename_replace(
                    temp_name,
                    temp,
                    &self.admission,
                    RETAINED_ADMISSION_REGISTRY_FILE,
                )
                .map_err(|_| BootstrapError("replace retained admission registry"))?;
            self.admission
                .sync()
                .map_err(|_| BootstrapError("sync retained admission directory"))
        }

        #[cfg(test)]
        pub(crate) fn stage_registry_replacement_for_test(
            &self,
            temp_name: &str,
            bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            if !admission_temp_file_name(temp_name) {
                return Err(BootstrapError(
                    "retained admission registry temp name is invalid",
                ));
            }
            let previous = self.read_registry()?;
            let signed =
                crate::execution::agent_runtime::retained_worker_runtime::seal_claim_publication(
                    self.authority_root.authority_store_id(),
                    previous.as_deref(),
                    &self.read_keys()?,
                    bytes,
                )
                .map_err(|_| BootstrapError("seal staged admission claims"))?;
            let bytes = signed.as_slice();
            let mut temp = self
                .tmp
                .create_file(temp_name)
                .map_err(|_| BootstrapError("create retained admission registry temp"))?;
            temp.write_all(bytes)
                .map_err(|_| BootstrapError("write retained admission registry temp"))?;
            temp.sync()
                .map_err(|_| BootstrapError("sync retained admission registry temp"))?;
            self.tmp
                .sync()
                .map_err(|_| BootstrapError("sync retained admission temp directory"))
        }

        fn publish_registry(
            &self,
            temp_name: &str,
            bytes: &[u8],
            replace: bool,
        ) -> Result<(), BootstrapError> {
            if !admission_temp_file_name(temp_name) {
                return Err(BootstrapError(
                    "retained admission registry temp name is invalid",
                ));
            }
            let previous = self.read_registry()?;
            let keys = self.read_keys()?;
            if previous.is_some() != replace {
                return Err(BootstrapError("admission publication existence changed"));
            }
            let signed =
                crate::execution::agent_runtime::retained_worker_runtime::seal_claim_publication(
                    self.authority_root.authority_store_id(),
                    previous.as_deref(),
                    &keys,
                    bytes,
                )
                .map_err(|_| BootstrapError("admission predecessor or claim seal invalid"))?;
            let bytes = signed.as_slice();
            let mut temp = self
                .tmp
                .create_file(temp_name)
                .map_err(|_| BootstrapError("create retained admission registry temp"))?;
            temp.write_all(bytes)
                .map_err(|_| BootstrapError("write retained admission registry temp"))?;
            temp.sync()
                .map_err(|_| BootstrapError("sync retained admission registry temp"))?;
            if self.read_registry()? != previous || self.read_keys()? != keys {
                return Err(BootstrapError(
                    "admission registry or key changed during staging",
                ));
            }
            if replace {
                self.tmp
                    .rename_replace(
                        temp_name,
                        temp,
                        &self.admission,
                        RETAINED_ADMISSION_REGISTRY_FILE,
                    )
                    .map_err(|_| BootstrapError("replace retained admission registry"))?;
            } else {
                self.tmp
                    .rename_no_replace(
                        temp_name,
                        temp,
                        &self.admission,
                        RETAINED_ADMISSION_REGISTRY_FILE,
                    )
                    .map_err(|_| BootstrapError("publish retained admission registry"))?;
            }
            self.admission
                .sync()
                .map_err(|_| BootstrapError("sync retained admission directory"))
        }
    }

    pub(super) fn retained_worker_admission_storage_opened(
        opened: &TrustedAuthorityRoot,
    ) -> Result<RetainedWorkerAdmissionStorageV1, BootstrapError> {
        opened
            .revalidate()
            .map_err(|_| BootstrapError("revalidate retained admission authority root"))?;
        let rebound =
            TrustedAuthorityRoot::open(std::path::Path::new(&opened.identity().physical_path))
                .map_err(|_| BootstrapError("open retained admission authority root"))?;
        #[cfg(target_os = "linux")]
        let rebound = if let Some(owner) = &opened.directory().current_owner {
            rebound.ordinary_owner(owner)
        } else if opened.directory().current_only {
            rebound.ordinary_current()
        } else {
            rebound
        };
        if rebound.identity() != opened.identity() {
            return Err(BootstrapError(
                "retained admission authority root identity mismatch",
            ));
        }
        let authority_store_id =
            with_opened_existing_versioned_semantic_preflight(&rebound, |transaction| {
                transaction.reconcile()?;
                Ok(transaction.root.authority_store_id().to_owned())
            })?;
        Ok(RetainedWorkerAdmissionStorageV1 {
            root: rebound,
            authority_store_id,
        })
    }

    #[cfg(all(target_os = "linux", test))]
    pub(super) fn retained_worker_admission_storage_existing_opened(
        opened: &TrustedAuthorityRoot,
    ) -> Result<RetainedWorkerAdmissionStorageV1, BootstrapError> {
        opened
            .revalidate()
            .map_err(|_| BootstrapError("revalidate existing admission authority root"))?;
        // Preserve the already authenticated owner when Root publishes an
        // authorized lifecycle fact in existing developer-owned admission state.
        let rebound = opened
            .reopen_for_dispatch_policy_commitment_storage()
            .map_err(|_| BootstrapError("open existing admission authority root"))?;
        if rebound.identity() != opened.identity() {
            return Err(BootstrapError(
                "existing admission authority identity differs",
            ));
        }
        let authority_store_id =
            with_opened_existing_versioned_read_only_snapshot(&rebound, |transaction| {
                Ok(transaction.authority_store_id().to_owned())
            })
            .map_err(|_| {
                BootstrapError("capture existing admission authority without reconciliation")
            })?;
        Ok(RetainedWorkerAdmissionStorageV1 {
            root: rebound,
            authority_store_id,
        })
    }

    #[cfg(target_os = "linux")]
    fn open_existing_retained_admission_control_transaction<'guard>(
        layout: &'guard StoreLayout<'_>,
        root: &VersionedStateRoot,
    ) -> Result<RetainedWorkerAdmissionStorageTransactionV1<'guard>, BootstrapError> {
        let admission = layout
            .authority
            .open_directory(RETAINED_ADMISSION_DIRECTORY)
            .map_err(|_| BootstrapError("open existing control admission directory"))?;
        let entries = admission
            .entries()
            .map_err(|_| BootstrapError("enumerate existing control admission directory"))?;
        if entries.len() != 3
            || entries.iter().any(|entry| {
                !matches!(
                    (entry.name.as_str(), entry.kind),
                    (RETAINED_ADMISSION_REGISTRY_FILE, EntryKind::RegularFile)
                        | (
                            RETAINED_ADMISSION_KEYS_DIRECTORY | RETAINED_ADMISSION_TEMP_DIRECTORY,
                            EntryKind::Directory
                        )
                )
            })
        {
            return Err(BootstrapError(
                "existing control admission layout is incomplete or unsafe",
            ));
        }
        for entry in &entries {
            admission
                .revalidate_entry(entry)
                .map_err(|_| BootstrapError("existing control admission entry changed"))?;
        }
        let keys = admission
            .open_directory(RETAINED_ADMISSION_KEYS_DIRECTORY)
            .map_err(|_| BootstrapError("open existing control admission keys"))?;
        let tmp = admission
            .open_directory(RETAINED_ADMISSION_TEMP_DIRECTORY)
            .map_err(|_| BootstrapError("open existing control admission staging"))?;
        if keys
            .entries()
            .map_err(|_| BootstrapError("enumerate existing control admission keys"))?
            .iter()
            .any(|entry| {
                entry.kind != EntryKind::RegularFile || !admission_key_file_name(&entry.name)
            })
            || !tmp
                .entries()
                .map_err(|_| BootstrapError("enumerate existing control admission staging"))?
                .is_empty()
        {
            return Err(BootstrapError(
                "existing control admission has unsafe or pending storage",
            ));
        }
        Ok(RetainedWorkerAdmissionStorageTransactionV1 {
            authority: &layout.authority,
            authority_root: root.clone(),
            admission,
            keys,
            tmp,
        })
    }

    fn open_retained_admission_transaction<'guard>(
        layout: &'guard StoreLayout<'_>,
        authority_root: &VersionedStateRoot,
    ) -> Result<RetainedWorkerAdmissionStorageTransactionV1<'guard>, BootstrapError> {
        let admission = match layout
            .authority
            .entry_kind(RETAINED_ADMISSION_DIRECTORY)
            .map_err(|_| BootstrapError("inspect retained admission directory"))?
        {
            None => layout
                .authority
                .create_directory(RETAINED_ADMISSION_DIRECTORY)
                .map_err(|_| BootstrapError("create retained admission directory"))?,
            Some(EntryKind::Directory) => layout
                .authority
                .open_directory(RETAINED_ADMISSION_DIRECTORY)
                .map_err(|_| BootstrapError("open retained admission directory"))?,
            Some(_) => return Err(BootstrapError("retained admission directory is unsafe")),
        };
        let entries = admission
            .entries()
            .map_err(|_| BootstrapError("enumerate retained admission directory"))?;
        let registry_exists = entries.iter().any(|entry| {
            entry.name == RETAINED_ADMISSION_REGISTRY_FILE && entry.kind == EntryKind::RegularFile
        });
        for entry in &entries {
            let valid = matches!(
                (entry.name.as_str(), entry.kind),
                (
                    RETAINED_ADMISSION_KEYS_DIRECTORY | RETAINED_ADMISSION_TEMP_DIRECTORY,
                    EntryKind::Directory
                ) | (RETAINED_ADMISSION_REGISTRY_FILE, EntryKind::RegularFile)
            );
            if !valid {
                return Err(BootstrapError(
                    "retained admission directory layout is invalid",
                ));
            }
            admission
                .revalidate_entry(entry)
                .map_err(|_| BootstrapError("retained admission directory entry changed"))?;
        }
        let open_component = |name: &str| match admission
            .entry_kind(name)
            .map_err(|_| BootstrapError("inspect retained admission component"))?
        {
            Some(EntryKind::Directory) => admission
                .open_directory(name)
                .map_err(|_| BootstrapError("open retained admission component")),
            None if !registry_exists => admission
                .create_directory(name)
                .map_err(|_| BootstrapError("create retained admission component")),
            None | Some(_) => Err(BootstrapError("retained admission component is invalid")),
        };
        let keys = open_component(RETAINED_ADMISSION_KEYS_DIRECTORY)?;
        let tmp = open_component(RETAINED_ADMISSION_TEMP_DIRECTORY)?;
        if registry_exists
            && (!tmp
                .entries()
                .map_err(|_| BootstrapError("inspect pending claims"))?
                .is_empty()
                || keys
                    .entries()
                    .map_err(|_| BootstrapError("inspect pending claim keys"))?
                    .iter()
                    .any(|e| admission_key_temp_file_name(&e.name)))
        {
            let bytes = admission
                .open_file(RETAINED_ADMISSION_REGISTRY_FILE)
                .and_then(|f| f.read_all())
                .map_err(|_| BootstrapError("read claim recovery owner"))?;
            if !crate::execution::agent_runtime::retained_worker_runtime::recognize_claim_format(
                &bytes,
            ) {
                return Err(BootstrapError("unrecognized claim format before recovery"));
            }
        }
        reconcile_retained_admission_key_temps(&keys)?;
        reconcile_retained_admission_temps(&tmp)?;
        admission
            .sync()
            .map_err(|_| BootstrapError("sync retained admission layout"))?;
        Ok(RetainedWorkerAdmissionStorageTransactionV1 {
            authority: &layout.authority,
            authority_root: authority_root.clone(),
            admission,
            keys,
            tmp,
        })
    }

    fn reconcile_retained_admission_key_temps(
        keys: &TrustedDirectory,
    ) -> Result<(), BootstrapError> {
        let mut removed = false;
        for entry in keys
            .entries()
            .map_err(|_| BootstrapError("enumerate retained admission keys"))?
        {
            if entry.kind != EntryKind::RegularFile {
                return Err(BootstrapError("retained admission key layout is invalid"));
            }
            keys.revalidate_entry(&entry)
                .map_err(|_| BootstrapError("retained admission key changed"))?;
            if admission_key_file_name(&entry.name) {
                continue;
            }
            if !admission_key_temp_file_name(&entry.name) {
                return Err(BootstrapError("retained admission key layout is invalid"));
            }
            keys.unlink_file(&entry.name)
                .map_err(|_| BootstrapError("remove retained admission key temp"))?;
            removed = true;
        }
        if removed {
            keys.sync()
                .map_err(|_| BootstrapError("sync retained admission key directory"))?;
        }
        Ok(())
    }

    fn reconcile_retained_admission_temps(tmp: &TrustedDirectory) -> Result<(), BootstrapError> {
        for entry in tmp
            .entries()
            .map_err(|_| BootstrapError("enumerate retained admission temps"))?
        {
            if entry.kind != EntryKind::RegularFile || !admission_temp_file_name(&entry.name) {
                return Err(BootstrapError("retained admission temp layout is invalid"));
            }
            tmp.revalidate_entry(&entry)
                .map_err(|_| BootstrapError("retained admission temp changed"))?;
            tmp.unlink_file(&entry.name)
                .map_err(|_| BootstrapError("remove retained admission temp"))?;
        }
        Ok(())
    }

    fn admission_key_file_name(name: &str) -> bool {
        name.strip_suffix(".key").is_some_and(|key_id| {
            key_id.strip_prefix("adk_").is_some_and(|hex| {
                hex.len() == 32
                    && hex
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            })
        })
    }

    fn admission_key_temp_file_name(name: &str) -> bool {
        name.strip_prefix("admission-key--").is_some_and(|suffix| {
            suffix.strip_suffix(".tmp").is_some_and(|hex| {
                hex.len() == 32
                    && hex
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            })
        })
    }

    fn admission_temp_file_name(name: &str) -> bool {
        ["admission-key--", "admission-registry--"]
            .into_iter()
            .any(|prefix| {
                name.strip_prefix(prefix)
                    .and_then(|rest| rest.strip_suffix(".tmp"))
                    .is_some_and(|hex| {
                        hex.len() == 32
                            && hex
                                .bytes()
                                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
                    })
            })
    }

    pub(super) fn classify(path: &std::path::Path) -> BootstrapClassificationV1 {
        classify_checked(path).unwrap_or(BootstrapClassificationV1::CorruptOrUnsupported)
    }

    pub(super) fn classify_opened(root: &TrustedAuthorityRoot) -> BootstrapClassificationV1 {
        classify_opened_checked(root).unwrap_or(BootstrapClassificationV1::CorruptOrUnsupported)
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn reconcile_existing_v3_fixture_opened_for_test(
        root: &TrustedAuthorityRoot,
    ) -> Result<StateRootV3, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            let VersionedStateRoot::V3(before) = &transaction.root else {
                return Err(BootstrapError(
                    "existing fixture requires strict V3 authority",
                ));
            };
            let before = before.clone();
            transaction.reconcile()?;
            let after = transaction
                .layout
                .read_existing_versioned_without_reconciliation(root.identity())
                .map_err(|_| BootstrapError("revalidate reconciled V3 fixture"))?;
            if after != VersionedStateRoot::V3(before.clone()) {
                return Err(BootstrapError(
                    "V3 fixture reconciliation changed the exact root",
                ));
            }
            transaction
                .legacy
                .revalidate(transaction.layout.bootstrap)
                .map_err(|_| BootstrapError("revalidate V3 fixture legacy custody"))?;
            root.revalidate()
                .map_err(|_| BootstrapError("revalidate V3 fixture physical root"))?;
            Ok(*before)
        })
    }

    pub(super) fn bootstrap(path: &std::path::Path) -> Result<StateRootV1, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open trusted authority root"))?;
        bootstrap_opened(&root)
    }

    pub(super) fn bootstrap_opened(
        root: &TrustedAuthorityRoot,
    ) -> Result<StateRootV1, BootstrapError> {
        with_opened_semantic_preflight(
            root,
            SemanticPreflightMode::AuthorityOperation,
            |layout, bootstrap_home, observed, _lock| {
                let material = match observed.classification {
                    BootstrapClassificationV1::FreshAbsent
                    | BootstrapClassificationV1::InitializationPending => Some(system_material()?),
                    BootstrapClassificationV1::ValidExisting
                    | BootstrapClassificationV1::UnsupportedLegacyState
                    | BootstrapClassificationV1::CorruptOrUnsupported => None,
                };
                bootstrap_locked(layout, bootstrap_home, observed, material, None)
            },
        )
    }

    pub(super) fn upgrade_greenfield_root_opened(
        root: &TrustedAuthorityRoot,
    ) -> Result<RootUpgradeOutcomeV1, BootstrapError> {
        upgrade_greenfield_root_opened_with(root, system_material()?.root_nonce, None)
    }

    pub(super) fn upgrade_v2_root_to_v3_exact_current_opened(
        root: &TrustedAuthorityRoot,
        exact_current: &StateRootV2,
        mut publication_guard: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<StateRootV3, BootstrapError> {
        let candidate_v3 = StateRootV3::try_from_v2(exact_current)
            .map_err(|_| BootstrapError("build strict StateRootV3 exact upgrade"))?;
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            match &transaction.root {
                VersionedStateRoot::V2(locked) => {
                    if locked != exact_current {
                        return Err(BootstrapError(
                            "locked V2 authority root differs from exact observed root",
                        ));
                    }
                    let candidate = VersionedStateRoot::V3(Box::new(candidate_v3.clone()));
                    transaction
                        .validate_publication_candidate(exact_current.root_revision, &candidate)?;
                    transaction.reconcile()?;
                    publish_versioned_replacement_root(
                        transaction.layout,
                        transaction.trusted_root,
                        &transaction.legacy,
                        &candidate,
                        system_material()?.root_nonce,
                        || {
                            transaction.validate_publication_candidate(
                                exact_current.root_revision,
                                &candidate,
                            )?;
                            publication_guard()
                        },
                    )?;
                    Ok(candidate_v3.clone())
                }
                VersionedStateRoot::V3(locked) if locked.as_ref() == &candidate_v3 => {
                    transaction.reconcile()?;
                    Ok(locked.as_ref().clone())
                }
                VersionedStateRoot::V3(_) => Err(BootstrapError(
                    "current authority root does not match the exact V3 retry candidate",
                )),
                VersionedStateRoot::V1(_) => Err(BootstrapError(
                    "A1.2b V3 publication requires strict StateRootV2",
                )),
            }
        })
    }

    #[cfg(test)]
    pub(super) fn upgrade_greenfield_root_test(
        path: &std::path::Path,
        nonce_bytes: [u8; 16],
        stop: Option<GreenfieldUpgradeCrashPointV1>,
    ) -> Result<RootUpgradeOutcomeV1, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open trusted authority root for greenfield upgrade"))?;
        upgrade_greenfield_root_opened_with(&root, nonce_bytes, stop)
    }

    #[cfg(test)]
    pub(super) fn upgrade_v2_root_to_v3_test(
        path: &std::path::Path,
        exact_current: &StateRootV2,
    ) -> Result<StateRootV3, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open trusted authority root for V3 upgrade"))?;
        upgrade_v2_root_to_v3_exact_current_opened(&root, exact_current, || Ok(()))
    }

    #[cfg(test)]
    pub(super) fn reachable_v2_ref_ids_test(
        root: &StateRootV2,
    ) -> Result<Vec<String>, BootstrapError> {
        collect_reachable_objects_v2(root)
            .map(|reachable| reachable.into_keys().collect())
            .map_err(|_| BootstrapError("collect strict V2 reachable objects"))
    }

    #[cfg(test)]
    pub(super) fn reserved_object_ref_id_is_globally_absent_test(
        path: &std::path::Path,
        ref_id: &str,
    ) -> Result<bool, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open retained collision test root"))?;
        with_opened_existing_versioned_semantic_preflight(&root, |transaction| {
            if !matches!(transaction.root, VersionedStateRoot::V2(_)) {
                return Err(BootstrapError(
                    "retained collision test requires strict StateRootV2",
                ));
            }
            reserved_object_ref_id_is_globally_absent(transaction.layout, ref_id)
        })
    }

    #[cfg(test)]
    pub(super) fn retained_reservation_authority_matches_test(
        root: &StateRootV2,
        orchestration_session_id: &str,
        expected_authority_store_id: &str,
        expected_authority_revision: u64,
        expected_authority_commitment: &AuthorityObjectCommitmentV1,
    ) -> Result<(), BootstrapError> {
        validate_reservation_authority(
            root,
            &RetainedWorkerReservationInputV1 {
                issuer_request_id: "retained-worker-registration:test".into(),
                orchestration_session_id: orchestration_session_id.into(),
                expected_authority_store_id: expected_authority_store_id.into(),
                expected_authority_revision,
                expected_authority_commitment: expected_authority_commitment.clone(),
                retained_participant_id: "test-retained-participant".into(),
                descriptor_bytes: Vec::new(),
                resume_handle_bytes: Vec::new(),
            },
        )
    }

    fn upgrade_greenfield_root_opened_with(
        root_handle: &TrustedAuthorityRoot,
        nonce_bytes: [u8; 16],
        stop: Option<GreenfieldUpgradeCrashPointV1>,
    ) -> Result<RootUpgradeOutcomeV1, BootstrapError> {
        root_handle
            .revalidate()
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        let lock_scope = StoreLayoutLockScope::open_existing_activated(root_handle.directory())
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        let _lock = lock_scope
            .root_lock
            .lock_exclusive_owned()
            .map_err(|_| BootstrapError("lock greenfield upgrade root"))?;
        lock_scope
            .validate_temps()
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        let layout = lock_scope
            .finish()
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        layout
            .validate_closed_layout()
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        let legacy = LegacyObservation::capture(layout.bootstrap)
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        if legacy.has_artifact {
            return Err(BootstrapError("UnsupportedNonGreenfieldRootV1"));
        }
        let current = layout
            .read_greenfield_upgrade_root(root_handle.identity())
            .map_err(greenfield_upgrade_store_error)?;
        layout
            .reconcile_temps()
            .map_err(|_| BootstrapError("reconcile eligible greenfield upgrade temps"))?;
        let VersionedStateRoot::V1(v1) = current else {
            let VersionedStateRoot::V2(v2) = current else {
                unreachable!("closed root version")
            };
            legacy
                .revalidate(layout.bootstrap)
                .map_err(|_| BootstrapError("revalidate legacy state for V2 exact join"))?;
            root_handle
                .revalidate()
                .map_err(|_| BootstrapError("revalidate trusted root for V2 exact join"))?;
            if layout
                .read_greenfield_upgrade_root(root_handle.identity())
                .map_err(greenfield_upgrade_store_error)?
                != VersionedStateRoot::V2(v2.clone())
            {
                return Err(BootstrapError(
                    "greenfield V2 exact retry changed under lock",
                ));
            }
            layout
                .remove_matching_marker_v2(&v2)
                .map_err(|_| BootstrapError("reconcile V2 initialization marker"))?;
            layout
                .authority
                .sync()
                .map_err(|_| BootstrapError("sync exact-joined V2 authority directory"))?;
            return Ok(RootUpgradeOutcomeV1::JoinedExact(v2));
        };
        let v2 = StateRootV2::try_from_greenfield_v1(&v1)
            .map_err(|_| BootstrapError("UnsupportedNonGreenfieldRootV1"))?;
        let temp_name = TempNameV1::Root {
            root_revision: v2.root_revision,
            nonce: nonce(nonce_bytes),
        }
        .file_name();
        let bytes = canonical_json::to_vec(&v2)
            .map_err(|_| BootstrapError("encode strict StateRootV2 upgrade"))?;
        let mut temp = layout
            .tmp
            .create_file(&temp_name)
            .map_err(|_| BootstrapError("create StateRootV2 upgrade temp"))?;
        temp.write_all(&bytes)
            .map_err(|_| BootstrapError("write StateRootV2 upgrade temp"))?;
        temp.sync()
            .map_err(|_| BootstrapError("sync StateRootV2 upgrade temp"))?;
        if stop == Some(GreenfieldUpgradeCrashPointV1::BeforeRootPublication) {
            return Err(BootstrapError(
                "injected crash before StateRootV2 publication",
            ));
        }
        let final_state_is_exact = stop
            != Some(GreenfieldUpgradeCrashPointV1::FinalRevalidationMismatch)
            && legacy.revalidate(layout.bootstrap).is_ok()
            && root_handle.revalidate().is_ok()
            && matches!(
                layout.read_greenfield_upgrade_root(root_handle.identity()),
                Ok(VersionedStateRoot::V1(ref current)) if current == &v1
            );
        if !final_state_is_exact {
            remove_rejected_upgrade_temp(&layout, &temp_name)?;
            return Err(BootstrapError("UnsupportedNonGreenfieldRootV1"));
        }
        layout
            .tmp
            .rename_replace(&temp_name, temp, &layout.authority, ROOT_FILE)
            .map_err(|_| BootstrapError("publish strict StateRootV2 upgrade"))?;
        layout
            .authority
            .sync()
            .map_err(|_| BootstrapError("sync StateRootV2 authority directory"))?;
        if stop == Some(GreenfieldUpgradeCrashPointV1::AfterRootPublication) {
            return Err(BootstrapError(
                "injected crash after StateRootV2 publication",
            ));
        }
        if layout
            .read_greenfield_upgrade_root(root_handle.identity())
            .map_err(greenfield_upgrade_store_error)?
            != VersionedStateRoot::V2(v2.clone())
        {
            return Err(BootstrapError(
                "published StateRootV2 does not exactly match upgrade candidate",
            ));
        }
        layout
            .remove_matching_marker_v2(&v2)
            .map_err(|_| BootstrapError("remove matching V2 initialization marker"))?;
        layout
            .authority
            .sync()
            .map_err(|_| BootstrapError("sync reconciled V2 authority directory"))?;
        Ok(RootUpgradeOutcomeV1::Upgraded(v2))
    }

    fn greenfield_upgrade_store_error(_error: StoreError) -> BootstrapError {
        BootstrapError("UnsupportedNonGreenfieldRootV1")
    }

    fn remove_rejected_upgrade_temp(
        layout: &StoreLayout<'_>,
        temp_name: &str,
    ) -> Result<(), BootstrapError> {
        layout
            .tmp
            .unlink_file(temp_name)
            .map_err(|_| BootstrapError("remove rejected StateRootV2 upgrade temp"))?;
        layout
            .tmp
            .sync()
            .map_err(|_| BootstrapError("sync rejected StateRootV2 upgrade temp removal"))
    }

    pub(super) fn rotate_commitment_key(
        path: &std::path::Path,
        expected_root_revision: u64,
    ) -> Result<StateRootV1, BootstrapError> {
        rotate_commitment_key_with(path, expected_root_revision, None, None)
    }

    pub(super) fn retire_commitment_key(
        path: &std::path::Path,
        retiring_key_id: &str,
        expected_root_revision: u64,
    ) -> Result<StateRootV1, BootstrapError> {
        let material = system_material()?;
        retire_commitment_key_with(
            path,
            retiring_key_id,
            expected_root_revision,
            material.root_nonce,
            None,
        )
    }

    pub(super) fn prepare_typed_object(
        path: &std::path::Path,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open trusted authority root"))?;
        prepare_typed_object_opened(&root, expected_root_revision, reference, bytes, context)
    }

    pub(super) fn prepare_typed_object_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        prepare_typed_object_opened_with(
            root,
            expected_root_revision,
            reference,
            bytes,
            context,
            system_material()?.key_nonce,
        )
    }

    pub(super) fn read_opened_root_v2(
        root: &TrustedAuthorityRoot,
    ) -> Result<StateRootV2, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            let VersionedStateRoot::V2(root) = &transaction.root else {
                return Err(BootstrapError("A1.2a requires strict StateRootV2"));
            };
            Ok(root.clone())
        })
    }

    pub(super) fn read_opened_root_v2_or_v3(
        root: &TrustedAuthorityRoot,
    ) -> Result<VersionedStateRoot, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            match &transaction.root {
                VersionedStateRoot::V2(root) => Ok(VersionedStateRoot::V2(root.clone())),
                VersionedStateRoot::V3(root) => Ok(VersionedStateRoot::V3(root.clone())),
                VersionedStateRoot::V1(_) => Err(BootstrapError(
                    "current authority requires strict StateRootV2 or StateRootV3",
                )),
            }
        })
    }

    pub(super) fn prepare_generated_object_v2_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<GeneratedObjectV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V2(root) = &transaction.root else {
                return Err(BootstrapError("A1.2a objects require strict StateRootV2"));
            };
            let reference =
                generated_object_ref_v2(transaction.layout, root, object_kind, bytes, context)?;
            validate_orphan_candidate(transaction.layout, root, &reference, bytes, context)?;
            transaction.reconcile()?;
            publish_or_join_orphan(
                transaction.layout,
                root,
                &reference,
                bytes,
                context,
                system_material()?.key_nonce,
            )?;
            Ok(GeneratedObjectV1 {
                reference,
                byte_length: bytes.len() as u64,
            })
        })
    }

    pub(super) fn prepare_generated_object_v3_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<GeneratedObjectV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V3(root) = &transaction.root else {
                return Err(BootstrapError("A1.2b objects require strict StateRootV3"));
            };
            let root = root.as_ref();
            let reference =
                generated_object_ref_v3(transaction.layout, root, object_kind, bytes, context)?;
            validate_orphan_candidate(transaction.layout, root, &reference, bytes, context)?;
            transaction.reconcile()?;
            publish_or_join_orphan(
                transaction.layout,
                root,
                &reference,
                bytes,
                context,
                system_material()?.key_nonce,
            )?;
            Ok(GeneratedObjectV1 {
                reference,
                byte_length: bytes.len() as u64,
            })
        })
    }

    pub(super) fn allocate_sensitive_object_ref_v2_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        context: &ObjectVerificationContextV1,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V2(root) = &transaction.root else {
                return Err(BootstrapError("A1.2a objects require strict StateRootV2"));
            };
            if sensitive_domain(object_kind).is_none() {
                return Err(BootstrapError("generated object kind is not sensitive"));
            }
            generated_object_ref_v2(transaction.layout, root, object_kind, bytes, Some(context))
        })
    }

    pub(super) fn allocate_sensitive_object_ref_v3_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        context: &ObjectVerificationContextV1,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V3(root) = &transaction.root else {
                return Err(BootstrapError("A1.2b objects require strict StateRootV3"));
            };
            if sensitive_domain(object_kind).is_none() {
                return Err(BootstrapError("generated object kind is not sensitive"));
            }
            generated_object_ref_v3(transaction.layout, root, object_kind, bytes, Some(context))
        })
    }

    pub(super) fn prepare_typed_object_v2_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V2(root) = &transaction.root else {
                return Err(BootstrapError("A1.2a objects require strict StateRootV2"));
            };
            validate_orphan_candidate(transaction.layout, root, reference, bytes, context)?;
            transaction.reconcile()?;
            publish_or_join_orphan(
                transaction.layout,
                root,
                reference,
                bytes,
                context,
                system_material()?.key_nonce,
            )
        })
    }

    pub(super) fn prepare_typed_object_v3_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V3(root) = &transaction.root else {
                return Err(BootstrapError("A1.2b objects require strict StateRootV3"));
            };
            let root = root.as_ref();
            validate_orphan_candidate(transaction.layout, root, reference, bytes, context)?;
            transaction.reconcile()?;
            publish_or_join_orphan(
                transaction.layout,
                root,
                reference,
                bytes,
                context,
                system_material()?.key_nonce,
            )
        })
    }

    pub(super) fn read_typed_object_v2_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<Vec<u8>, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            let VersionedStateRoot::V2(root) = &transaction.root else {
                return Err(BootstrapError("A1.2a objects require strict StateRootV2"));
            };
            let index = root
                .object_index
                .get(&reference.ref_id)
                .filter(|index| {
                    index.object_kind == reference.object_kind
                        && index.object_schema_version == reference.schema_version
                        && index.storage_state == AuthorityObjectStorageStateV1::Present
                })
                .ok_or(BootstrapError("typed object has no present index entry"))?;
            let kind = transaction
                .layout
                .objects
                .open_directory(kind_slug(reference.object_kind))
                .map_err(|_| BootstrapError("open typed object kind directory"))?;
            let version = kind
                .open_directory(&format!("v{}", reference.schema_version))
                .map_err(|_| BootstrapError("open typed object version directory"))?;
            let bytes = version
                .open_file(&format!("{}.obj", reference.ref_id))
                .and_then(|file| file.read_all())
                .map_err(|_| BootstrapError("read typed object"))?;
            if bytes.len() as u64 != index.byte_length {
                return Err(BootstrapError("typed object byte length mismatch"));
            }
            verify_object_bytes(transaction.layout, root, reference, &bytes, context, true)?;
            Ok(bytes)
        })
    }

    pub(super) fn read_typed_object_v2_or_v3_opened(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<Vec<u8>, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            match &transaction.root {
                VersionedStateRoot::V2(root) => {
                    read_typed_object_present_v2_or_v3(transaction.layout, root, reference, context)
                }
                VersionedStateRoot::V3(root) => read_typed_object_present_v2_or_v3(
                    transaction.layout,
                    root.as_ref(),
                    reference,
                    context,
                ),
                VersionedStateRoot::V1(_) => Err(BootstrapError(
                    "A1.2a objects require strict StateRootV2 or StateRootV3",
                )),
            }
        })
    }

    fn read_typed_object_present_v2_or_v3<R: object_persistence::ObjectVerificationRootV1>(
        layout: &StoreLayout<'_>,
        root: &R,
        reference: &AuthorityObjectRefV1,
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<Vec<u8>, BootstrapError> {
        let index = root
            .object_index()
            .get(&reference.ref_id)
            .filter(|index| {
                index.object_kind == reference.object_kind
                    && index.object_schema_version == reference.schema_version
                    && index.storage_state == AuthorityObjectStorageStateV1::Present
            })
            .ok_or(BootstrapError("typed object has no present index entry"))?;
        let kind = layout
            .objects
            .open_directory(kind_slug(reference.object_kind))
            .map_err(|_| BootstrapError("open typed object kind directory"))?;
        let version = kind
            .open_directory(&format!("v{}", reference.schema_version))
            .map_err(|_| BootstrapError("open typed object version directory"))?;
        let bytes = version
            .open_file(&format!("{}.obj", reference.ref_id))
            .and_then(|file| file.read_all())
            .map_err(|_| BootstrapError("read typed object"))?;
        if bytes.len() as u64 != index.byte_length {
            return Err(BootstrapError("typed object byte length mismatch"));
        }
        verify_object_bytes(layout, root, reference, &bytes, context, true)?;
        Ok(bytes)
    }

    pub(super) fn commit_v2_root_exact_current_opened(
        root: &TrustedAuthorityRoot,
        exact_current: &StateRootV2,
        proposed: &StateRootV2,
        mut publication_guard: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<StateRootV2, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            let VersionedStateRoot::V2(locked) = &transaction.root else {
                return Err(BootstrapError("A1.2a mutation requires strict StateRootV2"));
            };
            if locked != exact_current {
                return Err(BootstrapError(
                    "locked V2 authority root differs from exact observed root",
                ));
            }
            let candidate = VersionedStateRoot::V2(proposed.clone());
            transaction.validate_publication_candidate(exact_current.root_revision, &candidate)?;
            transaction.reconcile()?;
            publish_versioned_replacement_root(
                transaction.layout,
                transaction.trusted_root,
                &transaction.legacy,
                &candidate,
                system_material()?.root_nonce,
                || {
                    transaction
                        .validate_publication_candidate(exact_current.root_revision, &candidate)?;
                    publication_guard()
                },
            )?;
            Ok(proposed.clone())
        })
    }

    pub(super) fn commit_v3_root_exact_current_opened(
        root: &TrustedAuthorityRoot,
        exact_current: &StateRootV3,
        proposed: &StateRootV3,
        mut publication_guard: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<StateRootV3, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root, |transaction| {
            let VersionedStateRoot::V3(locked) = &transaction.root else {
                return Err(BootstrapError("A1.2b mutation requires strict StateRootV3"));
            };
            if locked.as_ref() != exact_current {
                return Err(BootstrapError(
                    "locked V3 authority root differs from exact observed root",
                ));
            }
            let candidate = VersionedStateRoot::V3(Box::new(proposed.clone()));
            transaction.validate_publication_candidate(exact_current.root_revision, &candidate)?;
            transaction.reconcile()?;
            publish_versioned_replacement_root(
                transaction.layout,
                transaction.trusted_root,
                &transaction.legacy,
                &candidate,
                system_material()?.root_nonce,
                || {
                    transaction
                        .validate_publication_candidate(exact_current.root_revision, &candidate)?;
                    publication_guard()
                },
            )?;
            Ok(proposed.clone())
        })
    }

    pub(super) fn reserve_retained_worker_registration_opened(
        root_handle: &TrustedAuthorityRoot,
        input: &RetainedWorkerReservationInputV1,
        build_worker: impl Fn(
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &crate::execution::agent_runtime::host_session_authority::schema::WorldBindingV1,
        ) -> Result<Vec<u8>, &'static str>,
    ) -> Result<RetainedWorkerReservationV1, BootstrapError> {
        reserve_retained_worker_registration_opened_with(
            root_handle,
            input,
            None,
            None,
            build_worker,
        )
    }

    fn retained_v2_view(root: &VersionedStateRoot) -> Result<Cow<'_, StateRootV2>, BootstrapError> {
        match root {
            VersionedStateRoot::V2(root) => Ok(Cow::Borrowed(root)),
            VersionedStateRoot::V3(root) => Ok(Cow::Owned(root.preserved_v2_view())),
            VersionedStateRoot::V1(_) => Err(BootstrapError(
                "retained authority requires strict StateRootV2 or StateRootV3",
            )),
        }
    }

    fn retained_versioned_candidate(
        current: &VersionedStateRoot,
        proposed: StateRootV2,
    ) -> Result<VersionedStateRoot, BootstrapError> {
        match current {
            VersionedStateRoot::V2(_) => Ok(VersionedStateRoot::V2(proposed)),
            VersionedStateRoot::V3(current) => {
                let mut candidate = current.clone();
                candidate.root_revision = proposed.root_revision;
                candidate.active_commitment_key_id = proposed.active_commitment_key_id;
                candidate.commitment_key_registry = proposed.commitment_key_registry;
                candidate.greenfield_namespace_certificate =
                    proposed.greenfield_namespace_certificate;
                candidate.session_namespace_map = proposed.session_namespace_map;
                candidate.transition_intent_map = proposed.transition_intent_map;
                candidate.issuer_request_index = proposed.issuer_request_index;
                candidate.application_journal = proposed.application_journal;
                candidate.retained_worker_registration_request_index =
                    proposed.retained_worker_registration_request_index;
                candidate.retained_worker_registration_journal =
                    proposed.retained_worker_registration_journal;
                candidate.object_index = proposed.object_index;
                Ok(VersionedStateRoot::V3(candidate))
            }
            VersionedStateRoot::V1(_) => Err(BootstrapError(
                "retained authority requires strict StateRootV2 or StateRootV3",
            )),
        }
    }

    fn validate_retained_v3_semantics_and_storage(
        layout: &StoreLayout<'_>,
        root: &StateRootV3,
    ) -> Result<(), BootstrapError> {
        // Only the registration writer needs the complete cross-owner
        // uniqueness proof. A normal read only expands its named owner.
        let mut complete;
        let root = if root.current_v31.branches.len() != root.current_v31.claims.len() {
            complete = root.clone();
            layout
                .load_owner_claims(&mut complete, None)
                .map_err(|_| BootstrapError("retained publication owner mismatch"))?;
            &complete
        } else {
            root
        };
        super::super::facade::validate_v3_schema_and_exact_history_with_reader(root, |reference| {
            let bytes = layout
                .read_object_bytes(reference)
                .map_err(|error| error.to_string())?;
            verify_object_bytes(layout, root, reference, &bytes, None, false)
                .map_err(|error| error.to_string())?;
            Ok(bytes)
        })
        .map_err(|_| {
            BootstrapError("authenticate complete retained V3 schema and authority history")
        })?;
        layout
            .validate_existing_keys_v3(root)
            .map_err(|_| BootstrapError("validate retained V3 commitment keys"))?;
        layout
            .validate_existing_objects_v3(root, false)
            .map_err(|_| BootstrapError("validate retained V3 authority objects"))?;
        layout
            .validate_reachable_objects_v3_with_external_start_ancestry(root)
            .map_err(|_| BootstrapError("validate retained V3 object reachability"))
    }

    fn validate_retained_v3_publication_candidate(
        transaction: &VersionedSemanticTransaction<'_, '_>,
        expected_root_revision: u64,
        candidate: &VersionedStateRoot,
    ) -> Result<(), BootstrapError> {
        let VersionedStateRoot::V3(candidate) = candidate else {
            return transaction.validate_publication_candidate(expected_root_revision, candidate);
        };
        transaction
            .trusted_root
            .revalidate()
            .map_err(|_| BootstrapError("revalidate trusted root for retained V3 candidate"))?;
        transaction.require_expected_root(expected_root_revision)?;
        let current = transaction
            .layout
            .read_existing_versioned_without_reconciliation(transaction.root.bootstrap_home())
            .map_err(|_| BootstrapError("reread locked root for retained V3 candidate"))?;
        if current != transaction.root
            || !matches!(&current, VersionedStateRoot::V3(base) if candidate.current_v31 == base.current_v31)
            || candidate.root_revision
                != expected_root_revision
                    .checked_add(1)
                    .ok_or(BootstrapError("retained V3 root revision overflow"))?
            || candidate.authority_store_id != current.authority_store_id()
            || &candidate.bootstrap_home != current.bootstrap_home()
            || &candidate.greenfield_namespace_certificate
                != current.greenfield_namespace_certificate()
            || !matches!(current, VersionedStateRoot::V3(_))
        {
            return Err(BootstrapError(
                "retained V3 publication identity or revision is invalid",
            ));
        }
        // Each publication checkpoint authenticates the locked base above and
        // the proposed graph below. Recheck physical identity across validation.
        transaction
            .legacy
            .revalidate(transaction.layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy state for retained V3 candidate"))?;
        transaction
            .trusted_root
            .revalidate()
            .map_err(|_| BootstrapError("revalidate trusted root after retained V3 candidate"))?;
        validate_retained_v3_semantics_and_storage(transaction.layout, candidate)?;
        let bytes = transaction
            .layout
            .read_versioned_root_bytes()
            .map_err(|_| BootstrapError("reread retained V3 locked root after validation"))?;
        let decoded = VersionedStateRoot::decode(&bytes)
            .map_err(|_| BootstrapError("decode retained base"))?;
        if transaction
            .layout
            .open_current(decoded)
            .map_err(|_| BootstrapError("authenticate retained base"))?
            != current
        {
            return Err(BootstrapError(
                "locked authority root changed during retained V3 validation",
            ));
        }
        transaction
            .legacy
            .revalidate(transaction.layout.bootstrap)
            .map_err(|_| BootstrapError("legacy state changed during retained V3 validation"))
    }

    #[cfg(test)]
    pub(super) fn reserve_retained_worker_registration_at_opened(
        root_handle: &TrustedAuthorityRoot,
        input: &RetainedWorkerReservationInputV1,
        registered_at: TimestampV1,
        crash_point: Option<RetainedReservationCrashPointV1>,
        build_worker: impl Fn(
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &crate::execution::agent_runtime::host_session_authority::schema::WorldBindingV1,
        ) -> Result<Vec<u8>, &'static str>,
    ) -> Result<RetainedWorkerReservationV1, BootstrapError> {
        reserve_retained_worker_registration_opened_with(
            root_handle,
            input,
            Some(registered_at),
            crash_point,
            build_worker,
        )
    }

    fn reserve_retained_worker_registration_opened_with(
        root_handle: &TrustedAuthorityRoot,
        input: &RetainedWorkerReservationInputV1,
        registered_at_override: Option<TimestampV1>,
        crash_point: Option<RetainedReservationCrashPointV1>,
        build_worker: impl Fn(
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &crate::execution::agent_runtime::host_session_authority::schema::WorldBindingV1,
        ) -> Result<Vec<u8>, &'static str>,
    ) -> Result<RetainedWorkerReservationV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root_handle, |transaction| {
            let versioned_root = &transaction.root;
            let root = retained_v2_view(versioned_root)?;
            if input.issuer_request_id.is_empty()
                || !input
                    .issuer_request_id
                    .starts_with("retained-worker-registration:")
                || input.issuer_request_id == "retained-worker-registration:"
                || input.orchestration_session_id.is_empty()
                || input.retained_participant_id.is_empty()
                || input.expected_authority_revision == 0
            {
                return Err(BootstrapError(
                    "retained registration input identity is invalid",
                ));
            }
            let descriptor: AgentDescriptorHashInputV1 =
                canonical_json::from_slice(&input.descriptor_bytes)
                    .map_err(|_| BootstrapError("decode retained descriptor bytes"))?;
            let resume: ResumeHandleHashInputV1 =
                canonical_json::from_slice(&input.resume_handle_bytes)
                    .map_err(|_| BootstrapError("decode retained resume bytes"))?;
            if descriptor.schema_version != 1
                || descriptor.descriptor.schema_version != 1
                || descriptor.descriptor.execution_scope != AgentExecutionScopeV1::World
                || resume.schema_version != 1
                || resume.orchestration_session_id != input.orchestration_session_id
                || resume.participant_id != input.retained_participant_id
                || resume.backend_id != descriptor.descriptor.backend_id
                || resume.protocol != descriptor.descriptor.protocol
            {
                return Err(BootstrapError(
                    "retained descriptor and resume plan disagree",
                ));
            }
            let descriptor_commitment = canonical_commitment_for_kind(
                AuthorityObjectKindV1::AgentDescriptor,
                &input.descriptor_bytes,
            )?;
            let resume_handle_commitment = canonical_commitment_for_kind(
                AuthorityObjectKindV1::ResumeHandle,
                &input.resume_handle_bytes,
            )?;

            if let Some(existing) = root
                .retained_worker_registration_request_index
                .get(&input.issuer_request_id)
            {
                let descriptor_ref = reserved_ref(
                    &existing.descriptor_ref_id,
                    AuthorityObjectKindV1::AgentDescriptor,
                    &existing.descriptor_commitment,
                );
                let resume_handle_ref = reserved_ref(
                    &existing.resume_handle_ref_id,
                    AuthorityObjectKindV1::ResumeHandle,
                    &existing.resume_handle_commitment,
                );
                let retained_worker_ref = reserved_ref(
                    &existing.retained_worker_ref_id,
                    AuthorityObjectKindV1::RetainedWorker,
                    &existing.retained_worker_commitment,
                );
                let worker_bytes = build_worker(
                    &descriptor_ref,
                    &resume_handle_ref,
                    &existing.current_policy_ref,
                    &existing.world_binding,
                )
                .map_err(BootstrapError)?;
                let worker_commitment = canonical_commitment_for_kind(
                    AuthorityObjectKindV1::RetainedWorker,
                    &worker_bytes,
                )?;
                if root.authority_store_id != input.expected_authority_store_id
                    || existing.orchestration_session_id != input.orchestration_session_id
                    || existing.authority_revision_before != input.expected_authority_revision
                    || existing.authority_record_commitment_before
                        != input.expected_authority_commitment
                    || existing.retained_participant_id != input.retained_participant_id
                    || existing.descriptor_commitment != descriptor_commitment
                    || existing.resume_handle_commitment != resume_handle_commitment
                    || existing.retained_worker_commitment != worker_commitment
                    || registered_at_override
                        .as_ref()
                        .is_some_and(|registered_at| registered_at != &existing.registered_at)
                {
                    return Err(BootstrapError(
                        "retained registration retry changed reserved bytes or scope",
                    ));
                }
                validate_reserved_graph(
                    transaction.layout,
                    &root,
                    existing,
                    &descriptor_ref,
                    &input.descriptor_bytes,
                    &resume_handle_ref,
                    &input.resume_handle_bytes,
                    &retained_worker_ref,
                    &worker_bytes,
                )?;
                if matches!(
                    existing.state,
                    RetainedWorkerAuthorityRegistrationRequestStateV1::Reserved
                ) {
                    validate_reservation_authority(&root, input)?;
                }
                transaction.reconcile()?;
                return Ok(RetainedWorkerReservationV1 {
                    request: existing.clone(),
                    descriptor_ref,
                    resume_handle_ref,
                    retained_worker_ref,
                    descriptor_bytes: input.descriptor_bytes.clone(),
                    resume_handle_bytes: input.resume_handle_bytes.clone(),
                    retained_worker_bytes: worker_bytes,
                    joined: true,
                });
            }

            validate_reservation_authority(&root, input)?;
            if root
                .issuer_request_index
                .contains_key(&input.issuer_request_id)
                || root
                    .retained_worker_registration_request_index
                    .values()
                    .any(|request| request.retained_participant_id == input.retained_participant_id)
            {
                return Err(BootstrapError(
                    "retained registration issuer or participant is already reserved",
                ));
            }
            let SessionNamespaceRecordV1::Authority(authority) = root
                .session_namespace_map
                .get(&input.orchestration_session_id)
                .ok_or(BootstrapError("retained registration session is absent"))?
            else {
                return Err(BootstrapError(
                    "retained registration session has no durable authority",
                ));
            };
            if authority
                .authoritative_participant_lineage
                .contains(&input.retained_participant_id)
            {
                return Err(BootstrapError(
                    "retained participant already belongs to authority lineage",
                ));
            }
            let current_policy_ref = authority.current_policy_ref.clone().ok_or(BootstrapError(
                "retained registration requires current policy",
            ))?;
            let world_binding = authority.world_binding.clone().ok_or(BootstrapError(
                "retained registration requires exact world binding",
            ))?;
            let mut allocated_ref_ids = std::collections::BTreeSet::new();
            let descriptor_ref = allocate_reserved_canonical_ref(
                transaction.layout,
                &root,
                AuthorityObjectKindV1::AgentDescriptor,
                &input.descriptor_bytes,
                &allocated_ref_ids,
            )?;
            allocated_ref_ids.insert(descriptor_ref.ref_id.clone());
            let resume_handle_ref = allocate_reserved_canonical_ref(
                transaction.layout,
                &root,
                AuthorityObjectKindV1::ResumeHandle,
                &input.resume_handle_bytes,
                &allocated_ref_ids,
            )?;
            allocated_ref_ids.insert(resume_handle_ref.ref_id.clone());
            let worker_bytes = build_worker(
                &descriptor_ref,
                &resume_handle_ref,
                &current_policy_ref,
                &world_binding,
            )
            .map_err(BootstrapError)?;
            let retained_worker_ref = allocate_reserved_canonical_ref(
                transaction.layout,
                &root,
                AuthorityObjectKindV1::RetainedWorker,
                &worker_bytes,
                &allocated_ref_ids,
            )?;
            let registration_id = allocate_registration_id(&root)?;
            let registered_at = match &registered_at_override {
                Some(value) => value.clone(),
                None => system_timestamp()?,
            };
            let request = RetainedWorkerAuthorityRegistrationRequestV1 {
                schema_version: 1,
                issuer_request_id: input.issuer_request_id.clone(),
                registration_id,
                orchestration_session_id: input.orchestration_session_id.clone(),
                authority_revision_before: input.expected_authority_revision,
                authority_record_commitment_before: input.expected_authority_commitment.clone(),
                retained_participant_id: input.retained_participant_id.clone(),
                descriptor_ref_id: descriptor_ref.ref_id.clone(),
                descriptor_commitment: descriptor_ref.commitment.clone(),
                resume_handle_ref_id: resume_handle_ref.ref_id.clone(),
                resume_handle_commitment: resume_handle_ref.commitment.clone(),
                retained_worker_ref_id: retained_worker_ref.ref_id.clone(),
                retained_worker_commitment: retained_worker_ref.commitment.clone(),
                current_policy_ref,
                world_binding,
                registered_at,
                state: RetainedWorkerAuthorityRegistrationRequestStateV1::Reserved,
            };
            validate_reserved_graph(
                transaction.layout,
                &root,
                &request,
                &descriptor_ref,
                &input.descriptor_bytes,
                &resume_handle_ref,
                &input.resume_handle_bytes,
                &retained_worker_ref,
                &worker_bytes,
            )?;
            let mut proposed = root.as_ref().clone();
            proposed.root_revision = proposed.root_revision.checked_add(1).ok_or(
                BootstrapError("retained reservation root revision overflow"),
            )?;
            proposed
                .retained_worker_registration_request_index
                .insert(input.issuer_request_id.clone(), request.clone());
            let candidate = retained_versioned_candidate(versioned_root, proposed)?;
            validate_retained_v3_publication_candidate(
                transaction,
                root.root_revision,
                &candidate,
            )?;
            transaction.reconcile()?;
            publish_versioned_replacement_root(
                transaction.layout,
                transaction.trusted_root,
                &transaction.legacy,
                &candidate,
                system_material()?.root_nonce,
                || {
                    validate_retained_v3_publication_candidate(
                        transaction,
                        root.root_revision,
                        &candidate,
                    )?;
                    if crash_point == Some(RetainedReservationCrashPointV1::BeforeRootPublication) {
                        return Err(BootstrapError(
                            "injected crash before retained reservation publication",
                        ));
                    }
                    Ok(())
                },
            )?;
            if crash_point == Some(RetainedReservationCrashPointV1::AfterRootPublication) {
                return Err(BootstrapError(
                    "injected crash after retained reservation publication",
                ));
            }
            Ok(RetainedWorkerReservationV1 {
                request,
                descriptor_ref,
                resume_handle_ref,
                retained_worker_ref,
                descriptor_bytes: input.descriptor_bytes.clone(),
                resume_handle_bytes: input.resume_handle_bytes.clone(),
                retained_worker_bytes: worker_bytes,
                joined: false,
            })
        })
    }

    pub(super) fn publish_reserved_retained_object_opened(
        root_handle: &TrustedAuthorityRoot,
        reserved: &RetainedWorkerReservationV1,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root_handle, |transaction| {
            let root = retained_v2_view(&transaction.root)?;
            let persisted = root
                .retained_worker_registration_request_index
                .get(&reserved.request.issuer_request_id)
                .filter(|persisted| *persisted == &reserved.request)
                .ok_or(BootstrapError(
                    "retained object publication has no exact reservation",
                ))?;
            if !matches!(
                persisted.state,
                RetainedWorkerAuthorityRegistrationRequestStateV1::Reserved
            ) {
                return Err(BootstrapError(
                    "retained object publication reservation is not Reserved",
                ));
            }
            validate_reservation_authority(
                &root,
                &RetainedWorkerReservationInputV1 {
                    issuer_request_id: persisted.issuer_request_id.clone(),
                    orchestration_session_id: persisted.orchestration_session_id.clone(),
                    expected_authority_store_id: root.authority_store_id.clone(),
                    expected_authority_revision: persisted.authority_revision_before,
                    expected_authority_commitment: persisted
                        .authority_record_commitment_before
                        .clone(),
                    retained_participant_id: persisted.retained_participant_id.clone(),
                    descriptor_bytes: reserved.descriptor_bytes.clone(),
                    resume_handle_bytes: reserved.resume_handle_bytes.clone(),
                },
            )?;
            validate_reserved_graph(
                transaction.layout,
                &root,
                persisted,
                &reserved.descriptor_ref,
                &reserved.descriptor_bytes,
                &reserved.resume_handle_ref,
                &reserved.resume_handle_bytes,
                &reserved.retained_worker_ref,
                &reserved.retained_worker_bytes,
            )?;
            let expected_bytes = if reference == &reserved.descriptor_ref {
                &reserved.descriptor_bytes
            } else if reference == &reserved.resume_handle_ref {
                &reserved.resume_handle_bytes
            } else if reference == &reserved.retained_worker_ref {
                &reserved.retained_worker_bytes
            } else {
                return Err(BootstrapError(
                    "retained object is outside the exact reserved graph",
                ));
            };
            if bytes != expected_bytes {
                return Err(BootstrapError(
                    "retained object publication bytes differ from reservation",
                ));
            }
            validate_orphan_candidate(transaction.layout, root.as_ref(), reference, bytes, None)?;
            transaction.reconcile()?;
            publish_or_join_orphan(
                transaction.layout,
                root.as_ref(),
                reference,
                bytes,
                None,
                system_material()?.key_nonce,
            )
        })
    }

    pub(super) fn apply_reserved_retained_worker_registration_opened(
        root_handle: &TrustedAuthorityRoot,
        reserved: &RetainedWorkerReservationV1,
    ) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
        apply_reserved_retained_worker_registration_opened_with(root_handle, reserved, None)
    }

    #[cfg(test)]
    pub(super) fn apply_reserved_retained_worker_registration_with_crash_point_opened(
        root_handle: &TrustedAuthorityRoot,
        reserved: &RetainedWorkerReservationV1,
        crash_point: RetainedApplicationCrashPointV1,
    ) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
        apply_reserved_retained_worker_registration_opened_with(
            root_handle,
            reserved,
            Some(crash_point),
        )
    }

    fn apply_reserved_retained_worker_registration_opened_with(
        root_handle: &TrustedAuthorityRoot,
        reserved: &RetainedWorkerReservationV1,
        crash_point: Option<RetainedApplicationCrashPointV1>,
    ) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
        with_opened_existing_versioned_semantic_preflight(root_handle, |transaction| {
            let versioned_root = &transaction.root;
            let root = retained_v2_view(versioned_root)?;
            let persisted = root
                .retained_worker_registration_request_index
                .get(&reserved.request.issuer_request_id)
                .ok_or(BootstrapError(
                    "retained authority application has no reservation",
                ))?;
            let mut expected_request = reserved.request.clone();
            expected_request.state = persisted.state.clone();
            if &expected_request != persisted {
                return Err(BootstrapError(
                    "retained authority application reservation is inexact",
                ));
            }
            validate_reserved_graph(
                transaction.layout,
                &root,
                persisted,
                &reserved.descriptor_ref,
                &reserved.descriptor_bytes,
                &reserved.resume_handle_ref,
                &reserved.resume_handle_bytes,
                &reserved.retained_worker_ref,
                &reserved.retained_worker_bytes,
            )?;
            for (reference, expected_bytes) in [
                (
                    &reserved.descriptor_ref,
                    reserved.descriptor_bytes.as_slice(),
                ),
                (
                    &reserved.resume_handle_ref,
                    reserved.resume_handle_bytes.as_slice(),
                ),
                (
                    &reserved.retained_worker_ref,
                    reserved.retained_worker_bytes.as_slice(),
                ),
            ] {
                let actual = transaction
                    .layout
                    .read_object_bytes(reference)
                    .map_err(|_| BootstrapError("read reserved retained object"))?;
                if actual != expected_bytes {
                    return Err(BootstrapError(
                        "reserved retained object bytes changed before application",
                    ));
                }
                verify_object_bytes(
                    transaction.layout,
                    root.as_ref(),
                    reference,
                    &actual,
                    None,
                    false,
                )?;
            }
            if matches!(
                persisted.state,
                RetainedWorkerAuthorityRegistrationRequestStateV1::Applied { .. }
            ) {
                let registration = root
                    .retained_worker_registration_journal
                    .get(&persisted.registration_id)
                    .ok_or(BootstrapError(
                        "applied retained registration has no exact journal",
                    ))?;
                return Ok(RetainedWorkerApplicationV1 {
                    registration: registration.clone(),
                    joined: true,
                });
            }
            validate_reservation_authority(
                &root,
                &RetainedWorkerReservationInputV1 {
                    issuer_request_id: persisted.issuer_request_id.clone(),
                    orchestration_session_id: persisted.orchestration_session_id.clone(),
                    expected_authority_store_id: root.authority_store_id.clone(),
                    expected_authority_revision: persisted.authority_revision_before,
                    expected_authority_commitment: persisted
                        .authority_record_commitment_before
                        .clone(),
                    retained_participant_id: persisted.retained_participant_id.clone(),
                    descriptor_bytes: reserved.descriptor_bytes.clone(),
                    resume_handle_bytes: reserved.resume_handle_bytes.clone(),
                },
            )?;
            let SessionNamespaceRecordV1::Authority(current_authority) = root
                .session_namespace_map
                .get(&persisted.orchestration_session_id)
                .ok_or(BootstrapError("retained application authority is absent"))?
            else {
                return Err(BootstrapError(
                    "retained application authority record is not durable",
                ));
            };
            if current_authority.current_policy_ref.as_ref() != Some(&persisted.current_policy_ref)
                || current_authority.world_binding.as_ref() != Some(&persisted.world_binding)
                || current_authority
                    .authoritative_participant_lineage
                    .contains(&persisted.retained_participant_id)
                || current_authority
                    .retained_worker_refs
                    .contains(&reserved.retained_worker_ref)
                || current_authority.updated_at.as_str() > persisted.registered_at.as_str()
            {
                return Err(BootstrapError(
                    "retained application authority inputs are no longer exact",
                ));
            }

            let mut next_authority = current_authority.as_ref().clone();
            next_authority.authority_revision = next_authority
                .authority_revision
                .checked_add(1)
                .ok_or(BootstrapError("retained authority revision overflow"))?;
            next_authority
                .authoritative_participant_lineage
                .push(persisted.retained_participant_id.clone());
            next_authority
                .retained_worker_refs
                .push(reserved.retained_worker_ref.clone());
            next_authority.updated_at = persisted.registered_at.clone();
            let authoritative_lineage_commitment_after =
                AuthorityObjectCommitmentV1::CanonicalSha256 {
                    digest_hex: canonical_sha256(&AuthoritativeLineageHashInputV1 {
                        schema_version: 1,
                        orchestration_session_id: persisted.orchestration_session_id.clone(),
                        participant_ids: next_authority.authoritative_participant_lineage.clone(),
                    })
                    .map_err(|_| BootstrapError("commit retained authority lineage"))?,
                };
            let authority_record_commitment_after =
                canonical_authority_commitment(&next_authority)?;
            let registration = RetainedWorkerAuthorityRegistrationV1 {
                schema_version: 1,
                issuer_request_id: persisted.issuer_request_id.clone(),
                registration_id: persisted.registration_id.clone(),
                orchestration_session_id: persisted.orchestration_session_id.clone(),
                authority_revision_before: persisted.authority_revision_before,
                authority_record_commitment_before: persisted
                    .authority_record_commitment_before
                    .clone(),
                authority_revision_after: next_authority.authority_revision,
                authority_record_commitment_after: authority_record_commitment_after.clone(),
                retained_participant_id: persisted.retained_participant_id.clone(),
                authoritative_lineage_commitment_after,
                descriptor_ref: reserved.descriptor_ref.clone(),
                resume_handle_ref: reserved.resume_handle_ref.clone(),
                retained_worker_ref: reserved.retained_worker_ref.clone(),
                current_policy_ref: persisted.current_policy_ref.clone(),
                world_binding: persisted.world_binding.clone(),
                registered_at: persisted.registered_at.clone(),
            };

            let mut proposed = root.as_ref().clone();
            proposed.root_revision = proposed.root_revision.checked_add(1).ok_or(
                BootstrapError("retained application root revision overflow"),
            )?;
            proposed.session_namespace_map.insert(
                persisted.orchestration_session_id.clone(),
                SessionNamespaceRecordV1::Authority(Box::new(next_authority)),
            );
            for (reference, bytes) in [
                (
                    &reserved.descriptor_ref,
                    reserved.descriptor_bytes.as_slice(),
                ),
                (
                    &reserved.resume_handle_ref,
                    reserved.resume_handle_bytes.as_slice(),
                ),
                (
                    &reserved.retained_worker_ref,
                    reserved.retained_worker_bytes.as_slice(),
                ),
            ] {
                insert_retained_present_index(&mut proposed, reference, bytes.len() as u64)?;
            }
            let next_request = proposed
                .retained_worker_registration_request_index
                .get_mut(&persisted.issuer_request_id)
                .ok_or(BootstrapError(
                    "retained reservation disappeared during application",
                ))?;
            next_request.state = RetainedWorkerAuthorityRegistrationRequestStateV1::Applied {
                authority_revision_after: registration.authority_revision_after,
                authority_record_commitment_after,
            };
            if proposed
                .retained_worker_registration_journal
                .insert(registration.registration_id.clone(), registration.clone())
                .is_some()
            {
                return Err(BootstrapError(
                    "retained registration journal identity already exists",
                ));
            }
            let candidate = retained_versioned_candidate(versioned_root, proposed)?;
            validate_retained_v3_publication_candidate(
                transaction,
                root.root_revision,
                &candidate,
            )?;
            transaction.reconcile()?;
            publish_versioned_replacement_root(
                transaction.layout,
                transaction.trusted_root,
                &transaction.legacy,
                &candidate,
                system_material()?.root_nonce,
                || {
                    validate_retained_v3_publication_candidate(
                        transaction,
                        root.root_revision,
                        &candidate,
                    )?;
                    if crash_point == Some(RetainedApplicationCrashPointV1::BeforeRootPublication) {
                        return Err(BootstrapError(
                            "injected crash before retained authority root publication",
                        ));
                    }
                    Ok(())
                },
            )?;
            if crash_point == Some(RetainedApplicationCrashPointV1::AfterRootPublication) {
                return Err(BootstrapError(
                    "injected crash after retained authority root publication",
                ));
            }
            Ok(RetainedWorkerApplicationV1 {
                registration,
                joined: false,
            })
        })
    }

    fn insert_retained_present_index(
        root: &mut StateRootV2,
        reference: &AuthorityObjectRefV1,
        byte_length: u64,
    ) -> Result<(), BootstrapError> {
        let entry = AuthorityObjectIndexEntryV1 {
            schema_version: 1,
            ref_id: reference.ref_id.clone(),
            object_kind: reference.object_kind,
            object_schema_version: reference.schema_version,
            byte_length,
            storage_state: AuthorityObjectStorageStateV1::Present,
        };
        match root
            .object_index
            .insert(reference.ref_id.clone(), entry.clone())
        {
            None => Ok(()),
            Some(existing) if existing == entry => Ok(()),
            Some(_) => Err(BootstrapError(
                "retained object index conflicts with existing authority",
            )),
        }
    }

    fn validate_reservation_authority(
        root: &StateRootV2,
        input: &RetainedWorkerReservationInputV1,
    ) -> Result<(), BootstrapError> {
        if root.authority_store_id != input.expected_authority_store_id {
            return Err(BootstrapError(
                "retained registration authority store is inexact",
            ));
        }
        let SessionNamespaceRecordV1::Authority(authority) = root
            .session_namespace_map
            .get(&input.orchestration_session_id)
            .ok_or(BootstrapError("retained registration authority is absent"))?
        else {
            return Err(BootstrapError(
                "retained registration authority record is not durable",
            ));
        };
        let commitment = canonical_authority_commitment(authority)?;
        if authority.authority_revision != input.expected_authority_revision
            || commitment != input.expected_authority_commitment
        {
            return Err(BootstrapError(
                "retained registration expected authority is stale",
            ));
        }
        Ok(())
    }

    fn canonical_authority_commitment(
        authority: &crate::execution::agent_runtime::host_session_authority::store_schema::DurableSessionAuthorityV1,
    ) -> Result<AuthorityObjectCommitmentV1, BootstrapError> {
        canonical_sha256(&DurableSessionAuthorityHashInputV1 {
            schema_version: authority.schema_version,
            orchestration_session_id: authority.orchestration_session_id.clone(),
            shell_trace_session_id: authority.shell_trace_session_id.clone(),
            authority_revision: authority.authority_revision,
            origin: authority.origin.clone(),
            authoritative_participant_lineage: authority.authoritative_participant_lineage.clone(),
            active_authoritative_participant_id: authority
                .active_authoritative_participant_id
                .clone(),
            workspace_binding: authority.workspace_binding.clone(),
            world_binding: authority.world_binding.clone(),
            host_attach_contract_ref: authority.host_attach_contract_ref.clone(),
            retained_worker_refs: authority.retained_worker_refs.clone(),
            internal_resume_handle_refs: authority.internal_resume_handle_refs.clone(),
            lifecycle_posture: authority.lifecycle_posture,
            current_policy_ref: authority.current_policy_ref.clone(),
            current_policy_revision: authority.current_policy_revision.clone(),
        })
        .map(|digest_hex| AuthorityObjectCommitmentV1::CanonicalSha256 { digest_hex })
        .map_err(|_| BootstrapError("commit retained registration authority"))
    }

    fn canonical_commitment_for_kind(
        kind: AuthorityObjectKindV1,
        bytes: &[u8],
    ) -> Result<AuthorityObjectCommitmentV1, BootstrapError> {
        canonical_digest(kind, bytes)
            .map(|digest_hex| AuthorityObjectCommitmentV1::CanonicalSha256 { digest_hex })
    }

    fn reserved_ref(
        ref_id: &str,
        object_kind: AuthorityObjectKindV1,
        commitment: &AuthorityObjectCommitmentV1,
    ) -> AuthorityObjectRefV1 {
        AuthorityObjectRefV1 {
            ref_id: ref_id.to_owned(),
            object_kind,
            schema_version: 1,
            commitment: commitment.clone(),
        }
    }

    fn allocate_reserved_canonical_ref(
        layout: &StoreLayout<'_>,
        root: &StateRootV2,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        allocated_ref_ids: &std::collections::BTreeSet<String>,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        let commitment = canonical_commitment_for_kind(object_kind, bytes)?;
        let mut random = rand::rngs::OsRng;
        for _ in 0..32 {
            let mut entropy = [0_u8; 16];
            random.fill_bytes(&mut entropy);
            let reference = reserved_ref(&object_ref_id(entropy), object_kind, &commitment);
            let reserved = root
                .retained_worker_registration_request_index
                .values()
                .any(|request| {
                    request.descriptor_ref_id == reference.ref_id
                        || request.resume_handle_ref_id == reference.ref_id
                        || request.retained_worker_ref_id == reference.ref_id
                });
            if !root.object_index.contains_key(&reference.ref_id)
                && !reserved
                && !allocated_ref_ids.contains(&reference.ref_id)
                && reserved_object_ref_id_is_globally_absent(layout, &reference.ref_id)?
            {
                return Ok(reference);
            }
        }
        Err(BootstrapError(
            "unable to allocate collision-free retained object ID",
        ))
    }

    fn allocate_registration_id(root: &StateRootV2) -> Result<String, BootstrapError> {
        let mut random = rand::rngs::OsRng;
        for _ in 0..32 {
            let mut entropy = [0_u8; 16];
            random.fill_bytes(&mut entropy);
            let candidate = format!("rr_{}", nonce(entropy));
            if !root
                .retained_worker_registration_request_index
                .values()
                .any(|request| request.registration_id == candidate)
                && !root
                    .retained_worker_registration_journal
                    .contains_key(&candidate)
            {
                return Ok(candidate);
            }
        }
        Err(BootstrapError(
            "unable to allocate collision-free retained registration ID",
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn validate_reserved_graph(
        layout: &StoreLayout<'_>,
        root: &StateRootV2,
        request: &RetainedWorkerAuthorityRegistrationRequestV1,
        descriptor_ref: &AuthorityObjectRefV1,
        descriptor_bytes: &[u8],
        resume_handle_ref: &AuthorityObjectRefV1,
        resume_handle_bytes: &[u8],
        retained_worker_ref: &AuthorityObjectRefV1,
        retained_worker_bytes: &[u8],
    ) -> Result<(), BootstrapError> {
        verify_object_bytes(layout, root, descriptor_ref, descriptor_bytes, None, false)?;
        verify_object_bytes(
            layout,
            root,
            resume_handle_ref,
            resume_handle_bytes,
            None,
            false,
        )?;
        verify_object_bytes(
            layout,
            root,
            retained_worker_ref,
            retained_worker_bytes,
            None,
            false,
        )?;
        let descriptor: AgentDescriptorHashInputV1 =
            canonical_json::from_slice(descriptor_bytes)
                .map_err(|_| BootstrapError("decode reserved retained descriptor"))?;
        let resume: ResumeHandleHashInputV1 = canonical_json::from_slice(resume_handle_bytes)
            .map_err(|_| BootstrapError("decode reserved retained resume handle"))?;
        let worker: RetainedWorkerObjectHashInputV1 =
            canonical_json::from_slice(retained_worker_bytes)
                .map_err(|_| BootstrapError("decode reserved retained worker"))?;
        if descriptor_ref.ref_id != request.descriptor_ref_id
            || descriptor_ref.commitment != request.descriptor_commitment
            || resume_handle_ref.ref_id != request.resume_handle_ref_id
            || resume_handle_ref.commitment != request.resume_handle_commitment
            || retained_worker_ref.ref_id != request.retained_worker_ref_id
            || retained_worker_ref.commitment != request.retained_worker_commitment
            || descriptor.descriptor.execution_scope != AgentExecutionScopeV1::World
            || resume.orchestration_session_id != request.orchestration_session_id
            || resume.participant_id != request.retained_participant_id
            || resume.backend_id != descriptor.descriptor.backend_id
            || resume.protocol != descriptor.descriptor.protocol
            || worker.orchestration_session_id != request.orchestration_session_id
            || worker.participant_id != request.retained_participant_id
            || worker.world_binding != request.world_binding
            || worker.descriptor_ref != *descriptor_ref
            || worker.resume_handle_ref != *resume_handle_ref
            || worker.policy_ref != request.current_policy_ref
        {
            return Err(BootstrapError("reserved retained object graph is inexact"));
        }
        Ok(())
    }

    fn system_timestamp() -> Result<TimestampV1, BootstrapError> {
        TimestampV1::parse(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true))
            .map_err(|_| BootstrapError("sample retained registration timestamp"))
    }

    fn generated_object_ref_v2(
        layout: &StoreLayout<'_>,
        root: &StateRootV2,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        let commitment = if let Some(domain) = sensitive_domain(object_kind) {
            let context =
                context.ok_or(BootstrapError("sensitive object parent context is missing"))?;
            let record = root
                .commitment_key_registry
                .get(&root.active_commitment_key_id)
                .filter(|record| record.state == AuthorityStoreCommitmentKeyStateV1::Active)
                .ok_or(BootstrapError("active commitment key is unavailable"))?;
            let key = layout
                .keys
                .open_file(&format!("{}.key", record.key_id))
                .map_err(|_| BootstrapError("open active commitment key"))?;
            let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
                &key.read_all()
                    .map_err(|_| BootstrapError("read active commitment key"))?,
            )
            .map_err(|_| BootstrapError("decode active commitment key"))?;
            AuthorityObjectCommitmentV1::StoreHmacSha256 {
                key_id: record.key_id.clone(),
                domain: String::from_utf8(domain.as_bytes().to_vec())
                    .map_err(|_| BootstrapError("sensitive object domain is invalid"))?,
                digest_hex: store_hmac_sha256(
                    &envelope.secret_key,
                    domain,
                    &root.authority_store_id,
                    &context.intent_id,
                    Some(&context.run_id),
                    bytes,
                )
                .map_err(|_| BootstrapError("commit sensitive object"))?,
            }
        } else {
            AuthorityObjectCommitmentV1::CanonicalSha256 {
                digest_hex: canonical_digest(object_kind, bytes)?,
            }
        };
        let mut random = rand::thread_rng();
        for _ in 0..32 {
            let mut entropy = [0_u8; 16];
            random.fill_bytes(&mut entropy);
            let reference = AuthorityObjectRefV1 {
                ref_id: object_ref_id(entropy),
                object_kind,
                schema_version: 1,
                commitment: commitment.clone(),
            };
            if !root.object_index.contains_key(&reference.ref_id) {
                return Ok(reference);
            }
        }
        Err(BootstrapError(
            "unable to allocate collision-free object ID",
        ))
    }

    fn generated_object_ref_v3(
        layout: &StoreLayout<'_>,
        root: &StateRootV3,
        object_kind: AuthorityObjectKindV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        let commitment = if let Some(domain) = sensitive_domain(object_kind) {
            let context =
                context.ok_or(BootstrapError("sensitive object parent context is missing"))?;
            let record = root
                .commitment_key_registry
                .get(&root.active_commitment_key_id)
                .filter(|record| record.state == AuthorityStoreCommitmentKeyStateV1::Active)
                .ok_or(BootstrapError("active commitment key is unavailable"))?;
            let key = layout
                .keys
                .open_file(&format!("{}.key", record.key_id))
                .map_err(|_| BootstrapError("open active commitment key"))?;
            let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
                &key.read_all()
                    .map_err(|_| BootstrapError("read active commitment key"))?,
            )
            .map_err(|_| BootstrapError("decode active commitment key"))?;
            AuthorityObjectCommitmentV1::StoreHmacSha256 {
                key_id: record.key_id.clone(),
                domain: String::from_utf8(domain.as_bytes().to_vec())
                    .map_err(|_| BootstrapError("sensitive object domain is invalid"))?,
                digest_hex: store_hmac_sha256(
                    &envelope.secret_key,
                    domain,
                    &root.authority_store_id,
                    &context.intent_id,
                    Some(&context.run_id),
                    bytes,
                )
                .map_err(|_| BootstrapError("commit sensitive object"))?,
            }
        } else {
            AuthorityObjectCommitmentV1::CanonicalSha256 {
                digest_hex: canonical_digest(object_kind, bytes)?,
            }
        };
        let mut random = rand::thread_rng();
        for _ in 0..32 {
            let mut entropy = [0_u8; 16];
            random.fill_bytes(&mut entropy);
            let reference = AuthorityObjectRefV1 {
                ref_id: object_ref_id(entropy),
                object_kind,
                schema_version: 1,
                commitment: commitment.clone(),
            };
            if !root.object_index.contains_key(&reference.ref_id) {
                return Ok(reference);
            }
        }
        Err(BootstrapError(
            "unable to allocate collision-free object ID",
        ))
    }

    pub(super) fn read_root(path: &std::path::Path) -> Result<StateRootV1, BootstrapError> {
        with_existing_semantic_preflight(path, |transaction| Ok(transaction.root.clone()))
    }

    pub(super) fn read_opened_root(
        root: &TrustedAuthorityRoot,
    ) -> Result<StateRootV1, BootstrapError> {
        with_opened_existing_semantic_preflight(root, |transaction| Ok(transaction.root.clone()))
    }

    pub(super) fn compare_and_swap_root(
        path: &std::path::Path,
        expected: &ExpectedRevisionsV1,
        proposed: &StateRootV1,
    ) -> Result<TransactionCommitOutcomeV1, BootstrapError> {
        compare_and_swap_root_with(path, expected, proposed, system_material()?.root_nonce)
    }

    pub(super) fn compare_and_swap_opened_root(
        root: &TrustedAuthorityRoot,
        expected: &ExpectedRevisionsV1,
        proposed: &StateRootV1,
    ) -> Result<TransactionCommitOutcomeV1, BootstrapError> {
        compare_and_swap_opened_root_with(root, expected, proposed, system_material()?.root_nonce)
    }

    pub(super) fn compare_and_swap_opened_root_exact_current(
        root: &TrustedAuthorityRoot,
        exact_current: &StateRootV1,
        expected: &ExpectedRevisionsV1,
        proposed: &StateRootV1,
    ) -> Result<TransactionCommitOutcomeV1, BootstrapError> {
        compare_and_swap_opened_root_with_exact_current(
            root,
            Some(exact_current),
            expected,
            proposed,
            system_material()?.root_nonce,
        )
    }

    pub(super) fn begin_legacy_state_store_transaction(
        path: &std::path::Path,
    ) -> Result<LegacyStateStoreTransactionV1, BootstrapError> {
        begin_legacy_transaction(path)
    }

    pub(super) fn begin_legacy_state_store_transaction_for_identity(
        path: &std::path::Path,
        expected: &CanonicalDirectoryV1,
    ) -> Result<LegacyStateStoreTransactionV1, BootstrapError> {
        begin_legacy_transaction_for_identity(path, expected)
    }

    #[cfg(test)]
    pub(super) fn legacy_transaction_admission_handoff_test(
        path: &std::path::Path,
        after_classification: impl FnOnce(),
    ) -> Result<(), BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open test legacy StateStore root"))?;
        let observation = LegacyObservation::capture(root.directory())
            .map_err(|_| BootstrapError("capture test legacy StateStore observation"))?;
        after_classification();
        retain_classified_legacy_directories_test(root.directory(), &observation)
    }

    #[cfg(test)]
    pub(super) fn rotate_commitment_key_test(
        path: &std::path::Path,
        material: InitializationMaterialV1,
        stop: Option<KeyLifecycleCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        let expected_root_revision = read_root(path)?.root_revision;
        rotate_commitment_key_with(path, expected_root_revision, Some(material), stop)
    }

    #[cfg(test)]
    pub(super) fn rotate_commitment_key_versioned_test(
        path: &std::path::Path,
        material: InitializationMaterialV1,
        stop: Option<KeyLifecycleCrashPointV1>,
    ) -> Result<VersionedStateRoot, BootstrapError> {
        let root = with_existing_versioned_semantic_preflight(path, |transaction| {
            Ok(transaction.root.clone())
        })?;
        rotate_commitment_key_versioned_with(path, root.root_revision(), Some(material), stop)
    }

    #[cfg(test)]
    pub(super) fn retire_commitment_key_test(
        path: &std::path::Path,
        key_id: &str,
        root_nonce: [u8; 16],
        stop: Option<KeyLifecycleCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        let expected_root_revision = read_root(path)?.root_revision;
        retire_commitment_key_with(path, key_id, expected_root_revision, root_nonce, stop)
    }

    #[cfg(test)]
    pub(super) fn retire_commitment_key_versioned_test(
        path: &std::path::Path,
        key_id: &str,
        root_nonce: [u8; 16],
        stop: Option<KeyLifecycleCrashPointV1>,
    ) -> Result<VersionedStateRoot, BootstrapError> {
        let root = with_existing_versioned_semantic_preflight(path, |transaction| {
            Ok(transaction.root.clone())
        })?;
        retire_commitment_key_versioned_with(path, key_id, root.root_revision(), root_nonce, stop)
    }

    #[cfg(test)]
    pub(super) fn validate_resume_identity_test(
        resume: &ResumeHandleHashInputV1,
        session_id: &str,
        participant_id: &str,
        backend_id: &str,
        protocol: &str,
    ) -> Result<(), &'static str> {
        validate_resume_identity(resume, session_id, participant_id, backend_id, protocol)
            .map_err(|error| error.0)
    }

    #[cfg(test)]
    pub(super) fn validate_exact_retry_expectation_test(
        expected: &ExpectedRevisionsV1,
        proposed: &StateRootV1,
    ) -> Result<(), BootstrapError> {
        transaction::validate_exact_retry_expectation_test(expected, proposed)
    }

    #[cfg(test)]
    pub(super) fn publish_key_lifecycle_candidate_test(
        path: &std::path::Path,
        expected_root_revision: u64,
        candidate: &StateRootV1,
        nonce_bytes: [u8; 16],
    ) -> Result<(), BootstrapError> {
        with_existing_semantic_preflight(path, |transaction| {
            transaction.reconcile()?;
            publish_replacement_root(
                transaction.layout,
                transaction.trusted_root,
                &transaction.legacy,
                candidate,
                nonce_bytes,
                || transaction.validate_publication_candidate(expected_root_revision, candidate),
            )
        })
    }

    #[cfg(test)]
    pub(super) fn publish_object_test(
        path: &std::path::Path,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
        nonce_bytes: [u8; 16],
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        let expected_root_revision = read_root(path)?.root_revision;
        prepare_typed_object_with(
            path,
            expected_root_revision,
            reference,
            bytes,
            context,
            nonce_bytes,
        )
    }

    fn prepare_typed_object_with(
        path: &std::path::Path,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
        nonce_bytes: [u8; 16],
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open trusted authority root"))?;
        prepare_typed_object_opened_with(
            &root,
            expected_root_revision,
            reference,
            bytes,
            context,
            nonce_bytes,
        )
    }

    fn prepare_typed_object_opened_with(
        root: &TrustedAuthorityRoot,
        expected_root_revision: u64,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
        nonce_bytes: [u8; 16],
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        with_opened_existing_semantic_preflight(root, |transaction| {
            transaction.require_expected_root(expected_root_revision)?;
            validate_orphan_candidate(
                transaction.layout,
                &transaction.root,
                reference,
                bytes,
                context,
            )?;
            transaction.reconcile()?;
            publish_or_join_orphan(
                transaction.layout,
                &transaction.root,
                reference,
                bytes,
                context,
                nonce_bytes,
            )
        })
    }

    #[cfg(test)]
    pub(super) fn verify_orphan_test(
        path: &std::path::Path,
        reference: &AuthorityObjectRefV1,
        bytes: &[u8],
        context: Option<&ObjectVerificationContextV1>,
    ) -> Result<(), BootstrapError> {
        with_existing_semantic_preflight(path, |transaction| {
            if transaction
                .root
                .object_index
                .contains_key(&reference.ref_id)
            {
                return Err(BootstrapError("object is already authoritative"));
            }
            let kind_directory = transaction
                .layout
                .objects
                .open_directory(kind_slug(reference.object_kind))
                .map_err(|_| BootstrapError("open orphan kind directory"))?;
            let version_directory = kind_directory
                .open_directory(&format!("v{}", reference.schema_version))
                .map_err(|_| BootstrapError("open orphan version directory"))?;
            let existing = version_directory
                .open_file(&format!("{}.obj", reference.ref_id))
                .map_err(|_| BootstrapError("open retained orphan"))?
                .read_all()
                .map_err(|_| BootstrapError("read retained orphan"))?;
            if existing != bytes {
                return Err(BootstrapError("retained orphan bytes differ from retry"));
            }
            verify_object_bytes(
                transaction.layout,
                &transaction.root,
                reference,
                &existing,
                context,
                true,
            )
        })
    }

    #[cfg(test)]
    pub(super) fn bootstrap_test(
        path: &std::path::Path,
        material: InitializationMaterialV1,
        stop: Option<InitializationCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        with_semantic_preflight(
            path,
            SemanticPreflightMode::AuthorityOperation,
            |layout, bootstrap_home, observed, _lock| {
                bootstrap_locked(layout, bootstrap_home, observed, Some(material), stop)
            },
        )
    }

    fn system_material() -> Result<InitializationMaterialV1, BootstrapError> {
        let mut store_entropy = [0_u8; 16];
        let mut key_entropy = [0_u8; 16];
        let mut marker_nonce = [0_u8; 16];
        let mut key_nonce = [0_u8; 16];
        let mut root_nonce = [0_u8; 16];
        let mut secret_key = [0_u8; 32];
        let mut random = rand::rngs::OsRng;
        random.fill_bytes(&mut store_entropy);
        random.fill_bytes(&mut key_entropy);
        random.fill_bytes(&mut marker_nonce);
        random.fill_bytes(&mut key_nonce);
        random.fill_bytes(&mut root_nonce);
        random.fill_bytes(&mut secret_key);
        let created_at =
            crate::execution::agent_runtime::host_session_authority::schema::TimestampV1::parse(
                chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
            )
            .map_err(|_| BootstrapError("sample canonical initialization timestamp"))?;
        Ok(InitializationMaterialV1 {
            store_entropy,
            key_entropy,
            marker_nonce,
            key_nonce,
            root_nonce,
            secret_key,
            created_at,
        })
    }

    fn bootstrap_locked(
        layout: &StoreLayout<'_>,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
        observed: LockedClassification,
        material: Option<InitializationMaterialV1>,
        stop: Option<InitializationCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        match observed.classification {
            BootstrapClassificationV1::FreshAbsent => {
                let material = material.ok_or(BootstrapError(
                    "fresh initialization material was not generated under lock",
                ))?;
                layout
                    .reconcile_temps()
                    .map_err(|_| BootstrapError("reconcile validated bootstrap temps"))?;
                initialize_fresh(layout, bootstrap_home, &observed.legacy, material, stop)
            }
            BootstrapClassificationV1::InitializationPending => {
                let material = material.ok_or(BootstrapError(
                    "pending recovery material was not generated under lock",
                ))?;
                layout
                    .reconcile_temps()
                    .map_err(|_| BootstrapError("reconcile validated bootstrap temps"))?;
                recover_pending(layout, bootstrap_home, &observed.legacy, material, stop)
            }
            BootstrapClassificationV1::ValidExisting => {
                let root = observed
                    .root
                    .ok_or(BootstrapError("semantic preflight omitted existing root"))?;
                layout
                    .reconcile_after_preflight(&root)
                    .map_err(|_| BootstrapError("reconcile valid existing authority store"))?;
                Ok(root)
            }
            BootstrapClassificationV1::UnsupportedLegacyState => {
                Err(BootstrapError("pre-A1 authority state is unsupported"))
            }
            BootstrapClassificationV1::CorruptOrUnsupported => {
                Err(BootstrapError("authority store is corrupt or unsupported"))
            }
        }
    }

    fn initialize_fresh(
        layout: &StoreLayout<'_>,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
        legacy: &LegacyObservation,
        material: InitializationMaterialV1,
        stop: Option<InitializationCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        let marker = AuthorityStoreInitializationV1 {
            schema_version: 1,
            authority_store_id: store_id(material.store_entropy),
            bootstrap_home: bootstrap_home.clone(),
            initial_key_id: key_id(material.key_entropy),
            created_at: material.created_at.clone(),
        };
        marker
            .validate()
            .map_err(|_| BootstrapError("validate fresh initialization marker"))?;
        publish_marker(layout, &marker, material.marker_nonce)?;
        if stop == Some(InitializationCrashPointV1::Marker) {
            return Err(BootstrapError("injected initialization interruption"));
        }
        finish_pending(layout, legacy, marker, material, stop)
    }

    fn recover_pending(
        layout: &StoreLayout<'_>,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
        legacy: &LegacyObservation,
        material: InitializationMaterialV1,
        stop: Option<InitializationCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        let marker = layout
            .read_marker()
            .map_err(|_| BootstrapError("read pending initialization marker"))?;
        if &marker.bootstrap_home != bootstrap_home {
            return Err(BootstrapError("pending initialization home mismatch"));
        }
        finish_pending(layout, legacy, marker, material, stop)
    }

    fn finish_pending(
        layout: &StoreLayout<'_>,
        legacy: &LegacyObservation,
        marker: AuthorityStoreInitializationV1,
        material: InitializationMaterialV1,
        stop: Option<InitializationCrashPointV1>,
    ) -> Result<StateRootV1, BootstrapError> {
        let key_record = AuthorityStoreCommitmentKeyV1 {
            schema_version: 1,
            authority_store_id: marker.authority_store_id.clone(),
            key_id: marker.initial_key_id.clone(),
            algorithm: AuthorityStoreCommitmentAlgorithmV1::HmacSha256,
            created_at: marker.created_at.clone(),
            state: AuthorityStoreCommitmentKeyStateV1::Active,
        };
        layout.ensure_initial_key(&marker, material.key_nonce, material.secret_key)?;
        if stop == Some(InitializationCrashPointV1::Key) {
            return Err(BootstrapError("injected initialization interruption"));
        }
        legacy
            .revalidate(layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy authority state"))?;
        let root = StateRootV1 {
            schema_version: 1,
            authority_store_id: marker.authority_store_id.clone(),
            bootstrap_home: marker.bootstrap_home.clone(),
            root_revision: 1,
            active_commitment_key_id: marker.initial_key_id.clone(),
            commitment_key_registry: std::collections::BTreeMap::from([(
                key_record.key_id.clone(),
                key_record,
            )]),
            greenfield_namespace_certificate: GreenfieldNamespaceCertificateV1 {
                schema_version: 1,
                authority_store_id: marker.authority_store_id.clone(),
                bootstrap_home: marker.bootstrap_home.clone(),
                certified_at: marker.created_at.clone(),
            },
            session_namespace_map: std::collections::BTreeMap::new(),
            transition_intent_map: std::collections::BTreeMap::new(),
            issuer_request_index: std::collections::BTreeMap::new(),
            application_journal: std::collections::BTreeMap::new(),
            object_index: std::collections::BTreeMap::new(),
        };
        root.validate()
            .map_err(|_| BootstrapError("validate initial state root"))?;
        publish_root(layout, legacy, &root, material.root_nonce)?;
        if stop == Some(InitializationCrashPointV1::Root) {
            return Err(BootstrapError("injected initialization interruption"));
        }
        layout
            .authority
            .unlink_file(INIT_FILE)
            .map_err(|_| BootstrapError("remove initialization marker"))?;
        Ok(root)
    }

    fn publish_marker(
        layout: &StoreLayout<'_>,
        marker: &AuthorityStoreInitializationV1,
        nonce_bytes: [u8; 16],
    ) -> Result<(), BootstrapError> {
        let temp_name = TempNameV1::Init {
            authority_store_id: marker.authority_store_id.clone(),
            nonce: nonce(nonce_bytes),
        }
        .file_name();
        let bytes = canonical_json::to_vec(marker)
            .map_err(|_| BootstrapError("encode initialization marker"))?;
        let mut temp = layout
            .tmp
            .create_file(&temp_name)
            .map_err(|_| BootstrapError("create initialization marker temp"))?;
        temp.write_all(&bytes)
            .map_err(|_| BootstrapError("write initialization marker temp"))?;
        temp.sync()
            .map_err(|_| BootstrapError("sync initialization marker temp"))?;
        layout
            .tmp
            .rename_no_replace(&temp_name, temp, &layout.authority, INIT_FILE)
            .map_err(|_| BootstrapError("publish initialization marker"))
    }

    fn publish_root(
        layout: &StoreLayout<'_>,
        legacy: &LegacyObservation,
        root: &StateRootV1,
        nonce_bytes: [u8; 16],
    ) -> Result<(), BootstrapError> {
        let temp_name = TempNameV1::Root {
            root_revision: root.root_revision,
            nonce: nonce(nonce_bytes),
        }
        .file_name();
        let bytes = canonical_json::to_vec(root)
            .map_err(|_| BootstrapError("encode initial state root"))?;
        let mut temp = layout
            .tmp
            .create_file(&temp_name)
            .map_err(|_| BootstrapError("create state root temp"))?;
        temp.write_all(&bytes)
            .map_err(|_| BootstrapError("write state root temp"))?;
        temp.sync()
            .map_err(|_| BootstrapError("sync state root temp"))?;
        legacy
            .revalidate(layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy state before root publish"))?;
        layout
            .tmp
            .rename_no_replace(&temp_name, temp, &layout.authority, ROOT_FILE)
            .map_err(|_| BootstrapError("publish initial state root"))
    }

    fn publish_replacement_root(
        layout: &StoreLayout<'_>,
        trusted_root: &TrustedAuthorityRoot,
        legacy: &LegacyObservation,
        root: &StateRootV1,
        nonce_bytes: [u8; 16],
        mut validate_candidate: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<(), BootstrapError> {
        legacy
            .revalidate(layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy state before root temp"))?;
        validate_candidate()?;
        let temp_name = TempNameV1::Root {
            root_revision: root.root_revision,
            nonce: nonce(nonce_bytes),
        }
        .file_name();
        let bytes = canonical_json::to_vec(root)
            .map_err(|_| BootstrapError("encode replacement state root"))?;
        let mut temp = layout
            .tmp
            .create_file(&temp_name)
            .map_err(|_| BootstrapError("create replacement state root temp"))?;
        temp.write_all(&bytes)
            .map_err(|_| BootstrapError("write replacement state root temp"))?;
        temp.sync()
            .map_err(|_| BootstrapError("sync replacement state root temp"))?;
        legacy
            .revalidate(layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy state before root replacement"))?;
        validate_candidate()?;
        trusted_root
            .revalidate()
            .map_err(|_| BootstrapError("revalidate trusted root before root replacement"))?;
        layout
            .tmp
            .rename_replace(&temp_name, temp, &layout.authority, ROOT_FILE)
            .map_err(|_| BootstrapError("replace authority state root"))
    }

    fn publish_versioned_replacement_root(
        layout: &StoreLayout<'_>,
        trusted_root: &TrustedAuthorityRoot,
        legacy: &LegacyObservation,
        root: &VersionedStateRoot,
        nonce_bytes: [u8; 16],
        mut validate_candidate: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<(), BootstrapError> {
        legacy
            .revalidate(layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy state before versioned root temp"))?;
        validate_candidate()?;
        let temp_name = TempNameV1::Root {
            root_revision: root.root_revision(),
            nonce: nonce(nonce_bytes),
        }
        .file_name();
        let bytes = layout
            .encode_current(root, &temp_name)
            .map_err(|e| BootstrapError(e.0))?;
        let mut temp = layout
            .tmp
            .create_file(&temp_name)
            .map_err(|_| BootstrapError("create versioned replacement state root temp"))?;
        temp.write_all(&bytes)
            .map_err(|_| BootstrapError("write versioned replacement state root temp"))?;
        temp.sync()
            .map_err(|_| BootstrapError("sync versioned replacement state root temp"))?;
        legacy
            .revalidate(layout.bootstrap)
            .map_err(|_| BootstrapError("revalidate legacy state before versioned root replace"))?;
        validate_candidate()?;
        layout
            .verify_encoded_current(&bytes, root)
            .map_err(|e| BootstrapError(e.0))?;
        trusted_root
            .revalidate()
            .map_err(|_| BootstrapError("revalidate trusted root before versioned replace"))?;
        layout
            .tmp
            .rename_replace(&temp_name, temp, &layout.authority, ROOT_FILE)
            .map_err(|_| BootstrapError("replace versioned authority state root"))
    }

    #[cfg(test)]
    pub(super) fn encode_authority_fixture(
        opened: &TrustedAuthorityRoot,
        root: &VersionedStateRoot,
    ) -> Vec<u8> {
        let layout = StoreLayout::open(opened.directory()).unwrap();
        let _lock = layout.root_lock.lock_exclusive().unwrap();
        let temp = TempNameV1::Root {
            root_revision: root.root_revision(),
            nonce: nonce([0x95; 16]),
        };
        layout.encode_current(root, &temp.file_name()).unwrap()
    }

    #[cfg(test)]
    pub(super) fn classify_diagnostic(
        path: &std::path::Path,
    ) -> Result<BootstrapClassificationV1, &'static str> {
        classify_checked(path).map_err(|error| error.0)
    }

    #[cfg(test)]
    pub(super) fn legacy_observation_mutation_test(
        path: &std::path::Path,
        mutation: LegacyMutationV1,
    ) -> Result<(), &'static str> {
        let root = TrustedAuthorityRoot::open(path).map_err(|_| "open trusted root")?;
        let layout = StoreLayout::open(root.directory()).map_err(|_| "open store layout")?;
        let _lock = layout
            .root_lock
            .lock_exclusive()
            .map_err(|_| "lock authority root")?;
        let observation = LegacyObservation::capture(layout.bootstrap)
            .map_err(|_| "capture legacy observation")?;
        let hub = path.join("run/agent-hub");
        match mutation {
            LegacyMutationV1::ReplaceSessions => {
                std::fs::rename(hub.join("sessions"), hub.join("sessions-replaced"))
                    .map_err(|_| "replace observed sessions directory")?;
                std::fs::create_dir(hub.join("sessions"))
                    .map_err(|_| "recreate sessions directory")?;
            }
            LegacyMutationV1::CreateMissingSessions => {
                std::fs::create_dir(hub.join("sessions"))
                    .map_err(|_| "create missing sessions directory")?;
            }
        }
        observation
            .revalidate(layout.bootstrap)
            .map_err(|error| error.0)
    }

    #[cfg(test)]
    pub(super) fn first_lock_creation_join_test(
        path: &std::path::Path,
    ) -> Result<(), &'static str> {
        let root = TrustedAuthorityRoot::open(path).map_err(|_| "open trusted root")?;
        let authority = root
            .directory()
            .create_directory(AUTHORITY_DIRECTORY)
            .map_err(|_| "create authority directory")?;
        let lock = authority
            .create_directory("lock")
            .map_err(|_| "create lock directory")?;
        let first = lock
            .create_file(ROOT_LOCK_FILE)
            .map_err(|_| "create first lock file")?;
        first.sync().map_err(|_| "sync first lock file")?;
        lock.sync().map_err(|_| "sync first lock directory")?;

        let joined = create_or_join_lock(&lock).map_err(|_| "join first lock creation")?;
        drop(
            joined
                .lock_exclusive_owned()
                .map_err(|_| "lock joined file")?,
        );
        Ok(())
    }

    fn classify_checked(
        path: &std::path::Path,
    ) -> Result<BootstrapClassificationV1, BootstrapError> {
        let root = TrustedAuthorityRoot::open(path)
            .map_err(|_| BootstrapError("open trusted authority root"))?;
        classify_opened_checked(&root)
    }

    fn classify_opened_checked(
        root: &TrustedAuthorityRoot,
    ) -> Result<BootstrapClassificationV1, BootstrapError> {
        with_opened_semantic_preflight(
            root,
            SemanticPreflightMode::AuthorityOperation,
            |layout, bootstrap_home, observed, _lock| {
                if observed.classification == BootstrapClassificationV1::UnsupportedLegacyState {
                    return Ok(observed.classification);
                }
                if let Some(root) = observed.root.as_ref() {
                    layout
                        .reconcile_after_preflight(root)
                        .map_err(|_| BootstrapError("reconcile valid existing classification"))?;
                } else {
                    layout
                        .reconcile_temps()
                        .map_err(|_| BootstrapError("reconcile validated classification temps"))?;
                }
                layout
                    .semantic_preflight(bootstrap_home)
                    .map(|revalidated| revalidated.classification)
                    .map_err(|_| BootstrapError("revalidate classified authority store"))
            },
        )
    }

    fn kind_from_slug(slug: &str) -> Option<AuthorityObjectKindV1> {
        Some(match slug {
            "agent-descriptor" => AuthorityObjectKindV1::AgentDescriptor,
            "retained-worker" => AuthorityObjectKindV1::RetainedWorker,
            "resume-handle" => AuthorityObjectKindV1::ResumeHandle,
            "policy" => AuthorityObjectKindV1::Policy,
            "host-attach-contract" => AuthorityObjectKindV1::HostAttachContract,
            "transition-transport-payload" => AuthorityObjectKindV1::TransitionTransportPayload,
            "transition-input" => AuthorityObjectKindV1::TransitionInput,
            "lease-token" => AuthorityObjectKindV1::LeaseToken,
            "application-result" => AuthorityObjectKindV1::ApplicationResult,
            "input-acceptance" => AuthorityObjectKindV1::InputAcceptance,
            "startup-ownership-result" => AuthorityObjectKindV1::StartupOwnershipResult,
            "obligation-snapshot" => AuthorityObjectKindV1::ObligationSnapshot,
            "post-turn-protocol-event" => AuthorityObjectKindV1::PostTurnProtocolEvent,
            "post-turn-completion" => AuthorityObjectKindV1::PostTurnCompletion,
            "terminal-handoff" => AuthorityObjectKindV1::TerminalHandoff,
            _ => return None,
        })
    }

    fn kind_slug(kind: AuthorityObjectKindV1) -> &'static str {
        match kind {
            AuthorityObjectKindV1::AgentDescriptor => "agent-descriptor",
            AuthorityObjectKindV1::RetainedWorker => "retained-worker",
            AuthorityObjectKindV1::ResumeHandle => "resume-handle",
            AuthorityObjectKindV1::Policy => "policy",
            AuthorityObjectKindV1::HostAttachContract => "host-attach-contract",
            AuthorityObjectKindV1::TransitionTransportPayload => "transition-transport-payload",
            AuthorityObjectKindV1::TransitionInput => "transition-input",
            AuthorityObjectKindV1::LeaseToken => "lease-token",
            AuthorityObjectKindV1::ApplicationResult => "application-result",
            AuthorityObjectKindV1::InputAcceptance => "input-acceptance",
            AuthorityObjectKindV1::StartupOwnershipResult => "startup-ownership-result",
            AuthorityObjectKindV1::ObligationSnapshot => "obligation-snapshot",
            AuthorityObjectKindV1::PostTurnProtocolEvent => "post-turn-protocol-event",
            AuthorityObjectKindV1::PostTurnCompletion => "post-turn-completion",
            AuthorityObjectKindV1::TerminalHandoff => "terminal-handoff",
        }
    }

    #[derive(Clone, Copy, Debug)]
    struct StoreError(&'static str);

    impl fmt::Display for StoreError {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.0)
        }
    }

    impl std::error::Error for StoreError {}
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod platform {
    #[cfg(test)]
    use super::RetainedReservationCrashPointV1;
    use super::{
        BootstrapClassificationV1, BootstrapError, GeneratedObjectV1, ObjectPublicationOutcomeV1,
        ObjectVerificationContextV1, RetainedApplicationCrashPointV1, RetainedWorkerApplicationV1,
        RetainedWorkerReservationInputV1, RetainedWorkerReservationV1, RootUpgradeOutcomeV1,
        TrustedAuthorityRoot,
    };
    #[cfg(test)]
    use crate::execution::agent_runtime::host_session_authority::schema::{
        AuthorityObjectCommitmentV1, TimestampV1,
    };
    use crate::execution::agent_runtime::host_session_authority::schema::{
        AuthorityObjectKindV1, AuthorityObjectRefV1, CanonicalDirectoryV1, WorldBindingV1,
    };
    #[cfg(test)]
    use crate::execution::agent_runtime::host_session_authority::store_schema::StateRootV2;
    use crate::execution::agent_runtime::host_session_authority::store_schema::{
        StateRootV1, VersionedStateRoot,
    };

    pub(crate) struct LegacyStateStoreTransactionV1;
    #[derive(Clone, Debug)]
    pub(crate) struct WorldWorkReceiptRegistryStorageV1;

    pub(crate) struct WorldWorkReceiptRegistryTransactionV1<'storage> {
        _storage: std::marker::PhantomData<&'storage ()>,
    }

    #[derive(Clone, Debug)]
    pub(crate) struct WorldWorkExecutionSupervisorStorageV1;

    pub(crate) struct WorldWorkExecutionSupervisorTransactionV1<'storage> {
        _storage: std::marker::PhantomData<&'storage ()>,
    }

    impl WorldWorkReceiptRegistryStorageV1 {
        pub(crate) fn bind(
            _path: &std::path::Path,
            _expected_root: &CanonicalDirectoryV1,
            _expected_authority_store_id: &str,
        ) -> Result<Self, BootstrapError> {
            Err(BootstrapError(
                "B1 receipt-registry storage is unsupported on this platform",
            ))
        }

        pub(crate) fn begin_transaction(
            &self,
        ) -> Result<WorldWorkReceiptRegistryTransactionV1<'_>, BootstrapError> {
            Err(BootstrapError(
                "B1 receipt-registry storage is unsupported on this platform",
            ))
        }
    }

    impl WorldWorkExecutionSupervisorStorageV1 {
        pub(crate) fn bind(
            _path: &std::path::Path,
            _expected_root: &CanonicalDirectoryV1,
            _expected_authority_store_id: &str,
        ) -> Result<Self, BootstrapError> {
            Err(BootstrapError(
                "B2.1 supervisor storage is unsupported on this platform",
            ))
        }

        pub(crate) fn begin_transaction(
            &self,
        ) -> Result<WorldWorkExecutionSupervisorTransactionV1<'_>, BootstrapError> {
            Err(BootstrapError(
                "B2.1 supervisor storage is unsupported on this platform",
            ))
        }
    }

    impl WorldWorkExecutionSupervisorTransactionV1<'_> {
        pub(crate) fn read_supervisor(&mut self) -> Result<Option<Vec<u8>>, BootstrapError> {
            Err(BootstrapError(
                "B2.1 supervisor storage is unsupported on this platform",
            ))
        }

        pub(crate) fn replace_supervisor(&mut self, _bytes: &[u8]) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "B2.1 supervisor storage is unsupported on this platform",
            ))
        }

        pub(crate) fn finish(self) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "B2.1 supervisor storage is unsupported on this platform",
            ))
        }
    }

    impl WorldWorkReceiptRegistryTransactionV1<'_> {
        pub(crate) fn read_registry(&mut self) -> Result<Option<Vec<u8>>, BootstrapError> {
            Err(BootstrapError(
                "B1 receipt-registry storage is unsupported on this platform",
            ))
        }

        pub(crate) fn replace_registry(&mut self, _bytes: &[u8]) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "B1 receipt-registry storage is unsupported on this platform",
            ))
        }

        pub(crate) fn finish(self) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "B1 receipt-registry storage is unsupported on this platform",
            ))
        }
    }

    pub(crate) struct RetainedWorkerAdmissionStorageV1;

    pub(crate) struct RetainedWorkerAdmissionStorageTransactionV1;

    impl RetainedWorkerAdmissionStorageV1 {
        pub(crate) fn authority_store_id(&self) -> &str {
            ""
        }

        pub(crate) fn transaction<T>(
            &self,
            _operation: impl FnOnce(
                &mut RetainedWorkerAdmissionStorageTransactionV1,
            ) -> Result<T, BootstrapError>,
        ) -> Result<T, BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }
    }

    impl RetainedWorkerAdmissionStorageTransactionV1 {
        pub(crate) fn authority_root(&self) -> &VersionedStateRoot {
            panic!("retained admission transaction is unavailable on this platform")
        }

        pub(crate) fn read_registry(&self) -> Result<Option<Vec<u8>>, BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        pub(crate) fn read_keys(&self) -> Result<Vec<(String, Vec<u8>)>, BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        pub(crate) fn stage_key_temp(
            &self,
            _temp_name: &str,
            _bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        pub(crate) fn publish_staged_key_no_replace(
            &self,
            _temp_name: &str,
            _key_name: &str,
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        pub(crate) fn remove_key(&self, _key_name: &str) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        pub(crate) fn publish_registry_no_replace(
            &self,
            _temp_name: &str,
            _bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        pub(crate) fn replace_registry(
            &self,
            _temp_name: &str,
            _bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }

        #[cfg(test)]
        pub(crate) fn stage_registry_replacement_for_test(
            &self,
            _temp_name: &str,
            _bytes: &[u8],
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "retained admission storage is unsupported on this platform",
            ))
        }
    }

    pub(super) fn retained_worker_admission_storage_opened(
        _root: &TrustedAuthorityRoot,
    ) -> Result<RetainedWorkerAdmissionStorageV1, BootstrapError> {
        Err(BootstrapError(
            "retained admission storage is unsupported on this platform",
        ))
    }

    impl LegacyStateStoreTransactionV1 {
        pub(crate) fn read_file(
            &self,
            _collection: super::LegacyStateStoreCollectionV1,
            _descendants: &[&str],
        ) -> Result<Option<Vec<u8>>, BootstrapError> {
            Err(BootstrapError(
                "legacy StateStore transactions are unsupported on this platform",
            ))
        }

        pub(crate) fn write_file(
            &self,
            _collection: super::LegacyStateStoreCollectionV1,
            _descendants: &[&str],
            _bytes: &[u8],
            _nonce_bytes: [u8; 16],
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "legacy StateStore transactions are unsupported on this platform",
            ))
        }

        pub(crate) fn remove_file(
            &self,
            _collection: super::LegacyStateStoreCollectionV1,
            _descendants: &[&str],
        ) -> Result<bool, BootstrapError> {
            Err(BootstrapError(
                "legacy StateStore transactions are unsupported on this platform",
            ))
        }

        pub(crate) fn read_directory(
            &mut self,
            _collection: super::LegacyStateStoreCollectionV1,
            _descendants: &[&str],
        ) -> Result<Vec<super::LegacyStateStoreDirectoryEntryV1>, BootstrapError> {
            Err(BootstrapError(
                "legacy StateStore transactions are unsupported on this platform",
            ))
        }

        pub(crate) fn verify_physical_root(
            &self,
            _expected: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
        ) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "legacy StateStore transactions are unsupported on this platform",
            ))
        }

        pub(crate) fn finish(self) -> Result<(), BootstrapError> {
            Err(BootstrapError(
                "legacy StateStore transactions are unsupported on this platform",
            ))
        }
    }

    pub(super) fn classify(_path: &std::path::Path) -> BootstrapClassificationV1 {
        BootstrapClassificationV1::CorruptOrUnsupported
    }

    pub(super) fn classify_opened(_root: &TrustedAuthorityRoot) -> BootstrapClassificationV1 {
        BootstrapClassificationV1::CorruptOrUnsupported
    }

    pub(super) fn bootstrap(_path: &std::path::Path) -> Result<StateRootV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn bootstrap_opened(
        _root: &TrustedAuthorityRoot,
    ) -> Result<StateRootV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn upgrade_greenfield_root_opened(
        _root: &TrustedAuthorityRoot,
    ) -> Result<RootUpgradeOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn upgrade_v2_root_to_v3_exact_current_opened(
        _root: &TrustedAuthorityRoot,
        _exact_current: &super::StateRootV2,
        _publication_guard: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<super::StateRootV3, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn read_opened_root_v2(
        _root: &TrustedAuthorityRoot,
    ) -> Result<super::StateRootV2, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn reserve_retained_worker_registration_opened(
        _root: &TrustedAuthorityRoot,
        _input: &RetainedWorkerReservationInputV1,
        _build_worker: impl Fn(
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &WorldBindingV1,
        ) -> Result<Vec<u8>, &'static str>,
    ) -> Result<RetainedWorkerReservationV1, BootstrapError> {
        Err(BootstrapError(
            "retained registration is unsupported on this platform",
        ))
    }

    pub(super) fn publish_reserved_retained_object_opened(
        _root: &TrustedAuthorityRoot,
        _reserved: &RetainedWorkerReservationV1,
        _reference: &AuthorityObjectRefV1,
        _bytes: &[u8],
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "retained object publication is unsupported on this platform",
        ))
    }

    pub(super) fn apply_reserved_retained_worker_registration_opened(
        _root: &TrustedAuthorityRoot,
        _reserved: &RetainedWorkerReservationV1,
    ) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
        Err(BootstrapError(
            "retained authority application is unsupported on this platform",
        ))
    }

    #[cfg(test)]
    pub(super) fn apply_reserved_retained_worker_registration_with_crash_point_opened(
        _root: &TrustedAuthorityRoot,
        _reserved: &RetainedWorkerReservationV1,
        _crash_point: RetainedApplicationCrashPointV1,
    ) -> Result<RetainedWorkerApplicationV1, BootstrapError> {
        Err(BootstrapError(
            "retained authority application is unsupported on this platform",
        ))
    }

    #[cfg(test)]
    pub(super) fn reserve_retained_worker_registration_at_opened(
        _root: &TrustedAuthorityRoot,
        _input: &RetainedWorkerReservationInputV1,
        _registered_at: TimestampV1,
        _crash_point: Option<RetainedReservationCrashPointV1>,
        _build_worker: impl Fn(
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &AuthorityObjectRefV1,
            &WorldBindingV1,
        ) -> Result<Vec<u8>, &'static str>,
    ) -> Result<RetainedWorkerReservationV1, BootstrapError> {
        Err(BootstrapError(
            "retained registration is unsupported on this platform",
        ))
    }

    #[cfg(test)]
    pub(super) fn reserved_object_ref_id_is_globally_absent_test(
        _path: &std::path::Path,
        _ref_id: &str,
    ) -> Result<bool, BootstrapError> {
        Err(BootstrapError(
            "retained collision checks are unsupported on this platform",
        ))
    }

    #[cfg(test)]
    pub(super) fn retained_reservation_authority_matches_test(
        _root: &StateRootV2,
        _orchestration_session_id: &str,
        _expected_authority_store_id: &str,
        _expected_authority_revision: u64,
        _expected_authority_commitment: &AuthorityObjectCommitmentV1,
    ) -> Result<(), BootstrapError> {
        Err(BootstrapError(
            "retained authority checks are unsupported on this platform",
        ))
    }

    pub(super) fn prepare_generated_object_v2_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _object_kind: AuthorityObjectKindV1,
        _bytes: &[u8],
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<GeneratedObjectV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn prepare_generated_object_v3_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _object_kind: AuthorityObjectKindV1,
        _bytes: &[u8],
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<GeneratedObjectV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn allocate_sensitive_object_ref_v2_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _object_kind: AuthorityObjectKindV1,
        _bytes: &[u8],
        _context: &ObjectVerificationContextV1,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn allocate_sensitive_object_ref_v3_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _object_kind: AuthorityObjectKindV1,
        _bytes: &[u8],
        _context: &ObjectVerificationContextV1,
    ) -> Result<AuthorityObjectRefV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn prepare_typed_object_v2_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _reference: &AuthorityObjectRefV1,
        _bytes: &[u8],
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn prepare_typed_object_v3_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _reference: &AuthorityObjectRefV1,
        _bytes: &[u8],
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn read_typed_object_v2_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _reference: &AuthorityObjectRefV1,
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<Vec<u8>, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn read_typed_object_v2_or_v3_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _reference: &AuthorityObjectRefV1,
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<Vec<u8>, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn commit_v2_root_exact_current_opened(
        _root: &TrustedAuthorityRoot,
        _exact_current: &super::StateRootV2,
        _proposed: &super::StateRootV2,
        _publication_guard: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<super::StateRootV2, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn commit_v3_root_exact_current_opened(
        _root: &TrustedAuthorityRoot,
        _exact_current: &super::StateRootV3,
        _proposed: &super::StateRootV3,
        _publication_guard: impl FnMut() -> Result<(), BootstrapError>,
    ) -> Result<super::StateRootV3, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    #[cfg(test)]
    pub(super) fn upgrade_v2_root_to_v3_test(
        _path: &std::path::Path,
        _exact_current: &super::StateRootV2,
    ) -> Result<super::StateRootV3, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn rotate_commitment_key(
        _path: &std::path::Path,
        _expected_root_revision: u64,
    ) -> Result<StateRootV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn retire_commitment_key(
        _path: &std::path::Path,
        _key_id: &str,
        _expected_root_revision: u64,
    ) -> Result<StateRootV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn prepare_typed_object(
        _path: &std::path::Path,
        _expected_root_revision: u64,
        _reference: &AuthorityObjectRefV1,
        _bytes: &[u8],
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn prepare_typed_object_opened(
        _root: &TrustedAuthorityRoot,
        _expected_root_revision: u64,
        _reference: &AuthorityObjectRefV1,
        _bytes: &[u8],
        _context: Option<&ObjectVerificationContextV1>,
    ) -> Result<ObjectPublicationOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn read_root(_path: &std::path::Path) -> Result<StateRootV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn read_opened_root(
        _root: &TrustedAuthorityRoot,
    ) -> Result<StateRootV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn compare_and_swap_root(
        _path: &std::path::Path,
        _expected: &super::ExpectedRevisionsV1,
        _proposed: &StateRootV1,
    ) -> Result<super::TransactionCommitOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn compare_and_swap_opened_root(
        _root: &TrustedAuthorityRoot,
        _expected: &super::ExpectedRevisionsV1,
        _proposed: &StateRootV1,
    ) -> Result<super::TransactionCommitOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn compare_and_swap_opened_root_exact_current(
        _root: &TrustedAuthorityRoot,
        _exact_current: &StateRootV1,
        _expected: &super::ExpectedRevisionsV1,
        _proposed: &StateRootV1,
    ) -> Result<super::TransactionCommitOutcomeV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn begin_legacy_state_store_transaction(
        _path: &std::path::Path,
    ) -> Result<LegacyStateStoreTransactionV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }

    pub(super) fn begin_legacy_state_store_transaction_for_identity(
        _path: &std::path::Path,
        _expected: &CanonicalDirectoryV1,
    ) -> Result<LegacyStateStoreTransactionV1, BootstrapError> {
        Err(BootstrapError(
            "authority store is unsupported on this platform",
        ))
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
#[path = "store_tests.rs"]
mod tests;
