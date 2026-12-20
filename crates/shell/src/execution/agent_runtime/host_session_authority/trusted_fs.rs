use std::fmt;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::fs::File;
use std::io;

use super::schema::CanonicalDirectoryV1;

#[derive(Debug)]
pub(crate) struct TrustedFsError {
    message: String,
    kind: Option<io::ErrorKind>,
}

impl TrustedFsError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: None,
        }
    }

    fn from_io(operation: &str, error: io::Error) -> Self {
        Self {
            message: format!("{operation}: {error}"),
            kind: Some(error.kind()),
        }
    }

    pub(crate) fn is_already_exists(&self) -> bool {
        self.kind == Some(io::ErrorKind::AlreadyExists)
    }
}

impl fmt::Display for TrustedFsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TrustedFsError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrivateHomeReason {
    MissingParent,
    WrongType,
    Symlink,
    WrongOwner,
    WrongMode,
    ForeignAcl,
    Replaced,
    ValidationUnavailable,
}

impl PrivateHomeReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::MissingParent => "missing-parent",
            Self::WrongType => "wrong-type",
            Self::Symlink => "symlink",
            Self::WrongOwner => "wrong-owner",
            Self::WrongMode => "wrong-mode",
            Self::ForeignAcl => "foreign-acl",
            Self::Replaced => "replaced",
            Self::ValidationUnavailable => "validation-unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrivateHomeObjectRole {
    Ancestor,
    FinalRoot,
}

impl PrivateHomeObjectRole {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Ancestor => "ancestor",
            Self::FinalRoot => "final-root",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrivateHomeAclKind {
    Access,
    Default,
    Unavailable,
}

impl PrivateHomeAclKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Access => "access",
            Self::Default => "default",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrivateHomeAclAuthority {
    EffectiveWrite,
    DefaultAclPresent,
    ExtendedAccessAcl,
    Malformed,
    Unsupported,
    Unreadable,
    Uncertain,
    Unavailable,
}

impl PrivateHomeAclAuthority {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::EffectiveWrite => "effective-write",
            Self::DefaultAclPresent => "default-acl-present",
            Self::ExtendedAccessAcl => "extended-access-acl",
            Self::Malformed => "malformed-acl",
            Self::Unsupported => "unsupported-acl-state",
            Self::Unreadable => "unreadable-acl-state",
            Self::Uncertain => "uncertain-acl-state",
            Self::Unavailable => "acl-validation-unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LinuxAclDiagnosticClassV1 {
    PresentAcceptedNoEffectiveWrite,
    PresentRejected,
    NoDataAcceptedUnderModeAuthority,
    FailedOrUnavailable,
}

impl LinuxAclDiagnosticClassV1 {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::PresentAcceptedNoEffectiveWrite => "present-accepted-no-effective-write",
            Self::PresentRejected => "present-rejected",
            Self::NoDataAcceptedUnderModeAuthority => "no-data-accepted-under-mode-authority",
            Self::FailedOrUnavailable => "failed-or-unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrivateHomeCandidateProvenance {
    NotCreated,
    PreExisting,
    Created,
    Unknown,
}

impl PrivateHomeCandidateProvenance {
    pub(crate) fn creation_as_str(self) -> &'static str {
        match self {
            Self::NotCreated | Self::PreExisting => "no",
            Self::Created => "yes",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrivateHomeCandidateRollback {
    NotAttempted,
    RolledBack,
    DisarmedAfterAcceptance,
    PreservedNonEmpty,
    PreservedRequestedPathMismatch,
    PreservedAlreadyExists,
    PreservedAmbiguousLookup,
    PreservedValidationUnavailable,
}

impl PrivateHomeCandidateRollback {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NotAttempted => "not-attempted",
            Self::RolledBack => "rolled-back-before-publication",
            Self::DisarmedAfterAcceptance => "disarmed-after-acceptance",
            Self::PreservedNonEmpty => "preserved-nonempty",
            Self::PreservedRequestedPathMismatch => "preserved-requested-path-mismatch",
            Self::PreservedAlreadyExists => "preserved-already-exists",
            Self::PreservedAmbiguousLookup => "preserved-ambiguous-lookup",
            Self::PreservedValidationUnavailable => "preserved-validation-unavailable",
        }
    }
}

#[derive(Debug)]
pub(crate) struct PrivateHomeError {
    reason: PrivateHomeReason,
    requested_home: Option<std::path::PathBuf>,
    offending_path: Option<std::path::PathBuf>,
    object_role: Option<PrivateHomeObjectRole>,
    acl_kind: Option<PrivateHomeAclKind>,
    acl_authority: Option<PrivateHomeAclAuthority>,
    acl_diagnostic_class: Option<LinuxAclDiagnosticClassV1>,
    candidate_provenance: PrivateHomeCandidateProvenance,
    candidate_rollback: PrivateHomeCandidateRollback,
}

impl PrivateHomeError {
    fn new(reason: PrivateHomeReason) -> Self {
        Self {
            reason,
            requested_home: None,
            offending_path: None,
            object_role: None,
            acl_kind: None,
            acl_authority: None,
            acl_diagnostic_class: None,
            candidate_provenance: PrivateHomeCandidateProvenance::NotCreated,
            candidate_rollback: PrivateHomeCandidateRollback::NotAttempted,
        }
    }

    fn acl(
        reason: PrivateHomeReason,
        kind: PrivateHomeAclKind,
        authority: PrivateHomeAclAuthority,
    ) -> Self {
        let acl_diagnostic_class = match authority {
            PrivateHomeAclAuthority::EffectiveWrite
            | PrivateHomeAclAuthority::DefaultAclPresent
            | PrivateHomeAclAuthority::ExtendedAccessAcl => {
                LinuxAclDiagnosticClassV1::PresentRejected
            }
            PrivateHomeAclAuthority::Malformed
            | PrivateHomeAclAuthority::Unsupported
            | PrivateHomeAclAuthority::Unreadable
            | PrivateHomeAclAuthority::Uncertain
            | PrivateHomeAclAuthority::Unavailable => {
                LinuxAclDiagnosticClassV1::FailedOrUnavailable
            }
        };
        Self {
            acl_kind: Some(kind),
            acl_authority: Some(authority),
            acl_diagnostic_class: Some(acl_diagnostic_class),
            ..Self::new(reason)
        }
    }

    fn at_path(mut self, path: &std::path::Path, role: PrivateHomeObjectRole) -> Self {
        if self.offending_path.is_none() {
            self.offending_path = Some(path.to_path_buf());
        }
        if self.object_role.is_none() {
            self.object_role = Some(role);
        }
        self
    }

    fn for_attempt(self, requested_home: &std::path::Path, candidate_created: bool) -> Self {
        let provenance = if candidate_created {
            PrivateHomeCandidateProvenance::Created
        } else {
            PrivateHomeCandidateProvenance::NotCreated
        };
        self.for_attempt_with_provenance(requested_home, provenance)
    }

    fn for_attempt_with_provenance(
        mut self,
        requested_home: &std::path::Path,
        provenance: PrivateHomeCandidateProvenance,
    ) -> Self {
        self.requested_home = Some(requested_home.to_path_buf());
        if self.candidate_provenance == PrivateHomeCandidateProvenance::NotCreated {
            self.candidate_provenance = provenance;
        }
        self
    }

    fn with_candidate_provenance(mut self, provenance: PrivateHomeCandidateProvenance) -> Self {
        self.candidate_provenance = provenance;
        self
    }

    fn with_candidate_rollback(mut self, rollback: PrivateHomeCandidateRollback) -> Self {
        self.candidate_rollback = rollback;
        self
    }

    pub(crate) fn reason(&self) -> PrivateHomeReason {
        self.reason
    }

    pub(crate) fn requested_home(&self) -> Option<&std::path::Path> {
        self.requested_home.as_deref()
    }

    pub(crate) fn offending_path(&self) -> Option<&std::path::Path> {
        self.offending_path.as_deref()
    }

    pub(crate) fn object_role(&self) -> Option<PrivateHomeObjectRole> {
        self.object_role
    }

    pub(crate) fn acl_kind(&self) -> Option<PrivateHomeAclKind> {
        self.acl_kind
    }

    pub(crate) fn acl_authority(&self) -> Option<PrivateHomeAclAuthority> {
        self.acl_authority
    }

    pub(crate) fn acl_diagnostic_class(&self) -> Option<LinuxAclDiagnosticClassV1> {
        self.acl_diagnostic_class
    }

    pub(crate) fn candidate_created(&self) -> bool {
        self.candidate_provenance == PrivateHomeCandidateProvenance::Created
    }

    pub(crate) fn candidate_provenance(&self) -> PrivateHomeCandidateProvenance {
        self.candidate_provenance
    }

    pub(crate) fn candidate_rollback(&self) -> PrivateHomeCandidateRollback {
        self.candidate_rollback
    }

    #[cfg(test)]
    pub(crate) fn acl_diagnostic_for_test(
        requested_home: &std::path::Path,
        offending_path: &std::path::Path,
        role: PrivateHomeObjectRole,
        kind: PrivateHomeAclKind,
        authority: PrivateHomeAclAuthority,
        candidate_provenance: PrivateHomeCandidateProvenance,
    ) -> Self {
        let reason = match authority {
            PrivateHomeAclAuthority::EffectiveWrite
            | PrivateHomeAclAuthority::DefaultAclPresent
            | PrivateHomeAclAuthority::ExtendedAccessAcl => PrivateHomeReason::ForeignAcl,
            PrivateHomeAclAuthority::Malformed
            | PrivateHomeAclAuthority::Unsupported
            | PrivateHomeAclAuthority::Unreadable
            | PrivateHomeAclAuthority::Uncertain
            | PrivateHomeAclAuthority::Unavailable => PrivateHomeReason::ValidationUnavailable,
        };
        Self::acl(reason, kind, authority)
            .at_path(offending_path, role)
            .for_attempt(requested_home, false)
            .with_candidate_provenance(candidate_provenance)
    }
}

#[cfg(all(test, target_os = "linux"))]
std::thread_local! {
    pub(super) static OWNED_LOCK_ACQUISITIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use std::ffi::{CStr, CString, OsStr};
    use std::fs;
    use std::fs::OpenOptions;
    use std::io;
    use std::mem::MaybeUninit;
    #[cfg(target_os = "linux")]
    use std::os::fd::{AsFd, BorrowedFd};
    use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Component, Path, PathBuf};

    use super::{
        CanonicalDirectoryV1, File, LinuxAclDiagnosticClassV1, PrivateHomeAclAuthority,
        PrivateHomeAclKind, PrivateHomeCandidateProvenance, PrivateHomeCandidateRollback,
        PrivateHomeError, PrivateHomeObjectRole, PrivateHomeReason, TrustedFsError,
    };
    use crate::execution::agent_runtime::host_session_authority::schema::DirectoryPhysicalIdentityV1;

    const DIRECTORY_MODE: libc::mode_t = 0o700;
    const FILE_MODE: libc::mode_t = 0o600;
    const ACL_USER: u16 = 0x0002;
    const ACL_GROUP: u16 = 0x0008;
    #[cfg(target_os = "linux")]
    const ACL_MASK: u16 = 0x0010;
    #[cfg(all(test, target_os = "linux"))]
    enum TestLinuxAclRead {
        Present(PrivateHomeAclKind, Vec<u8>),
        NoData(PrivateHomeAclKind),
        Unsupported(PrivateHomeAclKind),
        Unavailable(PrivateHomeAclKind),
    }
    #[cfg(all(test, target_os = "linux"))]
    std::thread_local! {
        static TEST_LINUX_ACL_READ: std::cell::RefCell<Option<TestLinuxAclRead>> = const {
            std::cell::RefCell::new(None)
        };
    }
    #[cfg(test)]
    enum TestPrivateHomeBeforeRestore {
        OccupyRequestedPath(PathBuf),
    }
    #[cfg(test)]
    std::thread_local! {
        static TEST_PRIVATE_HOME_BEFORE_RESTORE: std::cell::RefCell<Option<TestPrivateHomeBeforeRestore>> = const {
            std::cell::RefCell::new(None)
        };
    }
    #[cfg(target_os = "macos")]
    const MACOS_ACL_EXTENDED_ALLOW: libc::c_int = 1;
    #[cfg(target_os = "macos")]
    const MACOS_ACL_EXTENDED_DENY: libc::c_int = 2;

    #[derive(Debug)]
    pub(crate) struct TrustedAuthorityRoot {
        directory: TrustedDirectory,
        identity: CanonicalDirectoryV1,
        owner_uid: libc::uid_t,
        requested_home: PathBuf,
        candidate_provenance: PrivateHomeCandidateProvenance,
    }

    #[derive(Debug)]
    pub(crate) struct TrustedWorkspaceRoot {
        file: File,
        identity: CanonicalDirectoryV1,
    }

    #[derive(Debug)]
    pub(crate) struct TrustedDirectory {
        pub(crate) current_only: bool,
        pub(crate) current_owner: Option<String>,
        file: File,
        device_id: u64,
        owner_uid: libc::uid_t,
    }

    #[derive(Debug)]
    pub(crate) struct TrustedFile {
        file: File,
        device_id: u64,
        inode: u64,
    }

    pub(crate) struct TrustedScaffoldDirectory {
        file: File,
        device_id: u64,
        owner_uid: libc::uid_t,
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum DirectoryCreation {
        Created,
        Existing,
    }

    const PRIVATE_HOME_ROLLBACK_STAGE_MODE: libc::mode_t = 0o300;

    struct PrivateHomeRollbackStage {
        directory: File,
        stage_name: CString,
        candidate_name: CString,
        device_id: u64,
        inode: u64,
    }

    struct TrustedDirectoryChain {
        directories: Vec<File>,
        components: Vec<CString>,
        identities: Vec<(u64, u64)>,
    }

    impl TrustedDirectoryChain {
        fn final_directory(&self) -> &File {
            self.directories
                .last()
                .expect("trusted directory chain always contains filesystem root")
        }

        fn revalidate(&self, owner_uid: libc::uid_t) -> Result<(), PrivateHomeError> {
            for (index, directory) in self.directories.iter().enumerate() {
                let path = self.path_at(index);
                let stat = validate_private_home_ancestor(directory, owner_uid)
                    .map_err(|error| error.at_path(&path, PrivateHomeObjectRole::Ancestor))?;
                if (stat.st_dev as u64, stat.st_ino as u64) != self.identities[index] {
                    return Err(PrivateHomeError::new(PrivateHomeReason::Replaced)
                        .at_path(&path, PrivateHomeObjectRole::Ancestor));
                }
                if index > 0 {
                    let named = fstatat_nofollow(
                        self.directories[index - 1].as_raw_fd(),
                        &self.components[index - 1],
                    )
                    .map_err(|_| {
                        PrivateHomeError::new(PrivateHomeReason::Replaced)
                            .at_path(&path, PrivateHomeObjectRole::Ancestor)
                    })?;
                    if kind_from_mode(named.st_mode) == EntryKind::Symlink {
                        return Err(PrivateHomeError::new(PrivateHomeReason::Symlink)
                            .at_path(&path, PrivateHomeObjectRole::Ancestor));
                    }
                    if (named.st_dev as u64, named.st_ino as u64) != self.identities[index] {
                        return Err(PrivateHomeError::new(PrivateHomeReason::Replaced)
                            .at_path(&path, PrivateHomeObjectRole::Ancestor));
                    }
                }
            }
            let path = self.path_at(self.directories.len() - 1);
            validate_private_home_parent(self.final_directory(), owner_uid)
                .map_err(|error| error.at_path(&path, PrivateHomeObjectRole::Ancestor))?;
            Ok(())
        }

        fn path_at(&self, directory_index: usize) -> PathBuf {
            let mut path = PathBuf::from("/");
            for component in self.components.iter().take(directory_index) {
                path.push(OsStr::from_bytes(component.as_bytes()));
            }
            path
        }
    }

