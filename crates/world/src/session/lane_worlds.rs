//! Physical custody for native read-only Lane Worlds. Workspace owns mutable membership.
//! No generic cache registration, shared-owner adoption, caller command or environment.
use super::*;
use std::io::Write;
use std::os::{
    fd::{AsRawFd, FromRawFd},
    unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
};

pub const LANE_WORLD_ID_PREFIX_V1: &str = "wld_lane_";
const BIRTH: &str = "lane-birth.v1.json";
const STAGING: &str = ".lane-birth.v1.pending";

/// Backend-issued identity planned before allocation; never a caller execution grant.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldRefV1 {
    pub world_id: String,
    pub generation: u64,
    pub incarnation: String,
}
impl NativeLaneWorldRefV1 {
    /// Issue a fresh identity only after the authenticated Workspace owner admits create.
    /// ```
    /// let id=world::session::lane_worlds::NativeLaneWorldRefV1::issue();
    /// assert!(id.validate().is_ok());
    /// ```
    pub fn issue() -> Self {
        Self {
            world_id: format!("{LANE_WORLD_ID_PREFIX_V1}{}", uuid::Uuid::now_v7().simple()),
            generation: 1,
            incarnation: uuid::Uuid::now_v7().simple().to_string(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        let id = self
            .world_id
            .strip_prefix(LANE_WORLD_ID_PREFIX_V1)
            .context("unsupported native World ID")?;
        anyhow::ensure!(
            id.len() == 32
                && id
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                && self.generation == 1
                && self.incarnation.len() == 32
                && self
                    .incarnation
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "invalid native World identity"
        );
        Ok(())
    }
}
/// Issued from current native Workspace custody, not deserialized as peer authority.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldOwnerV1 {
    pub uid: u32,
    pub workspace_ref: String,
    pub workspace_incarnation: String,
    pub home_identity: [u64; 2],
    pub workspace_identity: [u64; 2],
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Birth {
    version: u32,
    reference: NativeLaneWorldRefV1,
    owner: NativeLaneWorldOwnerV1,
    root_identity: [u64; 2],
    directory_identity: [u64; 2],
    file_identity: [u64; 2],
    view_identity: [u64; 2],
    mount_namespace: [u64; 2],
    metadata_digest: String,
    spec_commitment: String,
}
fn mount_namespace() -> Result<[u64; 2]> {
    identity(&fs::File::open("/proc/self/ns/mnt")?)
}
fn identity(file: &fs::File) -> Result<[u64; 2]> {
    let m = file.metadata()?;
    Ok([m.dev(), m.ino()])
}
fn open_file(parent: &fs::File, name: &str, flags: i32) -> Result<fs::File> {
    let name = std::ffi::CString::new(name.as_bytes())?;
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOATIME,
            0o600,
        )
    };
    anyhow::ensure!(fd >= 0, "native World file unavailable");
    Ok(unsafe { fs::File::from_raw_fd(fd) })
}
fn file_bytes(file: &fs::File) -> Result<Vec<u8>> {
    use std::os::unix::fs::FileExt;
    custody_file_identity_v1(file)?;
    let before = custody_file_identity_v1(file)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    file.read_exact_at(&mut bytes, 0)?;
    anyhow::ensure!(
        custody_file_identity_v1(file)? == before,
        "changed native World file"
    );
    Ok(bytes)
}
fn named_present(directory: &fs::File, name: &str) -> Result<bool> {
    let name = std::ffi::CString::new(name)?;
    let mut value = std::mem::MaybeUninit::<libc::stat>::uninit();
    if unsafe {
        libc::fstatat(
            directory.as_raw_fd(),
            name.as_ptr(),
            value.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } == 0
    {
        return Ok(true);
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ENOENT) {
        Ok(false)
    } else {
        Err(error).context("native entry observation failed")
    }
}
fn canonical_birth(file: &fs::File) -> Result<(Birth, Vec<u8>)> {
    let bytes = file_bytes(file)?;
    let birth: Birth = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        serde_json::to_vec(&birth)? == bytes,
        "noncanonical native birth evidence"
    );
    Ok((birth, bytes))
}
fn unmounted_target(view: &fs::File, path: &Path, name: &str) -> Result<()> {
    if !named_present(view, name)? {
        return Ok(());
    }
    let file = open_file(view, name, libc::O_RDONLY | libc::O_DIRECTORY)?;
    custody_directory_identity_v1(&file)?;
    SessionWorld::validate_bound_directory_identity(&path.join(name), &file)?;
    anyhow::ensure!(
        fs::read_dir(format!("/proc/self/fd/{}", file.as_raw_fd()))?
            .next()
            .is_none(),
        "native unmounted target has unresolved state"
    );
    Ok(())
}
fn root_path(owner: &NativeLaneWorldOwnerV1) -> PathBuf {
    SessionWorld::shared_root_dir()
        .join("native-lanes-v1")
        .join(format!("uid-{}", owner.uid))
}
fn open_root(owner: &NativeLaneWorldOwnerV1, create: bool) -> Result<(PathBuf, fs::File)> {
    let base = SessionWorld::shared_root_dir();
    if create {
        fs::create_dir_all(&base)?;
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&base)?;
    custody_directory_identity_v1(&file)?;
    let path = root_path(owner);
    for name in ["native-lanes-v1".to_string(), format!("uid-{}", owner.uid)] {
        let component = std::ffi::CString::new(name.as_bytes())?;
        if create {
            let result = unsafe { libc::mkdirat(file.as_raw_fd(), component.as_ptr(), 0o700) };
            if result == 0 {
                file.sync_all()?;
            }
            if result != 0 {
                anyhow::ensure!(
                    std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST),
                    "native World root unavailable"
                );
            }
        }
        file = open_file(&file, &name, libc::O_RDONLY | libc::O_DIRECTORY)?;
        custody_directory_identity_v1(&file)?;
    }
    anyhow::ensure!(fs::canonicalize(&path)? == path, "native World root alias");
    SessionWorld::validate_bound_directory_identity(&path, &file)?;
    Ok((path, file))
}
fn supported(spec: &WorldSpec) -> Result<()> {
    anyhow::ensure!(
        spec.reuse_session
            && matches!(spec.reuse_mode, world_api::WorldReuseMode::ReplReserved)
            && !spec.isolate_network
            && spec.allowed_domains.is_empty()
            && spec.always_isolate
            && spec.fs_mode == WorldFsMode::ReadOnly,
        "unsupported native read-only World profile"
    );
    Ok(())
}
fn metadata(directory: &fs::File) -> Result<(SessionWorldMetadata, Vec<u8>)> {
    let file = open_file(directory, SESSION_METADATA_FILE_NAME, libc::O_RDONLY)?;
    let bytes = file_bytes(&file)?;
    let record: SessionWorldMetadata = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        serde_json::to_vec_pretty(&record)? == bytes,
        "noncanonical native reservation metadata"
    );
    anyhow::ensure!(
        record.owner_mode == SessionWorldOwnerMode::ReplReserved
            && record.repl_cgroup_origin.is_some(),
        "native World has no reserved kernel birth witness"
    );
    anyhow::ensure!(
        matches!(
            SessionWorld::ownership_from_metadata(&record)?,
            SessionWorldOwnership::ReplReserved
        ) && record.exact_adoption_policy_ref_id.is_none()
            && record.policy_snapshot_hash.is_none(),
        "native World was adopted by another owner"
    );
    SessionWorld::verify_repl_cgroup_origin(&record)?;
    Ok((record, bytes))
}