    impl PrivateHomeRollbackStage {
        fn create(parent: RawFd, owner_uid: libc::uid_t) -> Result<Self, PrivateHomeError> {
            for _ in 0..8 {
                let stage_name = random_component(".substrate-home-rollback-")?;
                match mkdirat_exact_mode(parent, &stage_name)? {
                    DirectoryCreation::Existing => continue,
                    DirectoryCreation::Created => {
                        let directory = openat_file(
                            parent,
                            &stage_name,
                            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                            0,
                        )
                        .map_err(|_| {
                            PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable)
                        })?;
                        converge_created_owner(directory.as_raw_fd(), owner_uid).map_err(|_| {
                            PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable)
                        })?;
                        // SAFETY: directory is the newly created rollback-stage container.
                        if unsafe {
                            libc::fchmod(directory.as_raw_fd(), PRIVATE_HOME_ROLLBACK_STAGE_MODE)
                        } != 0
                        {
                            return Err(PrivateHomeError::new(
                                PrivateHomeReason::ValidationUnavailable,
                            ));
                        }
                        let stat = fstat(directory.as_raw_fd()).map_err(|_| {
                            PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable)
                        })?;
                        return Ok(Self {
                            directory,
                            stage_name,
                            candidate_name: random_component("candidate-")?,
                            device_id: stat.st_dev as u64,
                            inode: stat.st_ino as u64,
                        });
                    }
                }
            }
            Err(PrivateHomeError::new(
                PrivateHomeReason::ValidationUnavailable,
            ))
        }

        #[cfg_attr(
            target_os = "linux",
            allow(
                clippy::unnecessary_cast,
                reason = "Darwin dev_t and ino_t require normalization to u64"
            )
        )]
        fn cleanup_empty_container_best_effort(&self, parent: RawFd) {
            let Ok(stat) = fstat(self.directory.as_raw_fd()) else {
                return;
            };
            if stat.st_dev as u64 != self.device_id || stat.st_ino as u64 != self.inode {
                return;
            }
            if validate_named_identity(parent, &self.stage_name, &stat).is_err() {
                return;
            }
            // SAFETY: parent and stage_name still reference the same empty rollback container.
            unsafe {
                libc::unlinkat(parent, self.stage_name.as_ptr(), libc::AT_REMOVEDIR);
            }
        }
    }

    struct TrustedDirectoryLock<'a> {
        file: &'a File,
    }

    impl<'a> TrustedDirectoryLock<'a> {
        fn acquire(file: &'a File) -> Result<Self, TrustedFsError> {
            // SAFETY: file owns a live directory descriptor for this lock lifetime.
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
                return Err(io_error_value("lock trusted directory"));
            }
            Ok(Self { file })
        }
    }

    impl Drop for TrustedDirectoryLock<'_> {
        fn drop(&mut self) {
            // SAFETY: the directory descriptor outlives this guard.
            unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_UN) };
        }
    }

    pub(crate) struct TrustedFileLock<'a> {
        file: Option<&'a TrustedFile>,
    }

    pub(crate) struct TrustedOwnedFileLock {
        file: Option<File>,
        perf: Option<(std::time::Instant, std::time::Duration, Vec<usize>)>,
    }

    #[cfg(target_env = "gnu")]
    #[inline(never)]
    fn perf_authority_caller_stack() -> Vec<usize> {
        static BASE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let base = *BASE.get_or_init(|| {
            let mut info = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
            // SAFETY: the diagnostic function is mapped; dladdr initializes info on success.
            unsafe {
                if libc::dladdr(
                    perf_authority_caller_stack as *const libc::c_void,
                    info.as_mut_ptr(),
                ) == 0
                {
                    return 0;
                }
                info.assume_init().dli_fbase as usize
            }
        });
        if base == 0 {
            return Vec::new();
        }
        let mut frames = [std::ptr::null_mut(); 48];
        // SAFETY: frames supplies exactly 48 writable slots for instruction pointers.
        let count = unsafe { libc::backtrace(frames.as_mut_ptr(), 48) };
        frames
            .iter()
            .take(count.max(0) as usize)
            .map(|address| (*address as usize).saturating_sub(base).saturating_sub(1))
            .collect()
    }

    #[cfg(not(target_env = "gnu"))]
    fn perf_authority_caller_stack() -> Vec<usize> {
        Vec::new()
    }

    fn perf_authority_lock_matches(device: u64, inode: u64) -> bool {
        static IDENTITY: std::sync::OnceLock<Option<(u64, u64)>> = std::sync::OnceLock::new();
        IDENTITY
            .get_or_init(|| {
                let value = std::env::var("SUBSTRATE_AUTHORITY_AB_LOCK").ok()?;
                let (device, inode) = value.split_once(':')?;
                Some((device.parse().ok()?, inode.parse().ok()?))
            })
            .as_ref()
            == Some(&(device, inode))
    }

    impl TrustedFileLock<'_> {
        pub(crate) fn release(mut self) -> Result<(), TrustedFsError> {
            let file = self
                .file
                .take()
                .ok_or_else(|| TrustedFsError::new("trusted lock already released"))?;
            // SAFETY: descriptor is live and owns this flock.
            if unsafe { libc::flock(file.file.as_raw_fd(), libc::LOCK_UN) } != 0 {
                return Err(io_error_value("release trusted file lock"));
            }
            Ok(())
        }
    }

    impl Drop for TrustedFileLock<'_> {
        fn drop(&mut self) {
            if let Some(file) = self.file.take() {
                // SAFETY: descriptor remains live; fd close also releases after any failure.
                unsafe { libc::flock(file.file.as_raw_fd(), libc::LOCK_UN) };
            }
        }
    }

    impl Drop for TrustedOwnedFileLock {
        fn drop(&mut self) {
            if let Some(file) = self.file.take() {
                let held = self
                    .perf
                    .take()
                    .map(|(acquired, wait, stack)| (acquired.elapsed(), wait, stack));
                // SAFETY: descriptor is live and owns this flock through dup(2).
                unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
                if let Some((held, wait, stack)) = held {
                    let end = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_micros();
                    eprintln!(
                        "authority_ab_lock {} {} {}",
                        end,
                        wait.as_micros(),
                        held.as_micros()
                    );
                    if !stack.is_empty() {
                        let offsets = stack
                            .iter()
                            .map(|offset| format!("{offset:x}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        eprintln!("authority_ab_callers {end} {offsets}");
                    }
                }
            }
        }
    }

    struct DirectoryStream(*mut libc::DIR);

    impl DirectoryStream {
        fn close(mut self) -> Result<(), TrustedFsError> {
            // SAFETY: the stream is live and this consumes its sole owner.
            let result = unsafe { libc::closedir(self.0) };
            self.0 = std::ptr::null_mut();
            if result == 0 {
                Ok(())
            } else {
                Err(io_error_value("close trusted directory enumeration"))
            }
        }
    }

    impl Drop for DirectoryStream {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a non-null stream is owned by this guard and not yet closed.
                unsafe { libc::closedir(self.0) };
            }
        }
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum EntryKind {
        Directory,
        RegularFile,
        Symlink,
        Other,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct DirectoryEntry {
        pub(crate) name: String,
        pub(crate) kind: EntryKind,
        device_id: u64,
        inode: u64,
    }

    #[cfg(target_os = "linux")]
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) struct TrustedEntryMetadataV1 {
        device_id: u64,
        inode: u64,
        owner_uid: u32,
        mode: u32,
        link_count: u64,
        size: u64,
        modified_seconds: i64,
        modified_nanoseconds: i64,
        changed_seconds: i64,
        changed_nanoseconds: i64,
    }

    #[cfg(target_os = "linux")]
    impl TrustedEntryMetadataV1 {
        pub(crate) fn identifies_directory(&self, entry: &DirectoryEntry) -> bool {
            entry.kind == EntryKind::Directory
                && self.device_id == entry.device_id
                && self.inode == entry.inode
        }

        /// For an owner publishing a sibling file: directory contents/timestamps
        /// may advance, while the original directory and security cannot.
        pub(crate) fn same_identity_and_security(self, other: Self) -> bool {
            self.device_id == other.device_id
                && self.inode == other.inode
                && self.owner_uid == other.owner_uid
                && self.mode == other.mode
                && self.link_count == other.link_count
        }

        pub(crate) fn link_count(self) -> u64 {
            self.link_count
        }
    }

    /// Opaque descriptor-rooted inventory discovery; never exports filesystem authority.
    #[cfg(target_os = "linux")]
    pub(crate) struct HeldE3AgentInventoryRootV1 {
        directory: TrustedDirectory,
        identity: config_projection::CanonicalDirectoryV1,
        scope: &'static str,
        prefix: &'static str,
        owner_uid: Option<libc::uid_t>,
        discovered: std::sync::Mutex<Option<Vec<(String, DirectoryEntry)>>>,
    }

    #[cfg(target_os = "linux")]
    impl HeldE3AgentInventoryRootV1 {
        pub(crate) fn from_global(
            root: &TrustedAuthorityRoot,
        ) -> Result<Self, config_projection::ConfigProjectionFailureV1> {
            use config_projection::ConfigProjectionFailureV1::UnsupportedSecurityPosture as Security;
            root.revalidate().map_err(|_| Security)?;
            let file = root.directory.file.try_clone().map_err(|_| Security)?;
            let identity =
                config_projection::CanonicalDirectoryV1::capture_linux_from_fd(file.as_fd())?;
            Ok(Self {
                directory: TrustedDirectory {
                    current_only: false,
                    current_owner: None,
                    file,
                    device_id: root.directory.device_id,
                    owner_uid: root.directory.owner_uid,
                },
                identity,
                scope: "global",
                prefix: "agents",
                owner_uid: Some(root.owner_uid),
                discovered: std::sync::Mutex::new(None),
            })
        }

        pub(crate) fn from_workspace(
            root: &TrustedWorkspaceRoot,
        ) -> Result<Self, config_projection::ConfigProjectionFailureV1> {
            use config_projection::ConfigProjectionFailureV1::UnsupportedSecurityPosture as Security;
            root.revalidate().map_err(|_| Security)?;
            let file = root.file.try_clone().map_err(|_| Security)?;
            let stat = fstat(file.as_raw_fd()).map_err(|_| Security)?;
            let identity =
                config_projection::CanonicalDirectoryV1::capture_linux_from_fd(file.as_fd())?;
            Ok(Self {
                directory: TrustedDirectory {
                    current_only: false,
                    current_owner: None,
                    file,
                    device_id: stat.st_dev,
                    owner_uid: effective_uid(),
                },
                identity,
                scope: "workspace",
                prefix: ".substrate/agents",
                owner_uid: None,
                discovered: std::sync::Mutex::new(None),
            })
        }

        pub(crate) fn source_relative_paths(
            &self,
        ) -> Result<Vec<String>, config_projection::ConfigProjectionFailureV1> {
            use config_projection::ConfigProjectionFailureV1::{
                UnsupportedSecurityPosture as Security, WrongBinding,
            };
            self.identity
                .revalidate_linux_from_fd(self.directory.file.as_fd())
                .map_err(|_| Security)?;
            let mut directory = TrustedDirectory {
                current_only: false,
                current_owner: None,
                file: self.directory.file.try_clone().map_err(|_| Security)?,
                device_id: self.directory.device_id,
                owner_uid: self.directory.owner_uid,
            };
            let mut snapshot = Vec::new();
            let mut missing = false;
            for name in self.prefix.split('/') {
                let entries = directory.entries().map_err(|_| Security)?;
                let Some(entry) = entries.into_iter().find(|entry| entry.name == name) else {
                    missing = true;
                    break;
                };
                if entry.kind != EntryKind::Directory {
                    return Err(WrongBinding);
                }
                let file = openat_file(
                    directory.file.as_raw_fd(),
                    &component(name).map_err(|_| WrongBinding)?,
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                    0,
                )
                .map_err(|_| Security)?;
                let stat = fstat(file.as_raw_fd()).map_err(|_| Security)?;
                if stat.st_dev != self.directory.device_id || stat.st_ino != entry.inode {
                    return Err(WrongBinding);
                }
                snapshot.push((name.to_string(), entry));
                directory = TrustedDirectory {
                    current_only: false,
                    current_owner: None,
                    file,
                    device_id: stat.st_dev,
                    owner_uid: directory.owner_uid,
                };
            }
            let mut paths = Vec::new();
            if !missing {
                for entry in directory.entries().map_err(|_| Security)? {
                    if entry.kind != EntryKind::RegularFile {
                        return Err(WrongBinding);
                    }
                    if entry.name.ends_with(".yaml") {
                        paths.push(format!("{}/{}", self.prefix, entry.name));
                    }
                    snapshot.push((self.prefix.to_string(), entry));
                }
            }
            paths.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            snapshot.sort_by(|a, b| {
                (a.0.as_bytes(), a.1.name.as_bytes()).cmp(&(b.0.as_bytes(), b.1.name.as_bytes()))
            });
            let mut discovered = self.discovered.lock().map_err(|_| Security)?;
            if let Some(expected) = &*discovered {
                if expected != &snapshot {
                    return Err(Security);
                }
            } else {
                *discovered = Some(snapshot);
            }
            Ok(paths)
        }

        pub(crate) fn revalidate(
            &self,
        ) -> Result<(), config_projection::ConfigProjectionFailureV1> {
            use config_projection::ConfigProjectionFailureV1::UnsupportedSecurityPosture as Security;
            self.identity
                .revalidate_linux_from_fd(self.directory.file.as_fd())
                .map_err(|_| Security)?;
            if let Some(owner) = self.owner_uid {
                let stat = fstat(self.directory.file.as_raw_fd()).map_err(|_| Security)?;
                validate_private_home_stat(&stat, owner).map_err(|_| Security)?;
                validate_final_private_home_acl(self.directory.file.as_raw_fd(), &stat, owner)
                    .map_err(|_| Security)?;
            }
            self.source_relative_paths().map_err(|_| Security)?;
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) struct HeldE3AgentInventorySourceV1<'root> {
        root: &'root HeldE3AgentInventoryRootV1,
        directories: Vec<(File, String, TrustedEntryMetadataV1)>,
        file: File,
        name: String,
        metadata: TrustedEntryMetadataV1,
        bytes: Vec<u8>,
        material: config_projection::AgentInventorySourceMaterialV1,
    }

    #[cfg(target_os = "linux")]
    impl<'root> HeldE3AgentInventorySourceV1<'root> {
        pub(crate) fn open(
            root: &'root HeldE3AgentInventoryRootV1,
            relative_path: &str,
        ) -> Result<Self, config_projection::ConfigProjectionFailureV1> {
            use config_projection::ConfigProjectionFailureV1::{
                UnsupportedSecurityPosture as Security, WrongBinding,
            };
            use sha2::{Digest, Sha256};
            use std::io::Read;
            let name = relative_path
                .strip_prefix(&format!("{}/", root.prefix))
                .filter(|name| !name.is_empty() && !name.contains('/') && name.ends_with(".yaml"))
                .ok_or(WrongBinding)?;
            if !root
                .source_relative_paths()?
                .iter()
                .any(|path| path == relative_path)
            {
                return Err(WrongBinding);
            }
            let mut directory = root.directory.file.try_clone().map_err(|_| Security)?;
            let mut directories = Vec::new();
            for part in root.prefix.split('/') {
                let file = openat_file(
                    directory.as_raw_fd(),
                    &component(part).map_err(|_| WrongBinding)?,
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                    0,
                )
                .map_err(|_| Security)?;
                let stat = fstat(file.as_raw_fd()).map_err(|_| Security)?;
                if stat.st_dev != root.directory.device_id
                    || stat.st_mode & libc::S_IFMT != libc::S_IFDIR
                {
                    return Err(WrongBinding);
                }
                let metadata = trusted_entry_metadata(&stat).map_err(|_| Security)?;
                directories.push((directory, part.to_string(), metadata));
                directory = file;
            }
            let mut file = openat_file(
                directory.as_raw_fd(),
                &component(name).map_err(|_| WrongBinding)?,
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
                0,
            )
            .map_err(|_| Security)?;
            let stat = fstat(file.as_raw_fd()).map_err(|_| Security)?;
            let metadata = trusted_entry_metadata(&stat).map_err(|_| Security)?;
            if stat.st_mode & libc::S_IFMT != libc::S_IFREG
                || stat.st_dev != root.directory.device_id
                || stat.st_nlink != 1
            {
                return Err(WrongBinding);
            }
            {
                let discovered = root.discovered.lock().map_err(|_| Security)?;
                let entry = discovered
                    .as_ref()
                    .and_then(|entries| {
                        entries
                            .iter()
                            .find(|(prefix, entry)| prefix == root.prefix && entry.name == name)
                    })
                    .ok_or(WrongBinding)?;
                if entry.1.device_id != stat.st_dev || entry.1.inode != stat.st_ino {
                    return Err(WrongBinding);
                }
            }
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|_| Security)?;
            let raw_bytes_sha256 = format!("{:x}", Sha256::digest(&bytes));
            let mut material = config_projection::AgentInventorySourceMaterialV1 {
                inventory_scope: root.scope.to_string(),
                accepted_root: root.identity.clone(),
                relative_path: relative_path.to_string(),
                file_device_id: stat.st_dev,
                file_inode: stat.st_ino,
                byte_length: bytes.len() as u64,
                source_revision: format!("aisr1_{raw_bytes_sha256}"),
                raw_bytes_sha256,
                source_hash: String::new(),
            };
            let mut value = serde_json::to_value(&material).map_err(|_| WrongBinding)?;
            value
                .as_object_mut()
                .ok_or(WrongBinding)?
                .remove("source_hash");
            material.source_hash = config_projection::ConfigProjectionCodecV1::domain_sha256(
                "substrate.e3.agent-inventory-source.v1",
                &serde_json::json!({"source": value}),
            )?;
            // The last retained directory is the exact file-name parent.
            directories.push((directory, String::new(), metadata));
            let held = Self {
                root,
                directories,
                file,
                name: name.to_string(),
                metadata,
                bytes,
                material,
            };
            held.revalidate()?;
            Ok(held)
        }

        pub(crate) fn source_bytes(&self) -> &[u8] {
            &self.bytes
        }
        pub(crate) fn source_material(&self) -> &config_projection::AgentInventorySourceMaterialV1 {
            &self.material
        }

        pub(crate) fn revalidate(
            &self,
        ) -> Result<(), config_projection::ConfigProjectionFailureV1> {
            use config_projection::ConfigProjectionFailureV1::UnsupportedSecurityPosture as Security;
            use std::os::unix::fs::FileExt;
            self.root.revalidate()?;
            for (parent, name, expected) in &self.directories {
                if name.is_empty() {
                    continue;
                }
                let file = openat_file(
                    parent.as_raw_fd(),
                    &component(name).map_err(|_| Security)?,
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                    0,
                )
                .map_err(|_| Security)?;
                let observed =
                    trusted_entry_metadata(&fstat(file.as_raw_fd()).map_err(|_| Security)?)
                        .map_err(|_| Security)?;
                if observed.device_id != expected.device_id
                    || observed.inode != expected.inode
                    || observed.mode != expected.mode
                    || observed.owner_uid != expected.owner_uid
                {
                    return Err(Security);
                }
            }
            let parent = &self.directories.last().ok_or(Security)?.0;
            let named = openat_file(
                parent.as_raw_fd(),
                &component(&self.name).map_err(|_| Security)?,
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
                0,
            )
            .map_err(|_| Security)?;
            for file in [&self.file, &named] {
                let current =
                    trusted_entry_metadata(&fstat(file.as_raw_fd()).map_err(|_| Security)?)
                        .map_err(|_| Security)?;
                if current != self.metadata || current.size != self.bytes.len() as u64 {
                    return Err(Security);
                }
            }
            let mut bytes = vec![0; self.bytes.len()];
            self.file
                .read_exact_at(&mut bytes, 0)
                .map_err(|_| Security)?;
            if bytes != self.bytes {
                return Err(Security);
            }
            if trusted_entry_metadata(&fstat(self.file.as_raw_fd()).map_err(|_| Security)?)
                .map_err(|_| Security)?
                != self.metadata
            {
                return Err(Security);
            }
            Ok(())
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    type StorageReopenTestHook = Box<dyn FnOnce(&TrustedAuthorityRoot)>;

    #[cfg(all(test, target_os = "linux"))]
    thread_local! {
        static STORAGE_REOPEN_BEFORE_OPEN: std::cell::RefCell<Option<StorageReopenTestHook>> =
            const { std::cell::RefCell::new(None) };
        static STORAGE_REOPEN_AFTER_OPEN: std::cell::RefCell<Option<StorageReopenTestHook>> =
            const { std::cell::RefCell::new(None) };
    }

    impl TrustedAuthorityRoot {
        #[cfg(target_os = "linux")]
        pub(crate) fn ordinary_current(mut self) -> Self {
            self.directory.current_only = true;
            self
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn ordinary_owner(mut self, session: &str) -> Self {
            self.directory.current_only = true;
            self.directory.current_owner = Some(session.to_owned());
            self
        }

        pub(in crate::execution::agent_runtime::host_session_authority) fn reopen_for_dispatch_policy_commitment_storage(
            &self,
        ) -> Result<Self, TrustedFsError> {
            self.revalidate()?;
            #[cfg(all(test, target_os = "linux"))]
            STORAGE_REOPEN_BEFORE_OPEN.with(|hook| {
                if let Some(hook) = hook.borrow_mut().take() {
                    hook(self);
                }
            });
            let mut reopened =
                Self::open_for_owner(Path::new(&self.identity.physical_path), self.owner_uid)?;
            reopened.directory.current_only = self.directory.current_only;
            reopened
                .directory
                .current_owner
                .clone_from(&self.directory.current_owner);
            #[cfg(all(test, target_os = "linux"))]
            STORAGE_REOPEN_AFTER_OPEN.with(|hook| {
                if let Some(hook) = hook.borrow_mut().take() {
                    hook(&reopened);
                }
            });
            if reopened.identity != self.identity {
                return Err(TrustedFsError::new(
                    "trusted root physical identity changed",
                ));
            }
            self.revalidate()?;
            reopened.revalidate()?;
            Ok(reopened)
        }

        pub(crate) fn open(raw_path: &Path) -> Result<Self, TrustedFsError> {
            Self::open_for_owner(raw_path, effective_uid())
        }

        pub(crate) fn open_for_owner(
            raw_path: &Path,
            owner_uid: libc::uid_t,
        ) -> Result<Self, TrustedFsError> {
            validate_bootstrap_input(raw_path)?;
            let (parent_chain, name) = open_private_home_parent(raw_path, owner_uid)
                .map_err(private_home_trusted_error)?;
            let parent = parent_chain.final_directory();
            let _lock = TrustedDirectoryLock::acquire(parent)?;
            let file = openat_file(
                parent.as_raw_fd(),
                &name,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            let stat = fstat(file.as_raw_fd())?;
            validate_private_home_stat(&stat, owner_uid).map_err(private_home_trusted_error)?;
            validate_final_private_home_acl(file.as_raw_fd(), &stat, owner_uid)
                .map_err(private_home_trusted_error)?;
            let root = Self::from_opened(
                file,
                owner_uid,
                raw_path,
                PrivateHomeCandidateProvenance::PreExisting,
            )
            .map_err(private_home_trusted_error)?;
            parent_chain
                .revalidate(owner_uid)
                .map_err(private_home_trusted_error)?;
            validate_named_private_home(parent.as_raw_fd(), &name, &stat, owner_uid)
                .map_err(private_home_trusted_error)?;
            Ok(root)
        }

        fn from_opened(
            file: File,
            owner_uid: libc::uid_t,
            requested_home: &Path,
            candidate_provenance: PrivateHomeCandidateProvenance,
        ) -> Result<Self, PrivateHomeError> {
            let error_at_root = |error: PrivateHomeError| {
                error
                    .at_path(requested_home, PrivateHomeObjectRole::FinalRoot)
                    .for_attempt_with_provenance(requested_home, candidate_provenance)
            };
            let stat = fstat(file.as_raw_fd()).map_err(|_| {
                error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ))
            })?;
            validate_private_home_stat(&stat, owner_uid).map_err(error_at_root)?;
            validate_final_private_home_acl(file.as_raw_fd(), &stat, owner_uid)
                .map_err(error_at_root)?;
            let opened_physical_path = physical_path_from_handle(&file).map_err(|_| {
                error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ))
            })?;
            let physical_utf8 = opened_physical_path
                .to_str()
                .filter(|path| path.starts_with('/') && !path.ends_with(" (deleted)"))
                .ok_or_else(|| {
                    error_at_root(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    ))
                })?;
            let identity = directory_identity(&file, physical_utf8, &stat).map_err(|_| {
                error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ))
            })?;
            let root = Self {
                directory: TrustedDirectory {
                    current_only: false,
                    current_owner: None,
                    file,
                    device_id: stat.st_dev as u64,
                    owner_uid,
                },
                identity,
                owner_uid,
                requested_home: requested_home.to_path_buf(),
                candidate_provenance,
            };
            root.revalidate_private_home()?;
            Ok(root)
        }

        pub(crate) fn identity(&self) -> &CanonicalDirectoryV1 {
            &self.identity
        }

        pub(crate) fn revalidate(&self) -> Result<(), TrustedFsError> {
            let stat = fstat(self.directory.file.as_raw_fd())?;
            validate_private_home_stat(&stat, self.owner_uid)
                .map_err(private_home_trusted_error)?;
            validate_final_private_home_acl(self.directory.file.as_raw_fd(), &stat, self.owner_uid)
                .map_err(private_home_trusted_error)?;
            if stat.st_dev as u64 != self.directory.device_id {
                return Err(TrustedFsError::new(
                    "trusted root physical identity changed",
                ));
            }
            let current_path = physical_path_from_handle(&self.directory.file)?;
            if current_path.to_str() != Some(self.identity.physical_path.as_str()) {
                return Err(TrustedFsError::new("trusted root physical path changed"));
            }
            match &self.identity.physical_identity {
                DirectoryPhysicalIdentityV1::Linux { device_id, inode }
                    if *device_id == stat.st_dev as u64 && *inode == stat.st_ino as u64 =>
                {
                    Ok(())
                }
                #[cfg(target_os = "macos")]
                DirectoryPhysicalIdentityV1::MacOs {
                    volume_uuid,
                    file_id,
                    case_sensitive,
                } => {
                    let (current_uuid, current_case_sensitive) =
                        macos_volume_identity(self.directory.file.as_raw_fd())?;
                    if *volume_uuid == current_uuid
                        && *file_id == stat.st_ino as u64
                        && *case_sensitive == current_case_sensitive
                    {
                        Ok(())
                    } else {
                        Err(TrustedFsError::new(
                            "trusted root physical identity changed",
                        ))
                    }
                }
                _ => Err(TrustedFsError::new(
                    "trusted root physical identity changed",
                )),
            }
        }

        pub(crate) fn revalidate_private_home(&self) -> Result<(), PrivateHomeError> {
            let error_at_root = |error: PrivateHomeError| {
                let error = error
                    .at_path(&self.requested_home, PrivateHomeObjectRole::FinalRoot)
                    .for_attempt_with_provenance(&self.requested_home, self.candidate_provenance);
                if self.candidate_provenance == PrivateHomeCandidateProvenance::Created {
                    error.with_candidate_rollback(
                        PrivateHomeCandidateRollback::DisarmedAfterAcceptance,
                    )
                } else {
                    error
                }
            };
            let stat = fstat(self.directory.file.as_raw_fd()).map_err(|_| {
                error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ))
            })?;
            validate_private_home_stat(&stat, self.owner_uid).map_err(error_at_root)?;
            validate_final_private_home_acl(self.directory.file.as_raw_fd(), &stat, self.owner_uid)
                .map_err(error_at_root)?;
            if stat.st_dev as u64 != self.directory.device_id {
                return Err(error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::Replaced,
                )));
            }
            let current_path = physical_path_from_handle(&self.directory.file).map_err(|_| {
                error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ))
            })?;
            if current_path.to_str() != Some(self.identity.physical_path.as_str()) {
                return Err(error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::Replaced,
                )));
            }
            let identity_matches = match &self.identity.physical_identity {
                DirectoryPhysicalIdentityV1::Linux { device_id, inode } => {
                    *device_id == stat.st_dev as u64 && *inode == stat.st_ino as u64
                }
                #[cfg(target_os = "macos")]
                DirectoryPhysicalIdentityV1::MacOs {
                    volume_uuid,
                    file_id,
                    case_sensitive,
                } => {
                    let (current_uuid, current_case_sensitive) =
                        macos_volume_identity(self.directory.file.as_raw_fd()).map_err(|_| {
                            error_at_root(PrivateHomeError::new(
                                PrivateHomeReason::ValidationUnavailable,
                            ))
                        })?;
                    *volume_uuid == current_uuid
                        && *file_id == stat.st_ino as u64
                        && *case_sensitive == current_case_sensitive
                }
                _ => false,
            };
            if !identity_matches {
                return Err(error_at_root(PrivateHomeError::new(
                    PrivateHomeReason::Replaced,
                )));
            }
            Ok(())
        }

        pub(crate) fn directory(&self) -> &TrustedDirectory {
            &self.directory
        }

        pub(crate) fn ensure_scaffold_directory(
            &self,
            name: &str,
        ) -> Result<TrustedScaffoldDirectory, TrustedFsError> {
            let root = TrustedScaffoldDirectory {
                file: self
                    .directory
                    .file
                    .try_clone()
                    .map_err(io_error("duplicate private home handle"))?,
                device_id: self.directory.device_id,
                owner_uid: self.owner_uid,
            };
            root.ensure_directory(name)
        }
    }

    impl TrustedWorkspaceRoot {
        pub(crate) fn open_exact(expected: &CanonicalDirectoryV1) -> Result<Self, TrustedFsError> {
            let path = Path::new(&expected.physical_path);
            if !path.is_absolute()
                || path.components().any(|component| {
                    !matches!(component, Component::RootDir | Component::Normal(_))
                })
            {
                return Err(TrustedFsError::new(
                    "workspace root requires an absolute normalized path",
                ));
            }
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW)
                .open(path)
                .map_err(|error| TrustedFsError::from_io("open exact workspace root", error))?;
            let stat = fstat(file.as_raw_fd())?;
            let physical_path = physical_path_from_handle(&file)?;
            let physical_utf8 = physical_path
                .to_str()
                .filter(|path| path.starts_with('/') && !path.ends_with(" (deleted)"))
                .ok_or_else(|| {
                    TrustedFsError::new("opened workspace has no stable UTF-8 physical path")
                })?;
            let identity = directory_identity(&file, physical_utf8, &stat)?;
            if &identity != expected {
                return Err(TrustedFsError::new(
                    "workspace root physical identity does not match request",
                ));
            }
            let opened = Self { file, identity };
            opened.revalidate()?;
            Ok(opened)
        }

        pub(crate) fn revalidate(&self) -> Result<(), TrustedFsError> {
            let stat = fstat(self.file.as_raw_fd())?;
            let physical_path = physical_path_from_handle(&self.file)?;
            if physical_path.to_str() != Some(self.identity.physical_path.as_str())
                || directory_identity(&self.file, &self.identity.physical_path, &stat)?
                    != self.identity
            {
                return Err(TrustedFsError::new(
                    "workspace root physical identity changed",
                ));
            }
            Ok(())
        }
    }

    impl TrustedScaffoldDirectory {
        pub(crate) fn ensure_directory(&self, name: &str) -> Result<Self, TrustedFsError> {
            let name = component(name)?;
            let _lock = TrustedDirectoryLock::acquire(&self.file)?;
            let creation = mkdirat_exact_mode(self.file.as_raw_fd(), &name)
                .map_err(private_home_trusted_error)?;
            let file = openat_file(
                self.file.as_raw_fd(),
                &name,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            if creation == DirectoryCreation::Created {
                converge_created_owner(file.as_raw_fd(), self.owner_uid)?;
                // SAFETY: legitimate creators serialize on the parent lock, and file is the
                // first no-follow-opened candidate descriptor for this creation attempt.
                if unsafe { libc::fchmod(file.as_raw_fd(), DIRECTORY_MODE) } != 0 {
                    return Err(io_error_value("set private scaffold directory mode"));
                }
            }
            validate_scaffold_directory(&file, self.device_id, self.owner_uid, creation)?;
            let accepted = fstat(file.as_raw_fd())?;
            validate_named_identity(self.file.as_raw_fd(), &name, &accepted)?;
            file.sync_all()
                .map_err(io_error("sync private scaffold directory"))?;
            self.file
                .sync_all()
                .map_err(io_error("sync private scaffold parent"))?;
            Ok(Self {
                file,
                device_id: self.device_id,
                owner_uid: self.owner_uid,
            })
        }

        pub(crate) fn ensure_file_if_missing(
            &self,
            name: &str,
            contents: &[u8],
        ) -> Result<(), TrustedFsError> {
            use std::io::Write as _;

            let name = component(name)?;
            let mut created = match openat_file(
                self.file.as_raw_fd(),
                &name,
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                FILE_MODE,
            ) {
                Ok(file) => file,
                Err(error) if error.is_already_exists() => {
                    let existing = openat_file(
                        self.file.as_raw_fd(),
                        &name,
                        libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                        0,
                    )?;
                    validate_scaffold_file(&existing, self.device_id, self.owner_uid, false)?;
                    return Ok(());
                }
                Err(error) => return Err(error),
            };
            converge_created_owner(created.as_raw_fd(), self.owner_uid)?;
            // SAFETY: created is the O_EXCL file returned by this call.
            if unsafe { libc::fchmod(created.as_raw_fd(), FILE_MODE) } != 0 {
                return Err(io_error_value("set private scaffold file mode"));
            }
            validate_scaffold_file(&created, self.device_id, self.owner_uid, true)?;
            created
                .write_all(contents)
                .map_err(io_error("write private scaffold file"))?;
            created
                .sync_all()
                .map_err(io_error("sync private scaffold file"))?;
            self.file
                .sync_all()
                .map_err(io_error("sync private scaffold parent"))
        }
    }

    pub(crate) fn ensure_private_substrate_home(
        raw_path: &Path,
        owner_uid: libc::uid_t,
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            || {},
            || {},
            || {},
            || {},
            || {},
            || {},
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_private_substrate_home_with_after_create_for_test(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        after_create: impl FnOnce(),
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            after_create,
            || {},
            || {},
            || {},
            || {},
            || {},
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_private_substrate_home_with_after_first_open_for_test(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        after_first_open: impl FnOnce(),
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            || {},
            after_first_open,
            || {},
            || {},
            || {},
            || {},
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_private_substrate_home_with_before_from_opened_for_test(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        before_from_opened: impl FnOnce(),
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            || {},
            || {},
            before_from_opened,
            || {},
            || {},
            || {},
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_private_substrate_home_with_before_cleanup_for_test(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        before_cleanup: impl FnOnce(),
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            || {},
            || {},
            || {},
            before_cleanup,
            || {},
            || {},
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_private_substrate_home_with_after_cleanup_for_test(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        after_cleanup: impl FnOnce(),
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            || {},
            || {},
            || {},
            || {},
            after_cleanup,
            || {},
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_private_substrate_home_with_after_acceptance_for_test(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        after_acceptance: impl FnOnce(),
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError> {
        ensure_private_substrate_home_with(
            raw_path,
            owner_uid,
            || {},
            || {},
            || {},
            || {},
            || {},
            after_acceptance,
        )
    }

    #[cfg_attr(
        target_os = "linux",
        allow(
            clippy::unnecessary_cast,
            reason = "Darwin dev_t and ino_t require normalization to u64"
        )
    )]
    #[allow(
        clippy::too_many_arguments,
        reason = "Test-only phase hooks bracket candidate lifecycle crash points without widening callers"
    )]
    fn ensure_private_substrate_home_with<
        AfterCreate,
        AfterFirstOpen,
        BeforeFromOpened,
        BeforeCleanup,
        AfterCleanup,
        AfterAcceptance,
    >(
        raw_path: &Path,
        owner_uid: libc::uid_t,
        after_create: AfterCreate,
        after_first_open: AfterFirstOpen,
        before_from_opened: BeforeFromOpened,
        before_cleanup: BeforeCleanup,
        after_cleanup: AfterCleanup,
        after_acceptance: AfterAcceptance,
    ) -> Result<TrustedAuthorityRoot, PrivateHomeError>
    where
        AfterCreate: FnOnce(),
        AfterFirstOpen: FnOnce(),
        BeforeFromOpened: FnOnce(),
        BeforeCleanup: FnOnce(),
        AfterCleanup: FnOnce(),
        AfterAcceptance: FnOnce(),
    {
        validate_bootstrap_input(raw_path)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))
            .map_err(|error| {
                error
                    .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                    .for_attempt(raw_path, false)
            })?;
        let parent_path = raw_path
            .parent()
            .filter(|parent| *parent != raw_path)
            .ok_or_else(|| PrivateHomeError::new(PrivateHomeReason::MissingParent))
            .map_err(|error| {
                error
                    .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                    .for_attempt(raw_path, false)
            })?;
        let name = raw_path
            .file_name()
            .ok_or_else(|| PrivateHomeError::new(PrivateHomeReason::WrongType))
            .map_err(|error| {
                error
                    .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                    .for_attempt(raw_path, false)
            })?;
        let name = c_string(name)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))
            .map_err(|error| {
                error
                    .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                    .for_attempt(raw_path, false)
            })?;
        let parent_chain = open_private_home_parent_chain(parent_path, owner_uid)
            .map_err(|error| error.for_attempt(raw_path, false))?;
        let parent = parent_chain.final_directory();
        let _lock = TrustedDirectoryLock::acquire(parent)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))
            .map_err(|error| {
                error
                    .at_path(parent_path, PrivateHomeObjectRole::Ancestor)
                    .for_attempt(raw_path, false)
            })?;
        parent_chain
            .revalidate(owner_uid)
            .map_err(|error| error.for_attempt(raw_path, false))?;

        let creation = mkdirat_exact_mode(parent.as_raw_fd(), &name).map_err(|error| {
            error
                .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                .for_attempt(raw_path, false)
        })?;
        if creation == DirectoryCreation::Created {
            after_create();
        }
        let candidate_created = creation == DirectoryCreation::Created;
        let candidate_provenance = if candidate_created {
            PrivateHomeCandidateProvenance::Created
        } else {
            PrivateHomeCandidateProvenance::PreExisting
        };
        let error_at_root = |error: PrivateHomeError| {
            error
                .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                .for_attempt_with_provenance(raw_path, candidate_provenance)
        };
        let error_at_parent = |error: PrivateHomeError| {
            error
                .at_path(parent_path, PrivateHomeObjectRole::Ancestor)
                .for_attempt_with_provenance(raw_path, candidate_provenance)
        };
        let mut before_cleanup = Some(before_cleanup);
        let mut after_cleanup = Some(after_cleanup);
        let mut rollback_created = |error: PrivateHomeError, opened: File| {
            if candidate_provenance != PrivateHomeCandidateProvenance::Created {
                return error;
            }
            if let Some(hook) = before_cleanup.take() {
                hook();
            }
            let error =
                rollback_created_private_home_candidate(parent, &name, owner_uid, opened, error);
            if let Some(hook) = after_cleanup.take() {
                hook();
            }
            error
        };

        let opened = openat_file(
            parent.as_raw_fd(),
            &name,
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            0,
        )
        .map_err(|_| {
            private_home_candidate_open_error(parent.as_raw_fd(), &name, owner_uid, creation)
                .at_path(raw_path, PrivateHomeObjectRole::FinalRoot)
                .for_attempt_with_provenance(raw_path, candidate_provenance)
        })?;

        let opened_stat = match fstat(opened.as_raw_fd()) {
            Ok(stat) => stat,
            Err(_) => {
                return Err(rollback_created(
                    error_at_root(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    )),
                    opened,
                ));
            }
        };
        after_first_open();

        if creation == DirectoryCreation::Created {
            // A1 V1 accepts identity only from this first no-follow-opened descriptor. Legitimate
            // creators serialize on the parent lock; malicious same-UID/root pre-open
            // substitution is outside the threat model and cannot be distinguished portably.
            let effective = effective_uid();
            if effective != owner_uid {
                if effective != 0 {
                    return Err(rollback_created(
                        error_at_root(PrivateHomeError::new(PrivateHomeReason::WrongOwner)),
                        opened,
                    ));
                }
                // SAFETY: opened is the newly created directory and gid -1 preserves its group.
                if unsafe { libc::fchown(opened.as_raw_fd(), owner_uid, !0 as libc::gid_t) } != 0 {
                    return Err(rollback_created(
                        error_at_root(PrivateHomeError::new(
                            PrivateHomeReason::ValidationUnavailable,
                        )),
                        opened,
                    ));
                }
            }
            // SAFETY: opened is the newly created directory; fchmod defeats ambient umask.
            if unsafe { libc::fchmod(opened.as_raw_fd(), DIRECTORY_MODE) } != 0 {
                return Err(rollback_created(
                    error_at_root(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    )),
                    opened,
                ));
            }
            if opened.sync_all().is_err() {
                return Err(rollback_created(
                    error_at_root(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    )),
                    opened,
                ));
            }
            if parent.sync_all().is_err() {
                return Err(rollback_created(
                    error_at_parent(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    )),
                    opened,
                ));
            }
        }

        let accepted_stat = match fstat(opened.as_raw_fd()) {
            Ok(stat) => stat,
            Err(_) => {
                return Err(rollback_created(
                    error_at_root(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    )),
                    opened,
                ));
            }
        };
        if accepted_stat.st_dev != opened_stat.st_dev || accepted_stat.st_ino != opened_stat.st_ino
        {
            return Err(rollback_created(
                error_at_root(PrivateHomeError::new(PrivateHomeReason::Replaced)),
                opened,
            ));
        }
        if let Err(error) =
            validate_private_home_stat(&accepted_stat, owner_uid).map_err(error_at_root)
        {
            return Err(rollback_created(error, opened));
        }
        if let Err(error) =
            validate_final_private_home_acl(opened.as_raw_fd(), &accepted_stat, owner_uid)
                .map_err(error_at_root)
        {
            return Err(rollback_created(error, opened));
        }
        before_from_opened();
        if let Err(error) = parent_chain
            .revalidate(owner_uid)
            .map_err(|error| error.for_attempt_with_provenance(raw_path, candidate_provenance))
        {
            return Err(rollback_created(error, opened));
        }
        if let Err(error) =
            validate_named_private_home(parent.as_raw_fd(), &name, &accepted_stat, owner_uid)
                .map_err(error_at_root)
        {
            return Err(rollback_created(error, opened));
        }
        let published = match opened.try_clone() {
            Ok(file) => file,
            Err(_) => {
                return Err(rollback_created(
                    error_at_root(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    )),
                    opened,
                ));
            }
        };
        let root = match TrustedAuthorityRoot::from_opened(
            published,
            owner_uid,
            raw_path,
            candidate_provenance,
        ) {
            Ok(root) => root,
            Err(error) => return Err(rollback_created(error, opened)),
        };
        drop(opened);
        after_acceptance();
        Ok(root)
    }

    fn rollback_created_private_home_candidate(
        parent: &File,
        name: &CStr,
        owner_uid: libc::uid_t,
        opened: File,
        original_error: PrivateHomeError,
    ) -> PrivateHomeError {
        let expected = match fstat(opened.as_raw_fd()) {
            Ok(stat) => stat,
            Err(_) => {
                return original_error.with_candidate_rollback(
                    PrivateHomeCandidateRollback::PreservedValidationUnavailable,
                );
            }
        };
        let stage = match PrivateHomeRollbackStage::create(parent.as_raw_fd(), owner_uid) {
            Ok(stage) => stage,
            Err(_) => {
                return original_error.with_candidate_rollback(
                    PrivateHomeCandidateRollback::PreservedValidationUnavailable,
                );
            }
        };
        if let Err(error) = validate_named_entry_identity(parent.as_raw_fd(), name, &expected) {
            stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
            return original_error
                .with_candidate_rollback(rollback_preserved_from_reason(error.reason()));
        }
        if rename_no_replace_at(
            parent.as_raw_fd(),
            name,
            stage.directory.as_raw_fd(),
            &stage.candidate_name,
        ) != 0
        {
            let rollback = rollback_move_failure(io::Error::last_os_error());
            stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
            return original_error.with_candidate_rollback(rollback);
        }
        if validate_named_entry_identity(
            stage.directory.as_raw_fd(),
            &stage.candidate_name,
            &expected,
        )
        .is_err()
        {
            let rollback = match restore_staged_candidate(parent, name, &stage, &expected) {
                Ok(()) => PrivateHomeCandidateRollback::PreservedRequestedPathMismatch,
                Err(rollback) => rollback,
            };
            stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
            return original_error.with_candidate_rollback(rollback);
        }
        match rollback_candidate_is_empty(&opened, expected.st_dev as u64) {
            Ok(true) => {}
            Ok(false) => {
                let rollback = match restore_staged_candidate(parent, name, &stage, &expected) {
                    Ok(()) => PrivateHomeCandidateRollback::PreservedNonEmpty,
                    Err(rollback) => rollback,
                };
                stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
                return original_error.with_candidate_rollback(rollback);
            }
            Err(rollback) => {
                let rollback = match restore_staged_candidate(parent, name, &stage, &expected) {
                    Ok(()) => rollback,
                    Err(restore_rollback) => restore_rollback,
                };
                stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
                return original_error.with_candidate_rollback(rollback);
            }
        }
        // SAFETY: stage.directory is the protected rollback container and candidate_name has just
        // been verified against the still-open candidate descriptor.
        if unsafe {
            libc::unlinkat(
                stage.directory.as_raw_fd(),
                stage.candidate_name.as_ptr(),
                libc::AT_REMOVEDIR,
            )
        } != 0
        {
            let error = io::Error::last_os_error();
            let preferred = if matches!(
                error.raw_os_error(),
                Some(libc::ENOTEMPTY) | Some(libc::EEXIST)
            ) {
                PrivateHomeCandidateRollback::PreservedNonEmpty
            } else {
                PrivateHomeCandidateRollback::PreservedValidationUnavailable
            };
            let rollback = match restore_staged_candidate(parent, name, &stage, &expected) {
                Ok(()) => preferred,
                Err(rollback) => rollback,
            };
            stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
            return original_error.with_candidate_rollback(rollback);
        }
        let _ = stage.directory.sync_all();
        let _ = parent.sync_all();
        stage.cleanup_empty_container_best_effort(parent.as_raw_fd());
        original_error.with_candidate_rollback(PrivateHomeCandidateRollback::RolledBack)
    }

    fn rollback_move_failure(error: io::Error) -> PrivateHomeCandidateRollback {
        match error.kind() {
            io::ErrorKind::NotFound => PrivateHomeCandidateRollback::PreservedRequestedPathMismatch,
            io::ErrorKind::AlreadyExists => PrivateHomeCandidateRollback::PreservedAlreadyExists,
            _ => PrivateHomeCandidateRollback::PreservedValidationUnavailable,
        }
    }

    fn rollback_preserved_from_reason(reason: PrivateHomeReason) -> PrivateHomeCandidateRollback {
        match reason {
            PrivateHomeReason::ValidationUnavailable => {
                PrivateHomeCandidateRollback::PreservedAmbiguousLookup
            }
            _ => PrivateHomeCandidateRollback::PreservedRequestedPathMismatch,
        }
    }

    fn rollback_candidate_is_empty(
        opened: &File,
        device_id: u64,
    ) -> Result<bool, PrivateHomeCandidateRollback> {
        let directory = TrustedDirectory {
            current_only: false,
            current_owner: None,
            file: opened
                .try_clone()
                .map_err(|_| PrivateHomeCandidateRollback::PreservedValidationUnavailable)?,
            device_id,
            owner_uid: effective_uid(),
        };
        directory
            .entries()
            .map(|entries| entries.is_empty())
            .map_err(|_| PrivateHomeCandidateRollback::PreservedValidationUnavailable)
    }

    #[cfg(test)]
    fn with_test_private_home_before_restore<T>(
        override_value: TestPrivateHomeBeforeRestore,
        run: impl FnOnce() -> T,
    ) -> T {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                TEST_PRIVATE_HOME_BEFORE_RESTORE.with(|state| *state.borrow_mut() = None);
            }
        }

        TEST_PRIVATE_HOME_BEFORE_RESTORE.with(|state| *state.borrow_mut() = Some(override_value));
        let _reset = Reset;
        run()
    }

    #[cfg(test)]
    fn trigger_test_private_home_before_restore() {
        TEST_PRIVATE_HOME_BEFORE_RESTORE.with(|state| {
            let Some(override_value) = state.borrow_mut().take() else {
                return;
            };
            match override_value {
                TestPrivateHomeBeforeRestore::OccupyRequestedPath(path) => {
                    fs::create_dir(&path).unwrap();
                    use std::os::unix::fs::PermissionsExt;

                    fs::set_permissions(&path, fs::Permissions::from_mode(DIRECTORY_MODE)).unwrap();
                }
            }
        });
    }

    fn restore_staged_candidate(
        parent: &File,
        name: &CStr,
        stage: &PrivateHomeRollbackStage,
        expected: &libc::stat,
    ) -> Result<(), PrivateHomeCandidateRollback> {
        #[cfg(test)]
        trigger_test_private_home_before_restore();
        if rename_no_replace_at(
            stage.directory.as_raw_fd(),
            &stage.candidate_name,
            parent.as_raw_fd(),
            name,
        ) != 0
        {
            let error = io::Error::last_os_error();
            return Err(match error.kind() {
                io::ErrorKind::AlreadyExists => {
                    PrivateHomeCandidateRollback::PreservedAlreadyExists
                }
                io::ErrorKind::NotFound => {
                    PrivateHomeCandidateRollback::PreservedRequestedPathMismatch
                }
                _ => PrivateHomeCandidateRollback::PreservedValidationUnavailable,
            });
        }
        if validate_named_identity(parent.as_raw_fd(), name, expected).is_err() {
            return Err(PrivateHomeCandidateRollback::PreservedValidationUnavailable);
        }
        let _ = stage.directory.sync_all();
        let _ = parent.sync_all();
        Ok(())
    }

    #[cfg_attr(
        target_os = "linux",
        allow(
            clippy::unnecessary_cast,
            reason = "Darwin dev_t and ino_t require normalization to u64"
        )
    )]
    fn mkdirat_exact_mode(
        parent: RawFd,
        name: &CStr,
    ) -> Result<DirectoryCreation, PrivateHomeError> {
        mkdirat_exact_mode_inner(parent, name, false)
    }

    #[cfg(test)]
    fn mkdirat_exact_mode_with_signaled_child_for_test(
        parent: RawFd,
        name: &CStr,
    ) -> Result<DirectoryCreation, PrivateHomeError> {
        mkdirat_exact_mode_inner(parent, name, true)
    }

    fn mkdirat_exact_mode_inner(
        parent: RawFd,
        name: &CStr,
        _signal_after_create: bool,
    ) -> Result<DirectoryCreation, PrivateHomeError> {
        match fstatat_nofollow(parent, name) {
            Ok(_) => return Ok(DirectoryCreation::Existing),
            Err(error) if error.kind == Some(io::ErrorKind::NotFound) => {}
            Err(_) => {
                return Err(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ));
            }
        }
        // `umask` is process-global. Perform the umask-independent creation in a short-lived
        // child so concurrent threads in the parent can never observe a broadened mask. The
        // child calls only async-signal-safe functions between `fork` and `_exit`.
        // SAFETY: fork has no pointer preconditions; the child immediately performs syscalls.
        let child = unsafe { libc::fork() };
        if child < 0 {
            return Err(PrivateHomeError::new(
                PrivateHomeReason::ValidationUnavailable,
            ));
        }
        if child == 0 {
            // SAFETY: umask/mkdirat/_exit are async-signal-safe and pointers reference inherited
            // immutable input. mkdirat establishes only a candidate name, never child identity.
            unsafe {
                libc::umask(0);
                let created = libc::mkdirat(parent, name.as_ptr(), DIRECTORY_MODE) == 0;
                #[cfg(test)]
                if created && _signal_after_create {
                    libc::kill(libc::getpid(), libc::SIGKILL);
                    libc::_exit(127);
                }
                libc::_exit(if created { 0 } else { 1 });
            }
        }

        let mut status = 0;
        loop {
            // SAFETY: child is the positive pid returned by fork and status is writable.
            if unsafe { libc::waitpid(child, &mut status, 0) } == child {
                break;
            }
            if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                return Err(private_home_creation_wait_error(parent, name));
            }
        }
        if !libc::WIFEXITED(status) {
            return Err(private_home_creation_wait_error(parent, name));
        }
        match libc::WEXITSTATUS(status) {
            0 => Ok(DirectoryCreation::Created),
            1 => match fstatat_nofollow(parent, name) {
                Ok(_) => Ok(DirectoryCreation::Existing),
                Err(error) if error.kind == Some(io::ErrorKind::NotFound) => Err(
                    PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable),
                ),
                Err(_) => Err(private_home_creation_wait_error(parent, name)),
            },
            _ => Err(private_home_creation_wait_error(parent, name)),
        }
    }

    fn private_home_creation_wait_error(_parent: RawFd, _name: &CStr) -> PrivateHomeError {
        // An abnormal or indeterminate child result cannot establish current-attempt
        // provenance from a later name lookup: another actor can create, replace, or remove it.
        PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable)
            .with_candidate_provenance(PrivateHomeCandidateProvenance::Unknown)
    }

    impl TrustedDirectory {
        #[cfg(target_os = "linux")]
        pub(crate) fn borrow_fd(&self) -> BorrowedFd<'_> {
            self.file.as_fd()
        }

        pub(crate) fn create_directory(&self, name: &str) -> Result<Self, TrustedFsError> {
            let name = component(name)?;
            // SAFETY: parent fd is open and name is a single validated component.
            let result =
                unsafe { libc::mkdirat(self.file.as_raw_fd(), name.as_ptr(), DIRECTORY_MODE) };
            if result != 0 && io::Error::last_os_error().kind() != io::ErrorKind::AlreadyExists {
                return Err(io_error_value("create trusted directory"));
            }
            let child = self.open_directory_cstr(&name)?;
            self.sync()?;
            child.sync()?;
            Ok(child)
        }

        pub(crate) fn create_directory_entry_exclusive(
            &self,
            name: &str,
        ) -> Result<(DirectoryEntry, Self), TrustedFsError> {
            self.create_directory_entry_exclusive_with(name, || {})
        }

        fn create_directory_entry_exclusive_with(
            &self,
            name: &str,
            after_open: impl FnOnce(),
        ) -> Result<(DirectoryEntry, Self), TrustedFsError> {
            let entry_name = name.to_owned();
            let name = component(name)?;
            // SAFETY: parent fd is open and name is a single validated component.
            if unsafe { libc::mkdirat(self.file.as_raw_fd(), name.as_ptr(), DIRECTORY_MODE) } != 0 {
                return Err(io_error_value("exclusively create trusted directory"));
            }
            let child = self.open_directory_cstr(&name)?;
            after_open();
            let child_stat = fstat(child.file.as_raw_fd())?;
            let entry = DirectoryEntry {
                name: entry_name,
                kind: EntryKind::Directory,
                device_id: child_stat.st_dev as u64,
                inode: child_stat.st_ino as u64,
            };
            self.revalidate_entry(&entry)?;
            self.sync()?;
            child.sync()?;
            Ok((entry, child))
        }

        pub(crate) fn open_directory(&self, name: &str) -> Result<Self, TrustedFsError> {
            self.open_directory_cstr(&component(name)?)
        }

        pub(crate) fn open_controlled_directory(&self, name: &str) -> Result<Self, TrustedFsError> {
            let name = component(name)?;
            let file = openat_file(
                self.file.as_raw_fd(),
                &name,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            validate_open_directory(&file, self.device_id, self.owner_uid, false)?;
            Ok(Self {
                current_only: false,
                current_owner: None,
                file,
                device_id: self.device_id,
                owner_uid: self.owner_uid,
            })
        }

        #[cfg_attr(
            target_os = "linux",
            allow(
                clippy::unnecessary_cast,
                reason = "Darwin dev_t and ino_t require normalization to u64"
            )
        )]
        pub(crate) fn open_controlled_directory_entry(
            &self,
            expected: &DirectoryEntry,
        ) -> Result<Self, TrustedFsError> {
            if expected.kind != EntryKind::Directory {
                return Err(TrustedFsError::new(
                    "controlled authority entry is not a directory",
                ));
            }
            let current = self
                .stat_entry(&expected.name)?
                .ok_or_else(|| TrustedFsError::new("controlled authority entry disappeared"))?;
            if current.st_dev as u64 != expected.device_id
                || current.st_ino as u64 != expected.inode
                || kind_from_mode(current.st_mode) != EntryKind::Directory
            {
                return Err(TrustedFsError::new(
                    "controlled authority directory changed after enumeration",
                ));
            }
            let opened = self.open_controlled_directory(&expected.name)?;
            let opened_stat = fstat(opened.file.as_raw_fd())?;
            if opened_stat.st_dev as u64 != expected.device_id
                || opened_stat.st_ino as u64 != expected.inode
            {
                return Err(TrustedFsError::new(
                    "opened controlled authority directory changed identity",
                ));
            }
            Ok(opened)
        }

        fn open_directory_cstr(&self, name: &CStr) -> Result<Self, TrustedFsError> {
            let file = openat_file(
                self.file.as_raw_fd(),
                name,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            validate_open_directory(&file, self.device_id, self.owner_uid, true)?;
            Ok(Self {
                current_only: false,
                current_owner: None,
                file,
                device_id: self.device_id,
                owner_uid: self.owner_uid,
            })
        }

        pub(crate) fn create_file(&self, name: &str) -> Result<TrustedFile, TrustedFsError> {
            let file = openat_file(
                self.file.as_raw_fd(),
                &component(name)?,
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                FILE_MODE,
            )?;
            validate_open_file(&file, self.device_id, self.owner_uid)?;
            let stat = fstat(file.as_raw_fd())?;
            Ok(TrustedFile {
                file,
                device_id: stat.st_dev as u64,
                inode: stat.st_ino as u64,
            })
        }

        /// Stage only an existing admission registry publication. Ownership is
        /// taken from this authenticated directory, never from a caller argument.
        /// Generic native writers keep their strict actor-owned creation path.
        #[cfg(target_os = "linux")]
        pub(in crate::execution::agent_runtime::host_session_authority) fn create_admission_registry_temp(
            &self,
            name: &str,
        ) -> Result<TrustedFile, TrustedFsError> {
            self.create_owned_registry_temp(name, "admission-registry--")
        }

        /// Stage a Task receiver publication with the owner of its held B1 directory.
        #[cfg(target_os = "linux")]
        pub(in crate::execution::agent_runtime::host_session_authority) fn create_world_work_receipt_registry_temp(
            &self,
            name: &str,
        ) -> Result<TrustedFile, TrustedFsError> {
            self.create_owned_registry_temp(name, "world-work-receipt-registry-v1--")
        }

        #[cfg(target_os = "linux")]
        fn create_owned_registry_temp(
            &self,
            name: &str,
            prefix: &str,
        ) -> Result<TrustedFile, TrustedFsError> {
            if !name
                .strip_prefix(prefix)
                .and_then(|suffix| suffix.strip_suffix(".tmp"))
                .is_some_and(|nonce| {
                    nonce.len() == 32
                        && nonce
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })
            {
                return Err(TrustedFsError::new("invalid registry temporary name"));
            }
            validate_open_directory(&self.file, self.device_id, self.owner_uid, true)?;
            let file = openat_file(
                self.file.as_raw_fd(),
                &component(name)?,
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                FILE_MODE,
            )?;
            let stat = fstat(file.as_raw_fd()).map_err(|error| {
                TrustedFsError::new(format!(
                    "created registry temporary identity unavailable; cleanup unresolved: {error}"
                ))
            })?;
            let created = TrustedFile {
                file,
                device_id: stat.st_dev as u64,
                inode: stat.st_ino as u64,
            };
            let prepared = (|| {
                if kind_from_mode(stat.st_mode) != EntryKind::RegularFile
                    || stat.st_dev as u64 != self.device_id
                    || stat.st_mode & 0o7777 != FILE_MODE
                    || stat.st_nlink != 1
                {
                    return Err(TrustedFsError::new(
                        "created registry temporary type/mode/device/link mismatch",
                    ));
                }
                let named = self
                    .stat_entry(name)?
                    .ok_or_else(|| TrustedFsError::new("created registry temporary disappeared"))?;
                if named.st_dev != created.device_id || named.st_ino != created.inode {
                    return Err(TrustedFsError::new(
                        "created registry temporary changed identity",
                    ));
                }
                if stat.st_uid != self.owner_uid {
                    converge_created_owner(created.file.as_raw_fd(), self.owner_uid)?;
                }
                validate_open_file(&created.file, self.device_id, self.owner_uid)?;
                self.verify_named_file_identity(name, &created)?;
                if fstat(created.file.as_raw_fd())?.st_nlink != 1 {
                    return Err(TrustedFsError::new(
                        "created registry temporary gained another link",
                    ));
                }
                Ok(())
            })();
            if let Err(error) = prepared {
                // Setup may have failed before the file acquired the intended
                // owner/mode. Compare the still-held created inode directly;
                // strict open_file would reject precisely the inode to discard.
                let dispose = (|| {
                    let named = self.stat_entry(name)?.ok_or_else(|| {
                        TrustedFsError::new("created registry temporary disappeared")
                    })?;
                    let held = fstat(created.file.as_raw_fd())?;
                    if named.st_dev != created.device_id
                        || named.st_ino != created.inode
                        || held.st_dev as u64 != created.device_id
                        || held.st_ino as u64 != created.inode
                        || kind_from_mode(named.st_mode) != EntryKind::RegularFile
                    {
                        return Err(TrustedFsError::new(
                            "created registry temporary cleanup identity differs",
                        ));
                    }
                    self.unlink_file(name)?;
                    if fstat(created.file.as_raw_fd())?.st_nlink != 0 {
                        return Err(TrustedFsError::new(
                            "created registry temporary disposal is unresolved",
                        ));
                    }
                    Ok(())
                })();
                if let Err(cleanup) = dispose {
                    return Err(TrustedFsError::new(format!(
                        "registry temporary setup failed: {error}; cleanup unresolved: {cleanup}"
                    )));
                }
                return Err(error);
            }
            Ok(created)
        }

        pub(crate) fn open_file(&self, name: &str) -> Result<TrustedFile, TrustedFsError> {
            let file = openat_file(
                self.file.as_raw_fd(),
                &component(name)?,
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            let stat = validate_open_file(&file, self.device_id, self.owner_uid)?;
            Ok(TrustedFile {
                file,
                device_id: stat.st_dev as u64,
                inode: stat.st_ino as u64,
            })
        }

        pub(crate) fn open_file_entry(
            &self,
            expected: &DirectoryEntry,
        ) -> Result<TrustedFile, TrustedFsError> {
            if expected.kind != EntryKind::RegularFile {
                return Err(TrustedFsError::new(
                    "controlled authority entry is not a regular file",
                ));
            }
            let opened = self.open_file(&expected.name)?;
            if opened.device_id != expected.device_id || opened.inode != expected.inode {
                return Err(TrustedFsError::new(
                    "opened controlled authority file changed identity",
                ));
            }
            Ok(opened)
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn metadata(&self) -> Result<TrustedEntryMetadataV1, TrustedFsError> {
            let stat = validate_open_directory(&self.file, self.device_id, self.owner_uid, false)?;
            trusted_entry_metadata(&stat)
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn entry_metadata(
            &self,
            expected: &DirectoryEntry,
        ) -> Result<TrustedEntryMetadataV1, TrustedFsError> {
            let stat = self.revalidated_entry_stat(expected)?;
            trusted_entry_metadata(&stat)
        }

        #[cfg(target_os = "linux")]
        pub(crate) fn read_regular_file_entry_stable_single_link(
            &self,
            expected: &DirectoryEntry,
        ) -> Result<(Vec<u8>, TrustedEntryMetadataV1), TrustedFsError> {
            let opened = self.open_file_entry(expected)?;
            let before = trusted_entry_metadata(&fstat(opened.file.as_raw_fd())?)?;
            if before.link_count != 1 {
                return Err(TrustedFsError::new(
                    "trusted authority file is not single-linked before read",
                ));
            }
            let bytes = opened.read_all()?;
            let after = trusted_entry_metadata(&fstat(opened.file.as_raw_fd())?)?;
            if after.link_count != 1 || before != after {
                return Err(TrustedFsError::new(
                    "trusted authority file metadata changed during read",
                ));
            }
            // The descriptor is still open. Check ACLs on that inode and
            // compare *all* metadata at the no-follow name after reading.
            // Opening the name a second time adds no identity evidence.
            validate_open_file(&opened.file, self.device_id, self.owner_uid)?;
            let named = self
                .stat_entry(&expected.name)?
                .ok_or_else(|| TrustedFsError::new("trusted authority file disappeared"))?;
            if trusted_entry_metadata(&named)? != before {
                return Err(TrustedFsError::new(
                    "trusted authority named entry changed during read",
                ));
            }
            Ok((bytes, before))
        }

        pub(crate) fn entry_kind(&self, name: &str) -> Result<Option<EntryKind>, TrustedFsError> {
            Ok(self
                .stat_entry(name)?
                .map(|stat| kind_from_mode(stat.st_mode)))
        }

        /// Observe one named component without enumerating unrelated entries.
        #[cfg_attr(target_os = "linux", allow(clippy::unnecessary_cast))]
        pub(crate) fn named_entry(
            &self,
            name: &str,
        ) -> Result<Option<DirectoryEntry>, TrustedFsError> {
            let Some(stat) = self.stat_entry(name)? else {
                return Ok(None);
            };
            if stat.st_dev as u64 != self.device_id {
                return Err(TrustedFsError::new(
                    "trusted directory contains cross-filesystem entry",
                ));
            }
            Ok(Some(DirectoryEntry {
                name: name.to_owned(),
                kind: kind_from_mode(stat.st_mode),
                device_id: stat.st_dev as u64,
                inode: stat.st_ino as u64,
            }))
        }

        fn stat_entry(&self, name: &str) -> Result<Option<libc::stat>, TrustedFsError> {
            let mut stat = MaybeUninit::<libc::stat>::uninit();
            // SAFETY: output points to valid storage; name is a validated component.
            let result = unsafe {
                libc::fstatat(
                    self.file.as_raw_fd(),
                    component(name)?.as_ptr(),
                    stat.as_mut_ptr(),
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if result != 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::NotFound {
                    return Ok(None);
                }
                return Err(TrustedFsError::new(format!("stat trusted entry: {error}")));
            }
            // SAFETY: fstatat initialized output on success.
            // SAFETY: fstatat initialized output on success.
            Ok(Some(unsafe { stat.assume_init() }))
        }

        pub(crate) fn revalidate_entry(
            &self,
            expected: &DirectoryEntry,
        ) -> Result<(), TrustedFsError> {
            self.revalidated_entry_stat(expected).map(|_| ())
        }

        #[cfg_attr(
            target_os = "linux",
            allow(
                clippy::unnecessary_cast,
                reason = "Darwin dev_t and ino_t require normalization to u64"
            )
        )]
        fn revalidated_entry_stat(
            &self,
            expected: &DirectoryEntry,
        ) -> Result<libc::stat, TrustedFsError> {
            let current = self
                .stat_entry(&expected.name)?
                .ok_or_else(|| TrustedFsError::new("scanned authority entry disappeared"))?;
            if kind_from_mode(current.st_mode) != expected.kind
                || current.st_dev as u64 != expected.device_id
                || current.st_ino as u64 != expected.inode
            {
                return Err(TrustedFsError::new(
                    "authority entry changed after safe enumeration",
                ));
            }
            let name = component(&expected.name)?;
            let open = |flags| {
                openat_file(
                    self.file.as_raw_fd(),
                    &name,
                    flags | libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                    0,
                )
            };
            // Use the metadata that actually passed the owner, mode, device
            // and ACL checks. The preceding named observation is independent.
            let opened = match expected.kind {
                EntryKind::Directory => validate_open_directory(
                    &open(libc::O_DIRECTORY)?,
                    self.device_id,
                    self.owner_uid,
                    true,
                )?,
                EntryKind::RegularFile => {
                    validate_open_file(&open(0)?, self.device_id, self.owner_uid)?
                }
                EntryKind::Symlink | EntryKind::Other => {
                    return Err(TrustedFsError::new(
                        "unsafe authority entry cannot be revalidated",
                    ));
                }
            };
            if opened.st_dev as u64 != expected.device_id || opened.st_ino as u64 != expected.inode
            {
                return Err(TrustedFsError::new(
                    "opened authority entry differs from scanned identity",
                ));
            }
            Ok(opened)
        }

        pub(crate) fn entries(&self) -> Result<Vec<DirectoryEntry>, TrustedFsError> {
            let fresh = openat_file(
                self.file.as_raw_fd(),
                c".",
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            // SAFETY: the raw descriptor ownership transfers to fdopendir on success.
            let fresh_fd = fresh.into_raw_fd();
            // SAFETY: raw descriptor ownership transfers to fdopendir on success.
            let stream = unsafe { libc::fdopendir(fresh_fd) };
            if stream.is_null() {
                // SAFETY: fdopendir did not consume the descriptor on failure.
                unsafe { libc::close(fresh_fd) };
                return Err(io_error_value("enumerate trusted directory"));
            }
            let stream = DirectoryStream(stream);
            let mut entries = Vec::new();
            loop {
                clear_errno();
                // SAFETY: stream is live until closed below.
                let entry = unsafe { libc::readdir(stream.0) };
                if entry.is_null() {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(0) {
                        return Err(TrustedFsError::new(format!(
                            "enumerate trusted directory: {error}"
                        )));
                    }
                    break;
                }
                // SAFETY: d_name is NUL-terminated within dirent.
                let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
                if name.to_bytes() == b"." || name.to_bytes() == b".." {
                    continue;
                }
                let name = std::str::from_utf8(name.to_bytes())
                    .map_err(|_| TrustedFsError::new("trusted directory entry is not UTF-8"))?
                    .to_string();
                let stat = self
                    .stat_entry(&name)?
                    .ok_or_else(|| TrustedFsError::new("trusted directory entry disappeared"))?;
                if stat.st_dev as u64 != self.device_id {
                    return Err(TrustedFsError::new(
                        "trusted directory contains cross-filesystem entry",
                    ));
                }
                entries.push(DirectoryEntry {
                    name,
                    kind: kind_from_mode(stat.st_mode),
                    device_id: stat.st_dev as u64,
                    inode: stat.st_ino as u64,
                });
            }
            entries.sort_by(|left, right| left.name.as_bytes().cmp(right.name.as_bytes()));
            stream.close()?;
            Ok(entries)
        }

        pub(crate) fn unlink_file(&self, name: &str) -> Result<(), TrustedFsError> {
            // SAFETY: descriptor and component are valid; flags select non-directory removal.
            if unsafe { libc::unlinkat(self.file.as_raw_fd(), component(name)?.as_ptr(), 0) } != 0 {
                return Err(io_error_value("unlink trusted file"));
            }
            self.sync()
        }

        /// Dispose only a named file matching this owner's still-held original
        /// descriptor. Substitution refuses; it never searches for or deletes
        /// another candidate. The descriptor stays live through unlink/sync.
        pub(crate) fn unlink_owned_file(
            &self,
            name: &str,
            expected: TrustedFile,
        ) -> Result<(), TrustedFsError> {
            use std::os::unix::fs::MetadataExt as _;
            self.verify_named_file_identity(name, &expected)?;
            self.unlink_file(name)?;
            if expected
                .file
                .metadata()
                .map_err(io_error("inspect disposed owned file"))?
                .nlink()
                != 0
            {
                return Err(TrustedFsError::new(
                    "owned file disposal identity is unresolved",
                ));
            }
            Ok(())
        }

        pub(crate) fn rename_no_replace(
            &self,
            source: &str,
            expected_source: TrustedFile,
            destination: &TrustedDirectory,
            target: &str,
        ) -> Result<(), TrustedFsError> {
            if self.device_id != destination.device_id {
                return Err(TrustedFsError::new("cross-filesystem authority rename"));
            }
            expected_source.sync()?;
            self.verify_named_file_identity(source, &expected_source)?;
            // SAFETY: descriptors and validated component pointers remain live for the syscall.
            let result = rename_no_replace_at(
                self.file.as_raw_fd(),
                &component(source)?,
                destination.file.as_raw_fd(),
                &component(target)?,
            );
            if result != 0 {
                return Err(io_error_value("publish trusted file without replacement"));
            }
            destination.verify_named_file_identity(target, &expected_source)?;
            destination.sync()
        }

        pub(crate) fn rename_replace(
            &self,
            source: &str,
            expected_source: TrustedFile,
            destination: &TrustedDirectory,
            target: &str,
        ) -> Result<(), TrustedFsError> {
            if self.device_id != destination.device_id {
                return Err(TrustedFsError::new("cross-filesystem authority rename"));
            }
            expected_source.sync()?;
            self.verify_named_file_identity(source, &expected_source)?;
            // SAFETY: descriptors and component pointers are valid for renameat.
            if unsafe {
                libc::renameat(
                    self.file.as_raw_fd(),
                    component(source)?.as_ptr(),
                    destination.file.as_raw_fd(),
                    component(target)?.as_ptr(),
                )
            } != 0
            {
                return Err(io_error_value("replace trusted file"));
            }
            destination.verify_named_file_identity(target, &expected_source)?;
            destination.sync()
        }

        fn verify_named_file_identity(
            &self,
            name: &str,
            expected: &TrustedFile,
        ) -> Result<(), TrustedFsError> {
            let opened = self.open_file(name)?;
            if opened.device_id != expected.device_id || opened.inode != expected.inode {
                return Err(TrustedFsError::new(
                    "authority publication source identity changed",
                ));
            }
            Ok(())
        }

        pub(crate) fn sync(&self) -> Result<(), TrustedFsError> {
            self.file
                .sync_all()
                .map_err(io_error("sync trusted directory"))
        }
    }

    impl TrustedFile {
        pub(crate) fn checked_size(&self) -> Result<u64, TrustedFsError> {
            u64::try_from(fstat(self.file.as_raw_fd())?.st_size)
                .map_err(|_| TrustedFsError::new("invalid trusted file size"))
        }

        pub(crate) fn write_all(&mut self, bytes: &[u8]) -> Result<(), TrustedFsError> {
            use std::io::Write as _;

            self.file
                .write_all(bytes)
                .map_err(io_error("write trusted file"))
        }

        pub(crate) fn read_all(&self) -> Result<Vec<u8>, TrustedFsError> {
            use std::io::Read as _;

            let mut bytes = Vec::new();
            (&self.file)
                .read_to_end(&mut bytes)
                .map_err(io_error("read trusted file"))?;
            Ok(bytes)
        }

        pub(crate) fn sync(&self) -> Result<(), TrustedFsError> {
            self.file.sync_all().map_err(io_error("sync trusted file"))
        }

        pub(crate) fn lock_exclusive(&self) -> Result<TrustedFileLock<'_>, TrustedFsError> {
            self.lock_with_flags(libc::LOCK_EX)?.ok_or_else(|| {
                TrustedFsError::new("blocking trusted lock unexpectedly unavailable")
            })
        }

        pub(crate) fn lock_exclusive_owned(&self) -> Result<TrustedOwnedFileLock, TrustedFsError> {
            let owned = self
                .file
                .try_clone()
                .map_err(io_error("duplicate trusted lock descriptor"))?;
            let started = perf_authority_lock_matches(self.device_id, self.inode).then(|| {
                let stack = perf_authority_caller_stack();
                (std::time::Instant::now(), stack)
            });
            // SAFETY: both descriptors reference the same live open-file description.
            if unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_EX) } != 0 {
                return Err(io_error_value("acquire owned trusted file lock"));
            }
            #[cfg(all(test, target_os = "linux"))]
            super::OWNED_LOCK_ACQUISITIONS.with(|count| count.set(count.get() + 1));
            let perf = started.map(|(started, stack)| {
                let acquired = std::time::Instant::now();
                (acquired, acquired.duration_since(started), stack)
            });
            Ok(TrustedOwnedFileLock {
                file: Some(owned),
                perf,
            })
        }

        pub(crate) fn try_lock_exclusive(
            &self,
        ) -> Result<Option<TrustedFileLock<'_>>, TrustedFsError> {
            self.lock_with_flags(libc::LOCK_EX | libc::LOCK_NB)
        }

        fn lock_with_flags(
            &self,
            flags: libc::c_int,
        ) -> Result<Option<TrustedFileLock<'_>>, TrustedFsError> {
            // SAFETY: descriptor is live and flock accepts these flags.
            if unsafe { libc::flock(self.file.as_raw_fd(), flags) } == 0 {
                return Ok(Some(TrustedFileLock { file: Some(self) }));
            }
            let error = io::Error::last_os_error();
            if flags & libc::LOCK_NB != 0 && error.raw_os_error() == Some(libc::EWOULDBLOCK) {
                return Ok(None);
            }
            Err(TrustedFsError::new(format!(
                "acquire trusted file lock: {error}"
            )))
        }
    }

    fn validate_bootstrap_input(path: &Path) -> Result<(), TrustedFsError> {
        if !path.is_absolute() || path.to_str().is_none() {
            return Err(TrustedFsError::new(
                "trusted root input must be absolute UTF-8",
            ));
        }
        if path
            .as_os_str()
            .as_bytes()
            .split(|byte| *byte == b'/')
            .any(|component| component == b"." || component == b"..")
        {
            return Err(TrustedFsError::new(
                "trusted root input contains dot component",
            ));
        }
        Ok(())
    }

    fn open_physical_directory(path: &Path) -> Result<File, TrustedFsError> {
        // SAFETY: the static slash path is valid and flags require a directory.
        let mut current = owned_file(
            unsafe {
                libc::open(
                    c"/".as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                )
            },
            "open physical root",
        )?;
        for component_value in path.components() {
            let Component::Normal(component_value) = component_value else {
                continue;
            };
            let component = c_string(component_value)?;
            let observed = fstatat_nofollow(current.as_raw_fd(), &component)?;
            if kind_from_mode(observed.st_mode) == EntryKind::Symlink {
                return Err(TrustedFsError::new("trusted root path contains a symlink"));
            }
            let next = openat_file(
                current.as_raw_fd(),
                &component,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )?;
            let stat = fstat(next.as_raw_fd())?;
            if kind_from_mode(stat.st_mode) != EntryKind::Directory || stat.st_mode & 0o022 != 0 {
                return Err(TrustedFsError::new(
                    "physical root ancestor is writable or not a directory",
                ));
            }
            validate_acl(next.as_raw_fd())?;
            current = next;
        }
        Ok(current)
    }

    fn fstatat_nofollow(parent: RawFd, name: &CStr) -> Result<libc::stat, TrustedFsError> {
        let mut stat = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: parent/name are live and stat points to writable storage.
        if unsafe {
            libc::fstatat(
                parent,
                name.as_ptr(),
                stat.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        } != 0
        {
            return Err(io_error_value("inspect trusted path component"));
        }
        // SAFETY: successful fstatat initialized stat.
        Ok(unsafe { stat.assume_init() })
    }

    fn component(value: &str) -> Result<CString, TrustedFsError> {
        if value.is_empty() || value == "." || value == ".." || value.as_bytes().contains(&b'/') {
            return Err(TrustedFsError::new(
                "authority name is not one path component",
            ));
        }
        CString::new(value).map_err(|_| TrustedFsError::new("authority name contains NUL"))
    }

    fn random_component(prefix: &str) -> Result<CString, PrivateHomeError> {
        #[cfg(target_os = "linux")]
        {
            linux_random_component_with_entropy(prefix, |buffer| {
                // SAFETY: buffer points to writable memory for the requested length.
                let read = unsafe { libc::getrandom(buffer.as_mut_ptr().cast(), buffer.len(), 0) };
                if read < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(read as usize)
                }
            })
        }

        #[cfg(target_os = "macos")]
        {
            let mut bytes = [0_u8; 12];
            // SAFETY: bytes points to writable memory and getentropy accepts <= 256 bytes.
            if unsafe { libc::getentropy(bytes.as_mut_ptr().cast(), bytes.len()) } != 0 {
                return Err(PrivateHomeError::new(
                    PrivateHomeReason::ValidationUnavailable,
                ));
            }
            const HEX: &[u8; 16] = b"0123456789abcdef";
            let mut value = String::with_capacity(prefix.len() + bytes.len() * 2);
            value.push_str(prefix);
            for byte in bytes {
                value.push(HEX[(byte >> 4) as usize] as char);
                value.push(HEX[(byte & 0x0f) as usize] as char);
            }
            component(&value)
                .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))
        }
    }

    #[cfg(target_os = "linux")]
    fn linux_random_component_with_entropy(
        prefix: &str,
        mut entropy: impl FnMut(&mut [u8]) -> io::Result<usize>,
    ) -> Result<CString, PrivateHomeError> {
        let mut bytes = [0_u8; 12];
        let mut filled = 0;
        while filled < bytes.len() {
            let remaining = bytes.len() - filled;
            match entropy(&mut bytes[filled..]) {
                Ok(read) if read == 0 || read > remaining => {
                    return Err(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    ));
                }
                Ok(read) => filled += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    return Err(PrivateHomeError::new(
                        PrivateHomeReason::ValidationUnavailable,
                    ));
                }
            }
        }

        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut value = String::with_capacity(prefix.len() + bytes.len() * 2);
        value.push_str(prefix);
        for byte in bytes {
            value.push(HEX[(byte >> 4) as usize] as char);
            value.push(HEX[(byte & 0x0f) as usize] as char);
        }
        component(&value)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))
    }

    fn c_string(value: &OsStr) -> Result<CString, TrustedFsError> {
        CString::new(value.as_bytes()).map_err(|_| TrustedFsError::new("path contains NUL"))
    }

    fn openat_file(
        parent: RawFd,
        name: &CStr,
        flags: libc::c_int,
        mode: libc::mode_t,
    ) -> Result<File, TrustedFsError> {
        // SAFETY: parent is live and name is NUL-terminated; mode is used only with O_CREAT.
        owned_file(
            unsafe { libc::openat(parent, name.as_ptr(), flags, mode as libc::c_uint) },
            "open trusted entry",
        )
    }

    fn owned_file(fd: RawFd, operation: &str) -> Result<File, TrustedFsError> {
        if fd < 0 {
            return Err(io_error_value(operation));
        }
        // SAFETY: fd is newly returned and ownership transfers to File exactly once.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    fn fstat(fd: RawFd) -> Result<libc::stat, TrustedFsError> {
        let mut stat = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: stat points to valid output storage.
        if unsafe { libc::fstat(fd, stat.as_mut_ptr()) } != 0 {
            return Err(io_error_value("fstat trusted entry"));
        }
        // SAFETY: fstat initialized output on success.
        Ok(unsafe { stat.assume_init() })
    }

    #[cfg(target_os = "linux")]
    fn clear_errno() {
        // SAFETY: this thread owns its errno location.
        unsafe { *libc::__errno_location() = 0 };
    }

    #[cfg(target_os = "macos")]
    fn clear_errno() {
        // SAFETY: this thread owns its errno location.
        unsafe { *libc::__error() = 0 };
    }

    #[cfg(target_os = "linux")]
    fn physical_path_from_handle(file: &File) -> Result<std::path::PathBuf, TrustedFsError> {
        fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
            .map_err(io_error("derive trusted root physical path from handle"))
    }

    #[cfg(target_os = "macos")]
    fn physical_path_from_handle(file: &File) -> Result<std::path::PathBuf, TrustedFsError> {
        let mut bytes = [0_u8; libc::PATH_MAX as usize];
        // SAFETY: buffer is writable PATH_MAX storage and fd is live.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, bytes.as_mut_ptr()) } != 0 {
            return Err(io_error_value(
                "derive trusted root physical path from handle",
            ));
        }
        let length = bytes.iter().position(|byte| *byte == 0).ok_or_else(|| {
            TrustedFsError::new("opened trusted root physical path is unterminated")
        })?;
        Ok(std::path::PathBuf::from(OsStr::from_bytes(
            &bytes[..length],
        )))
    }

    #[cfg(target_os = "linux")]
    fn directory_identity(
        _file: &File,
        physical_path: &str,
        stat: &libc::stat,
    ) -> Result<CanonicalDirectoryV1, TrustedFsError> {
        Ok(CanonicalDirectoryV1 {
            physical_path: physical_path.to_string(),
            physical_identity: DirectoryPhysicalIdentityV1::Linux {
                device_id: stat.st_dev,
                inode: stat.st_ino,
            },
        })
    }

    #[cfg(target_os = "macos")]
    fn directory_identity(
        file: &File,
        physical_path: &str,
        stat: &libc::stat,
    ) -> Result<CanonicalDirectoryV1, TrustedFsError> {
        let (volume_uuid, case_sensitive) = macos_volume_identity(file.as_raw_fd())?;
        Ok(CanonicalDirectoryV1 {
            physical_path: physical_path.to_string(),
            physical_identity: DirectoryPhysicalIdentityV1::MacOs {
                volume_uuid,
                file_id: stat.st_ino as u64,
                case_sensitive,
            },
        })
    }

    #[cfg(target_os = "linux")]
    fn rename_no_replace_at(
        source_dir: RawFd,
        source: &CStr,
        destination_dir: RawFd,
        target: &CStr,
    ) -> libc::c_long {
        // SAFETY: descriptors and component pointers remain live for the syscall.
        unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                source_dir,
                source.as_ptr(),
                destination_dir,
                target.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        }
    }

    #[cfg(target_os = "macos")]
    fn rename_no_replace_at(
        source_dir: RawFd,
        source: &CStr,
        destination_dir: RawFd,
        target: &CStr,
    ) -> libc::c_long {
        // SAFETY: descriptors and component pointers remain live for the call.
        unsafe {
            libc::renameatx_np(
                source_dir,
                source.as_ptr(),
                destination_dir,
                target.as_ptr(),
                libc::RENAME_EXCL,
            ) as libc::c_long
        }
    }

    #[cfg(target_os = "macos")]
    fn macos_volume_identity(fd: RawFd) -> Result<(String, bool), TrustedFsError> {
        #[repr(C)]
        struct VolumeResult {
            length: u32,
            capabilities: libc::vol_capabilities_attr_t,
            uuid: libc::uuid_t,
        }
        let mut attributes = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: 0,
            volattr: libc::ATTR_VOL_INFO | libc::ATTR_VOL_CAPABILITIES | libc::ATTR_VOL_UUID,
            dirattr: 0,
            fileattr: 0,
            forkattr: 0,
        };
        let mut result = MaybeUninit::<VolumeResult>::zeroed();
        // SAFETY: structures match Darwin getattrlist ABI and buffer has exact capacity.
        if unsafe {
            libc::fgetattrlist(
                fd,
                (&mut attributes as *mut libc::attrlist).cast(),
                result.as_mut_ptr().cast(),
                std::mem::size_of::<VolumeResult>(),
                0,
            )
        } != 0
        {
            return Err(io_error_value("derive trusted volume identity"));
        }
        // SAFETY: fgetattrlist initialized the full fixed result on success.
        let result = unsafe { result.assume_init() };
        if result.length as usize != std::mem::size_of::<VolumeResult>()
            || result.capabilities.valid[0] & libc::VOL_CAP_FMT_CASE_SENSITIVE == 0
        {
            return Err(TrustedFsError::new(
                "trusted volume did not report required capabilities",
            ));
        }
        let uuid = result
            .uuid
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Ok((
            uuid,
            result.capabilities.capabilities[0] & libc::VOL_CAP_FMT_CASE_SENSITIVE != 0,
        ))
    }

    fn validate_open_directory(
        file: &File,
        expected_device: u64,
        owner_uid: libc::uid_t,
        exact_mode: bool,
    ) -> Result<libc::stat, TrustedFsError> {
        let stat = fstat(file.as_raw_fd())?;
        if kind_from_mode(stat.st_mode) != EntryKind::Directory
            || stat.st_uid != owner_uid
            || stat.st_dev as u64 != expected_device
            || (exact_mode && stat.st_mode & 0o7777 != DIRECTORY_MODE)
            || (!exact_mode && stat.st_mode & 0o022 != 0)
        {
            return Err(TrustedFsError::new(
                "trusted directory type/owner/mode/device mismatch",
            ));
        }
        validate_acl(file.as_raw_fd())?;
        Ok(stat)
    }

    fn open_private_home_parent(
        raw_path: &Path,
        owner_uid: libc::uid_t,
    ) -> Result<(TrustedDirectoryChain, CString), PrivateHomeError> {
        validate_bootstrap_input(raw_path)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))?;
        let parent_path = raw_path
            .parent()
            .filter(|parent| *parent != raw_path)
            .ok_or_else(|| PrivateHomeError::new(PrivateHomeReason::MissingParent))?;
        let name = raw_path
            .file_name()
            .ok_or_else(|| PrivateHomeError::new(PrivateHomeReason::WrongType))?;
        let name = c_string(name)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))?;
        let parent = open_private_home_parent_chain(parent_path, owner_uid)?;
        Ok((parent, name))
    }

    fn open_private_home_parent_chain(
        parent_path: &Path,
        owner_uid: libc::uid_t,
    ) -> Result<TrustedDirectoryChain, PrivateHomeError> {
        // SAFETY: the static slash path is valid and flags require a directory.
        let root = owned_file(
            unsafe {
                libc::open(
                    c"/".as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                )
            },
            "open private home path root",
        )
        .map_err(private_home_parent_open_error)
        .map_err(|error| error.at_path(Path::new("/"), PrivateHomeObjectRole::Ancestor))?;
        let root_stat = validate_private_home_ancestor(&root, owner_uid)
            .map_err(|error| error.at_path(Path::new("/"), PrivateHomeObjectRole::Ancestor))?;
        let mut chain = TrustedDirectoryChain {
            directories: vec![root],
            components: Vec::new(),
            identities: vec![(root_stat.st_dev as u64, root_stat.st_ino as u64)],
        };

        for component_value in parent_path.components() {
            let Component::Normal(component_value) = component_value else {
                continue;
            };
            let path = chain
                .path_at(chain.directories.len() - 1)
                .join(component_value);
            let component = c_string(component_value).map_err(|_| {
                PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable)
                    .at_path(&path, PrivateHomeObjectRole::Ancestor)
            })?;
            let observed = fstatat_nofollow(chain.final_directory().as_raw_fd(), &component)
                .map_err(private_home_parent_open_error)
                .map_err(|error| error.at_path(&path, PrivateHomeObjectRole::Ancestor))?;
            match kind_from_mode(observed.st_mode) {
                EntryKind::Directory => {}
                EntryKind::Symlink => {
                    return Err(PrivateHomeError::new(PrivateHomeReason::Symlink)
                        .at_path(&path, PrivateHomeObjectRole::Ancestor));
                }
                EntryKind::RegularFile | EntryKind::Other => {
                    return Err(PrivateHomeError::new(PrivateHomeReason::WrongType)
                        .at_path(&path, PrivateHomeObjectRole::Ancestor));
                }
            }
            let next = openat_file(
                chain.final_directory().as_raw_fd(),
                &component,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                0,
            )
            .map_err(private_home_parent_open_error)
            .map_err(|error| error.at_path(&path, PrivateHomeObjectRole::Ancestor))?;
            let opened = validate_private_home_ancestor(&next, owner_uid)
                .map_err(|error| error.at_path(&path, PrivateHomeObjectRole::Ancestor))?;
            if opened.st_dev != observed.st_dev || opened.st_ino != observed.st_ino {
                return Err(PrivateHomeError::new(PrivateHomeReason::Replaced)
                    .at_path(&path, PrivateHomeObjectRole::Ancestor));
            }
            chain.components.push(component);
            chain
                .identities
                .push((opened.st_dev as u64, opened.st_ino as u64));
            chain.directories.push(next);
        }
        chain.revalidate(owner_uid)?;
        Ok(chain)
    }

    fn private_home_parent_open_error(error: TrustedFsError) -> PrivateHomeError {
        let reason = if error.kind == Some(io::ErrorKind::NotFound) {
            PrivateHomeReason::MissingParent
        } else if error.message.contains("symlink") {
            PrivateHomeReason::Symlink
        } else if error.message.contains("writable") {
            PrivateHomeReason::WrongMode
        } else if error.kind == Some(io::ErrorKind::NotADirectory)
            || error.message.contains("not a directory")
        {
            PrivateHomeReason::WrongType
        } else if error.message.contains("ACL")
            || error.message.contains("another principal")
            || error.message.contains("unexpected")
        {
            PrivateHomeReason::ForeignAcl
        } else {
            PrivateHomeReason::ValidationUnavailable
        };
        PrivateHomeError::new(reason)
    }

    fn validate_private_home_parent(
        parent: &File,
        owner_uid: libc::uid_t,
    ) -> Result<(u64, u64), PrivateHomeError> {
        let stat = validate_private_home_ancestor(parent, owner_uid)?;
        validate_private_home_parent_acl(parent.as_raw_fd())?;
        Ok((stat.st_dev as u64, stat.st_ino as u64))
    }

    fn validate_private_home_ancestor(
        directory: &File,
        owner_uid: libc::uid_t,
    ) -> Result<libc::stat, PrivateHomeError> {
        let stat = fstat(directory.as_raw_fd())
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))?;
        if kind_from_mode(stat.st_mode) != EntryKind::Directory {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongType));
        }
        // Root and the intended per-user owner are the only expected parent owners. Root is
        // outside the A1 V1 adversary model; any other owner could replace the child.
        if stat.st_uid != 0 && stat.st_uid != owner_uid {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongOwner));
        }
        validate_private_home_parent_acl(directory.as_raw_fd())?;
        if stat.st_mode & 0o022 != 0 {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongMode));
        }
        Ok(stat)
    }

    fn validate_named_identity(
        parent: RawFd,
        name: &CStr,
        accepted: &libc::stat,
    ) -> Result<(), TrustedFsError> {
        let named = fstatat_nofollow(parent, name)?;
        if named.st_dev != accepted.st_dev || named.st_ino != accepted.st_ino {
            return Err(TrustedFsError::new(
                "trusted directory name no longer joins accepted descriptor identity",
            ));
        }
        Ok(())
    }

    fn validate_named_entry_identity(
        parent: RawFd,
        name: &CStr,
        accepted: &libc::stat,
    ) -> Result<(), PrivateHomeError> {
        let named = fstatat_nofollow(parent, name)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))?;
        if kind_from_mode(named.st_mode) == EntryKind::Symlink {
            return Err(PrivateHomeError::new(PrivateHomeReason::Symlink));
        }
        if kind_from_mode(named.st_mode) != EntryKind::Directory {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongType));
        }
        if named.st_dev != accepted.st_dev || named.st_ino != accepted.st_ino {
            return Err(PrivateHomeError::new(PrivateHomeReason::Replaced));
        }
        Ok(())
    }

    fn validate_named_private_home(
        parent: RawFd,
        name: &CStr,
        accepted: &libc::stat,
        owner_uid: libc::uid_t,
    ) -> Result<(), PrivateHomeError> {
        let named = fstatat_nofollow(parent, name)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::Replaced))?;
        if kind_from_mode(named.st_mode) == EntryKind::Symlink {
            return Err(PrivateHomeError::new(PrivateHomeReason::Symlink));
        }
        validate_private_home_stat(&named, owner_uid)?;
        if named.st_dev != accepted.st_dev || named.st_ino != accepted.st_ino {
            return Err(PrivateHomeError::new(PrivateHomeReason::Replaced));
        }
        Ok(())
    }

    fn private_home_candidate_open_error(
        parent: RawFd,
        name: &CStr,
        owner_uid: libc::uid_t,
        creation: DirectoryCreation,
    ) -> PrivateHomeError {
        let reason = match fstatat_nofollow(parent, name) {
            Ok(stat) => private_home_reason_from_stat(&stat, owner_uid),
            Err(_) if creation == DirectoryCreation::Created => PrivateHomeReason::Replaced,
            Err(_) => PrivateHomeReason::ValidationUnavailable,
        };
        PrivateHomeError::new(reason)
    }

    fn validate_private_home_stat(
        stat: &libc::stat,
        owner_uid: libc::uid_t,
    ) -> Result<(), PrivateHomeError> {
        if kind_from_mode(stat.st_mode) != EntryKind::Directory {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongType));
        }
        if stat.st_uid != owner_uid {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongOwner));
        }
        if stat.st_mode & 0o7777 != DIRECTORY_MODE {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongMode));
        }
        Ok(())
    }

    fn converge_created_owner(fd: RawFd, owner_uid: libc::uid_t) -> Result<(), TrustedFsError> {
        let effective = effective_uid();
        if effective == owner_uid {
            return Ok(());
        }
        if effective != 0 {
            return Err(TrustedFsError::new(
                "created private entry has the wrong owner",
            ));
        }
        // SAFETY: fd is an identity-bound entry created by this call; gid -1 is preserved.
        if unsafe { libc::fchown(fd, owner_uid, !0 as libc::gid_t) } != 0 {
            return Err(io_error_value("set created private entry owner"));
        }
        Ok(())
    }

    fn validate_scaffold_directory(
        file: &File,
        expected_device: u64,
        owner_uid: libc::uid_t,
        creation: DirectoryCreation,
    ) -> Result<(), TrustedFsError> {
        let stat = fstat(file.as_raw_fd())?;
        let mode_valid = match creation {
            DirectoryCreation::Created => stat.st_mode & 0o7777 == DIRECTORY_MODE,
            DirectoryCreation::Existing => stat.st_mode & 0o7022 == 0,
        };
        if kind_from_mode(stat.st_mode) != EntryKind::Directory
            || stat.st_uid != owner_uid
            || stat.st_dev as u64 != expected_device
            || !mode_valid
        {
            return Err(TrustedFsError::new(
                "private scaffold directory type/owner/mode/device mismatch",
            ));
        }
        validate_private_home_acl(file.as_raw_fd(), &stat).map_err(private_home_trusted_error)
    }

    fn validate_scaffold_file(
        file: &File,
        expected_device: u64,
        owner_uid: libc::uid_t,
        exact_mode: bool,
    ) -> Result<(), TrustedFsError> {
        let stat = fstat(file.as_raw_fd())?;
        let mode_valid = if exact_mode {
            stat.st_mode & 0o7777 == FILE_MODE
        } else {
            stat.st_mode & 0o7022 == 0
        };
        if kind_from_mode(stat.st_mode) != EntryKind::RegularFile
            || stat.st_uid != owner_uid
            || stat.st_dev as u64 != expected_device
            || !mode_valid
        {
            return Err(TrustedFsError::new(
                "private scaffold file type/owner/mode/device mismatch",
            ));
        }
        validate_acl(file.as_raw_fd())
    }

    fn private_home_reason_from_stat(
        stat: &libc::stat,
        owner_uid: libc::uid_t,
    ) -> PrivateHomeReason {
        match kind_from_mode(stat.st_mode) {
            EntryKind::Symlink => PrivateHomeReason::Symlink,
            EntryKind::Directory if stat.st_uid != owner_uid => PrivateHomeReason::WrongOwner,
            EntryKind::Directory if stat.st_mode & 0o7777 != DIRECTORY_MODE => {
                PrivateHomeReason::WrongMode
            }
            EntryKind::Directory => PrivateHomeReason::ValidationUnavailable,
            EntryKind::RegularFile | EntryKind::Other => PrivateHomeReason::WrongType,
        }
    }

    fn validate_private_home_acl(fd: RawFd, expected: &libc::stat) -> Result<(), PrivateHomeError> {
        #[cfg(target_os = "linux")]
        {
            validate_linux_private_home_acl(fd, expected)?;
        }
        #[cfg(target_os = "macos")]
        let _ = expected;
        #[cfg(target_os = "macos")]
        validate_macos_acl(fd, true)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ForeignAcl))?;
        Ok(())
    }

    fn validate_final_private_home_acl(
        fd: RawFd,
        expected: &libc::stat,
        owner_uid: libc::uid_t,
    ) -> Result<(), PrivateHomeError> {
        validate_private_home_stat(expected, owner_uid)?;
        #[cfg(target_os = "linux")]
        let result = validate_linux_final_private_home_acl(fd, expected, owner_uid);
        #[cfg(target_os = "macos")]
        let result = validate_private_home_acl(fd, expected);
        result
    }

    fn validate_private_home_parent_acl(fd: RawFd) -> Result<(), PrivateHomeError> {
        #[cfg(target_os = "linux")]
        {
            validate_linux_private_home_parent_acl(fd)?;
        }
        #[cfg(target_os = "macos")]
        validate_macos_acl(fd, false)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ForeignAcl))?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct LinuxAclValidationV1 {
        access: LinuxAclDiagnosticClassV1,
        default_acl: LinuxAclDiagnosticClassV1,
    }

    #[cfg(target_os = "linux")]
    fn validate_linux_final_private_home_acl(
        fd: RawFd,
        expected: &libc::stat,
        owner_uid: libc::uid_t,
    ) -> Result<(), PrivateHomeError> {
        validate_private_home_stat(expected, owner_uid)?;
        validate_linux_private_home_acl(fd, expected).map(|_| ())
    }

    #[cfg(target_os = "linux")]
    fn validate_linux_private_home_acl(
        fd: RawFd,
        expected: &libc::stat,
    ) -> Result<LinuxAclValidationV1, PrivateHomeError> {
        let authority = linux_acl_mode_authority(fd)?;
        validate_linux_acl_mode_authority_matches(&authority, expected)?;
        let access = match read_linux_acl_xattr(fd, c"system.posix_acl_access") {
            LinuxAclObservationV1::Present(bytes) => {
                if parse_linux_posix_acl(&bytes).is_err() {
                    return Err(linux_acl_malformed(PrivateHomeAclKind::Access));
                }
                return Err(PrivateHomeError::acl(
                    PrivateHomeReason::ForeignAcl,
                    PrivateHomeAclKind::Access,
                    PrivateHomeAclAuthority::ExtendedAccessAcl,
                ));
            }
            LinuxAclObservationV1::NoData => {
                LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority
            }
            LinuxAclObservationV1::Failed(class) => {
                return Err(linux_acl_read_failure(PrivateHomeAclKind::Access, class));
            }
        };
        let default_acl = match read_linux_acl_xattr(fd, c"system.posix_acl_default") {
            LinuxAclObservationV1::Present(bytes) => {
                if parse_linux_posix_acl(&bytes).is_err() {
                    return Err(linux_acl_malformed(PrivateHomeAclKind::Default));
                }
                return Err(PrivateHomeError::acl(
                    PrivateHomeReason::ForeignAcl,
                    PrivateHomeAclKind::Default,
                    PrivateHomeAclAuthority::DefaultAclPresent,
                ));
            }
            LinuxAclObservationV1::NoData => {
                LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority
            }
            LinuxAclObservationV1::Failed(class) => {
                return Err(linux_acl_read_failure(PrivateHomeAclKind::Default, class));
            }
        };
        revalidate_linux_acl_mode_authority(fd, &authority)?;
        Ok(LinuxAclValidationV1 {
            access,
            default_acl,
        })
    }

    #[cfg(target_os = "linux")]
    fn validate_linux_private_home_parent_acl(
        fd: RawFd,
    ) -> Result<LinuxAclValidationV1, PrivateHomeError> {
        let authority = linux_acl_mode_authority(fd)?;
        let access = match read_linux_acl_xattr(fd, c"system.posix_acl_access") {
            LinuxAclObservationV1::Present(bytes) => {
                let acl = parse_linux_posix_acl(&bytes)
                    .map_err(|()| linux_acl_malformed(PrivateHomeAclKind::Access))?;
                if acl.effective_other_principal_write {
                    return Err(PrivateHomeError::acl(
                        PrivateHomeReason::ForeignAcl,
                        PrivateHomeAclKind::Access,
                        PrivateHomeAclAuthority::EffectiveWrite,
                    ));
                }
                if acl.group_class_permissions() != mode_group_permissions(authority.st_mode)
                    || acl.owner_permissions != mode_owner_permissions(authority.st_mode)
                    || acl.other_permissions != mode_other_permissions(authority.st_mode)
                {
                    return Err(PrivateHomeError::acl(
                        PrivateHomeReason::ValidationUnavailable,
                        PrivateHomeAclKind::Access,
                        PrivateHomeAclAuthority::Uncertain,
                    ));
                }
                LinuxAclDiagnosticClassV1::PresentAcceptedNoEffectiveWrite
            }
            LinuxAclObservationV1::NoData => {
                validate_linux_acl_safe_mode(&authority)?;
                LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority
            }
            LinuxAclObservationV1::Failed(class) => {
                return Err(linux_acl_read_failure(PrivateHomeAclKind::Access, class));
            }
        };
        let default_acl = match read_linux_acl_xattr(fd, c"system.posix_acl_default") {
            LinuxAclObservationV1::Present(bytes) => {
                if parse_linux_posix_acl(&bytes).is_err() {
                    return Err(linux_acl_malformed(PrivateHomeAclKind::Default));
                }
                return Err(PrivateHomeError::acl(
                    PrivateHomeReason::ForeignAcl,
                    PrivateHomeAclKind::Default,
                    PrivateHomeAclAuthority::DefaultAclPresent,
                ));
            }
            LinuxAclObservationV1::NoData => {
                LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority
            }
            LinuxAclObservationV1::Failed(class) => {
                return Err(linux_acl_read_failure(PrivateHomeAclKind::Default, class));
            }
        };
        revalidate_linux_acl_mode_authority(fd, &authority)?;
        Ok(LinuxAclValidationV1 {
            access,
            default_acl,
        })
    }

    #[cfg(target_os = "linux")]
    fn linux_acl_mode_authority(fd: RawFd) -> Result<libc::stat, PrivateHomeError> {
        let stat = fstat(fd)
            .map_err(|_| PrivateHomeError::new(PrivateHomeReason::ValidationUnavailable))?;
        if kind_from_mode(stat.st_mode) != EntryKind::Directory {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongType));
        }
        Ok(stat)
    }

    #[cfg(target_os = "linux")]
    fn validate_linux_acl_safe_mode(stat: &libc::stat) -> Result<(), PrivateHomeError> {
        if stat.st_mode & 0o022 != 0 {
            return Err(PrivateHomeError::new(PrivateHomeReason::WrongMode));
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn validate_linux_acl_mode_authority_matches(
        current: &libc::stat,
        expected: &libc::stat,
    ) -> Result<(), PrivateHomeError> {
        if current.st_dev != expected.st_dev
            || current.st_ino != expected.st_ino
            || current.st_uid != expected.st_uid
            || current.st_mode != expected.st_mode
        {
            return Err(PrivateHomeError::new(
                PrivateHomeReason::ValidationUnavailable,
            ));
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn revalidate_linux_acl_mode_authority(
        fd: RawFd,
        expected: &libc::stat,
    ) -> Result<(), PrivateHomeError> {
        let current = linux_acl_mode_authority(fd)?;
        validate_linux_acl_mode_authority_matches(&current, expected)
    }

    fn private_home_trusted_error(error: PrivateHomeError) -> TrustedFsError {
        TrustedFsError::new(format!(
            "private SUBSTRATE_HOME validation failed: {}",
            error.reason().as_str()
        ))
    }

    fn validate_open_file(
        file: &File,
        expected_device: u64,
        owner_uid: libc::uid_t,
    ) -> Result<libc::stat, TrustedFsError> {
        let stat = fstat(file.as_raw_fd())?;
        if kind_from_mode(stat.st_mode) != EntryKind::RegularFile
            || stat.st_uid != owner_uid
            || stat.st_dev as u64 != expected_device
            || stat.st_mode & 0o7777 != FILE_MODE
        {
            return Err(TrustedFsError::new(
                "trusted file type/owner/mode/device mismatch",
            ));
        }
        validate_acl(file.as_raw_fd())?;
        Ok(stat)
    }

    #[cfg(target_os = "linux")]
    #[allow(
        clippy::unnecessary_cast,
        reason = "libc stat aliases vary across supported Linux targets"
    )]
    fn trusted_entry_metadata(stat: &libc::stat) -> Result<TrustedEntryMetadataV1, TrustedFsError> {
        let size = u64::try_from(stat.st_size)
            .map_err(|_| TrustedFsError::new("trusted authority entry has negative size"))?;
        let (modified_seconds, modified_nanoseconds, changed_seconds, changed_nanoseconds) = (
            stat.st_mtime as i64,
            stat.st_mtime_nsec as i64,
            stat.st_ctime as i64,
            stat.st_ctime_nsec as i64,
        );
        Ok(TrustedEntryMetadataV1 {
            device_id: stat.st_dev as u64,
            inode: stat.st_ino as u64,
            owner_uid: stat.st_uid as u32,
            mode: stat.st_mode as u32,
            link_count: stat.st_nlink as u64,
            size,
            modified_seconds,
            modified_nanoseconds,
            changed_seconds,
            changed_nanoseconds,
        })
    }

    #[cfg(target_os = "linux")]
    fn validate_acl(fd: RawFd) -> Result<(), TrustedFsError> {
        let name = c"system.posix_acl_access";
        // SAFETY: fd is live; null buffer with zero length queries the xattr size.
        let size = unsafe { libc::fgetxattr(fd, name.as_ptr(), std::ptr::null_mut(), 0) };
        if size < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ENODATA) {
                return Ok(());
            }
            return Err(TrustedFsError::new(format!("read trusted ACL: {error}")));
        }
        let mut bytes = vec![0_u8; size as usize];
        // SAFETY: buffer is allocated to the queried size.
        if unsafe { libc::fgetxattr(fd, name.as_ptr(), bytes.as_mut_ptr().cast(), bytes.len()) } < 0
        {
            return Err(io_error_value("read trusted ACL"));
        }
        if acl_grants_named_principal(&bytes) {
            return Err(TrustedFsError::new(
                "trusted entry ACL grants another principal",
            ));
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn validate_acl(fd: RawFd) -> Result<(), TrustedFsError> {
        validate_macos_acl(fd, false)
    }

    #[cfg(target_os = "macos")]
    fn validate_macos_acl(fd: RawFd, reject_all_entries: bool) -> Result<(), TrustedFsError> {
        type Acl = *mut libc::c_void;
        type AclEntry = *mut libc::c_void;
        const ACL_TYPE_EXTENDED: libc::c_int = 0x0000_0100;
        const ACL_FIRST_ENTRY: libc::c_int = 0;
        const ACL_NEXT_ENTRY: libc::c_int = -1;

        unsafe extern "C" {
            fn acl_get_fd_np(fd: libc::c_int, acl_type: libc::c_int) -> Acl;
            fn acl_get_entry(acl: Acl, entry_id: libc::c_int, entry: *mut AclEntry) -> libc::c_int;
            fn acl_get_tag_type(entry: AclEntry, tag: *mut libc::c_int) -> libc::c_int;
            fn acl_free(acl: Acl) -> libc::c_int;
        }

        clear_errno();
        // SAFETY: fd is live and ACL_TYPE_EXTENDED requests a detached ACL copy.
        let acl = unsafe { acl_get_fd_np(fd, ACL_TYPE_EXTENDED) };
        if acl.is_null() {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(TrustedFsError::new(format!("inspect trusted ACL: {error}")))
            };
        }

        let validation = (|| {
            let mut entry_id = ACL_FIRST_ENTRY;
            loop {
                let mut entry = std::ptr::null_mut();
                clear_errno();
                // SAFETY: acl is live and entry points to initialized pointer storage.
                if unsafe { acl_get_entry(acl, entry_id, &mut entry) } != 0 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() == Some(libc::EINVAL) {
                        return Ok(());
                    }
                    return Err(TrustedFsError::new(format!(
                        "enumerate trusted ACL: {error}"
                    )));
                }
                if reject_all_entries {
                    return Err(TrustedFsError::new("trusted entry has an extended ACL"));
                }
                let mut tag = 0;
                // SAFETY: acl_get_entry returned a live entry owned by acl.
                if unsafe { acl_get_tag_type(entry, &mut tag) } != 0 {
                    return Err(io_error_value("inspect trusted ACL entry"));
                }
                validate_macos_acl_tag(tag)?;
                entry_id = ACL_NEXT_ENTRY;
            }
        })();

        // SAFETY: acl_get_fd_np returned a uniquely allocated ACL object.
        if unsafe { acl_free(acl) } != 0 {
            return Err(io_error_value("free trusted ACL"));
        }
        validation
    }

    #[cfg(target_os = "macos")]
    fn validate_macos_acl_tag(tag: libc::c_int) -> Result<(), TrustedFsError> {
        match tag {
            MACOS_ACL_EXTENDED_ALLOW => Err(TrustedFsError::new(
                "trusted entry ACL grants another principal",
            )),
            MACOS_ACL_EXTENDED_DENY => Ok(()),
            _ => Err(TrustedFsError::new(
                "trusted entry ACL has an unsupported tag",
            )),
        }
    }

    fn acl_grants_named_principal(bytes: &[u8]) -> bool {
        if bytes.get(..4) != Some(2_u32.to_le_bytes().as_slice()) {
            return true;
        }
        bytes.get(4..).is_none_or(|entries| {
            entries.len() % 8 != 0
                || entries.chunks_exact(8).any(|entry| {
                    let tag = u16::from_le_bytes([entry[0], entry[1]]);
                    let permissions = u16::from_le_bytes([entry[2], entry[3]]);
                    let _ = permissions;
                    matches!(tag, ACL_USER | ACL_GROUP)
                })
        })
    }

    #[cfg(target_os = "linux")]
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum LinuxAclReadErrorClassV1 {
        Unsupported,
        Unreadable,
        ChangedDuringRead,
        Oversized,
        Unavailable,
    }

    #[cfg(target_os = "linux")]
    #[derive(Debug, Eq, PartialEq)]
    enum LinuxAclObservationV1 {
        Present(Vec<u8>),
        NoData,
        Failed(LinuxAclReadErrorClassV1),
    }

    #[cfg(target_os = "linux")]
    const MAX_LINUX_ACL_XATTR_BYTES: usize = 64 * 1024;

    #[cfg(target_os = "linux")]
    fn linux_acl_size_result(
        size: isize,
        error_code: Option<i32>,
    ) -> Result<usize, LinuxAclObservationV1> {
        if size < 0 {
            if error_code == Some(libc::ENODATA) {
                // ENODATA means only that this descriptor-bound kernel request returned no ACL
                // data. It is not evidence that ACL metadata is physically absent.
                return Err(LinuxAclObservationV1::NoData);
            }
            return Err(LinuxAclObservationV1::Failed(
                linux_acl_read_error_class_from_code(error_code),
            ));
        }
        let Ok(size) = usize::try_from(size) else {
            return Err(LinuxAclObservationV1::Failed(
                LinuxAclReadErrorClassV1::Unavailable,
            ));
        };
        if size > MAX_LINUX_ACL_XATTR_BYTES {
            return Err(LinuxAclObservationV1::Failed(
                LinuxAclReadErrorClassV1::Oversized,
            ));
        }
        Ok(size)
    }

    #[cfg(target_os = "linux")]
    fn linux_acl_data_result(
        read: isize,
        expected: usize,
        error_code: Option<i32>,
    ) -> Result<(), LinuxAclReadErrorClassV1> {
        if read < 0 {
            if error_code == Some(libc::ENODATA) || error_code == Some(libc::ERANGE) {
                return Err(LinuxAclReadErrorClassV1::ChangedDuringRead);
            }
            return Err(linux_acl_read_error_class_from_code(error_code));
        }
        if usize::try_from(read).ok() != Some(expected) {
            return Err(LinuxAclReadErrorClassV1::ChangedDuringRead);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn read_linux_acl_xattr(fd: RawFd, name: &CStr) -> LinuxAclObservationV1 {
        #[cfg(test)]
        {
            let kind = match name.to_bytes() {
                b"system.posix_acl_access" => Some(PrivateHomeAclKind::Access),
                b"system.posix_acl_default" => Some(PrivateHomeAclKind::Default),
                _ => None,
            };
            if let Some(result) = TEST_LINUX_ACL_READ.with(|state| match &*state.borrow() {
                Some(TestLinuxAclRead::Present(expected, bytes)) if Some(*expected) == kind => {
                    Some(LinuxAclObservationV1::Present(bytes.clone()))
                }
                Some(TestLinuxAclRead::NoData(expected)) if Some(*expected) == kind => {
                    Some(LinuxAclObservationV1::NoData)
                }
                Some(TestLinuxAclRead::Unsupported(expected)) if Some(*expected) == kind => Some(
                    LinuxAclObservationV1::Failed(LinuxAclReadErrorClassV1::Unsupported),
                ),
                Some(TestLinuxAclRead::Unavailable(expected)) if Some(*expected) == kind => Some(
                    LinuxAclObservationV1::Failed(LinuxAclReadErrorClassV1::Unavailable),
                ),
                _ => None,
            }) {
                return result;
            }
        }

        // SAFETY: fd is live; a null buffer with zero length queries the xattr size.
        let size = unsafe { libc::fgetxattr(fd, name.as_ptr(), std::ptr::null_mut(), 0) };
        let size_error = (size < 0)
            .then(|| io::Error::last_os_error().raw_os_error())
            .flatten();
        let size = match linux_acl_size_result(size, size_error) {
            Ok(size) => size,
            Err(observation) => return observation,
        };
        let mut bytes = vec![0_u8; size];
        // SAFETY: bytes owns exactly the queried writable capacity.
        let read =
            unsafe { libc::fgetxattr(fd, name.as_ptr(), bytes.as_mut_ptr().cast(), bytes.len()) };
        let read_error = (read < 0)
            .then(|| io::Error::last_os_error().raw_os_error())
            .flatten();
        if let Err(class) = linux_acl_data_result(read, bytes.len(), read_error) {
            return LinuxAclObservationV1::Failed(class);
        }
        LinuxAclObservationV1::Present(bytes)
    }

    #[cfg(target_os = "linux")]
    fn linux_acl_read_error_class_from_code(code: Option<i32>) -> LinuxAclReadErrorClassV1 {
        if code == Some(libc::ENOTSUP) || code == Some(libc::EOPNOTSUPP) {
            LinuxAclReadErrorClassV1::Unsupported
        } else if code == Some(libc::EACCES) || code == Some(libc::EPERM) {
            LinuxAclReadErrorClassV1::Unreadable
        } else {
            LinuxAclReadErrorClassV1::Unavailable
        }
    }

    #[cfg(target_os = "linux")]
    fn linux_acl_read_failure(
        kind: PrivateHomeAclKind,
        class: LinuxAclReadErrorClassV1,
    ) -> PrivateHomeError {
        let authority = match class {
            LinuxAclReadErrorClassV1::Unsupported => PrivateHomeAclAuthority::Unsupported,
            LinuxAclReadErrorClassV1::Unreadable => PrivateHomeAclAuthority::Unreadable,
            LinuxAclReadErrorClassV1::ChangedDuringRead | LinuxAclReadErrorClassV1::Oversized => {
                PrivateHomeAclAuthority::Uncertain
            }
            LinuxAclReadErrorClassV1::Unavailable => PrivateHomeAclAuthority::Unavailable,
        };
        PrivateHomeError::acl(PrivateHomeReason::ValidationUnavailable, kind, authority)
    }

    #[cfg(target_os = "linux")]
    fn linux_acl_malformed(kind: PrivateHomeAclKind) -> PrivateHomeError {
        PrivateHomeError::acl(
            PrivateHomeReason::ValidationUnavailable,
            kind,
            PrivateHomeAclAuthority::Malformed,
        )
    }

    #[cfg(target_os = "linux")]
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct ParsedLinuxPosixAclV1 {
        owner_permissions: u16,
        group_permissions: u16,
        mask_permissions: Option<u16>,
        other_permissions: u16,
        effective_other_principal_write: bool,
    }

    #[cfg(target_os = "linux")]
    impl ParsedLinuxPosixAclV1 {
        fn group_class_permissions(self) -> u16 {
            self.mask_permissions.unwrap_or(self.group_permissions)
        }
    }

    #[cfg(target_os = "linux")]
    fn parse_linux_posix_acl(bytes: &[u8]) -> Result<ParsedLinuxPosixAclV1, ()> {
        #[derive(Clone, Copy, Eq, PartialEq)]
        enum AclEntryState {
            UserObject,
            Users,
            Groups,
            Other,
            Complete,
        }

        let Some(entries) = bytes.get(4..) else {
            return Err(());
        };
        if bytes.get(..4) != Some(2_u32.to_le_bytes().as_slice()) || entries.len() % 8 != 0 {
            return Err(());
        }
        let mut mask = None;
        let mut named_entries = Vec::new();
        let mut owner_permissions = None;
        let mut group_permissions = None;
        let mut other_permissions = None;
        let mut last_user_id = None;
        let mut last_group_id = None;
        let mut state = AclEntryState::UserObject;
        for entry in entries.chunks_exact(8) {
            let tag = u16::from_le_bytes([entry[0], entry[1]]);
            let permissions = u16::from_le_bytes([entry[2], entry[3]]);
            let identifier = u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]);
            if permissions & !0o7 != 0 {
                return Err(());
            }
            match tag {
                0x0001 if state == AclEntryState::UserObject => {
                    if identifier != u32::MAX {
                        return Err(());
                    }
                    owner_permissions = Some(permissions);
                    state = AclEntryState::Users;
                }
                ACL_USER if state == AclEntryState::Users => {
                    if identifier == u32::MAX
                        || last_user_id.is_some_and(|previous| identifier <= previous)
                    {
                        return Err(());
                    }
                    last_user_id = Some(identifier);
                    named_entries.push((tag, identifier, permissions));
                }
                0x0004 if state == AclEntryState::Users => {
                    if identifier != u32::MAX {
                        return Err(());
                    }
                    group_permissions = Some(permissions);
                    state = AclEntryState::Groups;
                }
                ACL_GROUP if state == AclEntryState::Groups => {
                    if identifier == u32::MAX
                        || last_group_id.is_some_and(|previous| identifier <= previous)
                    {
                        return Err(());
                    }
                    last_group_id = Some(identifier);
                    named_entries.push((tag, identifier, permissions));
                }
                ACL_MASK if state == AclEntryState::Groups => {
                    if identifier != u32::MAX || mask.replace(permissions).is_some() {
                        return Err(());
                    }
                    state = AclEntryState::Other;
                }
                0x0020
                    if state == AclEntryState::Other
                        || (state == AclEntryState::Groups && named_entries.is_empty()) =>
                {
                    if identifier != u32::MAX {
                        return Err(());
                    }
                    other_permissions = Some(permissions);
                    state = AclEntryState::Complete;
                }
                _ => return Err(()),
            }
        }
        if state != AclEntryState::Complete {
            return Err(());
        }
        if named_entries.is_empty() {
            let group_permissions = group_permissions.ok_or(())?;
            let other_permissions = other_permissions.ok_or(())?;
            let effective_other_principal_write =
                other_permissions & 0o2 != 0 || group_permissions & mask.unwrap_or(0o7) & 0o2 != 0;
            return Ok(ParsedLinuxPosixAclV1 {
                owner_permissions: owner_permissions.ok_or(())?,
                group_permissions,
                mask_permissions: mask,
                other_permissions,
                effective_other_principal_write,
            });
        }
        let Some(mask) = mask else {
            return Err(());
        };
        let group_permissions = group_permissions.ok_or(())?;
        let other_permissions = other_permissions.ok_or(())?;
        let effective_other_principal_write = other_permissions & 0o2 != 0
            || group_permissions & mask & 0o2 != 0
            || named_entries
                .into_iter()
                .any(|(_, _, permissions)| permissions & mask & 0o2 != 0);
        Ok(ParsedLinuxPosixAclV1 {
            owner_permissions: owner_permissions.ok_or(())?,
            group_permissions,
            mask_permissions: Some(mask),
            other_permissions,
            effective_other_principal_write,
        })
    }

    #[cfg(target_os = "linux")]
    fn parse_parent_acl(bytes: &[u8]) -> Result<bool, ()> {
        parse_linux_posix_acl(bytes).map(|acl| acl.effective_other_principal_write)
    }

    #[cfg(target_os = "linux")]
    fn mode_owner_permissions(mode: libc::mode_t) -> u16 {
        ((mode >> 6) & 0o7) as u16
    }

    #[cfg(target_os = "linux")]
    fn mode_group_permissions(mode: libc::mode_t) -> u16 {
        ((mode >> 3) & 0o7) as u16
    }

    #[cfg(target_os = "linux")]
    fn mode_other_permissions(mode: libc::mode_t) -> u16 {
        (mode & 0o7) as u16
    }

    #[cfg(target_os = "linux")]
    fn parent_acl_grants_named_principal(bytes: &[u8]) -> bool {
        parse_parent_acl(bytes).unwrap_or(true)
    }

    fn kind_from_mode(mode: libc::mode_t) -> EntryKind {
        match mode & libc::S_IFMT {
            libc::S_IFDIR => EntryKind::Directory,
            libc::S_IFREG => EntryKind::RegularFile,
            libc::S_IFLNK => EntryKind::Symlink,
            _ => EntryKind::Other,
        }
    }

    fn effective_uid() -> libc::uid_t {
        // SAFETY: geteuid has no preconditions.
        unsafe { libc::geteuid() }
    }

    fn io_error(operation: &'static str) -> impl FnOnce(io::Error) -> TrustedFsError {
        move |error| TrustedFsError::from_io(operation, error)
    }

    fn io_error_value(operation: &str) -> TrustedFsError {
        TrustedFsError::from_io(operation, io::Error::last_os_error())
    }

    #[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
    mod tests {
        use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
        use std::sync::{Arc, Barrier};

        use super::*;

        #[test]
        fn trusted_fs_errors_distinguish_create_races_from_other_failures() {
            assert!(TrustedFsError::from_io(
                "create",
                io::Error::from(io::ErrorKind::AlreadyExists),
            )
            .is_already_exists());
            assert!(!TrustedFsError::from_io(
                "create",
                io::Error::from(io::ErrorKind::PermissionDenied),
            )
            .is_already_exists());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_complete_acquisition_formats_exact_component() {
            let component = linux_random_component_with_entropy("candidate-", |buffer| {
                buffer.copy_from_slice(&[
                    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b,
                ]);
                Ok(buffer.len())
            })
            .unwrap();

            assert_eq!(component.to_bytes(), b"candidate-000102030405060708090a0b");
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_interrupted_acquisition_retries_then_succeeds() {
            let mut calls = 0;
            let component = linux_random_component_with_entropy("candidate-", |buffer| {
                calls += 1;
                if calls == 1 {
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                buffer.fill(0xab);
                Ok(buffer.len())
            })
            .unwrap();

            assert_eq!(calls, 2);
            assert_eq!(component.to_bytes(), b"candidate-abababababababababababab");
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_partial_acquisition_completes() {
            let mut filled = 0;
            let component = linux_random_component_with_entropy("candidate-", |buffer| {
                let read = if filled == 0 { 5 } else { buffer.len() };
                for (offset, byte) in buffer.iter_mut().take(read).enumerate() {
                    *byte = (filled + offset) as u8;
                }
                filled += read;
                Ok(read)
            })
            .unwrap();

            assert_eq!(filled, 12);
            assert_eq!(component.to_bytes(), b"candidate-000102030405060708090a0b");
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_zero_progress_fails_closed() {
            let error = linux_random_component_with_entropy("candidate-", |_| Ok(0)).unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_zero_progress_after_partial_acquisition_fails_closed() {
            let mut calls = 0;
            let error = linux_random_component_with_entropy("candidate-", |buffer| {
                calls += 1;
                if calls == 1 {
                    buffer[..5].fill(0xcd);
                    return Ok(5);
                }
                Ok(0)
            })
            .unwrap_err();

            assert_eq!(calls, 2);
            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_immediate_terminal_error_fails_closed() {
            let error = linux_random_component_with_entropy("candidate-", |_| {
                Err(io::Error::from(io::ErrorKind::PermissionDenied))
            })
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_terminal_error_after_partial_progress_fails_closed() {
            let mut calls = 0;
            let error = linux_random_component_with_entropy("candidate-", |buffer| {
                calls += 1;
                if calls == 1 {
                    buffer[..5].fill(0xcd);
                    return Ok(5);
                }
                Err(io::Error::from(io::ErrorKind::PermissionDenied))
            })
            .unwrap_err();

            assert_eq!(calls, 2);
            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_invalid_resulting_component_fails_closed() {
            let error = linux_random_component_with_entropy("candidate/", |buffer| {
                buffer.fill(0xef);
                Ok(buffer.len())
            })
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e3_e_entropy_actual_linux_success_path_formats_component() {
            let component = random_component("candidate-").unwrap();
            let value = component.to_str().unwrap();
            let suffix = value.strip_prefix("candidate-").unwrap();

            assert_eq!(suffix.len(), 24);
            assert!(suffix
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        }

        fn safe_test_parent() -> std::path::PathBuf {
            if let Some(explicit) = std::env::var_os("SUBSTRATE_A1_TEST_PARENT") {
                return explicit.into();
            }
            #[cfg(target_os = "macos")]
            {
                return std::path::PathBuf::from(
                    std::env::var_os("HOME").expect("macOS tests require HOME"),
                )
                .join("Library/Caches");
            }
            #[cfg(target_os = "linux")]
            std::env::var_os("XDG_RUNTIME_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(format!("/run/user/{}", effective_uid()))
                })
        }

        fn root() -> (tempfile::TempDir, TrustedAuthorityRoot) {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-trusted-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let root = TrustedAuthorityRoot::open(temp.path()).unwrap();
            (temp, root)
        }

        #[cfg(target_os = "linux")]
        fn linux_acl(entries: &[(u16, u16, u32)]) -> Vec<u8> {
            let mut acl = 2_u32.to_le_bytes().to_vec();
            for (tag, permissions, identifier) in entries {
                acl.extend_from_slice(&tag.to_le_bytes());
                acl.extend_from_slice(&permissions.to_le_bytes());
                acl.extend_from_slice(&identifier.to_le_bytes());
            }
            acl
        }

        #[cfg(target_os = "linux")]
        fn linux_named_user_acl(permissions: u16, mask: u16) -> Vec<u8> {
            linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, permissions, effective_uid().saturating_add(1)),
                (0x0004, 0, u32::MAX),
                (ACL_MASK, mask, u32::MAX),
                (0x0020, 0, u32::MAX),
            ])
        }

        #[cfg(target_os = "linux")]
        fn set_linux_acl(directory: &File, name: &CStr, acl: &[u8]) {
            // SAFETY: directory is live and acl points to an initialized buffer.
            assert_eq!(
                unsafe {
                    libc::fsetxattr(
                        directory.as_raw_fd(),
                        name.as_ptr(),
                        acl.as_ptr().cast(),
                        acl.len(),
                        0,
                    )
                },
                0,
                "{}",
                io::Error::last_os_error()
            );
        }

        #[cfg(target_os = "linux")]
        fn with_test_linux_acl_read<T>(
            override_value: TestLinuxAclRead,
            run: impl FnOnce() -> T,
        ) -> T {
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    TEST_LINUX_ACL_READ.with(|state| *state.borrow_mut() = None);
                }
            }

            TEST_LINUX_ACL_READ.with(|state| *state.borrow_mut() = Some(override_value));
            let _reset = Reset;
            run()
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn enodata_is_nodata_accepted_only_under_mode_authority() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-enodata-authority-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();

            let observation = with_test_linux_acl_read(
                TestLinuxAclRead::NoData(PrivateHomeAclKind::Access),
                || read_linux_acl_xattr(directory.as_raw_fd(), c"system.posix_acl_access"),
            );
            assert!(matches!(observation, LinuxAclObservationV1::NoData));

            let validation = with_test_linux_acl_read(
                TestLinuxAclRead::NoData(PrivateHomeAclKind::Access),
                || validate_linux_private_home_parent_acl(directory.as_raw_fd()).unwrap(),
            );
            assert_eq!(
                validation.access,
                LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority
            );

            for unsafe_mode in [0o770, 0o707, 0o777] {
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(unsafe_mode)).unwrap();
                let error = with_test_linux_acl_read(
                    TestLinuxAclRead::NoData(PrivateHomeAclKind::Access),
                    || validate_linux_private_home_parent_acl(directory.as_raw_fd()).unwrap_err(),
                );
                assert_eq!(error.reason(), PrivateHomeReason::WrongMode);
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn linux_acl_diagnostic_classes_do_not_claim_physical_absence() {
            for class in [
                LinuxAclDiagnosticClassV1::PresentAcceptedNoEffectiveWrite,
                LinuxAclDiagnosticClassV1::PresentRejected,
                LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority,
                LinuxAclDiagnosticClassV1::FailedOrUnavailable,
            ] {
                let rendered = class.as_str();
                assert!(!rendered.contains("absent"));
                assert!(!rendered.contains("acl-free"));
                assert!(!rendered.contains("physically"));
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn supported_nonwriting_ancestor_access_acl_shapes_are_accepted() {
            let owner_uid = effective_uid();
            let cases = [
                (
                    "libvirt-qemu-execute-only",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (ACL_USER, 0o1, 64_055),
                        (0x0004, 0, u32::MAX),
                        (ACL_MASK, 0o1, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
                ("named-user-read-execute", linux_named_user_acl(0o5, 0o5)),
                ("raw-write-masked-away", linux_named_user_acl(0o7, 0o5)),
                (
                    "multiple-named-entries",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (ACL_USER, 0o1, owner_uid.saturating_add(100)),
                        (ACL_USER, 0o5, owner_uid.saturating_add(101)),
                        (0x0004, 0, u32::MAX),
                        (ACL_GROUP, 0o5, owner_uid.saturating_add(200)),
                        (ACL_MASK, 0o5, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
            ];

            for (label, acl) in cases {
                let temp = tempfile::Builder::new()
                    .prefix(&format!("substrate-a1-{label}-"))
                    .tempdir_in(safe_test_parent())
                    .unwrap();
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
                let directory = File::open(temp.path()).unwrap();
                set_linux_acl(&directory, c"system.posix_acl_access", &acl);

                let validation =
                    validate_linux_private_home_parent_acl(directory.as_raw_fd()).unwrap();
                assert_eq!(
                    validation.access,
                    LinuxAclDiagnosticClassV1::PresentAcceptedNoEffectiveWrite,
                    "{label}"
                );
                assert_eq!(
                    validation.default_acl,
                    LinuxAclDiagnosticClassV1::NoDataAcceptedUnderModeAuthority,
                    "{label}"
                );
                let target = temp.path().join("home");
                let root = ensure_private_substrate_home(&target, owner_uid).unwrap();
                root.revalidate().unwrap();
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn ancestor_access_acl_evaluates_every_other_principal_after_mask() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-complete-effective-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            let directory = File::open(temp.path()).unwrap();

            for (label, mode, acl) in [
                (
                    "group-object-write",
                    0o720,
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (0x0004, 0o2, u32::MAX),
                        (ACL_MASK, 0o2, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
                (
                    "other-write",
                    0o702,
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (0x0004, 0, u32::MAX),
                        (0x0020, 0o2, u32::MAX),
                    ]),
                ),
            ] {
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(mode)).unwrap();
                let error = with_test_linux_acl_read(
                    TestLinuxAclRead::Present(PrivateHomeAclKind::Access, acl),
                    || validate_linux_private_home_parent_acl(directory.as_raw_fd()).unwrap_err(),
                );
                assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl, "{label}");
                assert_eq!(
                    error.acl_authority(),
                    Some(PrivateHomeAclAuthority::EffectiveWrite),
                    "{label}"
                );
                assert_eq!(
                    error.acl_diagnostic_class(),
                    Some(LinuxAclDiagnosticClassV1::PresentRejected),
                    "{label}"
                );
            }

            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o730)).unwrap();
            let mask_has_unused_write = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, effective_uid().saturating_add(1)),
                (0x0004, 0, u32::MAX),
                (ACL_MASK, 0o3, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let validation = with_test_linux_acl_read(
                TestLinuxAclRead::Present(PrivateHomeAclKind::Access, mask_has_unused_write),
                || validate_linux_private_home_parent_acl(directory.as_raw_fd()).unwrap(),
            );
            assert_eq!(
                validation.access,
                LinuxAclDiagnosticClassV1::PresentAcceptedNoEffectiveWrite
            );
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn unsupported_acl_observation_fails_closed_before_creation() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-unsupported-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");

            let error = with_test_linux_acl_read(
                TestLinuxAclRead::Unsupported(PrivateHomeAclKind::Access),
                || ensure_private_substrate_home(&target, effective_uid()).unwrap_err(),
            );
            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
            assert_eq!(error.acl_kind(), Some(PrivateHomeAclKind::Access));
            assert_eq!(
                error.acl_authority(),
                Some(PrivateHomeAclAuthority::Unsupported)
            );
            assert_eq!(
                error.acl_diagnostic_class(),
                Some(LinuxAclDiagnosticClassV1::FailedOrUnavailable)
            );
            assert!(!error.candidate_created());
            assert!(!target.exists());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn acl_two_read_races_and_unreadable_or_oversized_states_fail_closed() {
            let first_read_failures = [
                linux_acl_size_result(-1, Some(libc::EACCES)).unwrap_err(),
                linux_acl_size_result(65_537, None).unwrap_err(),
            ];
            assert!(matches!(
                first_read_failures[0],
                LinuxAclObservationV1::Failed(LinuxAclReadErrorClassV1::Unreadable)
            ));
            assert!(matches!(
                first_read_failures[1],
                LinuxAclObservationV1::Failed(LinuxAclReadErrorClassV1::Oversized)
            ));

            for (label, read, error, expected) in [
                (
                    "second-read-enodata",
                    -1,
                    Some(libc::ENODATA),
                    LinuxAclReadErrorClassV1::ChangedDuringRead,
                ),
                (
                    "second-read-erange",
                    -1,
                    Some(libc::ERANGE),
                    LinuxAclReadErrorClassV1::ChangedDuringRead,
                ),
                (
                    "second-read-short",
                    7,
                    None,
                    LinuxAclReadErrorClassV1::ChangedDuringRead,
                ),
            ] {
                let class = linux_acl_data_result(read, 8, error).unwrap_err();
                assert_eq!(class, expected, "{label}");
                let diagnostic = linux_acl_read_failure(PrivateHomeAclKind::Access, class);
                assert_eq!(
                    diagnostic.acl_diagnostic_class(),
                    Some(LinuxAclDiagnosticClassV1::FailedOrUnavailable),
                    "{label}"
                );
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn strict_posix_acl_parser_rejects_every_required_malformed_shape() {
            let valid = linux_named_user_acl(0o1, 0o1);
            let mut malformed_version = valid.clone();
            malformed_version[..4].copy_from_slice(&3_u32.to_le_bytes());
            let mut invalid_length = valid.clone();
            invalid_length.push(0);
            let malformed = [
                ("version", malformed_version),
                ("length", invalid_length),
                (
                    "order",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (ACL_USER, 0o1, 2),
                        (ACL_USER, 0o1, 1),
                        (0x0004, 0, u32::MAX),
                        (ACL_MASK, 0o1, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
                (
                    "duplicate",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (ACL_USER, 0o1, 1),
                        (ACL_USER, 0o1, 1),
                        (0x0004, 0, u32::MAX),
                        (ACL_MASK, 0o1, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
                (
                    "missing-base",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (ACL_USER, 0o1, 1),
                        (ACL_MASK, 0o1, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
                (
                    "missing-mask",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (ACL_USER, 0o1, 1),
                        (0x0004, 0, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
                (
                    "unsupported-tag",
                    linux_acl(&[
                        (0x0001, 0o7, u32::MAX),
                        (0x0040, 0, u32::MAX),
                        (0x0004, 0, u32::MAX),
                        (0x0020, 0, u32::MAX),
                    ]),
                ),
            ];
            for (label, bytes) in malformed {
                assert!(parse_linux_posix_acl(&bytes).is_err(), "{label}");
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn final_root_creation_is_exact_0700_under_required_umasks() {
            const CHILD_CASE: &str = "SUBSTRATE_A1_R1_UMASK_CASE";
            if let Some(value) = std::env::var_os(CHILD_CASE) {
                let value = value.to_string_lossy();
                let mask = u32::from_str_radix(&value, 8).unwrap() as libc::mode_t;
                // SAFETY: this branch runs as the only selected test in a dedicated subprocess.
                let previous = unsafe { libc::umask(mask) };
                let temp = tempfile::Builder::new()
                    .prefix("substrate-a1-umask-")
                    .tempdir_in(safe_test_parent())
                    .unwrap();
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
                let target = temp.path().join("home");
                let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
                let metadata = fs::symlink_metadata(&target).unwrap();
                assert_eq!(metadata.uid(), effective_uid());
                assert_eq!(metadata.mode() & 0o7777, 0o700);
                root.revalidate().unwrap();
                // SAFETY: restore this dedicated subprocess before returning to the harness.
                unsafe { libc::umask(previous) };
                return;
            }

            const TEST_NAME: &str = "execution::agent_runtime::host_session_authority::trusted_fs::platform::tests::final_root_creation_is_exact_0700_under_required_umasks";
            for mask in ["000", "022", "027", "077", "777"] {
                let output = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", TEST_NAME, "--nocapture", "--test-threads=1"])
                    .env(CHILD_CASE, mask)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "umask {mask} failed:\nstdout:\n{}\nstderr:\n{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn ancestor_access_acl_matrix_rejects_only_effective_named_write_or_invalid_state() {
            for (permissions, mask) in [(0o1, 0o1), (0o5, 0o5), (0o7, 0o5)] {
                let acl = linux_named_user_acl(permissions, mask);
                assert!(
                    !parent_acl_grants_named_principal(&acl),
                    "raw permissions {permissions:o} under mask {mask:o} confer no write"
                );
            }

            let multiple_non_writers = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, effective_uid().saturating_add(1)),
                (0x0004, 0, u32::MAX),
                (ACL_GROUP, 0o5, effective_uid().saturating_add(1)),
                (ACL_MASK, 0o5, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            assert!(!parent_acl_grants_named_principal(&multiple_non_writers));

            for (permissions, mask) in [(0o2, 0o2), (0o3, 0o3), (0o6, 0o6), (0o7, 0o7)] {
                let acl = linux_named_user_acl(permissions, mask);
                assert!(
                    parent_acl_grants_named_principal(&acl),
                    "raw permissions {permissions:o} under mask {mask:o} confer write"
                );
            }

            let duplicate_named = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, 1),
                (ACL_USER, 0o1, 1),
                (0x0004, 0, u32::MAX),
                (ACL_MASK, 0o1, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let missing_base = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, 1),
                (ACL_MASK, 0o1, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let missing_mask = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, 1),
                (0x0004, 0, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let duplicate_mask = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, 1),
                (0x0004, 0, u32::MAX),
                (ACL_MASK, 0o1, u32::MAX),
                (ACL_MASK, 0o1, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let out_of_order_named_group = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (ACL_USER, 0o1, 1),
                (ACL_GROUP, 0o1, 2),
                (0x0004, 0, u32::MAX),
                (ACL_MASK, 0o1, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let unsupported_tag = linux_acl(&[
                (0x0001, 0o7, u32::MAX),
                (0x0040, 0, u32::MAX),
                (0x0004, 0, u32::MAX),
                (0x0020, 0, u32::MAX),
            ]);
            let mut malformed_version = linux_named_user_acl(0o1, 0o1);
            malformed_version[..4].copy_from_slice(&3_u32.to_le_bytes());
            let mut invalid_length = linux_named_user_acl(0o1, 0o1);
            invalid_length.push(0);

            for malformed in [
                duplicate_named,
                missing_base,
                missing_mask,
                duplicate_mask,
                out_of_order_named_group,
                unsupported_tag,
                malformed_version,
                invalid_length,
            ] {
                assert!(parent_acl_grants_named_principal(&malformed));
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn every_present_ancestor_default_acl_is_rejected_before_candidate_creation() {
            for (label, permissions, mask) in [
                ("granting", 0o7, 0o7),
                ("zero-effective", 0, 0),
                ("masked", 0o7, 0o1),
            ] {
                let temp = tempfile::Builder::new()
                    .prefix(&format!("substrate-a1-default-acl-{label}-"))
                    .tempdir_in(safe_test_parent())
                    .unwrap();
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
                let directory = File::open(temp.path()).unwrap();
                let acl = linux_named_user_acl(permissions, mask);
                set_linux_acl(&directory, c"system.posix_acl_default", &acl);
                let target = temp.path().join("home");

                let error = ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
                assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl, "{label}");
                assert!(!target.exists(), "{label} default ACL created a candidate");
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn malformed_and_unavailable_ancestor_acl_state_fails_closed_before_creation() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-invalid-acl-state-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();

            let mut malformed_default = linux_named_user_acl(0, 0);
            malformed_default[..4].copy_from_slice(&3_u32.to_le_bytes());
            let malformed_access = malformed_default.clone();
            for (label, override_value, reason, kind, authority) in [
                (
                    "malformed-access",
                    TestLinuxAclRead::Present(PrivateHomeAclKind::Access, malformed_access),
                    PrivateHomeReason::ValidationUnavailable,
                    PrivateHomeAclKind::Access,
                    PrivateHomeAclAuthority::Malformed,
                ),
                (
                    "malformed-default",
                    TestLinuxAclRead::Present(PrivateHomeAclKind::Default, malformed_default),
                    PrivateHomeReason::ValidationUnavailable,
                    PrivateHomeAclKind::Default,
                    PrivateHomeAclAuthority::Malformed,
                ),
                (
                    "unavailable-default",
                    TestLinuxAclRead::Unavailable(PrivateHomeAclKind::Default),
                    PrivateHomeReason::ValidationUnavailable,
                    PrivateHomeAclKind::Default,
                    PrivateHomeAclAuthority::Unavailable,
                ),
                (
                    "unavailable-access",
                    TestLinuxAclRead::Unavailable(PrivateHomeAclKind::Access),
                    PrivateHomeReason::ValidationUnavailable,
                    PrivateHomeAclKind::Access,
                    PrivateHomeAclAuthority::Unavailable,
                ),
            ] {
                let target = temp.path().join(label);
                let error = with_test_linux_acl_read(override_value, || {
                    ensure_private_substrate_home(&target, effective_uid()).unwrap_err()
                });
                assert_eq!(error.reason(), reason, "{label}");
                assert_eq!(error.acl_kind(), Some(kind), "{label}");
                assert_eq!(error.acl_authority(), Some(authority), "{label}");
                assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::Ancestor));
                assert!(!error.candidate_created(), "{label}");
                assert!(!target.exists(), "{label} created a candidate");
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn ancestor_acl_failure_records_exact_non_sensitive_provenance() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-acl-provenance-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();
            set_linux_acl(
                &directory,
                c"system.posix_acl_access",
                &linux_named_user_acl(0o2, 0o2),
            );
            let target = temp.path().join("home");

            let error = ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
            assert_eq!(error.requested_home(), Some(target.as_path()));
            assert_eq!(error.offending_path(), Some(temp.path()));
            assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::Ancestor));
            assert_eq!(error.acl_kind(), Some(PrivateHomeAclKind::Access));
            assert_eq!(
                error.acl_authority(),
                Some(PrivateHomeAclAuthority::EffectiveWrite)
            );
            assert!(!error.candidate_created());
            assert!(!target.exists());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn rejected_current_attempt_candidate_rolls_back_before_publication() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-created-acl-provenance-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let error = ensure_private_substrate_home_with(
                &target,
                effective_uid(),
                || {
                    let candidate = File::open(&target).unwrap();
                    set_linux_acl(
                        &candidate,
                        c"system.posix_acl_default",
                        &linux_named_user_acl(0, 0),
                    );
                },
                || {},
                || {},
                || {},
                || {},
                || {},
            )
            .unwrap_err();

            assert_eq!(error.requested_home(), Some(target.as_path()));
            assert_eq!(error.offending_path(), Some(target.as_path()));
            assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::FinalRoot));
            assert_eq!(error.acl_kind(), Some(PrivateHomeAclKind::Default));
            assert_eq!(
                error.acl_authority(),
                Some(PrivateHomeAclAuthority::DefaultAclPresent)
            );
            assert!(error.candidate_created());
            assert_eq!(
                error.candidate_rollback(),
                PrivateHomeCandidateRollback::RolledBack
            );
            assert!(
                !target.exists(),
                "rolled-back candidate must not remain published"
            );
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn nonempty_rejected_current_attempt_candidate_is_preserved_in_place() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-created-nonempty-preserved-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let marker = target.join("marker");

            let error = ensure_private_substrate_home_with(
                &target,
                effective_uid(),
                || {},
                || {},
                || {
                    fs::write(&marker, b"retain-me").unwrap();
                    let candidate = File::open(&target).unwrap();
                    set_linux_acl(
                        &candidate,
                        c"system.posix_acl_default",
                        &linux_named_user_acl(0, 0),
                    );
                },
                || {},
                || {},
                || {},
            )
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl);
            assert_eq!(
                error.candidate_provenance(),
                PrivateHomeCandidateProvenance::Created
            );
            assert_eq!(
                error.candidate_rollback(),
                PrivateHomeCandidateRollback::PreservedNonEmpty
            );
            assert!(target.is_dir());
            assert_eq!(fs::read(marker).unwrap(), b"retain-me");
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn cleanup_requested_path_replacement_preserves_the_rejected_candidate() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-created-name-mismatch-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let retained = temp.path().join("retained");

            let error = ensure_private_substrate_home_with(
                &target,
                effective_uid(),
                || {},
                || {},
                || {
                    let candidate = File::open(&target).unwrap();
                    set_linux_acl(
                        &candidate,
                        c"system.posix_acl_default",
                        &linux_named_user_acl(0, 0),
                    );
                },
                || {
                    fs::rename(&target, &retained).unwrap();
                    fs::create_dir(&target).unwrap();
                    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
                },
                || {},
                || {},
            )
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl);
            assert_eq!(
                error.candidate_rollback(),
                PrivateHomeCandidateRollback::PreservedRequestedPathMismatch
            );
            assert!(retained.is_dir());
            assert!(target.is_dir());
            assert_ne!(
                fs::symlink_metadata(&retained).unwrap().ino(),
                fs::symlink_metadata(&target).unwrap().ino()
            );
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn cleanup_missing_requested_name_is_classified_as_ambiguous_lookup() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-created-ambiguous-lookup-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let retained = temp.path().join("retained");

            let error = ensure_private_substrate_home_with(
                &target,
                effective_uid(),
                || {},
                || {},
                || {
                    let candidate = File::open(&target).unwrap();
                    set_linux_acl(
                        &candidate,
                        c"system.posix_acl_default",
                        &linux_named_user_acl(0, 0),
                    );
                },
                || {
                    fs::rename(&target, &retained).unwrap();
                },
                || {},
                || {},
            )
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl);
            assert_eq!(
                error.candidate_rollback(),
                PrivateHomeCandidateRollback::PreservedAmbiguousLookup
            );
            assert!(!target.exists());
            assert!(retained.is_dir());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn cleanup_reoccupied_requested_path_is_classified_as_already_exists() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-created-restore-exists-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let marker = target.join("marker");

            let error = with_test_private_home_before_restore(
                TestPrivateHomeBeforeRestore::OccupyRequestedPath(target.clone()),
                || {
                    ensure_private_substrate_home_with(
                        &target,
                        effective_uid(),
                        || {},
                        || {},
                        || {
                            fs::write(&marker, b"retain-me").unwrap();
                            let candidate = File::open(&target).unwrap();
                            set_linux_acl(
                                &candidate,
                                c"system.posix_acl_default",
                                &linux_named_user_acl(0, 0),
                            );
                        },
                        || {},
                        || {},
                        || {},
                    )
                    .unwrap_err()
                },
            );

            assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl);
            assert_eq!(
                error.candidate_rollback(),
                PrivateHomeCandidateRollback::PreservedAlreadyExists
            );
            assert!(target.is_dir());
            assert!(!target.join("marker").exists());
            assert!(fs::read_dir(&target).unwrap().next().is_none());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn existing_final_root_matrix_preserves_acl_mode_and_identity_on_rejection() {
            for (label, xattr_name, expected_kind, expected_authority) in [
                (
                    "access",
                    c"system.posix_acl_access",
                    PrivateHomeAclKind::Access,
                    PrivateHomeAclAuthority::ExtendedAccessAcl,
                ),
                (
                    "default",
                    c"system.posix_acl_default",
                    PrivateHomeAclKind::Default,
                    PrivateHomeAclAuthority::DefaultAclPresent,
                ),
            ] {
                let temp = tempfile::Builder::new()
                    .prefix(&format!("substrate-a1-final-{label}-acl-"))
                    .tempdir_in(safe_test_parent())
                    .unwrap();
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
                let target = temp.path().join("home");
                fs::create_dir(&target).unwrap();
                fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
                let directory = File::open(&target).unwrap();
                let acl = linux_named_user_acl(0o7, 0);
                set_linux_acl(&directory, xattr_name, &acl);
                let before = fs::symlink_metadata(&target).unwrap();

                let error = ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
                let after = fs::symlink_metadata(&target).unwrap();
                assert_eq!(error.requested_home(), Some(target.as_path()));
                assert_eq!(error.offending_path(), Some(target.as_path()));
                assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::FinalRoot));
                assert_eq!(error.acl_kind(), Some(expected_kind));
                assert_eq!(error.acl_authority(), Some(expected_authority));
                assert!(!error.candidate_created());
                assert_eq!(
                    error.candidate_provenance(),
                    PrivateHomeCandidateProvenance::PreExisting
                );
                assert_eq!(before.ino(), after.ino());
                assert_eq!(before.mode(), after.mode());
                assert_eq!(before.uid(), after.uid());
                let LinuxAclObservationV1::Present(after_acl) =
                    read_linux_acl_xattr(directory.as_raw_fd(), xattr_name)
                else {
                    panic!("{label} ACL disappeared after rejection");
                };
                assert_eq!(after_acl, acl);
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn valid_created_and_existing_final_root_is_exact_owner_0700_and_acl_free() {
            // The legacy test name is retained to preserve historical test identity. Its
            // assertion is deliberately limited to NoData and does not claim physical absence.
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-valid-final-root-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");

            let created = ensure_private_substrate_home(&target, effective_uid()).unwrap();
            let first = fs::symlink_metadata(&target).unwrap();
            assert_eq!(first.uid(), effective_uid());
            assert_eq!(first.mode() & 0o7777, 0o700);
            let directory = File::open(&target).unwrap();
            assert!(matches!(
                read_linux_acl_xattr(directory.as_raw_fd(), c"system.posix_acl_access"),
                LinuxAclObservationV1::NoData
            ));
            assert!(matches!(
                read_linux_acl_xattr(directory.as_raw_fd(), c"system.posix_acl_default"),
                LinuxAclObservationV1::NoData
            ));
            created.revalidate().unwrap();

            let existing = ensure_private_substrate_home(&target, effective_uid()).unwrap();
            let second = fs::symlink_metadata(&target).unwrap();
            assert_eq!(first.ino(), second.ino());
            existing.revalidate().unwrap();
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn final_root_acl_validation_rejects_mode_drift_after_caller_snapshot() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-final-acl-mode-drift-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();
            let expected = fstat(directory.as_raw_fd()).unwrap();
            validate_private_home_stat(&expected, effective_uid()).unwrap();

            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o750)).unwrap();
            let error = validate_linux_final_private_home_acl(
                directory.as_raw_fd(),
                &expected,
                effective_uid(),
            )
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
        }

        #[test]
        fn final_root_type_mode_and_special_bit_rejections_are_non_mutating() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-final-state-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();

            for mode in [0o755, 0o750, 0o1700, 0o2700, 0o4700] {
                let target = temp.path().join(format!("mode-{mode:o}"));
                fs::create_dir(&target).unwrap();
                fs::set_permissions(&target, fs::Permissions::from_mode(mode)).unwrap();
                let before = fs::symlink_metadata(&target).unwrap();
                let error = ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
                let after = fs::symlink_metadata(&target).unwrap();
                assert_eq!(error.reason(), PrivateHomeReason::WrongMode);
                assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::FinalRoot));
                assert!(!error.candidate_created());
                assert_eq!(before.ino(), after.ino());
                assert_eq!(before.mode(), after.mode());
            }

            let file = temp.path().join("file");
            fs::write(&file, b"unchanged").unwrap();
            let file_before = fs::read(&file).unwrap();
            let error = ensure_private_substrate_home(&file, effective_uid()).unwrap_err();
            assert_eq!(error.reason(), PrivateHomeReason::WrongType);
            assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::FinalRoot));
            assert_eq!(fs::read(&file).unwrap(), file_before);

            let destination = temp.path().join("destination");
            fs::create_dir(&destination).unwrap();
            fs::set_permissions(&destination, fs::Permissions::from_mode(0o700)).unwrap();
            let link = temp.path().join("link");
            symlink(&destination, &link).unwrap();
            let error = ensure_private_substrate_home(&link, effective_uid()).unwrap_err();
            assert_eq!(error.reason(), PrivateHomeReason::Symlink);
            assert_eq!(error.object_role(), Some(PrivateHomeObjectRole::FinalRoot));
            assert!(fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink());
        }

        #[test]
        fn trusted_root_rejects_relative_dot_file_and_unsafe_mode_inputs() {
            assert!(TrustedAuthorityRoot::open(Path::new("relative")).is_err());
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-trusted-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            assert!(TrustedAuthorityRoot::open(&temp.path().join(".")).is_err());
            let file = temp.path().join("file");
            fs::write(&file, b"x").unwrap();
            assert!(TrustedAuthorityRoot::open(&file).is_err());
            for mode in [0o755, 0o750, 0o1700, 0o777] {
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(mode)).unwrap();
                assert!(
                    TrustedAuthorityRoot::open(temp.path()).is_err(),
                    "mode {mode:o} must not satisfy the exact private-root contract"
                );
            }
        }

        #[test]
        fn trusted_root_rejects_an_owner_other_than_the_intended_user() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-trusted-owner-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let foreign_uid = effective_uid().saturating_add(1);
            let error = TrustedAuthorityRoot::open_for_owner(temp.path(), foreign_uid).unwrap_err();
            assert!(error.to_string().contains("wrong-owner"));
        }

        #[test]
        fn first_open_accepts_valid_prebind_same_uid_substitution_as_candidate_identity() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-create-replacement-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let retained = temp.path().join("retained");
            let outcome = ensure_private_substrate_home_with(
                &target,
                effective_uid(),
                || {
                    fs::rename(&target, &retained).unwrap();
                    fs::create_dir(&target).unwrap();
                    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
                },
                || {},
                || {},
                || {},
                || {},
                || {},
            );
            let root = outcome.expect("the first opened valid candidate defines accepted identity");
            let retained_inode = fs::symlink_metadata(&retained).unwrap().ino();
            let accepted_inode = fs::symlink_metadata(&target).unwrap().ino();
            assert_ne!(retained_inode, accepted_inode);
            match root.identity().physical_identity {
                DirectoryPhysicalIdentityV1::Linux { inode, .. } => {
                    assert_eq!(inode, accepted_inode)
                }
                DirectoryPhysicalIdentityV1::MacOs { file_id, .. } => {
                    assert_eq!(file_id, accepted_inode)
                }
            }
            root.revalidate().unwrap();
        }

        #[test]
        fn parent_name_replacement_after_first_open_fails_closed() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-parent-replacement-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let parent = temp.path().join("parent");
            fs::create_dir(&parent).unwrap();
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
            let target = parent.join("home");
            let retained_parent = temp.path().join("retained-parent");
            let error = ensure_private_substrate_home_with(
                &target,
                effective_uid(),
                || {},
                || {
                    fs::rename(&parent, &retained_parent).unwrap();
                    fs::create_dir(&parent).unwrap();
                    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
                    fs::create_dir(parent.join("home")).unwrap();
                    fs::set_permissions(parent.join("home"), fs::Permissions::from_mode(0o700))
                        .unwrap();
                },
                || {},
                || {},
                || {},
                || {},
            )
            .unwrap_err();

            assert_eq!(error.reason(), PrivateHomeReason::Replaced);
            assert_eq!(
                error.candidate_rollback(),
                PrivateHomeCandidateRollback::RolledBack
            );
            assert!(!retained_parent.join("home").exists());
            assert!(parent.join("home").is_dir());
            assert!(!parent.join("home/deps").exists());
        }

        #[test]
        fn accepted_root_rejects_name_replacement_at_later_boundary() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-post-open-replacement-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = temp.path().join("home");
            let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
            let retained = temp.path().join("retained");
            fs::rename(&target, &retained).unwrap();
            fs::create_dir(&target).unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();

            let private_error = root.revalidate_private_home().unwrap_err();
            assert_eq!(private_error.reason(), PrivateHomeReason::Replaced);
            assert_eq!(
                private_error.candidate_provenance(),
                PrivateHomeCandidateProvenance::Created
            );
            assert_eq!(
                private_error.candidate_rollback(),
                PrivateHomeCandidateRollback::DisarmedAfterAcceptance
            );
            assert!(root.revalidate().is_err());
            assert!(retained.is_dir());
            assert!(target.is_dir());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn crash_boundaries_preserve_fail_closed_residue_until_cleanup_or_acceptance() {
            use std::os::unix::process::ExitStatusExt;

            const CHILD_TEST: &str = "execution::agent_runtime::host_session_authority::trusted_fs::platform::tests::crash_boundaries_preserve_fail_closed_residue_until_cleanup_or_acceptance";
            const ROOT_ENV: &str = "SUBSTRATE_A1_HOME_CRASH_ROOT";
            const PHASE_ENV: &str = "SUBSTRATE_A1_HOME_CRASH_PHASE";

            if let (Some(root_path), Some(phase)) =
                (std::env::var_os(ROOT_ENV), std::env::var_os(PHASE_ENV))
            {
                let target = PathBuf::from(root_path).join("home");
                match phase.to_string_lossy().as_ref() {
                    "after-create" => {
                        let _ = ensure_private_substrate_home_with_after_create_for_test(
                            &target,
                            effective_uid(),
                            || {
                                let candidate = File::open(&target).unwrap();
                                set_linux_acl(
                                    &candidate,
                                    c"system.posix_acl_default",
                                    &linux_named_user_acl(0, 0),
                                );
                                // SAFETY: test-only child intentionally simulates abrupt death.
                                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                            },
                        );
                    }
                    "after-first-open" => {
                        let _ = ensure_private_substrate_home_with_after_first_open_for_test(
                            &target,
                            effective_uid(),
                            || {
                                let candidate = File::open(&target).unwrap();
                                set_linux_acl(
                                    &candidate,
                                    c"system.posix_acl_default",
                                    &linux_named_user_acl(0, 0),
                                );
                                // SAFETY: test-only child intentionally simulates abrupt death.
                                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                            },
                        );
                    }
                    "before-validation" => {
                        let _ = ensure_private_substrate_home_with_before_from_opened_for_test(
                            &target,
                            effective_uid(),
                            || {
                                let candidate = File::open(&target).unwrap();
                                set_linux_acl(
                                    &candidate,
                                    c"system.posix_acl_default",
                                    &linux_named_user_acl(0, 0),
                                );
                                // SAFETY: test-only child intentionally simulates abrupt death.
                                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                            },
                        );
                    }
                    "before-cleanup" => {
                        let _ = ensure_private_substrate_home_with(
                            &target,
                            effective_uid(),
                            || {
                                let candidate = File::open(&target).unwrap();
                                set_linux_acl(
                                    &candidate,
                                    c"system.posix_acl_default",
                                    &linux_named_user_acl(0, 0),
                                );
                            },
                            || {},
                            || {},
                            || {
                                // SAFETY: test-only child intentionally simulates abrupt death.
                                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                            },
                            || {},
                            || {},
                        );
                    }
                    "after-cleanup" => {
                        let _ = ensure_private_substrate_home_with(
                            &target,
                            effective_uid(),
                            || {
                                let candidate = File::open(&target).unwrap();
                                set_linux_acl(
                                    &candidate,
                                    c"system.posix_acl_default",
                                    &linux_named_user_acl(0, 0),
                                );
                            },
                            || {},
                            || {},
                            || {},
                            || {
                                // SAFETY: test-only child intentionally simulates abrupt death.
                                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                            },
                            || {},
                        );
                    }
                    "after-acceptance" => {
                        let _ = ensure_private_substrate_home_with_after_acceptance_for_test(
                            &target,
                            effective_uid(),
                            || {
                                // SAFETY: test-only child intentionally simulates abrupt death.
                                unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
                            },
                        );
                    }
                    phase => panic!("unexpected crash phase {phase}"),
                }
                panic!("crash phase did not terminate the child");
            }

            for phase in [
                "after-create",
                "after-first-open",
                "before-validation",
                "before-cleanup",
                "after-cleanup",
                "after-acceptance",
            ] {
                let temp = tempfile::Builder::new()
                    .prefix(&format!("substrate-a1-home-crash-{phase}-"))
                    .tempdir_in(safe_test_parent())
                    .unwrap();
                fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
                let status = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", CHILD_TEST, "--nocapture", "--test-threads=1"])
                    .env(ROOT_ENV, temp.path())
                    .env(PHASE_ENV, phase)
                    .status()
                    .unwrap();
                assert_eq!(status.signal(), Some(libc::SIGKILL), "{phase}");

                let target = temp.path().join("home");
                match phase {
                    "after-cleanup" => {
                        assert!(!target.exists(), "{phase}");
                        let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
                        root.revalidate().unwrap();
                    }
                    "after-acceptance" => {
                        assert!(target.is_dir(), "{phase}");
                        let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
                        root.revalidate().unwrap();
                    }
                    _ => {
                        assert!(target.is_dir(), "{phase}");
                        let error =
                            ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
                        assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl, "{phase}");
                        assert_eq!(
                            error.candidate_provenance(),
                            PrivateHomeCandidateProvenance::PreExisting,
                            "{phase}"
                        );
                    }
                }
            }
        }

        #[test]
        fn private_home_rejects_parent_writable_by_another_principal() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-unsafe-parent-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o770)).unwrap();
            let target = temp.path().join("home");

            let error = ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
            assert_eq!(error.reason(), PrivateHomeReason::WrongMode);
            assert!(!target.exists());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn private_home_accepts_non_grant_parent_acl() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-parent-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();
            let mut acl = 2_u32.to_le_bytes().to_vec();
            for (tag, permissions, id) in [
                (0x0001_u16, 7_u16, u32::MAX),
                (ACL_USER, 0_u16, effective_uid().saturating_add(1)),
                (0x0004_u16, 0_u16, u32::MAX),
                (0x0010_u16, 0_u16, u32::MAX),
                (0x0020_u16, 0_u16, u32::MAX),
            ] {
                acl.extend_from_slice(&tag.to_le_bytes());
                acl.extend_from_slice(&permissions.to_le_bytes());
                acl.extend_from_slice(&id.to_le_bytes());
            }
            // SAFETY: directory is live and acl points to an initialized buffer.
            assert_eq!(
                unsafe {
                    libc::fsetxattr(
                        directory.as_raw_fd(),
                        c"system.posix_acl_access".as_ptr(),
                        acl.as_ptr().cast(),
                        acl.len(),
                        0,
                    )
                },
                0,
                "{}",
                io::Error::last_os_error()
            );
            assert!(!parent_acl_grants_named_principal(&acl));
            validate_private_home_parent_acl(directory.as_raw_fd()).unwrap();
            let target = temp.path().join("home");

            let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
            root.revalidate().unwrap();
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn private_home_rejects_foreign_parent_acl_grant() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-parent-acl-grant-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();
            let mut acl = 2_u32.to_le_bytes().to_vec();
            for (tag, permissions, id) in [
                (0x0001_u16, 7_u16, u32::MAX),
                (ACL_USER, 2_u16, effective_uid().saturating_add(1)),
                (0x0004_u16, 0_u16, u32::MAX),
                (0x0010_u16, 2_u16, u32::MAX),
                (0x0020_u16, 0_u16, u32::MAX),
            ] {
                acl.extend_from_slice(&tag.to_le_bytes());
                acl.extend_from_slice(&permissions.to_le_bytes());
                acl.extend_from_slice(&id.to_le_bytes());
            }
            // SAFETY: directory is live and acl points to an initialized buffer.
            assert_eq!(
                unsafe {
                    libc::fsetxattr(
                        directory.as_raw_fd(),
                        c"system.posix_acl_access".as_ptr(),
                        acl.as_ptr().cast(),
                        acl.len(),
                        0,
                    )
                },
                0,
                "{}",
                io::Error::last_os_error()
            );
            let target = temp.path().join("home");

            let error = ensure_private_substrate_home(&target, effective_uid()).unwrap_err();
            assert_eq!(error.reason(), PrivateHomeReason::ForeignAcl);
            assert!(!target.exists());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn private_home_accepts_execute_only_named_parent_acl() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-parent-acl-search-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();
            let acl = linux_named_user_acl(0o1, 0o1);
            // SAFETY: directory is live and acl points to an initialized buffer.
            assert_eq!(
                unsafe {
                    libc::fsetxattr(
                        directory.as_raw_fd(),
                        c"system.posix_acl_access".as_ptr(),
                        acl.as_ptr().cast(),
                        acl.len(),
                        0,
                    )
                },
                0,
                "{}",
                io::Error::last_os_error()
            );
            let target = temp.path().join("home");

            let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
            root.revalidate().unwrap();
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn private_home_accepts_deny_only_parent_acl() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-parent-deny-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let status = std::process::Command::new("/bin/chmod")
                .args(["+a", "everyone deny delete"])
                .arg(temp.path())
                .status()
                .unwrap();
            assert!(status.success());
            let target = temp.path().join("home");

            let result = ensure_private_substrate_home(&target, effective_uid());
            let cleanup = std::process::Command::new("/bin/chmod")
                .arg("-N")
                .arg(temp.path())
                .status()
                .unwrap();
            assert!(cleanup.success());
            result.unwrap().revalidate().unwrap();
        }

        #[test]
        fn signaled_creation_child_preserves_created_candidate_provenance() {
            // The legacy test name is retained to preserve historical test identity. An
            // abnormal wait can prove neither creation nor non-creation by this attempt.
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-signaled-create-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let parent = File::open(temp.path()).unwrap();
            let name = component("candidate").unwrap();
            let target = temp.path().join("candidate");

            let error = mkdirat_exact_mode_with_signaled_child_for_test(parent.as_raw_fd(), &name)
                .unwrap_err()
                .at_path(&target, PrivateHomeObjectRole::FinalRoot)
                .for_attempt(&target, false);

            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
            assert_eq!(
                error.candidate_provenance(),
                PrivateHomeCandidateProvenance::Unknown
            );
            assert!(!error.candidate_created());
            assert!(target.is_dir());
        }

        #[test]
        fn failed_child_creation_with_absent_target_is_not_created_provenance() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-failed-create-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let parent = File::open(temp.path()).unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o500)).unwrap();
            let name = component("candidate").unwrap();
            let target = temp.path().join("candidate");

            let error = mkdirat_exact_mode(parent.as_raw_fd(), &name)
                .unwrap_err()
                .at_path(&target, PrivateHomeObjectRole::FinalRoot)
                .for_attempt(&target, false);

            assert_eq!(error.reason(), PrivateHomeReason::ValidationUnavailable);
            assert_eq!(
                error.candidate_provenance(),
                PrivateHomeCandidateProvenance::NotCreated
            );
            assert!(!error.candidate_created());
            assert!(!target.exists());
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
        }

        #[test]
        fn legitimate_concurrent_private_home_creators_converge() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-concurrent-home-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let target = Arc::new(temp.path().join("home"));
            let barrier = Arc::new(Barrier::new(8));
            let mut creators = Vec::new();
            for _ in 0..8 {
                let target = Arc::clone(&target);
                let barrier = Arc::clone(&barrier);
                creators.push(std::thread::spawn(move || {
                    barrier.wait();
                    let root = ensure_private_substrate_home(&target, effective_uid()).unwrap();
                    root.identity().physical_identity.clone()
                }));
            }
            let identities = creators
                .into_iter()
                .map(|creator| creator.join().unwrap())
                .collect::<Vec<_>>();

            assert!(identities.windows(2).all(|pair| pair[0] == pair[1]));
            let metadata = fs::symlink_metadata(target.as_path()).unwrap();
            assert_eq!(metadata.mode() & 0o7777, DIRECTORY_MODE);
            assert_eq!(metadata.uid(), effective_uid());
        }

        #[test]
        fn failed_open_metadata_classifies_owner_and_mode_exactly() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-reason-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            let file = File::open(temp.path()).unwrap();
            let mut stat = fstat(file.as_raw_fd()).unwrap();
            stat.st_uid = effective_uid().saturating_add(1);
            assert_eq!(
                private_home_reason_from_stat(&stat, effective_uid()),
                PrivateHomeReason::WrongOwner
            );
            stat.st_uid = effective_uid();
            stat.st_mode &= libc::S_IFMT;
            assert_eq!(
                private_home_reason_from_stat(&stat, effective_uid()),
                PrivateHomeReason::WrongMode
            );
        }

        #[test]
        fn scaffold_writes_remain_bound_to_the_accepted_root_handle() {
            let (temp, root) = root();
            let original = temp.path().to_path_buf();
            let moved = original.with_extension("scaffold-moved");
            let _ = fs::remove_dir_all(&moved);
            fs::rename(&original, &moved).unwrap();
            fs::create_dir(&original).unwrap();
            fs::set_permissions(&original, fs::Permissions::from_mode(0o700)).unwrap();

            let deps = root.ensure_scaffold_directory("deps").unwrap();
            deps.ensure_file_if_missing("README.md", b"bound\n")
                .unwrap();
            assert_eq!(fs::read(moved.join("deps/README.md")).unwrap(), b"bound\n");
            assert!(!original.join("deps").exists());
            assert!(root.revalidate().is_err());

            fs::remove_dir(&original).unwrap();
            fs::rename(&moved, &original).unwrap();
            root.revalidate().unwrap();
        }

        #[test]
        fn descendant_access_is_nofollow_and_single_component_only() {
            let (temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            symlink(temp.path(), temp.path().join("authority-v1/link")).unwrap();
            assert_eq!(
                authority.entry_kind("link").unwrap(),
                Some(EntryKind::Symlink)
            );
            assert!(authority.open_directory("link").is_err());
            assert!(authority.open_file("link").is_err());
            assert!(authority.open_directory("../authority-v1").is_err());
            assert!(authority.create_file("nested/file").is_err());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn test_e3_storage_reopen_preserves_identity_and_independent_lifetime() {
            let (temp, original) = root();
            fs::write(temp.path().join("sentinel"), b"unchanged authority bytes").unwrap();
            let reopened = original
                .reopen_for_dispatch_policy_commitment_storage()
                .unwrap();
            assert_eq!(original.identity(), reopened.identity());
            assert_ne!(
                original.directory.file.as_raw_fd(),
                reopened.directory.file.as_raw_fd()
            );
            drop(original);
            reopened.revalidate().unwrap();
            assert_eq!(
                fs::read(temp.path().join("sentinel")).unwrap(),
                b"unchanged authority bytes"
            );
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn test_e3_storage_reopen_rejects_substitution_during_open_without_repair() {
            for fault in [
                "path",
                "symlink",
                "ancestor",
                "held-descriptor",
                "reopened-descriptor",
                "mode",
            ] {
                let parent = tempfile::tempdir_in(safe_test_parent()).unwrap();
                fs::set_permissions(parent.path(), fs::Permissions::from_mode(0o700)).unwrap();
                let home = parent.path().join("home");
                let moved = parent.path().join("moved");
                let replacement = parent.path().join("replacement");
                for path in [&home, &replacement] {
                    fs::create_dir(path).unwrap();
                    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
                }
                fs::write(home.join("sentinel"), b"original authority bytes").unwrap();
                fs::write(replacement.join("sentinel"), b"replacement bytes").unwrap();
                let original = TrustedAuthorityRoot::open(&home).unwrap();
                let saved = original.directory.file.try_clone().unwrap();
                let original_fd = original.directory.file.as_raw_fd();
                let other = File::open(&replacement).unwrap();
                let before_open = matches!(fault, "path" | "symlink" | "ancestor");
                let home_at_hook = home.clone();
                let moved_at_hook = moved.clone();
                let replacement_at_hook = replacement.clone();
                let parent_at_hook = parent.path().to_path_buf();
                let hook: StorageReopenTestHook = Box::new(move |opened| {
                    match fault {
                        "path" | "symlink" => {
                            fs::rename(&home_at_hook, &moved_at_hook).unwrap();
                            if fault == "path" {
                                fs::rename(&replacement_at_hook, &home_at_hook).unwrap();
                            } else {
                                symlink(&replacement_at_hook, &home_at_hook).unwrap();
                            }
                        }
                        "ancestor" => {
                            fs::set_permissions(&parent_at_hook, fs::Permissions::from_mode(0o777))
                                .unwrap();
                            // Held-root validation alone does not check ancestor traversal.
                            opened.revalidate().unwrap();
                        }
                        "held-descriptor" | "reopened-descriptor" => {
                            let target = if fault == "held-descriptor" {
                                original_fd
                            } else {
                                opened.directory.file.as_raw_fd()
                            };
                            assert_eq!(unsafe { libc::dup2(other.as_raw_fd(), target) }, target);
                        }
                        "mode" => opened
                            .directory
                            .file
                            .set_permissions(fs::Permissions::from_mode(0o755))
                            .unwrap(),
                        _ => unreachable!(),
                    }
                });
                if before_open {
                    STORAGE_REOPEN_BEFORE_OPEN.with(|slot| *slot.borrow_mut() = Some(hook));
                } else {
                    STORAGE_REOPEN_AFTER_OPEN.with(|slot| *slot.borrow_mut() = Some(hook));
                }
                let outcome = original.reopen_for_dispatch_policy_commitment_storage();
                assert!(STORAGE_REOPEN_BEFORE_OPEN.with(|slot| slot.borrow().is_none()));
                assert!(STORAGE_REOPEN_AFTER_OPEN.with(|slot| slot.borrow().is_none()));
                // Record unrepaired state before test-owned restoration.
                match fault {
                    "path" => {
                        assert_eq!(
                            fs::read(home.join("sentinel")).unwrap(),
                            b"replacement bytes"
                        );
                        fs::rename(&home, &replacement).unwrap();
                        fs::rename(&moved, &home).unwrap();
                    }
                    "symlink" => {
                        assert!(fs::symlink_metadata(&home)
                            .unwrap()
                            .file_type()
                            .is_symlink());
                        fs::remove_file(&home).unwrap();
                        fs::rename(&moved, &home).unwrap();
                    }
                    "ancestor" => {
                        assert_eq!(fs::metadata(parent.path()).unwrap().mode() & 0o777, 0o777);
                        fs::set_permissions(parent.path(), fs::Permissions::from_mode(0o700))
                            .unwrap();
                    }
                    "held-descriptor" => {
                        assert_eq!(
                            unsafe { libc::dup2(saved.as_raw_fd(), original_fd) },
                            original_fd
                        );
                    }
                    "mode" => {
                        assert_eq!(fs::metadata(&home).unwrap().mode() & 0o777, 0o755);
                        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
                    }
                    _ => {}
                }
                assert!(outcome.is_err(), "{fault}");
                assert_eq!(
                    fs::read(home.join("sentinel")).unwrap(),
                    b"original authority bytes",
                    "{fault}"
                );
                assert_eq!(
                    fs::read(replacement.join("sentinel")).unwrap(),
                    b"replacement bytes",
                    "{fault}"
                );
            }
        }

        #[test]
        fn opened_handle_survives_path_replacement_without_following_replacement() {
            let (temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            fs::rename(temp.path().join("authority-v1"), temp.path().join("moved")).unwrap();
            fs::create_dir(temp.path().join("authority-v1")).unwrap();
            fs::set_permissions(
                temp.path().join("authority-v1"),
                fs::Permissions::from_mode(0o700),
            )
            .unwrap();
            let mut file = authority.create_file("bound").unwrap();
            file.write_all(b"opened-handle").unwrap();
            file.sync().unwrap();
            assert!(temp.path().join("moved/bound").is_file());
            assert!(!temp.path().join("authority-v1/bound").exists());
        }

        #[test]
        fn exclusive_directory_creation_rejects_name_replacement_before_identity_binding() {
            let (temp, root) = root();
            let original = temp.path().join("child");
            let retained = temp.path().join("child-retained");
            let outcome = root
                .directory()
                .create_directory_entry_exclusive_with("child", || {
                    fs::rename(&original, &retained).unwrap();
                    fs::create_dir(&original).unwrap();
                    fs::set_permissions(&original, fs::Permissions::from_mode(0o700)).unwrap();
                });

            assert!(outcome.is_err());
            assert!(fs::read_dir(original).unwrap().next().is_none());
            assert!(fs::read_dir(retained).unwrap().next().is_none());
        }

        #[test]
        fn no_replace_replace_enumerate_and_unlink_are_directory_relative() {
            let (_temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let temp = authority.create_directory("tmp").unwrap();
            let objects = authority.create_directory("objects").unwrap();
            let mut source = temp.create_file("object.tmp").unwrap();
            source.write_all(b"one").unwrap();
            source.sync().unwrap();
            temp.rename_no_replace("object.tmp", source, &objects, "object.obj")
                .unwrap();

            let mut replacement = temp.create_file("root.tmp").unwrap();
            replacement.write_all(b"two").unwrap();
            replacement.sync().unwrap();
            temp.rename_replace("root.tmp", replacement, &objects, "object.obj")
                .unwrap();
            let bytes = objects.open_file("object.obj").unwrap().read_all().unwrap();
            assert_eq!(bytes, b"two");
            let first_scan = objects.entries().unwrap();
            let second_scan = objects.entries().unwrap();
            assert_eq!(first_scan, second_scan);
            assert_eq!(first_scan[0].name, "object.obj");
            objects.unlink_file("object.obj").unwrap();
            assert!(objects.entries().unwrap().is_empty());
        }

        #[test]
        fn no_replace_refuses_existing_target_without_partial_publication() {
            let (_temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let temp = authority.create_directory("tmp").unwrap();
            let objects = authority.create_directory("objects").unwrap();
            let mut published = temp.create_file("first.tmp").unwrap();
            published.write_all(b"published").unwrap();
            published.sync().unwrap();
            temp.rename_no_replace("first.tmp", published, &objects, "object.obj")
                .unwrap();

            let mut conflicting = temp.create_file("second.tmp").unwrap();
            conflicting.write_all(b"conflicting").unwrap();
            conflicting.sync().unwrap();
            assert!(temp
                .rename_no_replace("second.tmp", conflicting, &objects, "object.obj")
                .is_err());
            assert_eq!(
                objects.open_file("object.obj").unwrap().read_all().unwrap(),
                b"published"
            );
            assert_eq!(
                temp.open_file("second.tmp").unwrap().read_all().unwrap(),
                b"conflicting"
            );
        }

        #[test]
        fn child_file_and_directory_permissions_are_enforced() {
            let (temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let child = authority.create_directory("child").unwrap();
            let mut file = authority.create_file("record").unwrap();
            file.write_all(b"record").unwrap();
            file.sync().unwrap();

            fs::set_permissions(
                temp.path().join("authority-v1/child"),
                fs::Permissions::from_mode(0o755),
            )
            .unwrap();
            assert!(authority.open_directory("child").is_err());
            fs::set_permissions(
                temp.path().join("authority-v1/child"),
                fs::Permissions::from_mode(0o700),
            )
            .unwrap();
            child.sync().unwrap();

            fs::set_permissions(
                temp.path().join("authority-v1/record"),
                fs::Permissions::from_mode(0o640),
            )
            .unwrap();
            assert!(authority.open_file("record").is_err());
        }

        #[test]
        fn child_file_and_directory_special_permission_bits_are_rejected() {
            let (temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            authority.create_directory("child").unwrap();
            authority.create_file("record").unwrap();

            let child_path = temp.path().join("authority-v1/child");
            for mode in [0o4700, 0o2700, 0o1700] {
                fs::set_permissions(&child_path, fs::Permissions::from_mode(mode)).unwrap();
                assert_eq!(
                    fs::metadata(&child_path).unwrap().permissions().mode() & 0o7777,
                    mode
                );
                assert!(authority.open_directory("child").is_err());
                fs::set_permissions(&child_path, fs::Permissions::from_mode(0o700)).unwrap();
            }

            let record_path = temp.path().join("authority-v1/record");
            for mode in [0o4600, 0o2600, 0o1600] {
                fs::set_permissions(&record_path, fs::Permissions::from_mode(mode)).unwrap();
                assert_eq!(
                    fs::metadata(&record_path).unwrap().permissions().mode() & 0o7777,
                    mode
                );
                assert!(authority.open_file("record").is_err());
                fs::set_permissions(&record_path, fs::Permissions::from_mode(0o600)).unwrap();
            }
        }

        #[test]
        fn scanned_entry_replacement_fails_revalidation() {
            let (_temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let mut file = authority.create_file("root.json").unwrap();
            file.write_all(b"one").unwrap();
            file.sync().unwrap();
            let scanned = authority.entries().unwrap().remove(0);
            authority.unlink_file("root.json").unwrap();
            let mut replacement = authority.create_file("root.json").unwrap();
            replacement.write_all(b"two").unwrap();
            replacement.sync().unwrap();
            assert!(authority.revalidate_entry(&scanned).is_err());
        }

        #[test]
        fn publication_rejects_source_name_substitution() {
            let (_temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let temp = authority.create_directory("tmp").unwrap();
            let objects = authority.create_directory("objects").unwrap();
            let mut expected = temp.create_file("object.tmp").unwrap();
            expected.write_all(b"expected").unwrap();
            expected.sync().unwrap();
            temp.unlink_file("object.tmp").unwrap();
            let mut substitute = temp.create_file("object.tmp").unwrap();
            substitute.write_all(b"substitute").unwrap();
            substitute.sync().unwrap();
            assert!(temp
                .rename_no_replace("object.tmp", expected, &objects, "object.obj")
                .is_err());
            assert_eq!(objects.entry_kind("object.obj").unwrap(), None);
        }

        #[test]
        fn root_symlink_is_rejected_without_following() {
            let (target, _direct) = root();
            let parent = safe_test_parent();
            let link = parent.join(format!("substrate-a1-link-{}", std::process::id()));
            let _ = fs::remove_file(&link);
            symlink(target.path(), &link).unwrap();
            assert!(TrustedAuthorityRoot::open(&link).is_err());
            fs::remove_file(link).unwrap();
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn masked_named_acl_entry_is_rejected_even_without_effective_permissions() {
            let mut acl = 2_u32.to_le_bytes().to_vec();
            for (tag, permissions, id) in [
                (0x0001_u16, 7_u16, u32::MAX),
                (ACL_USER, 0_u16, effective_uid().saturating_add(1)),
                (0x0004_u16, 0_u16, u32::MAX),
                (0x0010_u16, 0_u16, u32::MAX),
                (0x0020_u16, 0_u16, u32::MAX),
            ] {
                acl.extend_from_slice(&tag.to_le_bytes());
                acl.extend_from_slice(&permissions.to_le_bytes());
                acl.extend_from_slice(&id.to_le_bytes());
            }
            assert!(acl_grants_named_principal(&acl));
        }

        #[test]
        fn trusted_root_rename_fails_byte_exact_path_revalidation() {
            let (temp, root) = root();
            let original = temp.path().to_path_buf();
            let moved = original.with_extension("moved");
            let _ = fs::remove_dir_all(&moved);
            fs::rename(&original, &moved).unwrap();
            assert!(root.revalidate().is_err());
            fs::rename(&moved, &original).unwrap();
            root.revalidate().unwrap();
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn actual_named_acl_grant_is_rejected() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let directory = File::open(temp.path()).unwrap();
            let mut acl = 2_u32.to_le_bytes().to_vec();
            for (tag, permissions, id) in [
                (0x0001_u16, 7_u16, u32::MAX),
                (ACL_USER, 1_u16, effective_uid().saturating_add(1)),
                (0x0004_u16, 0_u16, u32::MAX),
                (0x0010_u16, 1_u16, u32::MAX),
                (0x0020_u16, 0_u16, u32::MAX),
            ] {
                acl.extend_from_slice(&tag.to_le_bytes());
                acl.extend_from_slice(&permissions.to_le_bytes());
                acl.extend_from_slice(&id.to_le_bytes());
            }
            // SAFETY: directory is live and acl points to an initialized buffer.
            let result = unsafe {
                libc::fsetxattr(
                    directory.as_raw_fd(),
                    c"system.posix_acl_access".as_ptr(),
                    acl.as_ptr().cast(),
                    acl.len(),
                    0,
                )
            };
            assert_eq!(result, 0, "{}", io::Error::last_os_error());
            assert!(TrustedAuthorityRoot::open(temp.path()).is_err());
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn actual_extended_acl_is_rejected() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let status = std::process::Command::new("/bin/chmod")
                .args(["+a", "everyone allow write"])
                .arg(temp.path())
                .status()
                .unwrap();
            assert!(status.success());
            assert!(TrustedAuthorityRoot::open(temp.path()).is_err());
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn protective_extended_acl_deny_is_rejected() {
            let temp = tempfile::Builder::new()
                .prefix("substrate-a1-acl-")
                .tempdir_in(safe_test_parent())
                .unwrap();
            fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let status = std::process::Command::new("/bin/chmod")
                .args(["+a", "everyone deny delete"])
                .arg(temp.path())
                .status()
                .unwrap();
            assert!(status.success());
            assert!(TrustedAuthorityRoot::open(temp.path()).is_err());
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn macos_acl_tag_validation_fails_closed_except_for_deny() {
            assert!(validate_macos_acl_tag(MACOS_ACL_EXTENDED_ALLOW).is_err());
            validate_macos_acl_tag(MACOS_ACL_EXTENDED_DENY).unwrap();
            assert!(validate_macos_acl_tag(libc::c_int::MAX).is_err());
        }

        #[test]
        fn cross_process_flock_excludes_and_crash_releases() {
            const CHILD_TEST: &str = "execution::agent_runtime::host_session_authority::trusted_fs::platform::tests::cross_process_flock_excludes_and_crash_releases";
            if let Some(root_path) = std::env::var_os("SUBSTRATE_A1_LOCK_CHILD_ROOT") {
                let root = TrustedAuthorityRoot::open(Path::new(&root_path)).unwrap();
                let authority = root.directory().open_directory("authority-v1").unwrap();
                let lock_dir = authority.open_directory("lock").unwrap();
                let lock_file = lock_dir.open_file("root.lock").unwrap();
                match std::env::var("SUBSTRATE_A1_LOCK_CHILD_MODE")
                    .unwrap()
                    .as_str()
                {
                    "probe" => assert!(lock_file.try_lock_exclusive().unwrap().is_none()),
                    "lock-exit" => {
                        let _lock = lock_file.lock_exclusive().unwrap();
                        std::process::exit(0);
                    }
                    mode => panic!("unknown child mode {mode}"),
                }
                return;
            }

            let (temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let lock_dir = authority.create_directory("lock").unwrap();
            let lock_file = lock_dir.create_file("root.lock").unwrap();
            lock_file.sync().unwrap();
            let lock = lock_file.lock_exclusive().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", CHILD_TEST, "--nocapture"])
                .env("SUBSTRATE_A1_LOCK_CHILD_ROOT", temp.path())
                .env("SUBSTRATE_A1_LOCK_CHILD_MODE", "probe")
                .status()
                .unwrap();
            assert!(status.success());
            lock.release().unwrap();

            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", CHILD_TEST, "--nocapture"])
                .env("SUBSTRATE_A1_LOCK_CHILD_ROOT", temp.path())
                .env("SUBSTRATE_A1_LOCK_CHILD_MODE", "lock-exit")
                .status()
                .unwrap();
            assert!(status.success());
            assert!(lock_file.try_lock_exclusive().unwrap().is_some());
        }

        #[test]
        fn interrupted_primitive_temp_is_non_authoritative_and_cleanup_is_durable() {
            const CHILD_TEST: &str = "execution::agent_runtime::host_session_authority::trusted_fs::platform::tests::interrupted_primitive_temp_is_non_authoritative_and_cleanup_is_durable";
            const TEMP_NAME: &str =
                "object--ao_11111111111111111111111111111111--22222222222222222222222222222222.tmp";
            if let Some(root_path) = std::env::var_os("SUBSTRATE_A1_TEMP_CHILD_ROOT") {
                let root = TrustedAuthorityRoot::open(Path::new(&root_path)).unwrap();
                let authority = root.directory().open_directory("authority-v1").unwrap();
                let temp = authority.open_directory("tmp").unwrap();
                let mut partial = temp.create_file(TEMP_NAME).unwrap();
                partial.write_all(b"partial").unwrap();
                std::process::exit(73);
            }

            let (root_temp, root) = root();
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let temp = authority.create_directory("tmp").unwrap();
            let objects = authority.create_directory("objects").unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", CHILD_TEST, "--nocapture"])
                .env("SUBSTRATE_A1_TEMP_CHILD_ROOT", root_temp.path())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(73));
            assert_eq!(objects.entry_kind("partial.obj").unwrap(), None);
            assert_eq!(temp.entries().unwrap().len(), 1);
            temp.unlink_file(TEMP_NAME).unwrap();
            temp.sync().unwrap();
            assert!(temp.entries().unwrap().is_empty());
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn acl_parser_rejects_named_principal_grants_and_malformed_state() {
            let mut acl = 2_u32.to_le_bytes().to_vec();
            acl.extend_from_slice(&ACL_USER.to_le_bytes());
            acl.extend_from_slice(&4_u16.to_le_bytes());
            acl.extend_from_slice(&1001_u32.to_le_bytes());
            assert!(acl_grants_named_principal(&acl));
            assert!(acl_grants_named_principal(&[1, 2, 3]));

            let mut harmless = 2_u32.to_le_bytes().to_vec();
            harmless.extend_from_slice(&1_u16.to_le_bytes());
            harmless.extend_from_slice(&7_u16.to_le_bytes());
            harmless.extend_from_slice(&u32::MAX.to_le_bytes());
            assert!(!acl_grants_named_principal(&harmless));
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn e2_rm_trusted_fs_stable_single_link_read_rejects_hard_links() {
            let (temp, root) = root();
            assert!(
                TrustedAuthorityRoot::open_for_owner(temp.path(), effective_uid() + 1).is_err()
            );
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let mut file = authority.create_file("receipt.json").unwrap();
            file.write_all(b"immutable receipt material").unwrap();
            drop(file);

            let entry = authority
                .entries()
                .unwrap()
                .into_iter()
                .find(|entry| entry.name == "receipt.json")
                .unwrap();
            let (bytes, metadata) = authority
                .read_regular_file_entry_stable_single_link(&entry)
                .unwrap();
            assert_eq!(bytes, b"immutable receipt material");
            assert_eq!(metadata.link_count(), 1);

            fs::hard_link(
                temp.path().join("authority-v1/receipt.json"),
                temp.path().join("authority-v1/receipt-alias.json"),
            )
            .unwrap();
            assert!(authority
                .read_regular_file_entry_stable_single_link(&entry)
                .is_err());
            assert_eq!(
                fs::read(temp.path().join("authority-v1/receipt.json")).unwrap(),
                b"immutable receipt material"
            );
            fs::remove_file(temp.path().join("authority-v1/receipt-alias.json")).unwrap();

            fs::rename(
                temp.path().join("authority-v1/receipt.json"),
                temp.path().join("authority-v1/replaced-receipt.json"),
            )
            .unwrap();
            fs::write(
                temp.path().join("authority-v1/receipt.json"),
                b"replacement material",
            )
            .unwrap();
            fs::set_permissions(
                temp.path().join("authority-v1/receipt.json"),
                fs::Permissions::from_mode(FILE_MODE),
            )
            .unwrap();
            assert!(authority
                .read_regular_file_entry_stable_single_link(&entry)
                .is_err());
            assert_eq!(
                fs::read(temp.path().join("authority-v1/receipt.json")).unwrap(),
                b"replacement material"
            );
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn macos_case_aliases_follow_reported_volume_semantics() {
            let (temp, direct) = root();
            let name = temp.path().file_name().unwrap().to_str().unwrap();
            let alias_name = name
                .chars()
                .map(|character| {
                    if character.is_ascii_lowercase() {
                        character.to_ascii_uppercase()
                    } else {
                        character.to_ascii_lowercase()
                    }
                })
                .collect::<String>();
            assert_ne!(name, alias_name);
            let alias_path = temp.path().with_file_name(alias_name);
            let DirectoryPhysicalIdentityV1::MacOs { case_sensitive, .. } =
                &direct.identity().physical_identity
            else {
                panic!("macOS root must carry macOS physical identity");
            };
            if *case_sensitive {
                assert!(TrustedAuthorityRoot::open(&alias_path).is_err());
            } else {
                let through_alias = TrustedAuthorityRoot::open(&alias_path).unwrap();
                assert_eq!(through_alias.identity(), direct.identity());
            }
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn macos_case_folded_publication_collisions_follow_volume_semantics() {
            let (_temp, root) = root();
            let DirectoryPhysicalIdentityV1::MacOs { case_sensitive, .. } =
                &root.identity().physical_identity
            else {
                panic!("macOS root must carry macOS physical identity");
            };
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let mut first = authority.create_file("Object.obj").unwrap();
            first.write_all(b"first").unwrap();
            first.sync().unwrap();
            let second = authority.create_file("object.obj");
            if *case_sensitive {
                let mut second = second.unwrap();
                second.write_all(b"second").unwrap();
                second.sync().unwrap();
                assert_eq!(authority.entries().unwrap().len(), 2);
            } else {
                assert!(second.is_err());
                assert_eq!(authority.entries().unwrap().len(), 1);
                assert_eq!(
                    authority
                        .open_file("object.obj")
                        .unwrap()
                        .read_all()
                        .unwrap(),
                    b"first"
                );
            }
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn macos_case_folded_rename_collisions_follow_volume_semantics() {
            let (_temp, root) = root();
            let DirectoryPhysicalIdentityV1::MacOs { case_sensitive, .. } =
                &root.identity().physical_identity
            else {
                panic!("macOS root must carry macOS physical identity");
            };
            let authority = root.directory().create_directory("authority-v1").unwrap();
            let temp = authority.create_directory("tmp").unwrap();
            let objects = authority.create_directory("objects").unwrap();
            let mut first = temp.create_file("first.tmp").unwrap();
            first.write_all(b"first").unwrap();
            first.sync().unwrap();
            temp.rename_no_replace("first.tmp", first, &objects, "Object.obj")
                .unwrap();

            let mut second = temp.create_file("second.tmp").unwrap();
            second.write_all(b"second").unwrap();
            second.sync().unwrap();
            let publication = temp.rename_no_replace("second.tmp", second, &objects, "object.obj");
            if *case_sensitive {
                publication.unwrap();
                assert_eq!(objects.entries().unwrap().len(), 2);
            } else {
                assert!(publication.is_err());
                assert_eq!(objects.entries().unwrap().len(), 1);
                assert_eq!(
                    objects.open_file("object.obj").unwrap().read_all().unwrap(),
                    b"first"
                );
                assert_eq!(
                    temp.open_file("second.tmp").unwrap().read_all().unwrap(),
                    b"second"
                );
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(unused_imports)]
pub(crate) use platform::*;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[derive(Debug)]
pub(crate) struct TrustedAuthorityRoot;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[derive(Debug)]
pub(crate) struct TrustedWorkspaceRoot;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl TrustedAuthorityRoot {
    pub(crate) fn open(_path: &std::path::Path) -> Result<Self, TrustedFsError> {
        Err(TrustedFsError::new(
            "A1 trusted authority storage is unsupported on this platform",
        ))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl TrustedWorkspaceRoot {
    pub(crate) fn open_exact(_expected: &CanonicalDirectoryV1) -> Result<Self, TrustedFsError> {
        Err(TrustedFsError::new(
            "A1 trusted workspace binding is unsupported on this platform",
        ))
    }

    pub(crate) fn revalidate(&self) -> Result<(), TrustedFsError> {
        Err(TrustedFsError::new(
            "A1 trusted workspace binding is unsupported on this platform",
        ))
    }
}