/// Real backend birth. Caller first durably seals this exact issued ID in Workspace create.
/// Repeated explicit create/recovery can finish only that original physical allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeLaneWorldProvisionModeV1 {
    Fresh,
    Recover,
}

pub fn provision_native_lane_world_v1(
    reference: &NativeLaneWorldRefV1,
    owner: &NativeLaneWorldOwnerV1,
    spec: &WorldSpec,
    mode: NativeLaneWorldProvisionModeV1,
) -> Result<()> {
    reference.validate()?;
    supported(spec)?;
    let (path, root) = open_root(owner, mode == NativeLaneWorldProvisionModeV1::Fresh)?;
    let capacity = open_file(&root, ".capacity.v1.lock", libc::O_RDWR | libc::O_CREAT)?;
    anyhow::ensure!(
        unsafe { libc::flock(capacity.as_raw_fd(), libc::LOCK_EX) } == 0,
        "native World capacity busy"
    );
    if !named_present(&root, &reference.world_id)? {
        anyhow::ensure!(
            mode == NativeLaneWorldProvisionModeV1::Fresh,
            "original native World birth is missing; recovery never reallocates"
        );
        let mut count = 0;
        for entry in fs::read_dir(&path)? {
            if entry?
                .file_name()
                .as_bytes()
                .starts_with(LANE_WORLD_ID_PREFIX_V1.as_bytes())
            {
                count += 1;
            }
        }
        anyhow::ensure!(count < 16, "native World capacity exhausted");
        let world = SessionWorld::ensure_started_with_binding_at_root(
            spec.clone(),
            None,
            None,
            path.clone(),
            Some(reference.world_id.clone()),
        )?;
        anyhow::ensure!(
            world.repl_cgroup_origin.is_some(),
            "native World requires a genuine kernel cgroup"
        );
        drop(world);
    }
    let directory = SessionWorld::open_bound_world_directory(&root, &reference.world_id)?;
    custody_directory_identity_v1(&directory)?;
    anyhow::ensure!(
        unsafe { libc::flock(directory.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0,
        "native World producer busy"
    );
    if named_present(&directory, BIRTH)? {
        let _lease = load(reference, owner, spec, path, root, directory)?;
        _lease.directory.sync_all()?;
        _lease.root.sync_all()?;
        return Ok(());
    }
    let (physical, bytes) = metadata(&directory)?;
    anyhow::ensure!(
        physical.world_id == reference.world_id
            && SessionWorld::metadata_exactly_matches_physical_spec(&physical, spec),
        "native World allocation differs"
    );
    let name = std::ffi::CString::new("view")?;
    let result = unsafe { libc::mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o700) };
    if result != 0 {
        anyhow::ensure!(
            std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST),
            "native view unavailable"
        );
    }
    let view = open_file(&directory, "view", libc::O_RDONLY | libc::O_DIRECTORY)?;
    custody_directory_identity_v1(&view)?;
    view.sync_all()?;
    directory.sync_all()?;
    let mut staged_bytes = None;
    let mut staging = match open_file(
        &directory,
        STAGING,
        libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
    ) {
        Ok(file) => file,
        Err(_) => {
            let file = open_file(&directory, STAGING, libc::O_RDWR)?;
            let old = file_bytes(&file)?;
            let other: Birth =
                serde_json::from_slice(&old).context("incomplete native birth is retained")?;
            anyhow::ensure!(
                other.version == 1
                    && other.reference == *reference
                    && other.owner == *owner
                    && other.file_identity == identity(&file)?
                    && other.root_identity == identity(&root)?
                    && other.directory_identity == identity(&directory)?
                    && other.view_identity == identity(&view)?
                    && other.metadata_digest == format!("{:x}", Sha256::digest(&bytes))
                    && other.spec_commitment == SessionWorld::exact_world_spec_commitment(spec)?
                    && other.mount_namespace == mount_namespace()?,
                "conflicting native World birth"
            );
            staged_bytes = Some(old);
            file
        }
    };
    anyhow::ensure!(
        unsafe { libc::fchmod(staging.as_raw_fd(), 0o600) } == 0,
        "native World birth permissions unavailable"
    );
    let birth = Birth {
        version: 1,
        reference: reference.clone(),
        owner: owner.clone(),
        root_identity: identity(&root)?,
        directory_identity: identity(&directory)?,
        file_identity: identity(&staging)?,
        view_identity: identity(&view)?,
        mount_namespace: mount_namespace()?,
        metadata_digest: format!("{:x}", Sha256::digest(&bytes)),
        spec_commitment: SessionWorld::exact_world_spec_commitment(spec)?,
    };
    let expected = serde_json::to_vec(&birth)?;
    if let Some(bytes) = staged_bytes {
        anyhow::ensure!(
            bytes == expected,
            "native staging is not the exact canonical v1 birth"
        );
    } else {
        staging.write_all(&expected)?;
    }
    staging.sync_all()?;
    let old = std::ffi::CString::new(STAGING)?;
    let new = std::ffi::CString::new(BIRTH)?;
    anyhow::ensure!(
        unsafe {
            libc::renameat2(
                directory.as_raw_fd(),
                old.as_ptr(),
                directory.as_raw_fd(),
                new.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        } == 0,
        "native birth publication refused; original evidence retained"
    );
    directory.sync_all()?;
    root.sync_all()?;
    Ok(())
}

/// Holds the exact backend exclusion description; never explicitly unlock before drop.
/// Forked children inherit this description until placement and their first exec.
pub struct NativeLaneWorldCustodyV1 {
    // Fields drop in declaration order: retain exclusion through overlay cleanup.
    world: SessionWorld,
    origin: ReplCgroupOriginV1,
    birth_record: fs::File,
    birth_cut: CustodyFileIdentityV1,
    birth_bytes: Vec<u8>,
    metadata_record: fs::File,
    metadata_cut: CustodyFileIdentityV1,
    metadata_bytes: Vec<u8>,
    view: fs::File,
    writer: fs::File,
    cgroup: fs::File,
    root: fs::File,
    reference: NativeLaneWorldRefV1,
    directory: fs::File,
}
fn load(
    reference: &NativeLaneWorldRefV1,
    owner: &NativeLaneWorldOwnerV1,
    spec: &WorldSpec,
    path: PathBuf,
    root: fs::File,
    directory: fs::File,
) -> Result<NativeLaneWorldCustodyV1> {
    let record = open_file(&directory, BIRTH, libc::O_RDONLY)?;
    let (birth, birth_bytes) = canonical_birth(&record)?;
    anyhow::ensure!(
        birth.version == 1
            && birth.reference == *reference
            && birth.owner == *owner
            && birth.root_identity == identity(&root)?
            && birth.directory_identity == identity(&directory)?
            && birth.file_identity == identity(&record)?
            && birth.spec_commitment == SessionWorld::exact_world_spec_commitment(spec)?
            && birth.mount_namespace == mount_namespace()?,
        "native World custody differs"
    );
    anyhow::ensure!(
        !named_present(&directory, STAGING)?,
        "native birth has pending evidence"
    );
    let view = open_file(&directory, "view", libc::O_RDONLY | libc::O_DIRECTORY)?;
    custody_directory_identity_v1(&view)?;
    anyhow::ensure!(
        identity(&view)? == birth.view_identity,
        "native backing directory changed"
    );
    let (metadata, bytes) = metadata(&directory)?;
    anyhow::ensure!(
        birth.metadata_digest == format!("{:x}", Sha256::digest(&bytes))
            && metadata.world_id == reference.world_id
            && SessionWorld::metadata_exactly_matches_physical_spec(&metadata, spec),
        "native World physical birth differs"
    );
    let origin = metadata
        .repl_cgroup_origin
        .clone()
        .context("missing native World cgroup witness")?;
    let cgroup = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW)
        .open(&metadata.cgroup_path)?;
    anyhow::ensure!(
        ReplCgroupOriginV1::read(&reference.world_id, &metadata.cgroup_path, Some(&cgroup))?
            == origin,
        "pinned native cgroup differs"
    );
    let writer = open_file(&cgroup, "cgroup.procs", libc::O_WRONLY)?;
    let metadata_record = open_file(&directory, SESSION_METADATA_FILE_NAME, libc::O_RDONLY)?;
    anyhow::ensure!(
        file_bytes(&metadata_record)? == bytes,
        "native session changed"
    );
    let birth_cut = custody_file_identity_v1(&record)?;
    let metadata_cut = custody_file_identity_v1(&metadata_record)?;
    let world = SessionWorld::from_metadata(&path, spec, metadata, None);
    Ok(NativeLaneWorldCustodyV1 {
        directory,
        root,
        world,
        origin,
        birth_record: record,
        birth_cut,
        birth_bytes,
        metadata_record,
        metadata_cut,
        metadata_bytes: bytes,
        view,
        cgroup,
        writer,
        reference: reference.clone(),
    })
}
/// Acquire physical exclusion without creation, adoption, cleanup or cold reconciliation.
pub fn acquire_native_lane_world_v1(
    reference: &NativeLaneWorldRefV1,
    owner: &NativeLaneWorldOwnerV1,
    spec: &WorldSpec,
) -> Result<NativeLaneWorldCustodyV1> {
    reference.validate()?;
    supported(spec)?;
    let (path, root) = open_root(owner, false)?;
    let directory = SessionWorld::open_bound_world_directory(&root, &reference.world_id)?;
    custody_directory_identity_v1(&directory)?;
    anyhow::ensure!(
        unsafe { libc::flock(directory.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0,
        "native World producer busy"
    );
    load(reference, owner, spec, path, root, directory)
}
impl NativeLaneWorldCustodyV1 {
    /// Verify descendants, not merely the immediate command PID or cgroup.procs.
    pub fn revalidate(&self) -> Result<()> {
        anyhow::ensure!(
            custody_file_identity_v1(&self.birth_record)? == self.birth_cut
                && file_bytes(&self.birth_record)? == self.birth_bytes
                && custody_file_identity_v1(&self.metadata_record)? == self.metadata_cut
                && file_bytes(&self.metadata_record)? == self.metadata_bytes,
            "native birth changed"
        );
        let named_birth = open_file(&self.directory, BIRTH, libc::O_RDONLY)?;
        let named_metadata =
            open_file(&self.directory, SESSION_METADATA_FILE_NAME, libc::O_RDONLY)?;
        anyhow::ensure!(
            custody_file_identity_v1(&named_birth)? == self.birth_cut
                && custody_file_identity_v1(&named_metadata)? == self.metadata_cut,
            "native evidence replaced"
        );
        let birth: Birth = serde_json::from_slice(&self.birth_bytes)?;
        anyhow::ensure!(
            birth.mount_namespace == mount_namespace()?,
            "native mount namespace changed"
        );
        anyhow::ensure!(
            SessionWorld::exact_world_spec_commitment(&self.world.spec)? == birth.spec_commitment
                && identity(&open_file(
                    &self.directory,
                    "view",
                    libc::O_RDONLY | libc::O_DIRECTORY
                )?)? == identity(&self.view)?
                && !named_present(&self.directory, STAGING)?,
            "native physical evidence changed"
        );
        Ok(())
    }
    pub fn require_drained(&self) -> Result<()> {
        self.revalidate()?;
        SessionWorld::validate_bound_directory_identity(&self.world.root_dir, &self.root)?;
        SessionWorld::validate_bound_directory_identity(
            &self.world.root_dir.join(&self.reference.world_id),
            &self.directory,
        )?;
        let origin = ReplCgroupOriginV1::read(
            &self.reference.world_id,
            &self.world.cgroup_path,
            Some(&self.cgroup),
        )?;
        anyhow::ensure!(origin == self.origin, "native World cgroup changed");
        let mut events = open_file(&self.cgroup, "cgroup.events", libc::O_RDONLY)?;
        let mut bytes = String::new();
        events.read_to_string(&mut bytes)?;
        anyhow::ensure!(
            bytes.lines().any(|line| line == "populated 0"),
            "native World descendants remain"
        );
        Ok(())
    }
    /// One trusted read-only producer; caller seals possible launch before invoking this.
    /// No supplied command, environment, stderr-driven fallback or hidden retry.
    pub fn run_fixed_readonly_probe(&mut self) -> Result<crate::exec::CapturedCommandOutput> {
        self.require_drained()?;
        self.require_view_unmounted()?;
        anyhow::ensure!(
            crate::exec::process_capture_capability_available(),
            "native probe tracing unavailable"
        );
        let (merged, _targets) = self.mount_readonly_view()?;
        let env = HashMap::from([
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("HOME".into(), "/".into()),
        ]);
        let mut capture = crate::exec::ProcessCaptureSpec::from_env(&self.world.id, &env, None);
        capture.max_events = 32;
        let result = crate::exec::execute_shell_command_with_project_bind_mount_capture(
            "/usr/bin/stat -c '%d:%i' .",
            crate::exec::ProjectBindMount {
                merged_dir: &merged,
                project_dir: &self.world.project_dir,
                desired_cwd: &self.world.project_dir,
                fs_mode: WorldFsMode::ReadOnly,
            },
            &env,
            false,
            crate::exec::CgroupAttachPolicy::required("native_lane_probe", &self.world.cgroup_path),
            crate::exec::CommandCapture::new(None, Some(&capture))
                .for_native_lane_probe(&self.writer),
        );
        self.require_drained()?;
        self.recover_readonly_mount_disposition()?;
        result
    }
    fn mount_readonly_view(&self) -> Result<(PathBuf, Vec<fs::File>)> {
        use nix::mount::{mount, MsFlags};
        let path = self
            .world
            .root_dir
            .join(&self.reference.world_id)
            .join("view");
        let mut targets = Vec::new();
        for name in ["lower", "empty", "merged"] {
            let component = std::ffi::CString::new(name)?;
            if unsafe { libc::mkdirat(self.view.as_raw_fd(), component.as_ptr(), 0o700) } != 0 {
                anyhow::ensure!(
                    std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST),
                    "native mount target unavailable"
                );
            }
            let file = open_file(&self.view, name, libc::O_RDONLY | libc::O_DIRECTORY)?;
            custody_directory_identity_v1(&file)?;
            SessionWorld::validate_bound_directory_identity(&path.join(name), &file)?;
            anyhow::ensure!(
                fs::read_dir(format!("/proc/self/fd/{}", file.as_raw_fd()))?
                    .next()
                    .is_none(),
                "native mount target is not empty"
            );
            targets.push(file);
        }
        self.view.sync_all()?;
        self.require_view_unmounted()?;
        // Exact owned directories were opened without following links. No legacy detach,
        // strategy probe, subprocess or FUSE fallback is involved in this profile.
        let lower = path.join("lower");
        let merged = path.join("merged");
        mount(
            Some(self.world.project_dir.as_path()),
            &lower,
            None::<&str>,
            MsFlags::MS_BIND,
            None::<&str>,
        )
        .context("native read-only lower bind failed")?;
        // A lower-only read-only overlay needs at least two lower layers. The
        // second is an owned empty directory; there is still no writable upper/work.
        let options = format!(
            "lowerdir={}:{}",
            lower.display(),
            path.join("empty").display()
        );
        mount(
            Some("overlay"),
            &merged,
            Some("overlay"),
            MsFlags::MS_RDONLY,
            Some(options.as_bytes()),
        )
        .context("native read-only kernel overlay failed")?;
        Ok((merged, targets))
    }
    pub fn require_view_unmounted(&self) -> Result<()> {
        let path = self
            .world
            .root_dir
            .join(&self.reference.world_id)
            .join("view");
        for name in ["lower", "empty", "merged"] {
            anyhow::ensure!(
                self.view_mount(name)?.is_none(),
                "native view mount disposition unresolved"
            );
            unmounted_target(&self.view, &path, name)?;
        }
        Ok(())
    }
    fn view_mount(&self, name: &str) -> Result<Option<(String, bool)>> {
        let path = self
            .world
            .root_dir
            .join(&self.reference.world_id)
            .join("view")
            .join(name);
        let encoded = path
            .to_str()
            .context("native view path unsupported")?
            .replace('\\', "\\134")
            .replace(' ', "\\040")
            .replace('\t', "\\011")
            .replace('\n', "\\012");
        let raw = fs::read_to_string("/proc/self/mountinfo")?;
        let mut found = None;
        for line in raw.lines() {
            let Some((pre, post)) = line.split_once(" - ") else {
                continue;
            };
            let fields = pre.split_whitespace().collect::<Vec<_>>();
            if fields.get(4).copied() == Some(encoded.as_str()) {
                anyhow::ensure!(found.is_none(), "stacked native view mounts");
                found = Some((
                    post.split_whitespace()
                        .next()
                        .context("invalid mount")?
                        .to_string(),
                    fields
                        .get(5)
                        .is_some_and(|s| s.split(',').any(|p| p == "ro")),
                ));
            }
        }
        Ok(found)
    }
    /// Explicit recovery/normal completion only; no lazy detach or unverified Drop cleanup.
    pub fn recover_readonly_mount_disposition(&self) -> Result<()> {
        use nix::mount::umount;
        self.require_drained()?;
        let base = self
            .world
            .root_dir
            .join(&self.reference.world_id)
            .join("view");
        let merged = self.view_mount("merged")?;
        let lower = self.view_mount("lower")?;
        anyhow::ensure!(
            self.view_mount("empty")?.is_none(),
            "foreign native empty mount"
        );
        unmounted_target(&self.view, &base, "empty")?;
        if merged.is_some() || lower.is_some() {
            anyhow::ensure!(
                named_present(&self.view, "empty")?,
                "native empty layer missing"
            );
        }
        if lower.is_some() {
            let current = fs::metadata(base.join("lower"))?;
            let expected = fs::metadata(&self.world.project_dir)?;
            anyhow::ensure!(
                (current.dev(), current.ino()) == (expected.dev(), expected.ino()),
                "foreign native lower mount"
            );
        } else {
            unmounted_target(&self.view, &base, "lower")?;
        }
        if let Some((kind, readonly)) = &merged {
            anyhow::ensure!(
                kind == "overlay" && *readonly && lower.is_some(),
                "unexpected native merged mount"
            );
            let backing = crate::mountinfo::overlay_backing_dirs_for_mount_point(
                base.join("merged")
                    .to_str()
                    .context("native view path unsupported")?,
            )?
            .context("native view backing unavailable")?;
            anyhow::ensure!(
                backing.lowerdirs
                    == vec![
                        base.join("lower").to_string_lossy().into_owned(),
                        base.join("empty").to_string_lossy().into_owned()
                    ]
                    && backing.upperdir.is_none()
                    && backing.workdir.is_none(),
                "foreign native view backing"
            );
        } else {
            unmounted_target(&self.view, &base, "merged")?;
        }
        // Validate the complete set before any detach. Failed checks preserve all mounts.
        if merged.is_some() {
            umount(&base.join("merged"))?;
        }
        if lower.is_some() {
            umount(&base.join("lower"))?;
        }
        self.require_view_unmounted()
    }
    /// Retire only the original drained kernel leaf; keep project/backing and birth evidence.
    pub fn retire_drained(&mut self) -> Result<()> {
        self.require_drained()?;
        self.require_view_unmounted()?;
        self.world.remove_repl_reservation_cgroup()?;
        self.origin
            .verify_retired_leaf_absence(&self.reference.world_id)?;
        self.directory.sync_all()?;
        self.root.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_native_lane_world_identity_and_profile_are_not_generic() {
        let a = NativeLaneWorldRefV1::issue();
        let b = NativeLaneWorldRefV1::issue();
        assert_ne!(a, b);
        a.validate().unwrap();
        let mut wrong = a;
        wrong.generation += 1;
        assert!(wrong.validate().is_err());
        let mut spec = WorldSpec::default();
        assert!(supported(&spec).is_err());
        spec.reuse_mode = world_api::WorldReuseMode::ReplReserved;
        spec.isolate_network = false;
        spec.allowed_domains.clear();
        spec.always_isolate = true;
        spec.fs_mode = WorldFsMode::ReadOnly;
        supported(&spec).unwrap();
        spec.fs_mode = WorldFsMode::Writable;
        assert!(supported(&spec).is_err());
    }
}

/// Read-only interrupted-retirement proof; never creates a replacement kernel leaf.
pub fn verify_retired_native_lane_world_v1(
    reference: &NativeLaneWorldRefV1,
    owner: &NativeLaneWorldOwnerV1,
    spec: &WorldSpec,
) -> Result<()> {
    reference.validate()?;
    supported(spec)?;
    let (path, root) = open_root(owner, false)?;
    let directory = SessionWorld::open_bound_world_directory(&root, &reference.world_id)?;
    anyhow::ensure!(
        unsafe { libc::flock(directory.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0,
        "native World producer busy"
    );
    anyhow::ensure!(
        !named_present(&directory, STAGING)?,
        "retired native birth has pending evidence"
    );
    let file = open_file(&directory, BIRTH, libc::O_RDONLY)?;
    let (birth, _) = canonical_birth(&file)?;
    anyhow::ensure!(
        birth.version == 1
            && birth.reference == *reference
            && birth.owner == *owner
            && birth.root_identity == identity(&root)?
            && birth.directory_identity == identity(&directory)?
            && birth.file_identity == identity(&file)?
            && birth.spec_commitment == SessionWorld::exact_world_spec_commitment(spec)?
            && birth.mount_namespace == mount_namespace()?,
        "retired native birth differs"
    );
    let meta_file = open_file(&directory, SESSION_METADATA_FILE_NAME, libc::O_RDONLY)?;
    let bytes = file_bytes(&meta_file)?;
    let metadata: SessionWorldMetadata = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        birth.metadata_digest == format!("{:x}", Sha256::digest(&bytes))
            && serde_json::to_vec_pretty(&metadata)? == bytes
            && metadata.world_id == reference.world_id
            && SessionWorld::metadata_exactly_matches_physical_spec(&metadata, spec)
            && metadata.exact_adoption_policy_ref_id.is_none()
            && metadata.policy_snapshot_hash.is_none()
            && matches!(
                SessionWorld::ownership_from_metadata(&metadata)?,
                SessionWorldOwnership::ReplReserved
            ),
        "retired native metadata differs"
    );
    metadata
        .repl_cgroup_origin
        .as_ref()
        .context("missing retired birth witness")?
        .verify_retired_leaf_absence(&reference.world_id)?;
    let view = open_file(&directory, "view", libc::O_RDONLY | libc::O_DIRECTORY)?;
    anyhow::ensure!(
        identity(&view)? == birth.view_identity,
        "retired native view changed"
    );
    let raw = fs::read_to_string("/proc/self/mountinfo")?;
    for name in ["merged", "lower", "empty"] {
        let target = path.join(&reference.world_id).join("view").join(name);
        let encoded = target
            .to_str()
            .context("native view path unsupported")?
            .replace('\\', "\\134")
            .replace(' ', "\\040")
            .replace('\t', "\\011")
            .replace('\n', "\\012");
        anyhow::ensure!(
            !raw.lines().any(|line| line
                .split_once(" - ")
                .is_some_and(|(pre, _)| pre.split_whitespace().nth(4) == Some(encoded.as_str()))),
            "retired native mount remains"
        );
        unmounted_target(&view, &path.join(&reference.world_id).join("view"), name)?;
    }
    SessionWorld::validate_bound_directory_identity(&path, &root)?;
    SessionWorld::validate_bound_directory_identity(&path.join(&reference.world_id), &directory)?;
    Ok(())
}

#[cfg(test)]
mod kernel_tests {
    use super::*;
    use std::os::unix::fs::symlink;
    fn fixture() -> (NativeLaneWorldRefV1, NativeLaneWorldOwnerV1, WorldSpec) {
        assert_eq!(
            std::env::var("SUBSTRATE_STAGE51_DISPOSABLE").as_deref(),
            Ok("1")
        );
        assert_eq!(unsafe { libc::geteuid() }, 0);
        assert_eq!(
            fs::read_to_string("/proc/self/cgroup").unwrap(),
            "0::/manager\n"
        );
        let project = PathBuf::from(format!("/work/project-{}", uuid::Uuid::now_v7().simple()));
        fs::create_dir(&project).unwrap();
        let meta = fs::metadata(&project).unwrap();
        let reference = NativeLaneWorldRefV1::issue();
        let owner = NativeLaneWorldOwnerV1 {
            uid: 1000,
            workspace_ref: format!("ws_{}", "a".repeat(64)),
            workspace_incarnation: format!("wsi_{}", "b".repeat(64)),
            home_identity: [meta.dev(), meta.ino()],
            workspace_identity: [meta.dev(), meta.ino()],
        };
        let spec = WorldSpec {
            reuse_session: true,
            reuse_mode: world_api::WorldReuseMode::ReplReserved,
            isolate_network: false,
            allowed_domains: Vec::new(),
            always_isolate: true,
            project_dir: project,
            fs_mode: WorldFsMode::ReadOnly,
            ..Default::default()
        };
        (reference, owner, spec)
    }
    #[test]
    #[ignore = "explicit disposable cgroup/mount namespace only"]
    fn test_native_lane_kernel_birth_fence_and_retirement() {
        let (reference, owner, spec) = fixture();
        provision_native_lane_world_v1(
            &reference,
            &owner,
            &spec,
            NativeLaneWorldProvisionModeV1::Fresh,
        )
        .unwrap();
        let custody = acquire_native_lane_world_v1(&reference, &owner, &spec).unwrap();
        custody.require_drained().unwrap();
        let mut pipe = [-1; 2];
        assert_eq!(
            unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC) },
            0
        );
        let writer = custody.writer.as_raw_fd();
        let child = unsafe { libc::fork() };
        assert!(child >= 0);
        if child == 0 {
            unsafe {
                libc::close(pipe[1]);
                let mut byte = 0u8;
                if libc::read(pipe[0], (&mut byte as *mut u8).cast(), 1) != 1 {
                    libc::_exit(20);
                }
                if libc::write(writer, b"0\n".as_ptr().cast(), 2) != 2 {
                    libc::_exit(21);
                }
                // Exec closes the inherited custody description only after cgroup placement.
                let argv = [
                    c"/bin/sh".as_ptr(),
                    c"-c".as_ptr(),
                    c"sleep 30 &".as_ptr(),
                    std::ptr::null(),
                ];
                libc::execv(argv[0], argv.as_ptr());
                libc::_exit(22);
            }
        }
        unsafe {
            libc::close(pipe[0]);
        }
        let cgroup_path = PathBuf::from("/sys/fs/cgroup/substrate").join(&reference.world_id);
        drop(custody);
        assert!(
            acquire_native_lane_world_v1(&reference, &owner, &spec).is_err(),
            "delayed preattach child lost inherited lock"
        );
        assert_eq!(unsafe { libc::write(pipe[1], b"a".as_ptr().cast(), 1) }, 1);
        unsafe {
            libc::close(pipe[1]);
        }
        let mut status = 0;
        assert_eq!(unsafe { libc::waitpid(child, &mut status, 0) }, child);
        assert!(libc::WIFEXITED(status));
        assert_eq!(libc::WEXITSTATUS(status), 0);
        let mut custody = acquire_native_lane_world_v1(&reference, &owner, &spec).unwrap();
        assert!(
            custody.require_drained().is_err(),
            "surviving descendant was treated as drained"
        );
        fs::write(cgroup_path.join("cgroup.kill"), b"1\n").unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while custody.require_drained().is_err() {
            assert!(std::time::Instant::now() < until);
            std::thread::yield_now();
        }
        custody.retire_drained().unwrap();
        drop(custody);
        verify_retired_native_lane_world_v1(&reference, &owner, &spec).unwrap();
        assert!(acquire_native_lane_world_v1(&reference, &owner, &spec).is_err());
        let directory = root_path(&owner).join(&reference.world_id);
        fs::write(directory.join(STAGING), b"partial").unwrap();
        assert!(
            verify_retired_native_lane_world_v1(&reference, &owner, &spec).is_err(),
            "ambiguous retired birth accepted"
        );
        fs::remove_file(directory.join(STAGING)).unwrap();
        symlink("/missing-native-pending", directory.join(STAGING)).unwrap();
        assert!(verify_retired_native_lane_world_v1(&reference, &owner, &spec).is_err());
        fs::remove_file(directory.join(STAGING)).unwrap();
        let mut bytes = fs::read(directory.join(BIRTH)).unwrap();
        bytes.push(b'\n');
        fs::write(directory.join(BIRTH), bytes).unwrap();
        assert!(verify_retired_native_lane_world_v1(&reference, &owner, &spec).is_err());
    }
    #[test]
    #[ignore = "explicit disposable cgroup/mount namespace only"]
    fn test_native_lane_readonly_probe_and_stale_mount_target() {
        let (reference, owner, spec) = fixture();
        provision_native_lane_world_v1(
            &reference,
            &owner,
            &spec,
            NativeLaneWorldProvisionModeV1::Fresh,
        )
        .unwrap();
        let directory = root_path(&owner).join(&reference.world_id);
        fs::rename(directory.join(BIRTH), directory.join("saved-birth")).unwrap();
        symlink("/missing-native-birth", directory.join(BIRTH)).unwrap();
        assert!(provision_native_lane_world_v1(
            &reference,
            &owner,
            &spec,
            NativeLaneWorldProvisionModeV1::Recover
        )
        .is_err());
        assert!(fs::symlink_metadata(directory.join(BIRTH))
            .unwrap()
            .file_type()
            .is_symlink());
        fs::remove_file(directory.join(BIRTH)).unwrap();
        fs::rename(directory.join("saved-birth"), directory.join(BIRTH)).unwrap();
        let mut custody = acquire_native_lane_world_v1(&reference, &owner, &spec).unwrap();
        let directory = root_path(&owner).join(&reference.world_id);
        symlink("/missing-native-pending", directory.join(STAGING)).unwrap();
        assert!(custody.revalidate().is_err());
        fs::remove_file(directory.join(STAGING)).unwrap();
        let view = directory.join("view");
        let _targets = custody.mount_readonly_view().unwrap();
        fs::write(view.join("empty/unexpected"), b"retained fixture drift").unwrap();
        assert!(custody.recover_readonly_mount_disposition().is_err());
        assert!(custody.view_mount("merged").unwrap().is_some());
        assert!(custody.view_mount("lower").unwrap().is_some());
        fs::remove_file(view.join("empty/unexpected")).unwrap();
        custody.recover_readonly_mount_disposition().unwrap();
        let output = custody.run_fixed_readonly_probe().unwrap();
        assert!(output.output.status.success());
        assert!(!output.output.stdout.is_empty());
        custody.require_drained().unwrap();
        custody.require_view_unmounted().unwrap();
        let view = root_path(&owner).join(&reference.world_id).join("view");
        fs::remove_dir(view.join("lower")).unwrap();
        symlink(&spec.project_dir, view.join("lower")).unwrap();
        assert!(
            custody.run_fixed_readonly_probe().is_err(),
            "symlink mount target accepted"
        );
        assert!(fs::symlink_metadata(view.join("lower"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(custody.require_view_unmounted().is_err());
        drop(custody);
        let mut birth_bytes = fs::read(directory.join(BIRTH)).unwrap();
        birth_bytes.push(b'\n');
        fs::write(directory.join(BIRTH), birth_bytes).unwrap();
        assert!(acquire_native_lane_world_v1(&reference, &owner, &spec).is_err());
    }
}
