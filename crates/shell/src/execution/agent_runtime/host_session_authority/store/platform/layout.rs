use super::*;
use crate::execution::agent_runtime::host_session_authority::schema::{
    DurableSessionAuthorityOriginV1, HostPostTurnProtocolActorV1,
    HostSessionAuthorityPreconditionV1, HostSessionPostureV1, HostSessionTransitionModeV1,
    ObligationAttentionDispositionV1, PostTurnCompletionHashInputV3,
    StartContinuationHandleHashInputV2, StartContinuationHandleStateV2, StartTurnCompletionKindV1,
    TerminalHandoffHashInputV2,
};
use crate::execution::agent_runtime::host_session_authority::store_schema::StateRootV3;
use crate::execution::agent_runtime::host_session_authority::store_schema::{
    DurableSessionAuthorityV1, HostSessionPostTurnApplicationV2,
    HostSessionTransitionIntentStateV3, HostSessionTransitionIntentV2,
    HostSessionTransitionIntentV3,
};
use crate::execution::agent_runtime::host_session_authority::validation::validate_fork_successor_attach_semantics;

// Only the combined V3 check may defer an indexed file's content read.
// Successful reachability must consume every entry through the original inode.
type PendingObjectReads = std::collections::BTreeMap<String, DirectoryEntry>;

pub(super) struct StoreLayout<'a> {
    pub(super) bootstrap: &'a TrustedDirectory,
    pub(super) authority: TrustedDirectory,
    pub(super) lock: TrustedDirectory,
    pub(super) tmp: TrustedDirectory,
    pub(super) objects: TrustedDirectory,
    pub(super) keys: TrustedDirectory,
    pub(super) root_lock: TrustedFile,
}

fn read_inventoried_object(
    directory: &TrustedDirectory,
    entry: &DirectoryEntry,
    ref_id: &str,
    expected_size: u64,
) -> Result<Vec<u8>, StoreError> {
    if entry.name.strip_suffix(".obj") != Some(ref_id) {
        return Err(StoreError("V3 object name differs from inventory"));
    }
    let bytes = directory
        .open_file_entry(entry)
        .map_err(|_| StoreError("V3 object changed after inventory"))?
        .read_all()
        .map_err(|_| StoreError("read parent-owned object"))?;
    if bytes.len() as u64 != expected_size {
        return Err(StoreError("V3 object length changed after inventory"));
    }
    Ok(bytes)
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn test_inventoried_object_requires_original_file_and_length() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir_in(std::env::var_os("HOME").unwrap()).unwrap();
    std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let home = TrustedAuthorityRoot::open(temp.path()).unwrap();
    let dir = home.directory();
    let mut file = dir.create_file("test.obj").unwrap();
    file.write_all(b"one").unwrap();
    let entry = dir.entries().unwrap().pop().unwrap();
    assert_eq!(file.checked_size().unwrap(), 3);
    assert_eq!(
        read_inventoried_object(dir, &entry, "test", 3).unwrap(),
        b"one"
    );
    assert!(read_inventoried_object(dir, &entry, "wrong", 3).is_err());
    file.write_all(b"x").unwrap();
    assert!(read_inventoried_object(dir, &entry, "test", 3).is_err());
    std::fs::rename(temp.path().join("test.obj"), temp.path().join("held")).unwrap();
    dir.create_file("test.obj")
        .unwrap()
        .write_all(b"one")
        .unwrap();
    assert!(read_inventoried_object(dir, &entry, "test", 3).is_err());
}

fn reconcile_temp_directory(
    tmp: &TrustedDirectory,
    authority: &TrustedDirectory,
) -> Result<(), StoreError> {
    validate_temp_directory(tmp)?;
    let entries = tmp
        .entries()
        .map_err(|_| StoreError("enumerate authority temps"))?;
    if !entries.is_empty()
        && authority
            .entry_kind(ROOT_FILE)
            .map_err(|_| StoreError("inspect temp owner"))?
            .is_some()
    {
        let bytes = authority
            .open_file(ROOT_FILE)
            .and_then(|f| f.read_all())
            .map_err(|_| StoreError("read temp owner"))?;
        #[derive(serde::Deserialize)]
        struct Version {
            schema_version: u64,
        }
        match serde_json::from_slice::<Version>(&bytes).map(|v| v.schema_version) {
            Ok(1 | 2) => {}
            Ok(3) if matches!(VersionedStateRoot::decode(&bytes),Ok(VersionedStateRoot::V3(root)) if root.current_v31.seal.len()==32) =>
                {}
            _ => return Err(StoreError("unrecognized authority format before recovery")),
        }
    }
    for entry in entries {
        if entry.kind != EntryKind::RegularFile
            || TempNameV1::parse(&entry.name).is_err()
            || tmp.revalidate_entry(&entry).is_err()
        {
            return Err(StoreError("temporary authority file changed"));
        }
        tmp.unlink_file(&entry.name)
            .map_err(|_| StoreError("remove authority temp"))?;
    }
    Ok(())
}

fn validate_temp_directory(tmp: &TrustedDirectory) -> Result<(), StoreError> {
    for entry in tmp
        .entries()
        .map_err(|_| StoreError("enumerate authority temps"))?
    {
        if entry.kind != EntryKind::RegularFile
            || TempNameV1::parse(&entry.name).is_err()
            || tmp.revalidate_entry(&entry).is_err()
        {
            return Err(StoreError("authority temp state is invalid"));
        }
    }
    Ok(())
}

pub(super) struct StoreLayoutLockScope<'a> {
    pub(super) bootstrap: &'a TrustedDirectory,
    pub(super) authority: TrustedDirectory,
    pub(super) lock: TrustedDirectory,
    pub(super) tmp: TrustedDirectory,
    pub(super) root_lock: TrustedFile,
    strict: bool,
}

impl<'a> StoreLayoutLockScope<'a> {
    pub(super) fn open(root: &'a TrustedDirectory) -> Result<Self, StoreError> {
        let authority = match root
            .entry_kind(AUTHORITY_DIRECTORY)
            .map_err(|_| StoreError("inspect authority layout"))?
        {
            None => root
                .create_directory(AUTHORITY_DIRECTORY)
                .map_err(|_| StoreError("create authority layout"))?,
            Some(EntryKind::Directory) => root
                .open_directory(AUTHORITY_DIRECTORY)
                .map_err(|_| StoreError("open authority layout"))?,
            Some(_) => return Err(StoreError("authority layout is unsafe")),
        };
        let strict = authority
            .entry_kind(ROOT_FILE)
            .map_err(|_| StoreError("inspect authority root presence"))?
            .is_some()
            || authority
                .entry_kind(INIT_FILE)
                .map_err(|_| StoreError("inspect initialization marker presence"))?
                .is_some();
        let open_component = |name: &str, error| {
            if strict {
                authority
                    .open_directory(name)
                    .map_err(|_| StoreError(error))
            } else {
                authority
                    .create_directory(name)
                    .map_err(|_| StoreError(error))
            }
        };
        let lock = open_component("lock", "open authority lock directory")?;
        let tmp = open_component("tmp", "open authority temp directory")?;
        let root_lock = create_or_open_lock(&lock, strict)?;
        Ok(Self {
            bootstrap: root,
            authority,
            lock,
            tmp,
            root_lock,
            strict,
        })
    }

    pub(super) fn open_existing_activated(root: &'a TrustedDirectory) -> Result<Self, StoreError> {
        let authority = match root
            .entry_kind(AUTHORITY_DIRECTORY)
            .map_err(|_| StoreError("inspect existing authority layout"))?
        {
            Some(EntryKind::Directory) => root
                .open_directory(AUTHORITY_DIRECTORY)
                .map_err(|_| StoreError("open existing authority layout"))?,
            None | Some(_) => return Err(StoreError("activated authority layout is absent")),
        };
        if authority
            .entry_kind(ROOT_FILE)
            .map_err(|_| StoreError("inspect activated authority root"))?
            != Some(EntryKind::RegularFile)
        {
            return Err(StoreError("activated authority root is absent or unsafe"));
        }
        let lock = authority
            .open_directory("lock")
            .map_err(|_| StoreError("open existing authority lock directory"))?;
        let tmp = authority
            .open_directory("tmp")
            .map_err(|_| StoreError("open existing authority temp directory"))?;
        let root_lock = create_or_open_lock(&lock, true)?;
        Ok(Self {
            bootstrap: root,
            authority,
            lock,
            tmp,
            root_lock,
            strict: true,
        })
    }

    pub(super) fn authority_activated(&self) -> Result<bool, StoreError> {
        Ok(self
            .authority
            .entry_kind(ROOT_FILE)
            .map_err(|_| StoreError("inspect authority root activation"))?
            .is_some()
            || self
                .authority
                .entry_kind(INIT_FILE)
                .map_err(|_| StoreError("inspect authority marker activation"))?
                .is_some())
    }

    pub(super) fn validate_temps(&self) -> Result<(), StoreError> {
        validate_temp_directory(&self.tmp)
    }

    pub(super) fn reconcile_temps(&self) -> Result<(), StoreError> {
        reconcile_temp_directory(&self.tmp, &self.authority)
    }

    pub(super) fn finish(self) -> Result<StoreLayout<'a>, StoreError> {
        let open_component = |name: &str, error| {
            if self.strict {
                self.authority
                    .open_directory(name)
                    .map_err(|_| StoreError(error))
            } else {
                self.authority
                    .create_directory(name)
                    .map_err(|_| StoreError(error))
            }
        };
        let objects = open_component("objects", "open authority objects directory")?;
        let keys = open_component("keys", "open authority keys directory")?;
        Ok(StoreLayout {
            bootstrap: self.bootstrap,
            authority: self.authority,
            lock: self.lock,
            tmp: self.tmp,
            objects,
            keys,
            root_lock: self.root_lock,
        })
    }
}

impl<'a> StoreLayout<'a> {
    pub(super) fn open(root: &'a TrustedDirectory) -> Result<Self, StoreError> {
        StoreLayoutLockScope::open(root)?.finish()
    }

    pub(super) fn semantic_preflight(
        &self,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<LockedClassification, StoreError> {
        self.validate_closed_layout()?;
        self.validate_temps()?;
        let legacy = LegacyObservation::capture(self.bootstrap)?;
        let root_kind = self
            .authority
            .entry_kind(ROOT_FILE)
            .map_err(|_| StoreError("inspect authority root"))?;
        let init_kind = self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect initialization marker"))?;

        let (authority_classification, root) = match (root_kind, init_kind) {
            (None, None) if self.keys_empty()? && self.objects_empty()? => {
                (BootstrapClassificationV1::FreshAbsent, None)
            }
            (None, Some(EntryKind::RegularFile)) if self.objects_empty()? => {
                self.validate_pending(bootstrap_home)?;
                (BootstrapClassificationV1::InitializationPending, None)
            }
            (Some(EntryKind::RegularFile), None | Some(EntryKind::RegularFile)) => {
                let root = self.read_existing_without_reconciliation(bootstrap_home)?;
                self.validate_matching_marker_if_present(&root)?;
                (BootstrapClassificationV1::ValidExisting, Some(root))
            }
            _ => return Err(StoreError("authority root and marker state is invalid")),
        };
        let classification = if legacy.has_artifact {
            BootstrapClassificationV1::UnsupportedLegacyState
        } else {
            authority_classification
        };
        Ok(LockedClassification {
            classification,
            authority_classification,
            legacy,
            root,
        })
    }

    pub(super) fn reconcile_after_preflight(&self, root: &StateRootV1) -> Result<(), StoreError> {
        self.reconcile_temps()?;
        self.remove_matching_marker(root)?;
        self.reconcile_key_files(root)?;
        self.reconcile_released_objects(root)?;
        self.validate_existing_objects(root, false)
    }

    pub(super) fn reconcile_after_preflight_v2(
        &self,
        root: &StateRootV2,
    ) -> Result<(), StoreError> {
        self.reconcile_temps()?;
        self.remove_matching_marker_v2(root)?;
        self.reconcile_key_files_v2(root)?;
        self.reconcile_released_objects_v2(root)?;
        self.validate_existing_objects_v2(root, false)
    }

    pub(super) fn reconcile_after_preflight_v3(
        &self,
        root: &StateRootV3,
    ) -> Result<(), StoreError> {
        self.reconcile_temps()?;
        self.remove_matching_marker_v3(root)?;
        self.reconcile_key_files_v3(root)?;
        // Locked preflight has authenticated the selected graph. Only release
        // recovery can change the object tree during this reconciliation.
        if self.bootstrap.current_owner.is_some()
            && !root.current_v31.seal.is_empty()
            && !root.object_index.values().any(|index| {
                matches!(
                    index.storage_state,
                    AuthorityObjectStorageStateV1::Released { .. }
                )
            })
        {
            return Ok(());
        }
        self.reconcile_released_objects_v2(&root.preserved_v2_view())?;
        self.validate_existing_objects_v3(root, false)
    }

    pub(super) fn validate_closed_layout(&self) -> Result<(), StoreError> {
        for entry in self
            .authority
            .entries()
            .map_err(|_| StoreError("enumerate authority layout"))?
        {
            let valid = matches!(
                (entry.name.as_str(), entry.kind),
                (
                    "lock"
                        | "tmp"
                        | "objects"
                        | "keys"
                        | "retained-worker-admission-v1"
                        | "dispatch-policy-commitment-v1"
                        | "agent-config-projection-v1",
                    EntryKind::Directory
                ) | (ROOT_FILE | INIT_FILE, EntryKind::RegularFile)
            );
            if !valid {
                return Err(StoreError("authority layout contains an unknown entry"));
            }
            self.authority
                .revalidate_entry(&entry)
                .map_err(|_| StoreError("authority layout entry changed"))?;
        }
        let lock_entries = self
            .lock
            .entries()
            .map_err(|_| StoreError("enumerate authority lock directory"))?;
        if lock_entries.len() != 1
            || lock_entries[0].name != ROOT_LOCK_FILE
            || lock_entries[0].kind != EntryKind::RegularFile
        {
            return Err(StoreError("authority lock directory is invalid"));
        }
        self.lock
            .revalidate_entry(&lock_entries[0])
            .map_err(|_| StoreError("authority root lock changed"))
    }

    pub(super) fn reconcile_temps(&self) -> Result<(), StoreError> {
        reconcile_temp_directory(&self.tmp, &self.authority)
    }

    pub(super) fn validate_temps(&self) -> Result<(), StoreError> {
        validate_temp_directory(&self.tmp)
    }

    pub(super) fn validate_pending(
        &self,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<(), StoreError> {
        let marker = self
            .authority
            .open_file(INIT_FILE)
            .map_err(|_| StoreError("open initialization marker"))?;
        let marker: AuthorityStoreInitializationV1 = canonical_json::from_slice(
            &marker
                .read_all()
                .map_err(|_| StoreError("read initialization marker"))?,
        )
        .map_err(|_| StoreError("decode initialization marker"))?;
        marker
            .validate()
            .map_err(|_| StoreError("validate initialization marker"))?;
        if &marker.bootstrap_home != bootstrap_home {
            return Err(StoreError("initialization marker home mismatch"));
        }
        let keys = self
            .keys
            .entries()
            .map_err(|_| StoreError("enumerate initialization keys"))?;
        if keys.len() > 1
            || keys
                .first()
                .is_some_and(|entry| entry.name != format!("{}.key", marker.initial_key_id))
        {
            return Err(StoreError("pending initialization key state is invalid"));
        }
        if let Some(entry) = keys.first() {
            if entry.kind != EntryKind::RegularFile {
                return Err(StoreError("pending initialization key is unsafe"));
            }
            self.keys
                .revalidate_entry(entry)
                .map_err(|_| StoreError("pending initialization key changed"))?;
            let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
                &self
                    .keys
                    .open_file(&entry.name)
                    .map_err(|_| StoreError("open pending initialization key"))?
                    .read_all()
                    .map_err(|_| StoreError("read pending initialization key"))?,
            )
            .map_err(|_| StoreError("decode pending initialization key"))?;
            if envelope.authority_store_id != marker.authority_store_id
                || envelope.key_id != marker.initial_key_id
                || envelope.created_at != marker.created_at
            {
                return Err(StoreError("pending initialization key identity mismatch"));
            }
        }
        Ok(())
    }

    pub(super) fn read_marker(&self) -> Result<AuthorityStoreInitializationV1, StoreError> {
        let marker = self
            .authority
            .open_file(INIT_FILE)
            .map_err(|_| StoreError("open initialization marker"))?;
        let marker: AuthorityStoreInitializationV1 = canonical_json::from_slice(
            &marker
                .read_all()
                .map_err(|_| StoreError("read initialization marker"))?,
        )
        .map_err(|_| StoreError("decode initialization marker"))?;
        marker
            .validate()
            .map_err(|_| StoreError("validate initialization marker"))?;
        Ok(marker)
    }

    pub(super) fn ensure_initial_key(
        &self,
        marker: &AuthorityStoreInitializationV1,
        nonce_bytes: [u8; 16],
        secret_key: [u8; 32],
    ) -> Result<(), BootstrapError> {
        let final_name = format!("{}.key", marker.initial_key_id);
        match self
            .keys
            .entry_kind(&final_name)
            .map_err(|_| BootstrapError("inspect initial commitment key"))?
        {
            None => {
                let envelope = AuthorityStoreCommitmentKeyFileV1 {
                    authority_store_id: marker.authority_store_id.clone(),
                    key_id: marker.initial_key_id.clone(),
                    created_at: marker.created_at.clone(),
                    secret_key,
                };
                let temp_name = TempNameV1::Key {
                    key_id: marker.initial_key_id.clone(),
                    nonce: nonce(nonce_bytes),
                }
                .file_name();
                let mut temp = self
                    .tmp
                    .create_file(&temp_name)
                    .map_err(|_| BootstrapError("create commitment key temp"))?;
                temp.write_all(
                    &envelope
                        .encode()
                        .map_err(|_| BootstrapError("encode commitment key"))?,
                )
                .map_err(|_| BootstrapError("write commitment key temp"))?;
                temp.sync()
                    .map_err(|_| BootstrapError("sync commitment key temp"))?;
                self.tmp
                    .rename_no_replace(&temp_name, temp, &self.keys, &final_name)
                    .map_err(|_| BootstrapError("publish commitment key"))?;
            }
            Some(EntryKind::RegularFile) => {}
            Some(_) => return Err(BootstrapError("initial commitment key is unsafe")),
        }
        let key = self
            .keys
            .open_file(&final_name)
            .map_err(|_| BootstrapError("open initial commitment key"))?;
        let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
            &key.read_all()
                .map_err(|_| BootstrapError("read initial commitment key"))?,
        )
        .map_err(|_| BootstrapError("decode initial commitment key"))?;
        if envelope.authority_store_id != marker.authority_store_id
            || envelope.key_id != marker.initial_key_id
            || envelope.created_at != marker.created_at
        {
            return Err(BootstrapError("initial commitment key identity mismatch"));
        }
        key.sync()
            .map_err(|_| BootstrapError("sync initial commitment key"))?;
        self.keys
            .sync()
            .map_err(|_| BootstrapError("sync commitment key directory"))
    }

    pub(super) fn publish_key_envelope(
        &self,
        envelope: &AuthorityStoreCommitmentKeyFileV1,
        nonce_bytes: [u8; 16],
    ) -> Result<(), BootstrapError> {
        let final_name = format!("{}.key", envelope.key_id);
        if self
            .keys
            .entry_kind(&final_name)
            .map_err(|_| BootstrapError("inspect commitment key target"))?
            .is_some()
        {
            return Err(BootstrapError("commitment key target already exists"));
        }
        let temp_name = TempNameV1::Key {
            key_id: envelope.key_id.clone(),
            nonce: nonce(nonce_bytes),
        }
        .file_name();
        let mut temp = self
            .tmp
            .create_file(&temp_name)
            .map_err(|_| BootstrapError("create commitment key temp"))?;
        temp.write_all(
            &envelope
                .encode()
                .map_err(|_| BootstrapError("encode commitment key"))?,
        )
        .map_err(|_| BootstrapError("write commitment key temp"))?;
        temp.sync()
            .map_err(|_| BootstrapError("sync commitment key temp"))?;
        self.tmp
            .rename_no_replace(&temp_name, temp, &self.keys, &final_name)
            .map_err(|_| BootstrapError("publish commitment key"))?;
        let published = self
            .keys
            .open_file(&final_name)
            .map_err(|_| BootstrapError("open published commitment key"))?;
        let decoded = AuthorityStoreCommitmentKeyFileV1::decode(
            &published
                .read_all()
                .map_err(|_| BootstrapError("read published commitment key"))?,
        )
        .map_err(|_| BootstrapError("decode published commitment key"))?;
        if decoded != *envelope {
            return Err(BootstrapError("published commitment key changed"));
        }
        published
            .sync()
            .map_err(|_| BootstrapError("sync published commitment key"))?;
        self.keys
            .sync()
            .map_err(|_| BootstrapError("sync commitment key directory"))
    }

    pub(super) fn read_existing_without_reconciliation(
        &self,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<StateRootV1, StoreError> {
        let root = self
            .authority
            .open_file(ROOT_FILE)
            .map_err(|_| StoreError("open state root"))?;
        let root: StateRootV1 = canonical_json::from_slice(
            &root.read_all().map_err(|_| StoreError("read state root"))?,
        )
        .map_err(|_| StoreError("decode state root"))?;
        root.validate()
            .map_err(|_| StoreError("validate state root"))?;
        if &root.bootstrap_home != bootstrap_home {
            return Err(StoreError("state root home mismatch"));
        }
        self.validate_existing_keys(&root)?;
        self.validate_existing_objects(&root, true)?;
        self.validate_reachable_objects(&root)?;
        Ok(root)
    }

    pub(super) fn read_existing_versioned_without_reconciliation(
        &self,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<VersionedStateRoot, StoreError> {
        self.read_checked_versioned_root_and_bytes(bootstrap_home)
            .map(|(root, _)| root)
    }

    pub(super) fn read_checked_versioned_root_and_bytes(
        &self,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<(VersionedStateRoot, Vec<u8>), StoreError> {
        let bytes = self.read_versioned_root_bytes()?;
        let root = self.open_checked_wire(&bytes)?;
        self.validate_checked_versioned_root(&root, bootstrap_home)?;
        Ok((root, bytes))
    }

    pub(super) fn read_versioned_root_bytes(&self) -> Result<Vec<u8>, StoreError> {
        let file = self
            .authority
            .open_file(ROOT_FILE)
            .map_err(|_| StoreError("open versioned state root"))?;
        file.read_all()
            .map_err(|_| StoreError("read versioned state root"))
    }

    pub(super) fn validate_checked_versioned_root(
        &self,
        root: &VersionedStateRoot,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<(), StoreError> {
        if root.bootstrap_home() != bootstrap_home {
            return Err(StoreError("versioned state root home mismatch"));
        }
        match root {
            VersionedStateRoot::V1(root) => {
                root.validate()
                    .map_err(|_| StoreError("validate versioned StateRootV1"))?;
            }
            VersionedStateRoot::V2(root) => {
                root.validate()
                    .map_err(|_| StoreError("validate versioned StateRootV2"))?;
            }
            VersionedStateRoot::V3(root) => {
                // open_current authenticated this exact canonical root.
                // Its transition owner checked semantic relations before
                // signing. Physical objects and keys remain mutable.
                if !self.bootstrap.current_only || root.current_v31.seal.is_empty() {
                    self.validate_v3_semantics_and_exact_history(root)?;
                }
            }
        }
        self.validate_versioned_store_files(root)
    }

    pub(super) fn validate_versioned_store_files(
        &self,
        root: &VersionedStateRoot,
    ) -> Result<(), StoreError> {
        match root {
            VersionedStateRoot::V1(root) => {
                self.validate_existing_keys(root)?;
                self.validate_existing_objects(root, true)?;
                self.validate_reachable_objects(root)?;
            }
            VersionedStateRoot::V2(root) => {
                self.validate_existing_keys_v2(root)?;
                self.validate_existing_objects_v2(root, true)?;
                self.validate_reachable_objects_v2(root)?;
            }
            VersionedStateRoot::V3(root) => {
                self.validate_existing_keys_v3(root)?;
                if let Some(owner) = &self.bootstrap.current_owner {
                    if !root.current_v31.seal.is_empty() {
                        return self.check_owner_files(root, owner);
                    }
                }
                if self.bootstrap.current_only {
                    return self.validate_reachable_objects_v3_with_external_start_ancestry(root);
                }
                let mut pending = PendingObjectReads::new();
                self.check_object_inventory(&root.object_index, true, true, Some(&mut pending))?;
                self.check_reachable_v3(root, false, Some(&mut pending), None, None)?;
                if !pending.is_empty() {
                    return Err(StoreError("indexed V3 object was not authenticated"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn read_greenfield_upgrade_root(
        &self,
        bootstrap_home: &crate::execution::agent_runtime::host_session_authority::schema::CanonicalDirectoryV1,
    ) -> Result<VersionedStateRoot, StoreError> {
        let file = self
            .authority
            .open_file(ROOT_FILE)
            .map_err(|_| StoreError("open greenfield upgrade root"))?;
        let bytes = file
            .read_all()
            .map_err(|_| StoreError("read greenfield upgrade root"))?;
        let root = self.open_current(
            VersionedStateRoot::decode(&bytes)
                .map_err(|_| StoreError("decode strict greenfield upgrade root"))?,
        )?;
        match &root {
            VersionedStateRoot::V1(root) => {
                root.validate()
                    .map_err(|_| StoreError("validate strict greenfield StateRootV1"))?;
                if &root.bootstrap_home != bootstrap_home {
                    return Err(StoreError("greenfield StateRootV1 home mismatch"));
                }
                self.validate_existing_keys(root)?;
                self.validate_existing_objects(root, true)?;
                self.validate_reachable_objects(root)?;
                self.validate_greenfield_upgrade_occupancy(
                    &root.authority_store_id,
                    &root.commitment_key_registry,
                )?;
                StateRootV2::try_from_greenfield_v1(root)
                    .map_err(|_| StoreError("UnsupportedNonGreenfieldRootV1"))?;
                self.validate_matching_marker_if_present(root)?;
            }
            VersionedStateRoot::V2(root) => {
                root.validate_greenfield()
                    .map_err(|_| StoreError("validate strict greenfield StateRootV2"))?;
                if &root.bootstrap_home != bootstrap_home {
                    return Err(StoreError("greenfield StateRootV2 home mismatch"));
                }
                self.validate_existing_keys_v2(root)?;
                self.validate_greenfield_upgrade_occupancy(
                    &root.authority_store_id,
                    &root.commitment_key_registry,
                )?;
                self.validate_matching_marker_if_present_v2(root)?;
            }
            VersionedStateRoot::V3(root) => {
                root.validate_greenfield()
                    .map_err(|_| StoreError("validate strict greenfield StateRootV3"))?;
                if &root.bootstrap_home != bootstrap_home {
                    return Err(StoreError("greenfield StateRootV3 home mismatch"));
                }
                self.validate_existing_keys_v3(root)?;
                self.validate_existing_objects_v3(root, true)?;
                self.validate_reachable_objects_v3(root)?;
                self.validate_greenfield_upgrade_occupancy(
                    &root.authority_store_id,
                    &root.commitment_key_registry,
                )?;
                self.validate_matching_marker_if_present_v3(root)?;
            }
        }
        Ok(root)
    }

    fn validate_greenfield_upgrade_occupancy(
        &self,
        authority_store_id: &str,
        registry: &std::collections::BTreeMap<String, AuthorityStoreCommitmentKeyV1>,
    ) -> Result<(), StoreError> {
        let keys = self
            .keys
            .entries()
            .map_err(|_| StoreError("enumerate greenfield upgrade keys"))?;
        for entry in keys {
            let key_id = entry
                .name
                .strip_suffix(".key")
                .ok_or(StoreError("UnsupportedNonGreenfieldRootV1"))?;
            let record = registry
                .get(key_id)
                .ok_or(StoreError("UnsupportedNonGreenfieldRootV1"))?;
            let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
                &self
                    .keys
                    .open_file(&entry.name)
                    .map_err(|_| StoreError("open greenfield upgrade key"))?
                    .read_all()
                    .map_err(|_| StoreError("read greenfield upgrade key"))?,
            )
            .map_err(|_| StoreError("decode greenfield upgrade key"))?;
            if envelope.authority_store_id != authority_store_id
                || envelope.key_id != record.key_id
                || envelope.created_at != record.created_at
            {
                return Err(StoreError("greenfield upgrade key identity mismatch"));
            }
        }
        for kind_entry in self
            .objects
            .entries()
            .map_err(|_| StoreError("enumerate greenfield upgrade object kinds"))?
        {
            if kind_entry.kind != EntryKind::Directory || kind_from_slug(&kind_entry.name).is_none()
            {
                return Err(StoreError("greenfield upgrade object kind is invalid"));
            }
            self.objects
                .revalidate_entry(&kind_entry)
                .map_err(|_| StoreError("greenfield upgrade object kind changed"))?;
            let kind = self
                .objects
                .open_directory(&kind_entry.name)
                .map_err(|_| StoreError("open greenfield upgrade object kind"))?;
            for version_entry in kind
                .entries()
                .map_err(|_| StoreError("enumerate greenfield upgrade object versions"))?
            {
                if version_entry.kind != EntryKind::Directory || version_entry.name != "v1" {
                    return Err(StoreError("greenfield upgrade object version is invalid"));
                }
                kind.revalidate_entry(&version_entry)
                    .map_err(|_| StoreError("greenfield upgrade object version changed"))?;
                let version = kind
                    .open_directory(&version_entry.name)
                    .map_err(|_| StoreError("open greenfield upgrade object version"))?;
                if !version
                    .entries()
                    .map_err(|_| StoreError("enumerate greenfield upgrade objects"))?
                    .is_empty()
                {
                    return Err(StoreError("UnsupportedNonGreenfieldRootV1"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_existing_keys_v2(&self, root: &StateRootV2) -> Result<(), StoreError> {
        self.validate_key_files(&root.authority_store_id, &root.commitment_key_registry)
    }

    fn validate_key_files(
        &self,
        store: &str,
        registry: &std::collections::BTreeMap<String, AuthorityStoreCommitmentKeyV1>,
    ) -> Result<(), StoreError> {
        let entries = self
            .keys
            .entries()
            .map_err(|_| StoreError("enumerate V2 commitment keys"))?;
        for entry in &entries {
            let key_id = entry
                .name
                .strip_suffix(".key")
                .ok_or(StoreError("commitment key filename is invalid"))?;
            validate_key_id(key_id)
                .map_err(|_| StoreError("commitment key filename is invalid"))?;
            if entry.kind != EntryKind::RegularFile {
                return Err(StoreError("commitment key entry is unsafe"));
            }
            self.keys
                .revalidate_entry(entry)
                .map_err(|_| StoreError("commitment key changed during validation"))?;
            let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
                &self
                    .keys
                    .open_file(&entry.name)
                    .map_err(|_| StoreError("open registered V2 commitment key"))?
                    .read_all()
                    .map_err(|_| StoreError("read registered V2 commitment key"))?,
            )
            .map_err(|_| StoreError("decode registered V2 commitment key"))?;
            if let Some(record) = registry.get(key_id) {
                if record.algorithm != AuthorityStoreCommitmentAlgorithmV1::HmacSha256
                    || envelope.authority_store_id != store
                    || envelope.authority_store_id != record.authority_store_id
                    || envelope.key_id != record.key_id
                    || envelope.created_at != record.created_at
                {
                    return Err(StoreError("registered V2 commitment key identity mismatch"));
                }
            } else if envelope.authority_store_id != store || envelope.key_id != key_id {
                return Err(StoreError(
                    "unregistered V2 commitment key identity mismatch",
                ));
            }
        }
        for record in registry.values() {
            let present = entries
                .iter()
                .any(|entry| entry.name == format!("{}.key", record.key_id));
            if record.state != AuthorityStoreCommitmentKeyStateV1::Retired && !present {
                return Err(StoreError("required V2 commitment key file is missing"));
            }
        }
        Ok(())
    }

    pub(super) fn validate_existing_keys_v3(&self, root: &StateRootV3) -> Result<(), StoreError> {
        self.validate_key_files(&root.authority_store_id, &root.commitment_key_registry)
    }

    pub(super) fn validate_root_candidate(&self, root: &StateRootV1) -> Result<(), StoreError> {
        root.validate()
            .map_err(|_| StoreError("validate proposed state root"))?;
        self.validate_existing_keys(root)?;
        self.validate_existing_objects(root, false)?;
        self.validate_reachable_objects(root)
    }

    pub(super) fn validate_root_candidate_v2(&self, root: &StateRootV2) -> Result<(), StoreError> {
        root.validate()
            .map_err(|_| StoreError("validate proposed V2 state root"))?;
        self.validate_existing_keys_v2(root)?;
        self.validate_existing_objects_v2(root, false)?;
        self.validate_reachable_objects_v2(root)
    }

    pub(super) fn validate_root_candidate_v3(&self, root: &StateRootV3) -> Result<(), StoreError> {
        // A scoped reader can omit another owner's archived edges. Publication
        // verifies every session, so hydrate every signed dependency first,
        // just as retained registration does. Keep the writer's projection intact.
        let mut complete;
        let root = if root.current_v31.branches.len() != root.current_v31.claims.len() {
            complete = root.clone();
            self.load_owner_claims(&mut complete, None)?;
            &complete
        } else {
            root
        };
        self.validate_v3_semantics_and_exact_history(root)?;
        self.validate_existing_keys_v3(root)?;
        self.validate_existing_objects_v3(root, false)?;
        self.validate_reachable_objects_v3_with_external_start_ancestry(root)
    }

    fn validate_v3_semantics_and_exact_history(
        &self,
        root: &StateRootV3,
    ) -> Result<(), StoreError> {
        super::super::super::facade::validate_v3_schema_and_exact_history_with_reader(
            root,
            |reference| {
                let bytes = self
                    .read_object_bytes(reference)
                    .map_err(|error| error.to_string())?;
                verify_object_bytes(self, root, reference, &bytes, None, false)
                    .map_err(|error| error.to_string())?;
                Ok(bytes)
            },
        )
        .map_err(|_| StoreError("authenticate complete V3 schema and exact authority history"))
    }

    pub(super) fn validate_existing_keys(&self, root: &StateRootV1) -> Result<(), StoreError> {
        let entries = self
            .keys
            .entries()
            .map_err(|_| StoreError("enumerate commitment keys"))?;
        for entry in &entries {
            let key_id = entry
                .name
                .strip_suffix(".key")
                .ok_or(StoreError("commitment key filename is invalid"))?;
            validate_key_id(key_id)
                .map_err(|_| StoreError("commitment key filename is invalid"))?;
            if entry.kind != EntryKind::RegularFile {
                return Err(StoreError("commitment key entry is unsafe"));
            }
            self.keys
                .revalidate_entry(entry)
                .map_err(|_| StoreError("commitment key changed during validation"))?;
            if let Some(record) = root.commitment_key_registry.get(key_id) {
                self.validate_key_envelope(root, record)?;
            } else {
                let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
                    &self
                        .keys
                        .open_file(&entry.name)
                        .map_err(|_| StoreError("open unregistered commitment key"))?
                        .read_all()
                        .map_err(|_| StoreError("read unregistered commitment key"))?,
                )
                .map_err(|_| StoreError("decode unregistered commitment key"))?;
                if envelope.authority_store_id != root.authority_store_id
                    || envelope.key_id != key_id
                {
                    return Err(StoreError("unregistered commitment key identity mismatch"));
                }
            }
        }
        for record in root.commitment_key_registry.values() {
            let present = entries
                .iter()
                .any(|entry| entry.name == format!("{}.key", record.key_id));
            if record.state != AuthorityStoreCommitmentKeyStateV1::Retired && !present {
                return Err(StoreError("required commitment key file is missing"));
            }
        }
        Ok(())
    }

    pub(super) fn reconcile_key_files(&self, root: &StateRootV1) -> Result<(), StoreError> {
        self.reconcile_key_registry(&root.commitment_key_registry)
    }

    pub(super) fn reconcile_key_files_v2(&self, root: &StateRootV2) -> Result<(), StoreError> {
        self.reconcile_key_registry(&root.commitment_key_registry)
    }

    pub(super) fn reconcile_key_files_v3(&self, root: &StateRootV3) -> Result<(), StoreError> {
        self.reconcile_key_registry(&root.commitment_key_registry)
    }

    fn reconcile_key_registry(
        &self,
        registry: &std::collections::BTreeMap<String, AuthorityStoreCommitmentKeyV1>,
    ) -> Result<(), StoreError> {
        for entry in self
            .keys
            .entries()
            .map_err(|_| StoreError("enumerate commitment keys for reconciliation"))?
        {
            let key_id = entry
                .name
                .strip_suffix(".key")
                .ok_or(StoreError("commitment key filename is invalid"))?;
            let remove = match registry.get(key_id) {
                None => true,
                Some(record) => record.state == AuthorityStoreCommitmentKeyStateV1::Retired,
            };
            if remove {
                self.keys
                    .unlink_file(&entry.name)
                    .map_err(|_| StoreError("remove non-authoritative commitment key"))?;
            }
        }
        Ok(())
    }

    pub(super) fn validate_key_envelope(
        &self,
        root: &StateRootV1,
        record: &AuthorityStoreCommitmentKeyV1,
    ) -> Result<(), StoreError> {
        let file = self
            .keys
            .open_file(&format!("{}.key", record.key_id))
            .map_err(|_| StoreError("open registered commitment key"))?;
        let envelope = AuthorityStoreCommitmentKeyFileV1::decode(
            &file
                .read_all()
                .map_err(|_| StoreError("read registered commitment key"))?,
        )
        .map_err(|_| StoreError("decode registered commitment key"))?;
        if record.algorithm != AuthorityStoreCommitmentAlgorithmV1::HmacSha256
            || envelope.authority_store_id != root.authority_store_id
            || envelope.authority_store_id != record.authority_store_id
            || envelope.key_id != record.key_id
            || envelope.created_at != record.created_at
        {
            return Err(StoreError("registered commitment key identity mismatch"));
        }
        Ok(())
    }

    pub(super) fn validate_existing_objects(
        &self,
        root: &StateRootV1,
        allow_released_copy: bool,
    ) -> Result<(), StoreError> {
        self.validate_existing_object_index(&root.object_index, allow_released_copy, false)
    }

    pub(super) fn validate_existing_objects_v2(
        &self,
        root: &StateRootV2,
        allow_released_copy: bool,
    ) -> Result<(), StoreError> {
        self.validate_existing_object_index(&root.object_index, allow_released_copy, false)
    }

    pub(super) fn validate_existing_objects_v3(
        &self,
        root: &StateRootV3,
        allow_released_copy: bool,
    ) -> Result<(), StoreError> {
        if self.bootstrap.current_only {
            return self.check_current_files(root, allow_released_copy);
        }
        self.validate_existing_object_index(&root.object_index, allow_released_copy, true)
    }

    fn validate_existing_object_index(
        &self,
        object_index: &std::collections::BTreeMap<String, AuthorityObjectIndexEntryV1>,
        allow_released_copy: bool,
        allow_v3_schema_versions: bool,
    ) -> Result<(), StoreError> {
        self.check_object_inventory(
            object_index,
            allow_released_copy,
            allow_v3_schema_versions,
            None,
        )
    }

    fn check_object_inventory(
        &self,
        object_index: &std::collections::BTreeMap<String, AuthorityObjectIndexEntryV1>,
        allow_released_copy: bool,
        allow_v3_schema_versions: bool,
        mut pending: Option<&mut PendingObjectReads>,
    ) -> Result<(), StoreError> {
        let mut present = std::collections::BTreeSet::new();
        for kind_entry in self
            .objects
            .entries()
            .map_err(|_| StoreError("enumerate object kinds"))?
        {
            if kind_entry.kind != EntryKind::Directory {
                return Err(StoreError("object kind entry is unsafe"));
            }
            let kind = kind_from_slug(&kind_entry.name)
                .ok_or(StoreError("object kind directory is unknown"))?;
            let kind_directory = self
                .objects
                .open_directory(&kind_entry.name)
                .map_err(|_| StoreError("open object kind directory"))?;
            self.objects
                .revalidate_entry(&kind_entry)
                .map_err(|_| StoreError("object kind directory changed"))?;
            for version_entry in kind_directory
                .entries()
                .map_err(|_| StoreError("enumerate object schema versions"))?
            {
                let object_schema_version = match version_entry.name.as_str() {
                    "v1" => 1,
                    "v2" if allow_v3_schema_versions
                        && matches!(
                            kind,
                            AuthorityObjectKindV1::ResumeHandle
                                | AuthorityObjectKindV1::TerminalHandoff
                                | AuthorityObjectKindV1::PostTurnProtocolEvent
                                | AuthorityObjectKindV1::PostTurnCompletion
                        ) =>
                    {
                        2
                    }
                    "v3" if allow_v3_schema_versions
                        && matches!(
                            kind,
                            AuthorityObjectKindV1::PostTurnCompletion
                                | AuthorityObjectKindV1::ResumeHandle
                        ) =>
                    {
                        3
                    }
                    "v4" if allow_v3_schema_versions
                        && kind == AuthorityObjectKindV1::PostTurnCompletion =>
                    {
                        4
                    }
                    _ => return Err(StoreError("object schema version directory is invalid")),
                };
                if version_entry.kind != EntryKind::Directory {
                    return Err(StoreError("object schema version directory is invalid"));
                }
                let version_directory = kind_directory
                    .open_directory(&version_entry.name)
                    .map_err(|_| StoreError("open object schema version directory"))?;
                kind_directory
                    .revalidate_entry(&version_entry)
                    .map_err(|_| StoreError("object schema version directory changed"))?;
                for object_entry in version_directory
                    .entries()
                    .map_err(|_| StoreError("enumerate typed objects"))?
                {
                    if object_entry.kind != EntryKind::RegularFile {
                        return Err(StoreError("typed object entry is unsafe"));
                    }
                    let ref_id = object_entry
                        .name
                        .strip_suffix(".obj")
                        .ok_or(StoreError("typed object filename is invalid"))?;
                    validate_ref_id(ref_id)
                        .map_err(|_| StoreError("typed object ref ID is invalid"))?;
                    let file = version_directory
                        .open_file_entry(&object_entry)
                        .map_err(|_| StoreError("typed object changed during validation"))?;
                    let index = object_index.get(ref_id);
                    let length = match (pending.as_deref_mut(), index) {
                        (Some(reads), Some(entry))
                            if !matches!(
                                entry.storage_state,
                                AuthorityObjectStorageStateV1::Released { .. }
                            ) =>
                        {
                            let size = file
                                .checked_size()
                                .map_err(|_| StoreError("stat typed object"))?;
                            reads.insert(ref_id.to_owned(), object_entry.clone());
                            size
                        }
                        _ => file
                            .read_all()
                            .map_err(|_| StoreError("read typed object"))?
                            .len() as u64,
                    };
                    if !present.insert(ref_id.to_string()) {
                        return Err(StoreError("typed object ref is duplicated"));
                    }
                    if let Some(index) = index {
                        let released = matches!(
                            index.storage_state,
                            AuthorityObjectStorageStateV1::Released { .. }
                        );
                        if index.object_kind != kind
                            || index.object_schema_version != object_schema_version
                            || (!released && index.byte_length != length)
                            || (released && !allow_released_copy)
                        {
                            return Err(StoreError("typed object index does not match file"));
                        }
                    }
                }
            }
        }
        for (ref_id, index) in object_index {
            let must_exist = !matches!(
                index.storage_state,
                AuthorityObjectStorageStateV1::Released { .. }
            );
            if present.contains(ref_id) != must_exist
                && !(allow_released_copy && !must_exist && present.contains(ref_id))
            {
                return Err(StoreError("typed object presence does not match root"));
            }
        }
        Ok(())
    }

    pub(super) fn reconcile_released_objects(&self, root: &StateRootV1) -> Result<(), StoreError> {
        self.reconcile_released_object_index(&root.object_index)
    }

    pub(super) fn reconcile_released_objects_v2(
        &self,
        root: &StateRootV2,
    ) -> Result<(), StoreError> {
        self.reconcile_released_object_index(&root.object_index)
    }

    fn reconcile_released_object_index(
        &self,
        object_index: &std::collections::BTreeMap<String, AuthorityObjectIndexEntryV1>,
    ) -> Result<(), StoreError> {
        for (ref_id, index) in object_index {
            if !matches!(
                index.storage_state,
                AuthorityObjectStorageStateV1::Released { .. }
            ) {
                continue;
            }
            let slug = kind_slug(index.object_kind);
            let Some(EntryKind::Directory) = self
                .objects
                .entry_kind(slug)
                .map_err(|_| StoreError("inspect released object kind"))?
            else {
                continue;
            };
            let kind = self
                .objects
                .open_directory(slug)
                .map_err(|_| StoreError("open released object kind"))?;
            let Some(EntryKind::Directory) = kind
                .entry_kind("v1")
                .map_err(|_| StoreError("inspect released object version"))?
            else {
                continue;
            };
            let version = kind
                .open_directory("v1")
                .map_err(|_| StoreError("open released object version"))?;
            let name = format!("{ref_id}.obj");
            if version
                .entry_kind(&name)
                .map_err(|_| StoreError("inspect released object copy"))?
                .is_some()
            {
                version
                    .unlink_file(&name)
                    .map_err(|_| StoreError("remove released object copy"))?;
            }
        }
        Ok(())
    }

    pub(super) fn validate_reachable_objects(&self, root: &StateRootV1) -> Result<(), StoreError> {
        let mut reachable = collect_reachable_objects(root)?;
        let mut pending = reachable.keys().cloned().collect::<Vec<_>>();
        let mut processed = std::collections::BTreeSet::new();
        let mut attach_contracts = std::collections::BTreeMap::new();
        let mut descriptors = std::collections::BTreeMap::new();
        let mut resume_handles = std::collections::BTreeMap::new();
        let mut retained_workers = std::collections::BTreeMap::new();
        let mut terminal_handoffs = std::collections::BTreeMap::new();
        while let Some(ref_id) = pending.pop() {
            if !processed.insert(ref_id.clone()) {
                continue;
            }
            let object = reachable
                .get(&ref_id)
                .cloned()
                .ok_or(StoreError("reachable object disappeared"))?;
            let index = root
                .object_index
                .get(&ref_id)
                .ok_or(StoreError("parent ref is absent from object index"))?;
            if index.object_kind != object.reference.object_kind
                || index.object_schema_version != object.reference.schema_version
            {
                return Err(StoreError("parent ref and object index disagree"));
            }
            if matches!(
                index.storage_state,
                AuthorityObjectStorageStateV1::Released { .. }
            ) {
                continue;
            }
            let bytes = self.read_object_bytes(&object.reference)?;
            verify_object_bytes(
                self,
                root,
                &object.reference,
                &bytes,
                object.context.as_ref(),
                true,
            )
            .map_err(|_| StoreError("parent-owned object commitment mismatch"))?;
            let before = reachable.len();
            match object.reference.object_kind {
                AuthorityObjectKindV1::HostAttachContract => {
                    let value: HostAttachContractHashInputV1 =
                        canonical_json::from_slice(&bytes)
                            .map_err(|_| StoreError("decode host attach contract graph"))?;
                    add_expected_ref(
                        &mut reachable,
                        &value.contract.descriptor_ref,
                        AuthorityObjectKindV1::AgentDescriptor,
                        None,
                    )?;
                    add_expected_ref(
                        &mut reachable,
                        &value.contract.policy_ref,
                        AuthorityObjectKindV1::Policy,
                        None,
                    )?;
                    if let Some(reference) = &value.contract.continuity_resume_handle_ref {
                        add_expected_ref(
                            &mut reachable,
                            reference,
                            AuthorityObjectKindV1::ResumeHandle,
                            None,
                        )?;
                    }
                    attach_contracts.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::RetainedWorker => {
                    let value: RetainedWorkerObjectHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode retained worker graph"))?;
                    for (reference, kind) in [
                        (
                            &value.descriptor_ref,
                            AuthorityObjectKindV1::AgentDescriptor,
                        ),
                        (
                            &value.resume_handle_ref,
                            AuthorityObjectKindV1::ResumeHandle,
                        ),
                        (&value.policy_ref, AuthorityObjectKindV1::Policy),
                    ] {
                        add_expected_ref(&mut reachable, reference, kind, None)?;
                    }
                    retained_workers.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::AgentDescriptor => {
                    let value: AgentDescriptorHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode agent descriptor graph"))?;
                    descriptors.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::ResumeHandle => {
                    let value: ResumeHandleHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode resume handle graph"))?;
                    resume_handles.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::TerminalHandoff => {
                    let value: TerminalHandoffHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode terminal handoff graph"))?;
                    terminal_handoffs.insert(ref_id.clone(), value);
                }
                _ => {}
            }
            if reachable.len() > before {
                pending.extend(
                    reachable
                        .keys()
                        .filter(|key| !processed.contains(*key))
                        .cloned(),
                );
            }
        }
        if reachable.len() != root.object_index.len() {
            return Err(StoreError("object index and parent reachability differ"));
        }
        self.validate_decoded_object_graphs(
            root,
            &attach_contracts,
            &descriptors,
            &resume_handles,
            &retained_workers,
            &terminal_handoffs,
        )?;
        Ok(())
    }

    pub(super) fn validate_reachable_objects_v2(
        &self,
        root: &StateRootV2,
    ) -> Result<(), StoreError> {
        let mut reachable = collect_reachable_objects_v2(root)?;
        let mut pending = reachable.keys().cloned().collect::<Vec<_>>();
        let mut processed = std::collections::BTreeSet::new();
        let mut attach_contracts = std::collections::BTreeMap::new();
        let mut descriptors = std::collections::BTreeMap::new();
        let mut resume_handles = std::collections::BTreeMap::new();
        let mut retained_workers = std::collections::BTreeMap::new();
        let mut terminal_handoffs = std::collections::BTreeMap::new();
        while let Some(ref_id) = pending.pop() {
            if !processed.insert(ref_id.clone()) {
                continue;
            }
            let object = reachable
                .get(&ref_id)
                .cloned()
                .ok_or(StoreError("V2 reachable object disappeared"))?;
            let index = root
                .object_index
                .get(&ref_id)
                .ok_or(StoreError("V2 parent ref is absent from object index"))?;
            if index.object_kind != object.reference.object_kind
                || index.object_schema_version != object.reference.schema_version
            {
                return Err(StoreError("V2 parent ref and object index disagree"));
            }
            if matches!(
                index.storage_state,
                AuthorityObjectStorageStateV1::Released { .. }
            ) {
                continue;
            }
            let bytes = self.read_object_bytes(&object.reference)?;
            verify_object_bytes(
                self,
                root,
                &object.reference,
                &bytes,
                object.context.as_ref(),
                true,
            )
            .map_err(|_| StoreError("V2 parent-owned object commitment mismatch"))?;
            let before = reachable.len();
            match object.reference.object_kind {
                AuthorityObjectKindV1::HostAttachContract => {
                    let value: HostAttachContractHashInputV1 =
                        canonical_json::from_slice(&bytes)
                            .map_err(|_| StoreError("decode V2 host attach contract graph"))?;
                    add_expected_ref(
                        &mut reachable,
                        &value.contract.descriptor_ref,
                        AuthorityObjectKindV1::AgentDescriptor,
                        None,
                    )?;
                    add_expected_ref(
                        &mut reachable,
                        &value.contract.policy_ref,
                        AuthorityObjectKindV1::Policy,
                        None,
                    )?;
                    if value.contract.continuity_resume_handle_ref.is_some() {
                        return Err(StoreError("A1.2a Start attach contract has a resume ref"));
                    }
                    attach_contracts.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::AgentDescriptor => {
                    let value: AgentDescriptorHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V2 agent descriptor graph"))?;
                    descriptors.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::RetainedWorker => {
                    let value: RetainedWorkerObjectHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V2 retained worker graph"))?;
                    for (reference, kind) in [
                        (
                            &value.descriptor_ref,
                            AuthorityObjectKindV1::AgentDescriptor,
                        ),
                        (
                            &value.resume_handle_ref,
                            AuthorityObjectKindV1::ResumeHandle,
                        ),
                        (&value.policy_ref, AuthorityObjectKindV1::Policy),
                    ] {
                        add_expected_ref(&mut reachable, reference, kind, None)?;
                    }
                    retained_workers.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::ResumeHandle => {
                    let value: ResumeHandleHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V2 resume handle graph"))?;
                    resume_handles.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::TerminalHandoff => {
                    let value: TerminalHandoffHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V2 terminal handoff graph"))?;
                    terminal_handoffs.insert(ref_id.clone(), value);
                }
                _ => {}
            }
            if reachable.len() > before {
                pending.extend(
                    reachable
                        .keys()
                        .filter(|key| !processed.contains(*key))
                        .cloned(),
                );
            }
        }
        if reachable.len() != root.object_index.len() {
            return Err(StoreError("V2 object index and parent reachability differ"));
        }
        for (ref_id, attach) in &attach_contracts {
            let descriptor = descriptors
                .get(&attach.contract.descriptor_ref.ref_id)
                .ok_or(StoreError("V2 attach descriptor is unreachable"))?;
            if descriptor.descriptor.backend_id != attach.contract.backend_id
                || descriptor.descriptor.protocol != attach.contract.protocol
                || descriptor.descriptor.execution_scope != attach.contract.execution_scope
            {
                return Err(StoreError("V2 attach contract and descriptor disagree"));
            }
            for intent in root
                .transition_intent_map
                .values()
                .filter(|intent| intent.host_attach_contract_ref.ref_id == *ref_id)
            {
                if attach.contract.descriptor_ref != intent.descriptor_ref
                    || attach.contract.continuity_resume_handle_ref.is_some()
                {
                    return Err(StoreError("V2 attach contract and Start intent disagree"));
                }
            }
        }
        for (ref_id, worker) in &retained_workers {
            let descriptor = descriptors
                .get(&worker.descriptor_ref.ref_id)
                .ok_or(StoreError("V2 retained descriptor is unreachable"))?;
            let resume = resume_handles
                .get(&worker.resume_handle_ref.ref_id)
                .ok_or(StoreError("V2 retained resume handle is unreachable"))?;
            if descriptor.descriptor.execution_scope != AgentExecutionScopeV1::World {
                return Err(StoreError("V2 retained descriptor is not world-scoped"));
            }
            validate_resume_identity(
                resume,
                &worker.orchestration_session_id,
                &worker.participant_id,
                &descriptor.descriptor.backend_id,
                &descriptor.descriptor.protocol,
            )?;
            let parents = root
                .session_namespace_map
                .values()
                .filter_map(|record| match record {
                    SessionNamespaceRecordV1::Authority(authority)
                        if authority
                            .retained_worker_refs
                            .iter()
                            .any(|reference| reference.ref_id == *ref_id) =>
                    {
                        Some(authority.as_ref())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            let [authority] = parents.as_slice() else {
                return Err(StoreError(
                    "V2 retained worker has no unique authority parent",
                ));
            };
            let registrations = root
                .retained_worker_registration_journal
                .values()
                .filter(|registration| registration.retained_worker_ref.ref_id == *ref_id)
                .collect::<Vec<_>>();
            let [registration] = registrations.as_slice() else {
                return Err(StoreError(
                    "V2 retained worker has no unique registration parent",
                ));
            };
            if worker.orchestration_session_id != authority.orchestration_session_id
                || worker.orchestration_session_id != registration.orchestration_session_id
                || worker.participant_id != registration.retained_participant_id
                || !authority
                    .authoritative_participant_lineage
                    .contains(&worker.participant_id)
                || authority.world_binding.as_ref() != Some(&worker.world_binding)
                || authority.current_policy_ref.as_ref() != Some(&worker.policy_ref)
                || worker.world_binding != registration.world_binding
                || worker.descriptor_ref != registration.descriptor_ref
                || worker.resume_handle_ref != registration.resume_handle_ref
                || worker.policy_ref != registration.current_policy_ref
            {
                return Err(StoreError(
                    "V2 retained object graph and authority disagree",
                ));
            }
        }
        for intent in root.transition_intent_map.values() {
            let terminal_ref = match &intent.state {
                HostSessionTransitionIntentStateV2::Rejected {
                    terminal_handoff_ref,
                    ..
                }
                | HostSessionTransitionIntentStateV2::Expired {
                    terminal_handoff_ref,
                    ..
                } => Some(terminal_handoff_ref),
                _ => match &intent.transport_payload_state {
                    HostSessionTransitionTransportPayloadStateV1::ReleaseEligible {
                        terminal_handoff_ref,
                    }
                    | HostSessionTransitionTransportPayloadStateV1::Released {
                        terminal_handoff_ref,
                        ..
                    } => Some(terminal_handoff_ref),
                    HostSessionTransitionTransportPayloadStateV1::Retained => None,
                },
            };
            if let Some(reference) = terminal_ref {
                let terminal = terminal_handoffs
                    .get(&reference.ref_id)
                    .ok_or(StoreError("V2 terminal handoff is unreachable"))?;
                validate_terminal_handoff_v2(intent, terminal)?;
            }
        }
        Ok(())
    }

    pub(super) fn validate_reachable_objects_v3(
        &self,
        root: &StateRootV3,
    ) -> Result<(), StoreError> {
        self.validate_reachable_objects_v3_with_mode(root, true)
    }

    pub(super) fn validate_reachable_objects_v3_with_external_start_ancestry(
        &self,
        root: &StateRootV3,
    ) -> Result<(), StoreError> {
        self.validate_reachable_objects_v3_with_mode(root, false)
    }

    fn validate_reachable_objects_v3_with_mode(
        &self,
        root: &StateRootV3,
        validate_start_ancestry: bool,
    ) -> Result<(), StoreError> {
        self.check_reachable_v3(root, validate_start_ancestry, None, None, None)
    }

    fn check_owner_files(&self, root: &StateRootV3, owner: &str) -> Result<(), StoreError> {
        let needed = Self::connected_owners(root, owner);
        if !root.session_namespace_map.contains_key(owner) {
            return Err(StoreError(MISSING_CURRENT_OWNER));
        }
        if root.retained_worker_registration_journal.is_empty()
            && root
                .session_namespace_map
                .keys()
                .all(|k| needed.contains(k))
        {
            return self.validate_reachable_objects_v3_with_external_start_ancestry(root);
        }
        // Project only physical dependencies. Registry and capacity readers
        // still receive the complete signed population and allocation rows.
        let mut view = root.clone();
        view.session_namespace_map.retain(|k, _| needed.contains(k));
        // This is the controller's physical closure. Selected Worker readers
        // open their exact registered edges with typed guards. Never infer a
        // release from an omitted physical edge. The signed population and
        // the complete authority used for admission remain untouched.
        for record in view.session_namespace_map.values_mut() {
            if let SessionNamespaceRecordV1::Authority(authority) = record {
                authority.retained_worker_refs.clear();
            }
        }
        view.transition_intent_map
            .retain(|_, v| needed.contains(&v.orchestration_session_id));
        view.application_journal
            .retain(|k, _| view.transition_intent_map.contains_key(k));
        view.successor_transition_intent_map
            .retain(|_, v| needed.contains(&v.orchestration_session_id));
        view.successor_application_journal
            .retain(|k, _| view.successor_transition_intent_map.contains_key(k));
        view.fork_successor_allocation_map.retain(|_, a| {
            needed.contains(&a.request.source_orchestration_session_id)
                || needed.contains(&a.request.target_orchestration_session_id)
        });
        self.check_reachable_v3(&view, false, None, None, Some(root))
    }

    fn check_reachable_v3(
        &self,
        root: &StateRootV3,
        validate_start_ancestry: bool,
        mut inventory: Option<&mut PendingObjectReads>,
        partition: Option<&mut std::collections::BTreeSet<String>>,
        selected_history: Option<&StateRootV3>,
    ) -> Result<(), StoreError> {
        let mut reachable = super::reachability::collect_reachable_objects_v3(root)?;
        let mut pending = reachable.keys().cloned().collect::<Vec<_>>();
        let mut processed = std::collections::BTreeSet::new();
        let mut attach_contracts = std::collections::BTreeMap::new();
        let mut descriptors = std::collections::BTreeMap::new();
        let mut policies = std::collections::BTreeMap::new();
        let mut resume_handles = std::collections::BTreeMap::new();
        let mut start_continuation_handles = std::collections::BTreeMap::new();
        let mut retained_workers = std::collections::BTreeMap::new();
        let mut terminal_handoffs_v1 = std::collections::BTreeMap::new();
        let mut terminal_handoffs_v2 = std::collections::BTreeMap::new();
        while let Some(ref_id) = pending.pop() {
            if !processed.insert(ref_id.clone()) {
                continue;
            }
            let object = reachable
                .get(&ref_id)
                .cloned()
                .ok_or(StoreError("V3 reachable object disappeared"))?;
            let index = root
                .object_index
                .get(&ref_id)
                .ok_or(StoreError("V3 parent ref is absent from object index"))?;
            if index.object_kind != object.reference.object_kind
                || index.object_schema_version != object.reference.schema_version
            {
                return Err(StoreError("V3 parent ref and object index disagree"));
            }
            if matches!(
                index.storage_state,
                AuthorityObjectStorageStateV1::Released { .. }
            ) {
                continue;
            }
            let bytes = if let Some(reads) = inventory.as_deref_mut() {
                let entry = reads
                    .remove(&ref_id)
                    .ok_or(StoreError("V3 object missing from inventory"))?;
                let version = self.object_version_directory(&object.reference)?;
                read_inventoried_object(
                    &version,
                    &entry,
                    &object.reference.ref_id,
                    index.byte_length,
                )?
            } else {
                self.read_object_bytes(&object.reference)?
            };
            if bytes.len() as u64 != index.byte_length {
                return Err(StoreError("current object size changed"));
            }
            verify_object_bytes(
                self,
                root,
                &object.reference,
                &bytes,
                object.context.as_ref(),
                true,
            )
            .map_err(|_| StoreError("V3 parent-owned object commitment mismatch"))?;
            let before = reachable.len();
            match object.reference.object_kind {
                AuthorityObjectKindV1::HostAttachContract => {
                    let value: HostAttachContractHashInputV1 =
                        canonical_json::from_slice(&bytes)
                            .map_err(|_| StoreError("decode V3 host attach contract graph"))?;
                    add_expected_ref(
                        &mut reachable,
                        &value.contract.descriptor_ref,
                        AuthorityObjectKindV1::AgentDescriptor,
                        None,
                    )?;
                    add_expected_ref(
                        &mut reachable,
                        &value.contract.policy_ref,
                        AuthorityObjectKindV1::Policy,
                        None,
                    )?;
                    if let Some(reference) = value.contract.continuity_resume_handle_ref.as_ref() {
                        add_expected_ref(
                            &mut reachable,
                            reference,
                            AuthorityObjectKindV1::ResumeHandle,
                            None,
                        )?;
                    }
                    attach_contracts.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::AgentDescriptor => {
                    let value: AgentDescriptorHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V3 agent descriptor graph"))?;
                    descriptors.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::Policy => {
                    let value: PolicyObjectHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V3 policy graph"))?;
                    policies.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::RetainedWorker => {
                    let value: RetainedWorkerObjectHashInputV1 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode V3 retained worker graph"))?;
                    for (reference, kind) in [
                        (
                            &value.descriptor_ref,
                            AuthorityObjectKindV1::AgentDescriptor,
                        ),
                        (
                            &value.resume_handle_ref,
                            AuthorityObjectKindV1::ResumeHandle,
                        ),
                        (&value.policy_ref, AuthorityObjectKindV1::Policy),
                    ] {
                        add_expected_ref(&mut reachable, reference, kind, None)?;
                    }
                    retained_workers.insert(ref_id.clone(), value);
                }
                AuthorityObjectKindV1::ResumeHandle => match object.reference.schema_version {
                    1 => {
                        let value: ResumeHandleHashInputV1 = canonical_json::from_slice(&bytes)
                            .map_err(|_| StoreError("decode V3 resume handle graph"))?;
                        resume_handles.insert(ref_id.clone(), value);
                    }
                    2 => {
                        let value: StartContinuationHandleHashInputV2 =
                            canonical_json::from_slice(&bytes).map_err(|_| {
                                StoreError("decode V3 Start continuation handle graph")
                            })?;
                        start_continuation_handles.insert(ref_id.clone(), crate::execution::agent_runtime::host_session_authority::start_continuity::DecodedStartContinuationHandleV1::V2(Box::new(value)));
                    }
                    3 => {
                        let value = crate::execution::agent_runtime::host_session_authority::start_continuity::decode_start_continuation_handle(&object.reference, &bytes)
                            .map_err(|_| StoreError("decode World Start continuation handle graph"))?;
                        start_continuation_handles.insert(ref_id.clone(), value);
                    }
                    _ => return Err(StoreError("decode V3 resume handle graph")),
                },
                AuthorityObjectKindV1::TerminalHandoff => {
                    match terminal_handoff_schema_version(&bytes)? {
                        1 => {
                            let value: TerminalHandoffHashInputV1 =
                                canonical_json::from_slice(&bytes)
                                    .map_err(|_| StoreError("decode V3 terminal handoff graph"))?;
                            terminal_handoffs_v1.insert(ref_id.clone(), value);
                        }
                        2 => {
                            let value: TerminalHandoffHashInputV2 =
                                canonical_json::from_slice(&bytes)
                                    .map_err(|_| StoreError("decode V3 terminal handoff graph"))?;
                            terminal_handoffs_v2.insert(ref_id.clone(), value);
                        }
                        _ => return Err(StoreError("decode V3 terminal handoff graph")),
                    }
                }
                AuthorityObjectKindV1::PostTurnCompletion => {
                    let protocol_event_ref = match object.reference.schema_version {
                        1 => {
                            let value: PostTurnCompletionHashInputV1 =
                                canonical_json::from_slice(&bytes).map_err(|_| {
                                    StoreError("decode V3 post-turn completion graph")
                                })?;
                            // Generic canonical digest dispatch supports both
                            // protocols. Preserve actual V1 event bytes as well
                            // as the V1 reference at the world completion join.
                            let event_bytes = self.read_object_bytes(&value.protocol_event_ref)?;
                            decode_world_post_turn_event_v1(
                                &value.protocol_event_ref,
                                &event_bytes,
                            )?;
                            Some(value.protocol_event_ref)
                        }
                        2 | 3 => {
                            #[cfg(target_os = "linux")]
                            {
                                let mut parents = root.successor_transition_intent_map.values().filter(|intent| {
                                    matches!(&intent.state, HostSessionTransitionIntentStateV3::Applied { post_turn, .. }
                                        if matches!(post_turn.as_ref(), HostSessionPostTurnApplicationV2::Applied { completion_ref, .. }
                                            if completion_ref.as_ref() == &object.reference))
                                });
                                let parent = parents.next().ok_or(StoreError(
                                    "V2 direct-host completion has no exact successor parent",
                                ))?;
                                if parents.next().is_some() {
                                    return Err(StoreError(
                                        "V2 direct-host completion has ambiguous successor parents",
                                    ));
                                }
                                let value = crate::execution::agent_runtime::host_session_authority::direct_host_resume::verify_direct_host_completed_join(
                                    root, parent, &object.reference,
                                    &mut |reference| {
                                        let bytes = self.read_object_bytes(reference)
                                            .map_err(|_| BootstrapError("read V2 direct-host graph object"))?;
                                        verify_object_bytes(self, root, reference, &bytes, None, true)?;
                                        Ok(bytes)
                                    },
                                ).map_err(|_| StoreError("V2 direct-host completion/native/history/handoff graph disagrees"))?;
                                if object.reference.schema_version == 3 {
                                    let completion: PostTurnCompletionHashInputV3 =
                                        canonical_json::from_slice(&bytes).map_err(|_| {
                                            StoreError("decode V3 direct-host completion graph")
                                        })?;
                                    if let Some(reference) = &completion.produced_resume_handle_ref
                                    {
                                        add_expected_ref(
                                            &mut reachable,
                                            reference,
                                            AuthorityObjectKindV1::ResumeHandle,
                                            None,
                                        )?;
                                    }
                                }
                                Some(value.protocol_event_ref)
                            }
                            #[cfg(not(target_os = "linux"))]
                            {
                                return Err(StoreError(
                                    "V2 direct-host Resume graph is unsupported on this platform",
                                ));
                            }
                        }
                        4 => {
                            #[cfg(target_os = "linux")]
                            {
                                let parents = root.successor_transition_intent_map.values().filter(|intent|
                                    matches!(&intent.state, HostSessionTransitionIntentStateV3::Applied { post_turn, .. }
                                        if matches!(post_turn.as_ref(), HostSessionPostTurnApplicationV2::Applied { completion_ref, .. }
                                            if completion_ref.as_ref() == &object.reference))).collect::<Vec<_>>();
                                let [parent] = parents.as_slice() else {
                                    return Err(StoreError(
                                        "World completion has no unique exact successor parent",
                                    ));
                                };
                                let completion = crate::execution::agent_runtime::host_session_authority::world_bound_controller::verify_world_controller_completed_join(
                                    // The file projection omits worker refs. Reconstruct the
                                    // authority revision against the unprojected signed lineage.
                                    selected_history.unwrap_or(root), parent, &object.reference,
                                    &mut |reference| {
                                        let bytes = self.read_object_bytes(reference).map_err(|_| BootstrapError::world_controller_source_guard())?;
                                        verify_object_bytes(self, root, reference, &bytes, None, true)?;
                                        Ok(bytes)
                                    },
                                ).map_err(|_| StoreError("World completion/native/history/handoff graph differs"))?;
                                if let Some(reference) = completion.produced_resume_handle_ref {
                                    add_expected_ref(
                                        &mut reachable,
                                        &reference,
                                        AuthorityObjectKindV1::ResumeHandle,
                                        None,
                                    )?;
                                }
                                None
                            }
                            #[cfg(not(target_os = "linux"))]
                            {
                                return Err(StoreError(
                                    "World completion graph is unsupported on this platform",
                                ));
                            }
                        }
                        _ => return Err(StoreError("unsupported V3 post-turn completion version")),
                    };
                    if let Some(protocol_event_ref) = protocol_event_ref {
                        add_expected_ref(
                            &mut reachable,
                            &protocol_event_ref,
                            AuthorityObjectKindV1::PostTurnProtocolEvent,
                            None,
                        )?;
                    }
                }
                _ => {}
            }
            if reachable.len() > before {
                pending.extend(
                    reachable
                        .keys()
                        .filter(|key| !processed.contains(*key))
                        .cloned(),
                );
            }
        }
        if let Some(ids) = partition {
            ids.extend(reachable.into_keys());
            return Ok(());
        }
        // The signer and complete publication check own global coverage.
        // Each selected edge above still requires its exact physical index.
        if selected_history.is_none() && reachable.len() != root.object_index.len() {
            return Err(StoreError("V3 object index and parent reachability differ"));
        }
        self.validate_decoded_object_graphs_v3(
            root,
            DecodedObjectGraphsV3 {
                attach_contracts: &attach_contracts,
                descriptors: &descriptors,
                policies: &policies,
                resume_handles: &resume_handles,
                start_continuation_handles: &start_continuation_handles,
                retained_workers: &retained_workers,
                terminal_handoffs_v1: &terminal_handoffs_v1,
                terminal_handoffs_v2: &terminal_handoffs_v2,
            },
            validate_start_ancestry,
        )?;
        Ok(())
    }

    fn validate_decoded_object_graphs(
        &self,
        root: &StateRootV1,
        attach_contracts: &std::collections::BTreeMap<String, HostAttachContractHashInputV1>,
        descriptors: &std::collections::BTreeMap<String, AgentDescriptorHashInputV1>,
        resume_handles: &std::collections::BTreeMap<String, ResumeHandleHashInputV1>,
        retained_workers: &std::collections::BTreeMap<String, RetainedWorkerObjectHashInputV1>,
        terminal_handoffs: &std::collections::BTreeMap<String, TerminalHandoffHashInputV1>,
    ) -> Result<(), StoreError> {
        for (ref_id, attach) in attach_contracts {
            let descriptor = descriptors
                .get(&attach.contract.descriptor_ref.ref_id)
                .ok_or(StoreError("attach contract descriptor is unreachable"))?;
            if descriptor.descriptor.backend_id != attach.contract.backend_id
                || descriptor.descriptor.protocol != attach.contract.protocol
                || descriptor.descriptor.execution_scope != attach.contract.execution_scope
            {
                return Err(StoreError("attach contract and descriptor disagree"));
            }
            for intent in root
                .transition_intent_map
                .values()
                .filter(|intent| intent.host_attach_contract_ref.ref_id == *ref_id)
            {
                if attach.contract.descriptor_ref != intent.descriptor_ref
                    || attach.contract.continuity_resume_handle_ref != intent.resume_handle_ref
                {
                    return Err(StoreError("attach contract and intent graph disagree"));
                }
                if let Some(reference) = &attach.contract.continuity_resume_handle_ref {
                    let resume = resume_handles
                        .get(&reference.ref_id)
                        .ok_or(StoreError("attach resume handle is unreachable"))?;
                    validate_resume_identity(
                        resume,
                        &intent.orchestration_session_id,
                        &intent.target_authoritative_participant_id,
                        &attach.contract.backend_id,
                        &attach.contract.protocol,
                    )?;
                }
            }
        }
        for (ref_id, worker) in retained_workers {
            let descriptor = descriptors
                .get(&worker.descriptor_ref.ref_id)
                .ok_or(StoreError("retained worker descriptor is unreachable"))?;
            let resume = resume_handles
                .get(&worker.resume_handle_ref.ref_id)
                .ok_or(StoreError("retained worker resume handle is unreachable"))?;
            validate_resume_identity(
                resume,
                &worker.orchestration_session_id,
                &worker.participant_id,
                &descriptor.descriptor.backend_id,
                &descriptor.descriptor.protocol,
            )?;
            let mut parent_count = 0_usize;
            for authority in root
                .session_namespace_map
                .values()
                .filter_map(|record| match record {
                    SessionNamespaceRecordV1::Authority(authority)
                        if authority
                            .retained_worker_refs
                            .iter()
                            .any(|reference| reference.ref_id == *ref_id) =>
                    {
                        Some(authority.as_ref())
                    }
                    _ => None,
                })
            {
                parent_count += 1;
                if worker.orchestration_session_id != authority.orchestration_session_id
                    || !authority
                        .authoritative_participant_lineage
                        .contains(&worker.participant_id)
                    || authority.world_binding.as_ref() != Some(&worker.world_binding)
                {
                    return Err(StoreError("retained worker and authority disagree"));
                }
            }
            if parent_count == 0 {
                return Err(StoreError("retained worker has no authority parent"));
            }
        }
        for authority in root
            .session_namespace_map
            .values()
            .filter_map(|record| match record {
                SessionNamespaceRecordV1::Authority(authority) => Some(authority.as_ref()),
                _ => None,
            })
        {
            for reference in &authority.internal_resume_handle_refs {
                let resume = resume_handles
                    .get(&reference.ref_id)
                    .ok_or(StoreError("authority resume handle is unreachable"))?;
                if resume.orchestration_session_id != authority.orchestration_session_id
                    || !authority
                        .authoritative_participant_lineage
                        .contains(&resume.participant_id)
                {
                    return Err(StoreError("authority resume identity disagrees"));
                }
                let attach = authority
                    .host_attach_contract_ref
                    .as_ref()
                    .and_then(|attach_ref| attach_contracts.get(&attach_ref.ref_id))
                    .filter(|attach| {
                        attach.contract.continuity_resume_handle_ref.as_ref() == Some(reference)
                    });
                let worker = retained_workers
                    .values()
                    .find(|worker| worker.resume_handle_ref == *reference);
                match (attach, worker) {
                    (Some(attach), _) => validate_resume_identity(
                        resume,
                        &authority.orchestration_session_id,
                        &resume.participant_id,
                        &attach.contract.backend_id,
                        &attach.contract.protocol,
                    )?,
                    (None, Some(worker)) => {
                        let descriptor = descriptors
                            .get(&worker.descriptor_ref.ref_id)
                            .ok_or(StoreError("resume owner descriptor is unreachable"))?;
                        validate_resume_identity(
                            resume,
                            &authority.orchestration_session_id,
                            &worker.participant_id,
                            &descriptor.descriptor.backend_id,
                            &descriptor.descriptor.protocol,
                        )?;
                    }
                    (None, None) => {
                        return Err(StoreError("authority resume handle has no semantic owner"))
                    }
                }
            }
        }
        for intent in root.transition_intent_map.values() {
            let terminal_ref = match &intent.state {
                HostSessionTransitionIntentStateV1::Rejected {
                    terminal_handoff_ref,
                    ..
                }
                | HostSessionTransitionIntentStateV1::Expired {
                    terminal_handoff_ref,
                    ..
                } => Some(terminal_handoff_ref),
                HostSessionTransitionIntentStateV1::Issued
                | HostSessionTransitionIntentStateV1::Claimed { .. }
                | HostSessionTransitionIntentStateV1::Applied { .. } => {
                    match &intent.transport_payload_state {
                        HostSessionTransitionTransportPayloadStateV1::ReleaseEligible {
                            terminal_handoff_ref,
                        }
                        | HostSessionTransitionTransportPayloadStateV1::Released {
                            terminal_handoff_ref,
                            ..
                        } => Some(terminal_handoff_ref),
                        HostSessionTransitionTransportPayloadStateV1::Retained => None,
                    }
                }
            };
            if let Some(reference) = terminal_ref {
                let terminal = terminal_handoffs
                    .get(&reference.ref_id)
                    .ok_or(StoreError("terminal handoff is unreachable"))?;
                validate_terminal_handoff(intent, terminal)?;
            }
        }
        Ok(())
    }

    fn validate_decoded_object_graphs_v3(
        &self,
        root: &StateRootV3,
        graphs: DecodedObjectGraphsV3<'_>,
        validate_start_ancestry: bool,
    ) -> Result<(), StoreError> {
        for allocation in root.fork_successor_allocation_map.values() {
            let source_ref = allocation
                .source_authority_before
                .host_attach_contract_ref
                .as_ref()
                .ok_or(StoreError(
                    "fork successor source attach contract is absent",
                ))?;
            let target_ref = allocation
                .target_authority
                .host_attach_contract_ref
                .as_ref()
                .ok_or(StoreError(
                    "fork successor target attach contract is absent",
                ))?;
            let source_attach =
                graphs
                    .attach_contracts
                    .get(&source_ref.ref_id)
                    .ok_or(StoreError(
                        "fork successor source attach contract is unreachable",
                    ))?;
            let target_attach =
                graphs
                    .attach_contracts
                    .get(&target_ref.ref_id)
                    .ok_or(StoreError(
                        "fork successor target attach contract is unreachable",
                    ))?;
            validate_fork_successor_attach_semantics(source_attach, target_attach).map_err(
                |_| StoreError("fork successor attach capability or transformation is invalid"),
            )?;
        }
        for (ref_id, attach) in graphs.attach_contracts {
            let descriptor = graphs
                .descriptors
                .get(&attach.contract.descriptor_ref.ref_id)
                .ok_or(StoreError("V3 attach descriptor is unreachable"))?;
            if descriptor.descriptor.backend_id != attach.contract.backend_id
                || descriptor.descriptor.protocol != attach.contract.protocol
                || descriptor.descriptor.execution_scope != attach.contract.execution_scope
            {
                return Err(StoreError("V3 attach contract and descriptor disagree"));
            }
            for intent in root
                .transition_intent_map
                .values()
                .filter(|intent| intent.host_attach_contract_ref.ref_id == *ref_id)
            {
                if attach.contract.descriptor_ref != intent.descriptor_ref
                    || attach.contract.continuity_resume_handle_ref != intent.resume_handle_ref
                {
                    return Err(StoreError(
                        "V3 preserved Start attach contract and intent graph disagree",
                    ));
                }
                if let Some(reference) = &attach.contract.continuity_resume_handle_ref {
                    let resume = graphs
                        .resume_handles
                        .get(&reference.ref_id)
                        .ok_or(StoreError(
                            "V3 preserved Start resume handle is unreachable",
                        ))?;
                    validate_resume_identity(
                        resume,
                        &intent.orchestration_session_id,
                        &intent.target_authoritative_participant_id,
                        &attach.contract.backend_id,
                        &attach.contract.protocol,
                    )?;
                }
            }
            for intent in root
                .successor_transition_intent_map
                .values()
                .filter(|intent| intent.host_attach_contract_ref.ref_id == *ref_id)
            {
                if attach.contract.descriptor_ref != intent.descriptor_ref {
                    return Err(StoreError(
                        "V3 attach contract and successor intent graph disagree",
                    ));
                }
                let Some(source_participant_id) =
                    intent.source_authoritative_participant_id.as_ref()
                else {
                    return Err(StoreError(
                        "V3 successor intent is missing its source participant",
                    ));
                };
                if let Some(reference) = &attach.contract.continuity_resume_handle_ref {
                    validate_resume_identity_v3(
                        reference,
                        graphs.resume_handles,
                        graphs.start_continuation_handles,
                        &intent.orchestration_session_id,
                        source_participant_id,
                        &attach.contract.backend_id,
                        &attach.contract.protocol,
                    )?;
                }
                if let Some(reference) = &intent.resume_handle_ref {
                    validate_resume_identity_v3(
                        reference,
                        graphs.resume_handles,
                        graphs.start_continuation_handles,
                        &intent.orchestration_session_id,
                        source_participant_id,
                        &attach.contract.backend_id,
                        &attach.contract.protocol,
                    )?;
                }
            }
        }
        for (ref_id, worker) in graphs.retained_workers {
            let descriptor = graphs
                .descriptors
                .get(&worker.descriptor_ref.ref_id)
                .ok_or(StoreError("V3 retained descriptor is unreachable"))?;
            let resume = graphs
                .resume_handles
                .get(&worker.resume_handle_ref.ref_id)
                .ok_or(StoreError("V3 retained resume handle is unreachable"))?;
            if descriptor.descriptor.execution_scope != AgentExecutionScopeV1::World {
                return Err(StoreError("V3 retained descriptor is not world-scoped"));
            }
            validate_resume_identity(
                resume,
                &worker.orchestration_session_id,
                &worker.participant_id,
                &descriptor.descriptor.backend_id,
                &descriptor.descriptor.protocol,
            )?;
            let parents = root
                .session_namespace_map
                .values()
                .filter_map(|record| match record {
                    SessionNamespaceRecordV1::Authority(authority)
                        if authority
                            .retained_worker_refs
                            .iter()
                            .any(|reference| reference.ref_id == *ref_id) =>
                    {
                        Some(authority.as_ref())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            let [authority] = parents.as_slice() else {
                return Err(StoreError(
                    "V3 retained worker has no unique authority parent",
                ));
            };
            let registrations = root
                .retained_worker_registration_journal
                .values()
                .filter(|registration| registration.retained_worker_ref.ref_id == *ref_id)
                .collect::<Vec<_>>();
            let [registration] = registrations.as_slice() else {
                return Err(StoreError(
                    "V3 retained worker has no unique registration parent",
                ));
            };
            // The exact registration still binds the worker's original policy
            // and World when the session has since retired that physical World.
            let replaced_world = authority.world_binding.as_ref().is_some_and(|current| {
                super::super::super::repl_world_replacement::physically_superseded(
                    root,
                    &authority.orchestration_session_id,
                    &worker.world_binding,
                    current,
                )
            });
            if worker.orchestration_session_id != authority.orchestration_session_id
                || worker.orchestration_session_id != registration.orchestration_session_id
                || worker.participant_id != registration.retained_participant_id
                || !authority
                    .authoritative_participant_lineage
                    .contains(&worker.participant_id)
                || (!replaced_world
                    && (authority.world_binding.as_ref() != Some(&worker.world_binding)
                        || authority.current_policy_ref.as_ref() != Some(&worker.policy_ref)))
                || worker.world_binding != registration.world_binding
                || worker.descriptor_ref != registration.descriptor_ref
                || worker.resume_handle_ref != registration.resume_handle_ref
                || worker.policy_ref != registration.current_policy_ref
            {
                return Err(StoreError(
                    "V3 retained object graph and authority disagree",
                ));
            }
        }
        for authority in root
            .session_namespace_map
            .values()
            .filter_map(|record| match record {
                SessionNamespaceRecordV1::Authority(authority) => Some(authority.as_ref()),
                _ => None,
            })
        {
            let handles = root
                .current_v31
                .claims
                .get(&authority.orchestration_session_id)
                .map_or(&authority.internal_resume_handle_refs, |deps| {
                    &deps.live_handles
                });
            for reference in handles {
                if matches!(reference.schema_version, 2 | 3) {
                    let start = graphs
                        .start_continuation_handles
                        .get(&reference.ref_id)
                        .ok_or(StoreError(
                            "V3 authority Start continuation handle is unreachable",
                        ))?;
                    if start.orchestration_session_id != authority.orchestration_session_id
                        || !authority
                            .authoritative_participant_lineage
                            .contains(&start.participant_id)
                        || start.authority_store_id != root.authority_store_id
                        || start.world_controller().is_some_and(|world| {
                            authority.world_binding.as_ref() != Some(&world.world_binding)
                        })
                    {
                        return Err(StoreError(
                            "V3 Start continuation identity disagrees with authority",
                        ));
                    }
                    continue;
                }
                let resume = graphs
                    .resume_handles
                    .get(&reference.ref_id)
                    .ok_or(StoreError("V3 authority resume handle is unreachable"))?;
                if resume.orchestration_session_id != authority.orchestration_session_id
                    || !authority
                        .authoritative_participant_lineage
                        .contains(&resume.participant_id)
                {
                    return Err(StoreError("V3 authority resume identity disagrees"));
                }
                let attach = authority
                    .host_attach_contract_ref
                    .as_ref()
                    .and_then(|attach_ref| graphs.attach_contracts.get(&attach_ref.ref_id))
                    .filter(|attach| {
                        attach.contract.continuity_resume_handle_ref.as_ref() == Some(reference)
                    });
                let worker = graphs
                    .retained_workers
                    .values()
                    .find(|worker| worker.resume_handle_ref == *reference);
                match (attach, worker) {
                    (Some(attach), _) => validate_resume_identity(
                        resume,
                        &authority.orchestration_session_id,
                        &resume.participant_id,
                        &attach.contract.backend_id,
                        &attach.contract.protocol,
                    )?,
                    (None, Some(worker)) => {
                        let descriptor = graphs
                            .descriptors
                            .get(&worker.descriptor_ref.ref_id)
                            .ok_or(StoreError("V3 resume owner descriptor is unreachable"))?;
                        validate_resume_identity(
                            resume,
                            &authority.orchestration_session_id,
                            &worker.participant_id,
                            &descriptor.descriptor.backend_id,
                            &descriptor.descriptor.protocol,
                        )?;
                    }
                    (None, None) => {}
                }
            }
        }
        if validate_start_ancestry {
            validate_start_continuation_graphs_v3(root, &graphs)?;
        }
        for intent in root.transition_intent_map.values() {
            let terminal_ref = match &intent.state {
                HostSessionTransitionIntentStateV2::Rejected {
                    terminal_handoff_ref,
                    ..
                }
                | HostSessionTransitionIntentStateV2::Expired {
                    terminal_handoff_ref,
                    ..
                } => Some(terminal_handoff_ref),
                HostSessionTransitionIntentStateV2::Issued
                | HostSessionTransitionIntentStateV2::Claimed { .. }
                | HostSessionTransitionIntentStateV2::Applied { .. } => {
                    match &intent.transport_payload_state {
                        HostSessionTransitionTransportPayloadStateV1::ReleaseEligible {
                            terminal_handoff_ref,
                        }
                        | HostSessionTransitionTransportPayloadStateV1::Released {
                            terminal_handoff_ref,
                            ..
                        } => Some(terminal_handoff_ref),
                        HostSessionTransitionTransportPayloadStateV1::Retained => None,
                    }
                }
            };
            if let Some(reference) = terminal_ref {
                let terminal = terminal_handoff_graph(
                    reference,
                    graphs.terminal_handoffs_v1,
                    graphs.terminal_handoffs_v2,
                )?;
                validate_terminal_handoff_preserved_start_v3(intent, terminal)?;
            }
        }
        for intent in root.successor_transition_intent_map.values() {
            let terminal_ref = match &intent.state {
                HostSessionTransitionIntentStateV3::Rejected {
                    terminal_handoff_ref,
                    ..
                }
                | HostSessionTransitionIntentStateV3::Expired {
                    terminal_handoff_ref,
                    ..
                } => Some(terminal_handoff_ref),
                HostSessionTransitionIntentStateV3::Issued
                | HostSessionTransitionIntentStateV3::Claimed { .. }
                | HostSessionTransitionIntentStateV3::Applied { .. } => {
                    match &intent.transport_payload_state {
                        HostSessionTransitionTransportPayloadStateV1::ReleaseEligible {
                            terminal_handoff_ref,
                        }
                        | HostSessionTransitionTransportPayloadStateV1::Released {
                            terminal_handoff_ref,
                            ..
                        } => Some(terminal_handoff_ref),
                        HostSessionTransitionTransportPayloadStateV1::Retained => None,
                    }
                }
            };
            if let Some(reference) = terminal_ref {
                let terminal = terminal_handoff_graph(
                    reference,
                    graphs.terminal_handoffs_v1,
                    graphs.terminal_handoffs_v2,
                )?;
                validate_terminal_handoff_v3(intent, terminal)?;
            }
        }
        Ok(())
    }

    fn object_version_directory(
        &self,
        reference: &AuthorityObjectRefV1,
    ) -> Result<TrustedDirectory, StoreError> {
        let kind = self
            .objects
            .open_directory(kind_slug(reference.object_kind))
            .map_err(|_| StoreError("open parent-owned object kind"))?;
        kind.open_directory(&format!("v{}", reference.schema_version))
            .map_err(|_| StoreError("open parent-owned object version"))
    }

    pub(super) fn read_object_bytes(
        &self,
        reference: &AuthorityObjectRefV1,
    ) -> Result<Vec<u8>, StoreError> {
        let version = self.object_version_directory(reference)?;
        version
            .open_file(&format!("{}.obj", reference.ref_id))
            .map_err(|_| StoreError("open parent-owned object"))?
            .read_all()
            .map_err(|_| StoreError("read parent-owned object"))
    }

    pub(super) fn remove_matching_marker(&self, root: &StateRootV1) -> Result<(), StoreError> {
        match self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect committed initialization marker"))?
        {
            None => Ok(()),
            Some(EntryKind::RegularFile) => {
                self.validate_matching_marker_if_present(root)?;
                self.authority
                    .unlink_file(INIT_FILE)
                    .map_err(|_| StoreError("remove committed initialization marker"))
            }
            Some(_) => Err(StoreError("committed initialization marker is unsafe")),
        }
    }

    pub(super) fn validate_matching_marker_if_present(
        &self,
        root: &StateRootV1,
    ) -> Result<(), StoreError> {
        match self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect committed initialization marker"))?
        {
            None => Ok(()),
            Some(EntryKind::RegularFile) => {
                let marker = self.read_marker()?;
                let key = root
                    .commitment_key_registry
                    .get(&marker.initial_key_id)
                    .ok_or(StoreError("initial commitment key is absent from root"))?;
                if marker.authority_store_id != root.authority_store_id
                    || marker.bootstrap_home != root.bootstrap_home
                    || marker.created_at != key.created_at
                    || marker.created_at != root.greenfield_namespace_certificate.certified_at
                {
                    return Err(StoreError("committed initialization marker mismatch"));
                }
                Ok(())
            }
            Some(_) => Err(StoreError("committed initialization marker is unsafe")),
        }
    }

    pub(super) fn validate_matching_marker_if_present_v2(
        &self,
        root: &StateRootV2,
    ) -> Result<(), StoreError> {
        match self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect committed V2 initialization marker"))?
        {
            None => Ok(()),
            Some(EntryKind::RegularFile) => {
                let marker = self.read_marker()?;
                let key = root
                    .commitment_key_registry
                    .get(&marker.initial_key_id)
                    .ok_or(StoreError("initial commitment key is absent from V2 root"))?;
                if marker.authority_store_id != root.authority_store_id
                    || marker.bootstrap_home != root.bootstrap_home
                    || marker.created_at != key.created_at
                    || marker.created_at != root.greenfield_namespace_certificate.certified_at
                {
                    return Err(StoreError("committed V2 initialization marker mismatch"));
                }
                Ok(())
            }
            Some(_) => Err(StoreError("committed V2 initialization marker is unsafe")),
        }
    }

    pub(super) fn remove_matching_marker_v2(&self, root: &StateRootV2) -> Result<(), StoreError> {
        self.validate_matching_marker_if_present_v2(root)?;
        if self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect V2 initialization marker for removal"))?
            .is_some()
        {
            self.authority
                .unlink_file(INIT_FILE)
                .map_err(|_| StoreError("remove committed V2 initialization marker"))?;
        }
        Ok(())
    }

    pub(super) fn validate_matching_marker_if_present_v3(
        &self,
        root: &StateRootV3,
    ) -> Result<(), StoreError> {
        if self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect committed V3 initialization marker"))?
            .is_none()
        {
            return Ok(());
        }
        self.validate_matching_marker_if_present_v2(&root.preserved_v2_view())
    }

    pub(super) fn remove_matching_marker_v3(&self, root: &StateRootV3) -> Result<(), StoreError> {
        self.validate_matching_marker_if_present_v3(root)?;
        if self
            .authority
            .entry_kind(INIT_FILE)
            .map_err(|_| StoreError("inspect V3 initialization marker for removal"))?
            .is_some()
        {
            self.authority
                .unlink_file(INIT_FILE)
                .map_err(|_| StoreError("remove committed V3 initialization marker"))?;
        }
        Ok(())
    }

    pub(super) fn keys_empty(&self) -> Result<bool, StoreError> {
        self.keys
            .entries()
            .map(|entries| entries.is_empty())
            .map_err(|_| StoreError("enumerate authority keys"))
    }

    pub(super) fn objects_empty(&self) -> Result<bool, StoreError> {
        self.objects
            .entries()
            .map(|entries| entries.is_empty())
            .map_err(|_| StoreError("enumerate authority objects"))
    }
}

pub(super) fn validate_resume_identity(
    resume: &ResumeHandleHashInputV1,
    session_id: &str,
    participant_id: &str,
    backend_id: &str,
    protocol: &str,
) -> Result<(), StoreError> {
    if resume.orchestration_session_id != session_id
        || resume.participant_id != participant_id
        || resume.backend_id != backend_id
        || resume.protocol != protocol
    {
        Err(StoreError(
            "resume handle identity disagrees with parent graph",
        ))
    } else {
        Ok(())
    }
}

struct DecodedObjectGraphsV3<'a> {
    attach_contracts: &'a std::collections::BTreeMap<String, HostAttachContractHashInputV1>,
    descriptors: &'a std::collections::BTreeMap<String, AgentDescriptorHashInputV1>,
    policies: &'a std::collections::BTreeMap<String, PolicyObjectHashInputV1>,
    resume_handles: &'a std::collections::BTreeMap<String, ResumeHandleHashInputV1>,
    start_continuation_handles:
        &'a std::collections::BTreeMap<String, crate::execution::agent_runtime::host_session_authority::start_continuity::DecodedStartContinuationHandleV1>,
    retained_workers: &'a std::collections::BTreeMap<String, RetainedWorkerObjectHashInputV1>,
    terminal_handoffs_v1: &'a std::collections::BTreeMap<String, TerminalHandoffHashInputV1>,
    terminal_handoffs_v2: &'a std::collections::BTreeMap<String, TerminalHandoffHashInputV2>,
}

fn validate_resume_identity_v3(
    reference: &AuthorityObjectRefV1,
    resume_handles: &std::collections::BTreeMap<String, ResumeHandleHashInputV1>,
    start_continuation_handles: &std::collections::BTreeMap<
        String,
        crate::execution::agent_runtime::host_session_authority::start_continuity::DecodedStartContinuationHandleV1,
    >,
    orchestration_session_id: &str,
    participant_id: &str,
    backend_id: &str,
    protocol: &str,
) -> Result<(), StoreError> {
    match reference.schema_version {
        1 => {
            let resume = resume_handles
                .get(&reference.ref_id)
                .ok_or(StoreError("V3 successor resume handle is unreachable"))?;
            validate_resume_identity(
                resume,
                orchestration_session_id,
                participant_id,
                backend_id,
                protocol,
            )
        }
        2 | 3 => {
            let resume = start_continuation_handles
                .get(&reference.ref_id)
                .ok_or(StoreError(
                    "V3 successor Start continuation handle is unreachable",
                ))?;
            if resume.orchestration_session_id != orchestration_session_id
                || resume.participant_id != participant_id
                || resume.backend_id != backend_id
                || resume.protocol != protocol
                || !matches!(resume.state, StartContinuationHandleStateV2::Settled { .. })
            {
                return Err(StoreError(
                    "Start continuation handle identity disagrees with successor graph",
                ));
            }
            Ok(())
        }
        _ => Err(StoreError("V3 successor resume handle schema is invalid")),
    }
}

fn validate_start_continuation_graphs_v3(
    root: &StateRootV3,
    graphs: &DecodedObjectGraphsV3<'_>,
) -> Result<(), StoreError> {
    for authority in root
        .session_namespace_map
        .values()
        .filter_map(|record| match record {
            SessionNamespaceRecordV1::Authority(authority) => Some(authority.as_ref()),
            _ => None,
        })
    {
        let start_refs = authority
            .internal_resume_handle_refs
            .iter()
            .filter(|reference| matches!(reference.schema_version, 2 | 3))
            .collect::<Vec<_>>();
        if start_refs.is_empty() {
            continue;
        }
        if start_refs.len() > 2 {
            return Err(StoreError(
                "V3 Start continuation has more than two authority phases",
            ));
        }
        let DurableSessionAuthorityOriginV1::StartIntent { intent_id, .. } = &authority.origin;
        let intent = root.transition_intent_map.get(intent_id).ok_or(StoreError(
            "V3 Start continuation origin intent is unreachable",
        ))?;
        let HostSessionTransitionIntentStateV2::Applied {
            claim_id,
            claimant_attempt_id,
            authority_revision_after,
            active_authoritative_participant_id,
            resulting_posture,
            authority_record_commitment,
            application_result_ref,
            ..
        } = &intent.state
        else {
            return Err(StoreError(
                "V3 Start continuation origin intent is not applied",
            ));
        };
        if *authority_revision_after != 1
            || *resulting_posture != HostSessionPostureV1::ActiveAttached
            || active_authoritative_participant_id != &intent.target_authoritative_participant_id
        {
            return Err(StoreError(
                "V3 Start continuation origin application is inconsistent",
            ));
        }
        let attach = graphs
            .attach_contracts
            .get(&intent.host_attach_contract_ref.ref_id)
            .ok_or(StoreError("V3 Start continuation attach is unreachable"))?;
        let descriptor = graphs
            .descriptors
            .get(&intent.descriptor_ref.ref_id)
            .ok_or(StoreError(
                "V3 Start continuation descriptor is unreachable",
            ))?;
        let policy = graphs
            .policies
            .get(&attach.contract.policy_ref.ref_id)
            .ok_or(StoreError("V3 Start continuation policy is unreachable"))?;
        let registered_ref = start_refs[0];
        let registered = graphs
            .start_continuation_handles
            .get(&registered_ref.ref_id)
            .ok_or(StoreError(
                "V3 Start continuation registration is unreachable",
            ))?;
        validate_start_handle_identity_v3(
            root,
            intent,
            application_result_ref,
            descriptor,
            registered,
        )?;
        let StartContinuationHandleStateV2::Registered {
            exchange_sequence, ..
        } = &registered.state
        else {
            return Err(StoreError(
                "V3 Start continuation first phase is not registration",
            ));
        };
        if registered.authority_revision_before != 1
            || registered.authority_revision_after != 2
            || registered.authority_record_commitment_before != *authority_record_commitment
        {
            return Err(StoreError(
                "V3 Start continuation registration ancestry is inconsistent",
            ));
        }
        let registered_commitment = start_authority_commitment_v3(
            intent,
            policy,
            &attach.contract.policy_ref,
            vec![registered_ref.clone()],
            2,
            HostSessionPostureV1::ActiveAttached,
        )?;
        if start_refs.len() == 1 {
            if root
                .successor_transition_intent_map
                .values()
                .any(|successor| {
                    successor.orchestration_session_id == authority.orchestration_session_id
                })
                || authority.authority_revision != 2
                || authority.lifecycle_posture != HostSessionPostureV1::ActiveAttached
                || authority.internal_resume_handle_refs != vec![registered_ref.clone()]
                || authority_commitment_for_record_v3(authority)? != registered_commitment
            {
                return Err(StoreError(
                    "V3 registered Start continuation is not exact current authority",
                ));
            }
            continue;
        }

        let settled_ref = start_refs[1];
        let settled = graphs
            .start_continuation_handles
            .get(&settled_ref.ref_id)
            .ok_or(StoreError("V3 Start settlement is unreachable"))?;
        validate_start_handle_identity_v3(
            root,
            intent,
            application_result_ref,
            descriptor,
            settled,
        )?;
        if settled.internal_uaa_session_id != registered.internal_uaa_session_id {
            return Err(StoreError(
                "V3 Start settlement substitutes the registered continuation ID",
            ));
        }
        let StartContinuationHandleStateV2::Settled {
            registered_resume_handle_ref,
            protocol_actor,
            event_sequence,
            completion_kind,
            obligation_snapshot,
            ..
        } = &settled.state
        else {
            return Err(StoreError(
                "V3 Start continuation second phase is not settlement",
            ));
        };
        if registered_resume_handle_ref.as_ref() != registered_ref
            || *event_sequence <= *exchange_sequence
            || settled.authority_revision_before != 2
            || settled.authority_revision_after != 3
            || settled.authority_record_commitment_before != registered_commitment
        {
            return Err(StoreError("V3 Start settlement ancestry is inconsistent"));
        }
        let actor_is_exact = match protocol_actor {
            HostPostTurnProtocolActorV1::TargetAuthoritativeParticipant { participant_id } => {
                participant_id == &intent.target_authoritative_participant_id
            }
            HostPostTurnProtocolActorV1::LaunchApplicationClaimant {
                claim_id: actor_claim_id,
                claimant_attempt_id: actor_attempt_id,
            } => actor_claim_id == claim_id && actor_attempt_id == claimant_attempt_id,
        };
        if !actor_is_exact {
            return Err(StoreError("V3 Start settlement actor is not authoritative"));
        }
        let settled_posture = if let Some(world) = settled.world_controller() {
            if intent.world_binding.as_ref() != Some(&world.world_binding) {
                return Err(StoreError(
                    "World Start source does not match applied placement",
                ));
            }
            world.resulting_posture()
        } else {
            match completion_kind {
                StartTurnCompletionKindV1::TerminalClean
                | StartTurnCompletionKindV1::TerminalFailure { .. } => {
                    if obligation_snapshot.is_some() {
                        return Err(StoreError(
                            "V3 terminal Start settlement carries obligation evidence",
                        ));
                    }
                    HostSessionPostureV1::Terminal
                }
                StartTurnCompletionKindV1::ResumableClean => match obligation_snapshot.as_deref() {
                    None => HostSessionPostureV1::ParkedResumable,
                    Some(snapshot) => {
                        if snapshot.authority_store_id != root.authority_store_id
                            || snapshot.orchestration_session_id != intent.orchestration_session_id
                            || snapshot.authoritative_participant_id
                                != intent.target_authoritative_participant_id
                            || snapshot.transition_intent_id != intent.intent_id
                            || snapshot.transition_run_id != intent.run_id
                            || snapshot.authority_revision_observed != 2
                        {
                            return Err(StoreError(
                                "V3 Start settlement obligation evidence does not authenticate",
                            ));
                        }
                        match snapshot.attention_disposition {
                            ObligationAttentionDispositionV1::HasUnresolvedAttention
                                if !snapshot.unresolved_attention_obligations.is_empty() =>
                            {
                                HostSessionPostureV1::AwaitingAttention
                            }
                            ObligationAttentionDispositionV1::NoUnresolvedAttention
                                if snapshot.unresolved_attention_obligations.is_empty() =>
                            {
                                HostSessionPostureV1::ParkedResumable
                            }
                            _ => {
                                return Err(StoreError(
                                    "V3 Start settlement obligation disposition is inconsistent",
                                ));
                            }
                        }
                    }
                },
            }
        };
        let settled_commitment = start_authority_commitment_v3(
            intent,
            policy,
            &attach.contract.policy_ref,
            vec![registered_ref.clone(), settled_ref.clone()],
            3,
            settled_posture,
        )?;
        let earliest_successor = root
            .successor_transition_intent_map
            .values()
            .filter(|successor| {
                successor.orchestration_session_id == intent.orchestration_session_id
            })
            .filter_map(|successor| match &successor.authority_precondition {
                HostSessionAuthorityPreconditionV1::ExpectedRevision {
                    authority_revision,
                    authority_record_commitment,
                    active_authoritative_participant_id,
                    lifecycle_posture,
                    ..
                } => Some((
                    *authority_revision,
                    authority_record_commitment,
                    active_authoritative_participant_id,
                    *lifecycle_posture,
                )),
                HostSessionAuthorityPreconditionV1::ExpectedAbsent => None,
            })
            .min_by_key(|(revision, ..)| *revision);
        if let Some((revision, commitment, participant, posture)) = earliest_successor {
            if revision != 3
                || commitment != &settled_commitment
                || participant != &intent.target_authoritative_participant_id
                || posture != settled_posture
            {
                return Err(StoreError(
                    "V3 successor does not descend from exact Start settlement",
                ));
            }
        } else if authority.authority_revision != 3
            || authority.lifecycle_posture != settled_posture
            || authority.internal_resume_handle_refs
                != vec![registered_ref.clone(), settled_ref.clone()]
            || authority_commitment_for_record_v3(authority)? != settled_commitment
        {
            return Err(StoreError(
                "V3 settled Start continuation is not exact current authority",
            ));
        }
    }
    Ok(())
}

fn validate_start_handle_identity_v3(
    root: &StateRootV3,
    intent: &HostSessionTransitionIntentV2,
    application_result_ref: &AuthorityObjectRefV1,
    descriptor: &AgentDescriptorHashInputV1,
    handle: &crate::execution::agent_runtime::host_session_authority::start_continuity::DecodedStartContinuationHandleV1,
) -> Result<(), StoreError> {
    if handle
        .world_controller()
        .is_some_and(|world| intent.world_binding.as_ref() != Some(&world.world_binding))
        || handle.authority_store_id != root.authority_store_id
        || handle.orchestration_session_id != intent.orchestration_session_id
        || handle.participant_id != intent.target_authoritative_participant_id
        || handle.backend_id != descriptor.descriptor.backend_id
        || handle.protocol != descriptor.descriptor.protocol
        || handle.start_intent_id != intent.intent_id
        || handle.start_issuer_request_id != intent.issuer_request_id
        || handle.start_payload_commitment != intent.payload_commitment
        || handle.start_application_result_ref != *application_result_ref
        || handle.start_run_id != intent.run_id
    {
        return Err(StoreError(
            "V3 Start continuation identity does not authenticate",
        ));
    }
    Ok(())
}

fn start_authority_commitment_v3(
    intent: &HostSessionTransitionIntentV2,
    policy: &PolicyObjectHashInputV1,
    policy_ref: &AuthorityObjectRefV1,
    internal_resume_handle_refs: Vec<AuthorityObjectRefV1>,
    authority_revision: u64,
    lifecycle_posture: HostSessionPostureV1,
) -> Result<AuthorityObjectCommitmentV1, StoreError> {
    let digest_hex = canonical_sha256(&DurableSessionAuthorityHashInputV1 {
        schema_version: 1,
        orchestration_session_id: intent.orchestration_session_id.clone(),
        shell_trace_session_id: intent.shell_trace_session_id.clone(),
        authority_revision,
        origin: DurableSessionAuthorityOriginV1::StartIntent {
            intent_id: intent.intent_id.clone(),
            issuer_request_id: intent.issuer_request_id.clone(),
            payload_commitment: intent.payload_commitment.clone(),
        },
        authoritative_participant_lineage: intent.resulting_authoritative_lineage.clone(),
        active_authoritative_participant_id: Some(
            intent.target_authoritative_participant_id.clone(),
        ),
        workspace_binding: intent.workspace_binding.clone(),
        world_binding: intent.world_binding.clone(),
        host_attach_contract_ref: Some(intent.host_attach_contract_ref.clone()),
        retained_worker_refs: Vec::new(),
        internal_resume_handle_refs,
        lifecycle_posture,
        current_policy_ref: Some(policy_ref.clone()),
        current_policy_revision: Some(policy.policy_revision.clone()),
    })
    .map_err(|_| StoreError("commit V3 Start continuation authority"))?;
    Ok(AuthorityObjectCommitmentV1::CanonicalSha256 { digest_hex })
}

fn authority_commitment_for_record_v3(
    authority: &DurableSessionAuthorityV1,
) -> Result<AuthorityObjectCommitmentV1, StoreError> {
    let digest_hex = canonical_sha256(&DurableSessionAuthorityHashInputV1 {
        schema_version: authority.schema_version,
        orchestration_session_id: authority.orchestration_session_id.clone(),
        shell_trace_session_id: authority.shell_trace_session_id.clone(),
        authority_revision: authority.authority_revision,
        origin: authority.origin.clone(),
        authoritative_participant_lineage: authority.authoritative_participant_lineage.clone(),
        active_authoritative_participant_id: authority.active_authoritative_participant_id.clone(),
        workspace_binding: authority.workspace_binding.clone(),
        world_binding: authority.world_binding.clone(),
        host_attach_contract_ref: authority.host_attach_contract_ref.clone(),
        retained_worker_refs: authority.retained_worker_refs.clone(),
        internal_resume_handle_refs: authority.internal_resume_handle_refs.clone(),
        lifecycle_posture: authority.lifecycle_posture,
        current_policy_ref: authority.current_policy_ref.clone(),
        current_policy_revision: authority.current_policy_revision.clone(),
    })
    .map_err(|_| StoreError("commit current V3 Start continuation authority"))?;
    Ok(AuthorityObjectCommitmentV1::CanonicalSha256 { digest_hex })
}

enum TerminalHandoffGraphV3<'a> {
    V1(&'a TerminalHandoffHashInputV1),
    V2(&'a TerminalHandoffHashInputV2),
}

fn terminal_handoff_schema_version(bytes: &[u8]) -> Result<u32, StoreError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| StoreError("decode V3 terminal handoff graph"))?;
    let version = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .ok_or(StoreError("decode V3 terminal handoff graph"))?;
    u32::try_from(version).map_err(|_| StoreError("decode V3 terminal handoff graph"))
}

fn terminal_handoff_graph<'a>(
    reference: &AuthorityObjectRefV1,
    terminal_handoffs_v1: &'a std::collections::BTreeMap<String, TerminalHandoffHashInputV1>,
    terminal_handoffs_v2: &'a std::collections::BTreeMap<String, TerminalHandoffHashInputV2>,
) -> Result<TerminalHandoffGraphV3<'a>, StoreError> {
    match (
        terminal_handoffs_v1.get(&reference.ref_id),
        terminal_handoffs_v2.get(&reference.ref_id),
    ) {
        (Some(_), Some(_)) => Err(StoreError(
            "V3 terminal handoff appears with multiple schema versions",
        )),
        (Some(terminal), None) => Ok(TerminalHandoffGraphV3::V1(terminal)),
        (None, Some(terminal)) => Ok(TerminalHandoffGraphV3::V2(terminal)),
        (None, None) => Err(StoreError("V3 terminal handoff is unreachable")),
    }
}

fn validate_terminal_handoff(
    intent: &HostSessionTransitionIntentV1,
    terminal: &TerminalHandoffHashInputV1,
) -> Result<(), StoreError> {
    let (state, application_result_ref) = match &intent.state {
        HostSessionTransitionIntentStateV1::Applied {
            application_result_ref,
            ..
        } => (
            TerminalHandoffStateV1::Applied,
            Some(application_result_ref),
        ),
        HostSessionTransitionIntentStateV1::Rejected { reason, .. } => {
            (TerminalHandoffStateV1::Rejected { reason: *reason }, None)
        }
        HostSessionTransitionIntentStateV1::Expired { .. } => {
            (TerminalHandoffStateV1::Expired, None)
        }
        HostSessionTransitionIntentStateV1::Issued
        | HostSessionTransitionIntentStateV1::Claimed { .. } => {
            return Err(StoreError("nonterminal intent has a terminal handoff"))
        }
    };
    let input_acceptance_ref = match &intent.input_handoff {
        HostSessionTransitionInputHandoffV1::Accepted { acceptance_ref, .. } => {
            Some(acceptance_ref)
        }
        _ => None,
    };
    let (post_turn_completion_ref, post_turn_application_result_ref) = match &intent.state {
        HostSessionTransitionIntentStateV1::Applied { post_turn, .. } => match post_turn.as_ref() {
            HostSessionPostTurnApplicationV1::Applied {
                completion_ref,
                application_result_ref,
                ..
            } => (
                Some(completion_ref.as_ref()),
                Some(application_result_ref.as_ref()),
            ),
            _ => (None, None),
        },
        _ => (None, None),
    };
    if terminal.intent_id != intent.intent_id
        || terminal.run_id != intent.run_id
        || terminal.payload_commitment != intent.payload_commitment
        || terminal.terminal_state != state
        || terminal.application_result_ref.as_ref() != application_result_ref
        || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
        || terminal.post_turn_completion_ref.as_ref() != post_turn_completion_ref
        || terminal.post_turn_application_result_ref.as_ref() != post_turn_application_result_ref
    {
        Err(StoreError("terminal handoff and intent graph disagree"))
    } else {
        Ok(())
    }
}

fn validate_terminal_handoff_preserved_start_v3(
    intent: &HostSessionTransitionIntentV2,
    terminal: TerminalHandoffGraphV3<'_>,
) -> Result<(), StoreError> {
    let input_acceptance_ref = match &intent.input_handoff {
        HostSessionTransitionInputHandoffV1::Accepted { acceptance_ref, .. } => {
            Some(acceptance_ref)
        }
        _ => None,
    };
    match &intent.state {
        HostSessionTransitionIntentStateV2::Applied {
            application_result_ref,
            startup_ownership,
            ..
        } => {
            let HostSessionStartupOwnershipApplicationV1::TerminalReconciled { result_ref, .. } =
                startup_ownership.as_ref()
            else {
                return Err(StoreError(
                    "nonterminal V3 preserved Start has a terminal handoff",
                ));
            };
            let TerminalHandoffGraphV3::V2(terminal) = terminal else {
                return Err(StoreError(
                    "V3 preserved Start terminal handoff must use the successor schema",
                ));
            };
            if terminal.intent_id != intent.intent_id
                || terminal.run_id != intent.run_id
                || terminal.payload_commitment != intent.payload_commitment
                || terminal.terminal_state != TerminalHandoffStateV1::Applied
                || terminal.application_result_ref.as_ref() != Some(application_result_ref)
                || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                || terminal.startup_ownership_result_ref.as_ref() != Some(result_ref)
                || terminal.post_turn_completion_ref.is_some()
                || terminal.post_turn_application_result_ref.is_some()
            {
                Err(StoreError(
                    "V3 preserved Start terminal handoff and intent graph disagree",
                ))
            } else {
                Ok(())
            }
        }
        HostSessionTransitionIntentStateV2::Rejected { reason, .. } => {
            let TerminalHandoffGraphV3::V1(terminal) = terminal else {
                return Err(StoreError(
                    "V3 preserved Start rejection handoff must preserve the V1 schema",
                ));
            };
            if terminal.intent_id != intent.intent_id
                || terminal.run_id != intent.run_id
                || terminal.payload_commitment != intent.payload_commitment
                || terminal.terminal_state != (TerminalHandoffStateV1::Rejected { reason: *reason })
                || terminal.application_result_ref.is_some()
                || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                || terminal.post_turn_completion_ref.is_some()
                || terminal.post_turn_application_result_ref.is_some()
            {
                Err(StoreError(
                    "V3 preserved Start terminal handoff and intent graph disagree",
                ))
            } else {
                Ok(())
            }
        }
        HostSessionTransitionIntentStateV2::Expired { .. } => {
            let TerminalHandoffGraphV3::V1(terminal) = terminal else {
                return Err(StoreError(
                    "V3 preserved Start expiry handoff must preserve the V1 schema",
                ));
            };
            if terminal.intent_id != intent.intent_id
                || terminal.run_id != intent.run_id
                || terminal.payload_commitment != intent.payload_commitment
                || terminal.terminal_state != TerminalHandoffStateV1::Expired
                || terminal.application_result_ref.is_some()
                || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                || terminal.post_turn_completion_ref.is_some()
                || terminal.post_turn_application_result_ref.is_some()
            {
                Err(StoreError(
                    "V3 preserved Start terminal handoff and intent graph disagree",
                ))
            } else {
                Ok(())
            }
        }
        HostSessionTransitionIntentStateV2::Issued
        | HostSessionTransitionIntentStateV2::Claimed { .. } => Err(StoreError(
            "nonterminal V3 preserved Start has a terminal handoff",
        )),
    }
}

fn validate_terminal_handoff_v2(
    intent: &HostSessionTransitionIntentV2,
    terminal: &TerminalHandoffHashInputV1,
) -> Result<(), StoreError> {
    let (state, application_result_ref) = match &intent.state {
        HostSessionTransitionIntentStateV2::Applied {
            application_result_ref,
            ..
        } => (
            TerminalHandoffStateV1::Applied,
            Some(application_result_ref),
        ),
        HostSessionTransitionIntentStateV2::Rejected { reason, .. } => {
            (TerminalHandoffStateV1::Rejected { reason: *reason }, None)
        }
        HostSessionTransitionIntentStateV2::Expired { .. } => {
            (TerminalHandoffStateV1::Expired, None)
        }
        HostSessionTransitionIntentStateV2::Issued
        | HostSessionTransitionIntentStateV2::Claimed { .. } => {
            return Err(StoreError("nonterminal V2 Start has a terminal handoff"))
        }
    };
    let input_acceptance_ref = match &intent.input_handoff {
        HostSessionTransitionInputHandoffV1::Accepted { acceptance_ref, .. } => {
            Some(acceptance_ref)
        }
        _ => None,
    };
    if terminal.intent_id != intent.intent_id
        || terminal.run_id != intent.run_id
        || terminal.payload_commitment != intent.payload_commitment
        || terminal.terminal_state != state
        || terminal.application_result_ref.as_ref() != application_result_ref
        || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
        || terminal.post_turn_completion_ref.is_some()
        || terminal.post_turn_application_result_ref.is_some()
    {
        Err(StoreError("V2 terminal handoff and Start intent disagree"))
    } else {
        Ok(())
    }
}

fn validate_terminal_handoff_v3(
    intent: &HostSessionTransitionIntentV3,
    terminal: TerminalHandoffGraphV3<'_>,
) -> Result<(), StoreError> {
    let input_acceptance_ref = match &intent.input_handoff {
        HostSessionTransitionInputHandoffV1::Accepted { acceptance_ref, .. } => {
            Some(acceptance_ref)
        }
        _ => None,
    };
    match &intent.state {
        HostSessionTransitionIntentStateV3::Applied {
            application_result_ref,
            startup_ownership,
            post_turn,
            ..
        } => match intent.mode {
            HostSessionTransitionModeV1::Attach => {
                let HostSessionStartupOwnershipApplicationV1::TerminalReconciled {
                    result_ref, ..
                } = startup_ownership.as_ref()
                else {
                    return Err(StoreError("nonterminal V3 Attach has a terminal handoff"));
                };
                let TerminalHandoffGraphV3::V2(terminal) = terminal else {
                    return Err(StoreError(
                        "V3 Attach terminal handoff must use the successor schema",
                    ));
                };
                if terminal.intent_id != intent.intent_id
                    || terminal.run_id != intent.run_id
                    || terminal.payload_commitment != intent.payload_commitment
                    || terminal.terminal_state != TerminalHandoffStateV1::Applied
                    || terminal.application_result_ref.as_ref() != Some(application_result_ref)
                    || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                    || terminal.startup_ownership_result_ref.as_ref() != Some(result_ref)
                    || terminal.post_turn_completion_ref.is_some()
                    || terminal.post_turn_application_result_ref.is_some()
                {
                    Err(StoreError(
                        "V3 Attach terminal handoff and intent graph disagree",
                    ))
                } else {
                    Ok(())
                }
            }
            HostSessionTransitionModeV1::ResumeOneTurn => {
                if startup_ownership.as_ref()
                    != &HostSessionStartupOwnershipApplicationV1::NotApplicable
                {
                    return Err(StoreError(
                        "V3 Resume startup ownership cannot coexist with a terminal handoff",
                    ));
                }
                let HostSessionPostTurnApplicationV2::Applied {
                    completion_ref,
                    application_result_ref: post_turn_application_result_ref,
                    ..
                } = post_turn.as_ref()
                else {
                    return Err(StoreError("nonterminal V3 Resume has a terminal handoff"));
                };
                let TerminalHandoffGraphV3::V1(terminal) = terminal else {
                    return Err(StoreError(
                        "V3 Resume post-turn handoff must preserve the V1 terminal schema",
                    ));
                };
                if terminal.intent_id != intent.intent_id
                    || terminal.run_id != intent.run_id
                    || terminal.payload_commitment != intent.payload_commitment
                    || terminal.terminal_state != TerminalHandoffStateV1::Applied
                    || terminal.application_result_ref.as_ref() != Some(application_result_ref)
                    || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                    || terminal.post_turn_completion_ref.as_ref() != Some(completion_ref.as_ref())
                    || terminal.post_turn_application_result_ref.as_ref()
                        != Some(post_turn_application_result_ref.as_ref())
                {
                    Err(StoreError(
                        "V3 Resume terminal handoff and intent graph disagree",
                    ))
                } else {
                    Ok(())
                }
            }
            HostSessionTransitionModeV1::Start => Err(StoreError(
                "V3 successor terminal handoff cannot belong to Start",
            )),
        },
        HostSessionTransitionIntentStateV3::Rejected { reason, .. } => {
            let TerminalHandoffGraphV3::V2(terminal) = terminal else {
                return Err(StoreError(
                    "V3 successor rejection handoff must use the successor schema",
                ));
            };
            if terminal.intent_id != intent.intent_id
                || terminal.run_id != intent.run_id
                || terminal.payload_commitment != intent.payload_commitment
                || terminal.terminal_state != (TerminalHandoffStateV1::Rejected { reason: *reason })
                || terminal.application_result_ref.is_some()
                || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                || terminal.startup_ownership_result_ref.is_some()
                || terminal.post_turn_completion_ref.is_some()
                || terminal.post_turn_application_result_ref.is_some()
            {
                Err(StoreError(
                    "V3 successor terminal handoff and intent graph disagree",
                ))
            } else {
                Ok(())
            }
        }
        HostSessionTransitionIntentStateV3::Expired { .. } => {
            let TerminalHandoffGraphV3::V2(terminal) = terminal else {
                return Err(StoreError(
                    "V3 successor expiry handoff must use the successor schema",
                ));
            };
            if terminal.intent_id != intent.intent_id
                || terminal.run_id != intent.run_id
                || terminal.payload_commitment != intent.payload_commitment
                || terminal.terminal_state != TerminalHandoffStateV1::Expired
                || terminal.application_result_ref.is_some()
                || terminal.input_acceptance_ref.as_ref() != input_acceptance_ref
                || terminal.startup_ownership_result_ref.is_some()
                || terminal.post_turn_completion_ref.is_some()
                || terminal.post_turn_application_result_ref.is_some()
            {
                Err(StoreError(
                    "V3 successor terminal handoff and intent graph disagree",
                ))
            } else {
                Ok(())
            }
        }
        HostSessionTransitionIntentStateV3::Issued
        | HostSessionTransitionIntentStateV3::Claimed { .. } => Err(StoreError(
            "nonterminal V3 successor has a terminal handoff",
        )),
    }
}

fn create_or_open_lock(
    directory: &TrustedDirectory,
    strict: bool,
) -> Result<TrustedFile, StoreError> {
    match directory
        .entry_kind(ROOT_LOCK_FILE)
        .map_err(|_| StoreError("inspect authority lock file"))?
    {
        None if strict => Err(StoreError("authority lock file is missing")),
        None => create_or_join_lock(directory),
        Some(EntryKind::RegularFile) => directory
            .open_file(ROOT_LOCK_FILE)
            .map_err(|_| StoreError("open authority lock file")),
        Some(_) => Err(StoreError("authority lock entry is unsafe")),
    }
}

pub(super) fn create_or_join_lock(directory: &TrustedDirectory) -> Result<TrustedFile, StoreError> {
    match directory.create_file(ROOT_LOCK_FILE) {
        Ok(file) => {
            file.sync()
                .map_err(|_| StoreError("sync authority lock file"))?;
            directory
                .sync()
                .map_err(|_| StoreError("sync authority lock directory"))?;
            Ok(file)
        }
        Err(error) if error.is_already_exists() => {
            let file = directory
                .open_file(ROOT_LOCK_FILE)
                .map_err(|_| StoreError("join authority lock creation"))?;
            file.sync()
                .map_err(|_| StoreError("sync joined authority lock file"))?;
            directory
                .sync()
                .map_err(|_| StoreError("sync joined authority lock directory"))?;
            Ok(file)
        }
        Err(_) => Err(StoreError("create authority lock file")),
    }
}

pub(super) struct LockedClassification {
    pub(super) classification: BootstrapClassificationV1,
    pub(super) authority_classification: BootstrapClassificationV1,
    pub(super) legacy: LegacyObservation,
    pub(super) root: Option<StateRootV1>,
}
fn decode_world_post_turn_event_v1(
    reference: &AuthorityObjectRefV1,
    bytes: &[u8],
) -> Result<crate::execution::agent_runtime::host_session_authority::schema::PostTurnProtocolEventHashInputV1, StoreError>{
    use crate::execution::agent_runtime::host_session_authority::{
        schema::PostTurnProtocolEventHashInputV1, validation::ValidatedCanonicalV1 as _,
    };
    if reference.object_kind != AuthorityObjectKindV1::PostTurnProtocolEvent
        || reference.schema_version != 1
    {
        return Err(StoreError(
            "world V1 completion requires V1 protocol event reference",
        ));
    }
    let event: PostTurnProtocolEventHashInputV1 = canonical_json::from_slice(bytes)
        .map_err(|_| StoreError("world V1 completion requires actual V1 protocol event bytes"))?;
    event
        .validate()
        .map_err(|_| StoreError("invalid world V1 protocol event bytes"))?;
    Ok(event)
}

#[cfg(all(test, target_os = "linux"))]
mod direct_host_world_version_tests {
    use super::*;
    use crate::execution::agent_runtime::host_session_authority::{
        hash::{canonical_object_bytes, CanonicalObjectHashInputV1},
        schema::*,
    };
    fn commitment() -> AuthorityObjectCommitmentV1 {
        AuthorityObjectCommitmentV1::CanonicalSha256 {
            digest_hex: "1".repeat(64),
        }
    }
    fn reference(kind: AuthorityObjectKindV1) -> AuthorityObjectRefV1 {
        AuthorityObjectRefV1 {
            ref_id: format!("ao_{}", "1".repeat(32)),
            object_kind: kind,
            schema_version: 1,
            commitment: if kind == AuthorityObjectKindV1::TransitionInput {
                AuthorityObjectCommitmentV1::StoreHmacSha256 {
                    key_id: format!("ak_{}", "1".repeat(32)),
                    domain: "substrate.a1.transition-input.v1".into(),
                    digest_hex: "1".repeat(64),
                }
            } else {
                commitment()
            },
        }
    }
    fn binding() -> DirectHostResumeBindingV1 {
        let home = CanonicalDirectoryV1 {
            physical_path: "/test/home".into(),
            physical_identity: DirectoryPhysicalIdentityV1::Linux {
                device_id: 1,
                inode: 2,
            },
        };
        DirectHostResumeBindingV1 {
            schema_version: 1,
            authority_store_id: format!("as_{}", "1".repeat(32)),
            bootstrap_home: home.clone(),
            workspace_binding: WorkspaceBindingV1 {
                workspace_root: CanonicalDirectoryV1 {
                    physical_path: "/test/workspace".into(),
                    ..home.clone()
                },
                authority_store_root: home,
                authority_store_id: format!("as_{}", "1".repeat(32)),
            },
            orchestration_session_id: "session".into(),
            shell_trace_session_id: "trace".into(),
            authoritative_participant_id: "participant".into(),
            authoritative_lineage: vec!["participant".into()],
            authority_history_commitment: commitment(),
            authority_revision_observed: 4,
            authority_record_commitment: commitment(),
            policy_ref: None,
            policy_revision: None,
            descriptor_ref: reference(AuthorityObjectKindV1::AgentDescriptor),
            host_attach_contract_ref: reference(AuthorityObjectKindV1::HostAttachContract),
            intent_id: "intent".into(),
            issuer_request_id: "request".into(),
            payload_commitment: commitment(),
            intent_revision_observed: 3,
            claim_id: "claim".into(),
            claimant_attempt_id: "attempt".into(),
            run_id: "run".into(),
            initial_application_result_ref: reference(AuthorityObjectKindV1::ApplicationResult),
            transition_input_ref: reference(AuthorityObjectKindV1::TransitionInput),
            input_acceptance_ref: Some(reference(AuthorityObjectKindV1::InputAcceptance)),
            consumed_resume_handle_ref: reference(AuthorityObjectKindV1::ResumeHandle),
        }
    }
    fn native() -> DirectHostNativeTerminalEvidenceV1 {
        DirectHostNativeTerminalEvidenceV1 {
            schema_version: 1,
            backend_id: "backend".into(),
            protocol: "protocol".into(),
            native_session_id: "thread".into(),
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            sequence: DirectHostNativeSequenceV1::Codex {
                resumed_thread_id: "thread".into(),
                started_turn_id: "turn".into(),
            },
            terminal_event_kind: "turn.completed".into(),
            raw_event_sha256: "2".repeat(64),
            terminal_ordinal: 1,
        }
    }
    fn event() -> PostTurnProtocolEventHashInputV2 {
        PostTurnProtocolEventHashInputV2 {
            schema_version: 2,
            binding: binding(),
            protocol_actor: HostPostTurnProtocolActorV1::TargetAuthoritativeParticipant {
                participant_id: "participant".into(),
            },
            event_id: "run-terminal".into(),
            kind: HostPostTurnProtocolEventKindV1::ResumableClean,
            native_terminal: Some(native()),
            emitted_at: TimestampV1::parse("2026-10-29T00:00:00.000000000Z").unwrap(),
        }
    }

    #[test]
    fn test_direct_host_resume_world_v1_graph_rejects_disguised_v2_event_bytes() {
        let event = event();
        let bytes = canonical_object_bytes(
            AuthorityObjectKindV1::PostTurnProtocolEvent,
            CanonicalObjectHashInputV1::PostTurnProtocolEventV2(&event),
        )
        .unwrap();
        // These are independently valid V2 canonical bytes with their correct
        // widened generic digest. Relabeling just the ref as V1 cannot admit
        // them through the world completion's actual-version decoder.
        let digest = super::super::object_persistence::canonical_digest(
            AuthorityObjectKindV1::PostTurnProtocolEvent,
            &bytes,
        )
        .unwrap();
        let mut disguised = reference(AuthorityObjectKindV1::PostTurnProtocolEvent);
        disguised.commitment = AuthorityObjectCommitmentV1::CanonicalSha256 { digest_hex: digest };
        assert_eq!(disguised.schema_version, 1);
        assert!(decode_world_post_turn_event_v1(&disguised, &bytes).is_err());
        disguised.schema_version = 2;
        assert!(decode_world_post_turn_event_v1(&disguised, &bytes).is_err());
    }
}

// V31 writes an authenticated current root. The older transition owners and
// explicit audits open the disjoint journal partition under the same root lock.
impl StoreLayout<'_> {
    fn root_mac(&self, root: &StateRootV3) -> Result<Vec<u8>, StoreError> {
        let canonical =
            canonical_json::to_vec(root).map_err(|_| StoreError("encode current facts"))?;
        self.mac_current_bytes(root, &canonical)
    }

    fn mac_current_bytes(
        &self,
        root: &StateRootV3,
        canonical: &[u8],
    ) -> Result<Vec<u8>, StoreError> {
        let id = &root.active_commitment_key_id;
        validate_key_id(id).map_err(|_| StoreError("invalid current key ID"))?;
        let bytes = self
            .keys
            .open_file(&format!("{id}.key"))
            .and_then(|f| f.read_all())
            .map_err(|_| StoreError("read current key"))?;
        let key = AuthorityStoreCommitmentKeyFileV1::decode(&bytes)
            .map_err(|_| StoreError("decode current key"))?;
        if key.authority_store_id != root.authority_store_id
            || key.key_id != *id
            || !root.commitment_key_registry.get(id).is_some_and(|r| {
                r.state == AuthorityStoreCommitmentKeyStateV1::Active
                    && r.created_at == key.created_at
            })
        {
            return Err(StoreError("current root key identity"));
        }
        Ok(super::super::super::hash::current_root_mac(
            &key.secret_key,
            canonical,
        ))
    }

    fn check_current_files(
        &self,
        root: &StateRootV3,
        allow_released: bool,
    ) -> Result<(), StoreError> {
        for (id, index) in &root.object_index {
            validate_ref_id(id).map_err(|_| StoreError("invalid current index"))?;
            let dir = self
                .objects
                .open_directory(kind_slug(index.object_kind))
                .and_then(|d| d.open_directory(&format!("v{}", index.object_schema_version)))
                .map_err(|_| StoreError("open current object directory"))?;
            let name = format!("{id}.obj");
            if matches!(
                index.storage_state,
                AuthorityObjectStorageStateV1::Released { .. }
            ) {
                if !allow_released
                    && dir
                        .entry_kind(&name)
                        .map_err(|_| StoreError("inspect release"))?
                        .is_some()
                {
                    return Err(StoreError("released copy remains"));
                }
                continue;
            }
            let size = dir
                .open_file(&name)
                .and_then(|f| f.checked_size())
                .map_err(|_| StoreError("open indexed current object"))?;
            if size != index.byte_length {
                return Err(StoreError("current object length"));
            }
        }
        Ok(())
    }

    fn split_settled(&self, active: &mut StateRootV3) -> Result<Option<StateRootV3>, StoreError> {
        use super::super::super::store_schema::ContinuationOwnerV31;
        // Never detach an unresolved transition, worker registration, fork,
        // stop or attached World ledger from the claims that depend on it.
        for (session, record) in &active.session_namespace_map {
            let SessionNamespaceRecordV1::Authority(a) = record else {
                continue;
            };
            if active.attached_repl_turns.contains_key(session)
                || active.repl_bootstrap_worlds.contains_key(session)
                || active
                    .repl_world_replacements
                    .values()
                    .any(|r| r.owns_settlement_session(session))
                || active
                    .repl_terminal_world_inputs
                    .values()
                    .any(|r| r.owns_settlement_session(session))
                || active
                    .stop_transaction_map
                    .values()
                    .any(|s| s.orchestration_session_id == *session)
                || active.fork_successor_allocation_map.values().any(|r| {
                    r.request.source_orchestration_session_id == *session
                        || r.request.target_orchestration_session_id == *session
                })
                || a.lifecycle_posture != HostSessionPostureV1::ParkedResumable
                || !a.retained_worker_refs.is_empty()
                || active
                    .retained_worker_registration_request_index
                    .values()
                    .any(|r| r.orchestration_session_id == *session)
            {
                continue;
            }
            let mut starts = active
                .transition_intent_map
                .values()
                .filter(|t| t.orchestration_session_id == *session);
            let Some(start) = starts.next() else { continue };
            if starts.next().is_some() {
                continue;
            }
            let mut producer = None;
            let mut complete = true;
            for t in active
                .successor_transition_intent_map
                .values()
                .filter(|t| t.orchestration_session_id == *session)
            {
                if !matches!(&t.state,HostSessionTransitionIntentStateV3::Applied{post_turn,..} if matches!(post_turn.as_ref(),HostSessionPostTurnApplicationV2::Applied{..}))
                {
                    complete = false;
                    break;
                }
                let row = active
                    .successor_application_journal
                    .get(&t.intent_id)
                    .ok_or(StoreError("missing settled journal"))?;
                let post = row
                    .post_turn_application
                    .as_ref()
                    .ok_or(StoreError("missing settled result"))?;
                if post.authority_revision_after == a.authority_revision
                    && producer.replace((t, row)).is_some()
                {
                    return Err(StoreError("ambiguous continuation producer"));
                }
            }
            let Some((t, row)) = producer else { continue };
            if !complete {
                continue;
            }
            use super::super::super::store_schema::SettlementAttentionV31;
            let post = row
                .post_turn_application
                .as_ref()
                .ok_or(StoreError("absent completion"))?;
            let reference = &post.completion_ref;
            let bytes = self.read_object_bytes(reference)?;
            verify_object_bytes(self, active, reference, &bytes, None, true)
                .map_err(|_| StoreError("authenticate settled completion"))?;
            let (predecessor, consumed, produced, attention) = match reference.schema_version {
                3 => {
                    let c: PostTurnCompletionHashInputV3 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("decode Direct settlement"))?;
                    (
                        c.binding.authority_record_commitment,
                        c.binding.consumed_resume_handle_ref,
                        c.produced_resume_handle_ref,
                        SettlementAttentionV31::Direct(c.attention_cut.map(Box::new)),
                    )
                }
                4 => {
                    let c: super::super::super::schema::PostTurnCompletionHashInputV4 =
                        canonical_json::from_slice(&bytes)
                            .map_err(|_| StoreError("decode World settlement"))?;
                    (
                        c.binding.authority_record_commitment,
                        c.binding.consumed_resume_handle_ref,
                        c.produced_resume_handle_ref,
                        SettlementAttentionV31::World(Box::new(c.work_attention_cut)),
                    )
                }
                _ => continue,
            };
            let Some(produced) = produced else { continue };
            if a.internal_resume_handle_refs.last() != Some(&produced)
                || authority_commitment_for_record_v3(a)? != post.authority_record_commitment
            {
                return Err(StoreError("settled continuation head mismatch"));
            }
            active.current_v31.owners.insert(
                session.clone(),
                ContinuationOwnerV31 {
                    start_request: start.issuer_request_id.clone(),
                    session: session.clone(),
                    participant: t.target_authoritative_participant_id.clone(),
                    revision: a.authority_revision,
                    predecessor,
                    consumed,
                    produced,
                    attention,
                    producer: row.clone(),
                    run_id: t.run_id.clone(),
                    input: t.input_handoff.clone(),
                    start_responses: active
                        .start_transaction_map
                        .values()
                        .filter(|r| r.orchestration_session_id == *session)
                        .cloned()
                        .collect(),
                },
            );
        }
        let mut settled = std::collections::BTreeSet::new();
        // Full transition owners have already authenticated the complete
        // successor graph. Keep all unresolved intents and both sides of
        // every live cross-session edge. Retire only applied completions.
        for (session, record) in &active.session_namespace_map {
            let SessionNamespaceRecordV1::Authority(a) = record else {
                continue;
            };
            // A live parked REPL may need another automatic turn on the
            // very next receipt. Its work cut pins the active history through
            // publication. Archiving that producer now would require replacing
            // the pinned owner record during the next settlement. As for a
            // Start above, keep these edges inline until the Host is closed.
            if active.current_v31.owners.contains_key(session)
                || (active.attached_repl_turns.contains_key(session)
                    && a.lifecycle_posture != HostSessionPostureV1::Terminal)
            {
                continue;
            }
            let mut complete = Vec::new();
            let mut required = std::collections::BTreeSet::from([1, a.authority_revision]);
            for t in active
                .successor_transition_intent_map
                .values()
                .filter(|t| &t.orchestration_session_id == session)
            {
                if let Some(row) = active.successor_application_journal.get(&t.intent_id) {
                    if let Some(post) = &row.post_turn_application {
                        if matches!(post.completion_ref.schema_version, 3 | 4)
                            && matches!(&t.state, HostSessionTransitionIntentStateV3::Applied { post_turn, .. } if matches!(post_turn.as_ref(), HostSessionPostTurnApplicationV2::Applied { .. }))
                        {
                            complete.push((post.authority_revision_after, t, row, post));
                            continue;
                        }
                    }
                }
                if let super::super::super::schema::HostSessionAuthorityPreconditionV1::ExpectedRevision { authority_revision, .. } = &t.authority_precondition {
                    required.insert(*authority_revision);
                }
            }
            let Some(&(revision, t, row, post)) = complete.iter().max_by_key(|v| v.0) else {
                continue;
            };
            let history = super::super::super::facade::exact_v3_authority_history_with_reader(
                active,
                session,
                |r| {
                    let bytes = self.read_object_bytes(r).map_err(|e| e.to_string())?;
                    verify_object_bytes(self, active, r, &bytes, None, false)
                        .map_err(|e| e.to_string())?;
                    Ok(bytes)
                },
            )
            .map_err(|_| StoreError("claim ancestry is not exact"))?;
            let bytes = self.read_object_bytes(&post.completion_ref)?;
            verify_object_bytes(self, active, &post.completion_ref, &bytes, None, true)
                .map_err(|_| StoreError("claim settlement commitment"))?;
            use super::super::super::store_schema::{ClaimDependenciesV31, SettlementAttentionV31};
            let (predecessor, consumed, produced, attention, native, world) =
                if post.completion_ref.schema_version == 3 {
                    let c: PostTurnCompletionHashInputV3 = canonical_json::from_slice(&bytes)
                        .map_err(|_| StoreError("claim Direct completion"))?;
                    let event = self.read_object_bytes(&c.protocol_event_ref)?;
                    verify_object_bytes(self, active, &c.protocol_event_ref, &event, None, true)
                        .map_err(|_| StoreError("claim native evidence commitment"))?;
                    let event: super::super::super::schema::PostTurnProtocolEventHashInputV2 =
                        canonical_json::from_slice(&event)
                            .map_err(|_| StoreError("claim native evidence"))?;
                    (
                        c.binding.authority_record_commitment,
                        c.binding.consumed_resume_handle_ref,
                        c.produced_resume_handle_ref,
                        SettlementAttentionV31::Direct(c.attention_cut.map(Box::new)),
                        event
                            .native_terminal
                            .ok_or(StoreError("claim missing native terminal"))?,
                        None,
                    )
                } else {
                    let c: super::super::super::schema::PostTurnCompletionHashInputV4 =
                        canonical_json::from_slice(&bytes)
                            .map_err(|_| StoreError("claim World completion"))?;
                    (
                        c.binding.authority_record_commitment,
                        c.binding.consumed_resume_handle_ref,
                        c.produced_resume_handle_ref,
                        SettlementAttentionV31::World(Box::new(c.work_attention_cut)),
                        c.native_terminal,
                        Some(c.binding.world_binding),
                    )
                };
            let Some(produced) = produced else { continue };
            let result = history
                .get(&revision)
                .ok_or(StoreError("claim producer revision missing"))?;
            if result.authority_record_commitment != post.authority_record_commitment
                || result.authority.internal_resume_handle_refs.last() != Some(&produced)
            {
                return Err(StoreError("claim producer does not own result"));
            }
            required.extend([revision, post.authority_revision_before]);
            for request in active
                .retained_worker_registration_request_index
                .values()
                .filter(|r| &r.orchestration_session_id == session)
            {
                required.insert(request.authority_revision_before);
                if let super::super::super::store_schema::RetainedWorkerAuthorityRegistrationRequestStateV1::Applied{authority_revision_after,..}=&request.state {required.insert(*authority_revision_after);}
            }
            for allocation in active.fork_successor_allocation_map.values() {
                if &allocation.request.source_orchestration_session_id == session {
                    required.insert(allocation.source_authority_before.authority_revision);
                }
                if &allocation.request.target_orchestration_session_id == session {
                    required.insert(allocation.target_authority.authority_revision);
                }
            }
            for stop in active
                .stop_transaction_map
                .values()
                .filter(|s| &s.orchestration_session_id == session)
            {
                required.insert(stop.authority_before.authority_revision);
            }
            // Include Start and the outstanding tail. Neither depends on the
            // number of completed intervening Resumes.
            let first = complete
                .iter()
                .map(|v| v.2.initial_application.authority_revision_after)
                .min()
                .ok_or(StoreError("empty claim interval"))?;
            let endpoints: Vec<_> = history
                .into_iter()
                .filter(|(r, _)| *r < first || *r >= revision || required.contains(r))
                .map(|(_, v)| v.authority)
                .collect();
            let live_handles = a
                .internal_resume_handle_refs
                .iter()
                .filter(|r| {
                    **r == consumed
                        || **r == produced
                        || endpoints
                            .iter()
                            .any(|e| e.internal_resume_handle_refs.last() == Some(*r))
                })
                .cloned()
                .collect();
            active.current_v31.claims.insert(
                session.clone(),
                ClaimDependenciesV31 {
                    actor: t.target_authoritative_participant_id.clone(),
                    world,
                    native,
                    endpoints,
                    live_handles,
                    producer: row.clone(),
                    input: t.input_handoff.clone(),
                    run_id: t.run_id.clone(),
                    predecessor,
                    consumed,
                    produced,
                    attention,
                },
            );
            settled.extend(complete.into_iter().map(|v| v.1.intent_id.clone()));
        }
        if active.current_v31.owners.is_empty() && settled.is_empty() {
            return Ok(None);
        }
        let mut archive = active.clone();
        archive.current_v31 = Default::default();
        let owners = &active.current_v31.owners;
        macro_rules! divide {
            ($field:ident,$predicate:expr) => {{
                archive.$field.retain($predicate);
                active.$field.retain(|k, _| !archive.$field.contains_key(k));
            }};
        }
        divide!(session_namespace_map, |k, _| owners.contains_key(k));
        divide!(transition_intent_map, |_, v| owners
            .contains_key(&v.orchestration_session_id));
        divide!(issuer_request_index, |_, v| owners
            .contains_key(&v.orchestration_session_id));
        divide!(application_journal, |k, _| archive
            .transition_intent_map
            .contains_key(k));
        divide!(successor_transition_intent_map, |k, v| settled.contains(k)
            || owners.contains_key(&v.orchestration_session_id));
        divide!(successor_issuer_request_index, |_, v| settled
            .contains(&v.intent_id)
            || owners.contains_key(&v.orchestration_session_id));
        divide!(successor_application_journal, |k, _| archive
            .successor_transition_intent_map
            .contains_key(k));
        divide!(start_transaction_map, |_, v| owners
            .contains_key(&v.orchestration_session_id));
        archive.fork_successor_allocation_map.clear();
        archive.stop_transaction_map.clear();
        archive.attached_repl_turns.clear();
        // Each public input ledger joins a parked REPL ledger, which already
        // keeps the session's Start and Attach in the active history.
        archive.attach_public_inputs.clear();
        archive.repl_bootstrap_worlds.clear();
        archive.repl_terminal_world_inputs.clear();
        archive.repl_world_replacements.clear();
        archive.retained_worker_registration_request_index.clear();
        archive.retained_worker_registration_journal.clear();
        let mut ids = std::collections::BTreeSet::new();
        self.check_reachable_v3(active, false, None, Some(&mut ids), None)?;
        divide!(object_index, |k, _| !ids.contains(k));
        Ok(Some(archive))
    }

    // Journal rows carry all fields of applied requests. Keep one canonical
    // representation, and reject any lossy conversion before signing.
    fn applied_request(
        row: &super::super::super::store_schema::RetainedWorkerAuthorityRegistrationV1,
    ) -> super::super::super::store_schema::RetainedWorkerAuthorityRegistrationRequestV1 {
        use super::super::super::store_schema::{
            RetainedWorkerAuthorityRegistrationRequestStateV1 as State,
            RetainedWorkerAuthorityRegistrationRequestV1 as Request,
        };
        Request {
            schema_version: 1,
            issuer_request_id: row.issuer_request_id.clone(),
            registration_id: row.registration_id.clone(),
            orchestration_session_id: row.orchestration_session_id.clone(),
            authority_revision_before: row.authority_revision_before,
            authority_record_commitment_before: row.authority_record_commitment_before.clone(),
            retained_participant_id: row.retained_participant_id.clone(),
            descriptor_ref_id: row.descriptor_ref.ref_id.clone(),
            descriptor_commitment: row.descriptor_ref.commitment.clone(),
            resume_handle_ref_id: row.resume_handle_ref.ref_id.clone(),
            resume_handle_commitment: row.resume_handle_ref.commitment.clone(),
            retained_worker_ref_id: row.retained_worker_ref.ref_id.clone(),
            retained_worker_commitment: row.retained_worker_ref.commitment.clone(),
            current_policy_ref: row.current_policy_ref.clone(),
            world_binding: row.world_binding.clone(),
            registered_at: row.registered_at.clone(),
            state: State::Applied {
                authority_revision_after: row.authority_revision_after,
                authority_record_commitment_after: row.authority_record_commitment_after.clone(),
            },
        }
    }

    fn pack_population(root: &mut StateRootV3) -> Result<(), StoreError> {
        if !root.current_v31.population.is_empty() {
            return Err(StoreError("unexpected encoded population"));
        }
        for (id, row) in std::mem::take(&mut root.retained_worker_registration_journal) {
            if id != row.registration_id
                || root
                    .retained_worker_registration_request_index
                    .remove(&row.issuer_request_id)
                    != Some(Self::applied_request(&row))
                || root
                    .current_v31
                    .population
                    .insert(row.retained_participant_id.clone(), row)
                    .is_some()
            {
                return Err(StoreError("inexact participant registration"));
            }
        }
        Self::check_reservations(root)
    }

    fn check_reservations(root: &StateRootV3) -> Result<(), StoreError> {
        use super::super::super::store_schema::RetainedWorkerAuthorityRegistrationRequestStateV1 as State;
        let mut participants = std::collections::BTreeSet::new();
        let mut registrations = std::collections::BTreeSet::new();
        for (issuer, request) in &root.retained_worker_registration_request_index {
            if issuer != &request.issuer_request_id
                || !matches!(request.state, State::Reserved)
                || root
                    .current_v31
                    .population
                    .contains_key(&request.retained_participant_id)
                || !participants.insert(&request.retained_participant_id)
                || !registrations.insert(&request.registration_id)
            {
                return Err(StoreError("inexact population reservation"));
            }
        }
        if !registrations.is_empty()
            && root
                .current_v31
                .population
                .values()
                .any(|row| registrations.contains(&row.registration_id))
        {
            return Err(StoreError("participant reservation already applied"));
        }
        Ok(())
    }

    fn expand_population(root: &mut StateRootV3) -> Result<(), StoreError> {
        Self::check_reservations(root)?;
        if !root.retained_worker_registration_journal.is_empty() {
            return Err(StoreError("multiple population representations"));
        }
        for (participant, row) in std::mem::take(&mut root.current_v31.population) {
            if participant != row.retained_participant_id
                || root
                    .retained_worker_registration_request_index
                    .insert(row.issuer_request_id.clone(), Self::applied_request(&row))
                    .is_some()
                || root
                    .retained_worker_registration_journal
                    .insert(row.registration_id.clone(), row)
                    .is_some()
            {
                return Err(StoreError("ambiguous participant registration"));
            }
        }
        Ok(())
    }

    fn read_owner(&self, tag: &str) -> Result<Vec<u8>, StoreError> {
        use sha2::{Digest, Sha256};
        if tag.len() != 64 || !tag.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(StoreError("invalid owner digest"));
        }
        let dir = self
            .bootstrap
            .open_directory("authority-owners-v31")
            .map_err(|_| StoreError("open current owner directory"))?;
        let file = dir
            .open_file(tag)
            .map_err(|_| StoreError("open current owner"))?;
        let size = file
            .checked_size()
            .map_err(|_| StoreError("unsafe current owner"))?;
        let data = file
            .read_all()
            .map_err(|_| StoreError("read current owner"))?;
        if size != data.len() as u64 || format!("{:x}", Sha256::digest(&data)) != tag {
            return Err(StoreError("current owner commitment mismatch"));
        }
        Ok(data)
    }

    fn publish_owner(&self, data: &[u8], temp: &str) -> Result<String, StoreError> {
        use sha2::{Digest, Sha256};
        let tag = format!("{:x}", Sha256::digest(data));
        let dir = self
            .bootstrap
            .create_directory("authority-owners-v31")
            .map_err(|_| StoreError("create owner directory"))?;
        if dir
            .entry_kind(&tag)
            .map_err(|_| StoreError("inspect current owner"))?
            .is_none()
        {
            let mut f = self
                .tmp
                .create_file(temp)
                .map_err(|_| StoreError("stage owner"))?;
            f.write_all(data)
                .map_err(|_| StoreError("write current owner"))?;
            self.tmp
                .rename_no_replace(temp, f, &dir, &tag)
                .map_err(|_| StoreError("publish current owner"))?;
        }
        if self.read_owner(&tag)? != data {
            return Err(StoreError("current owner collision"));
        }
        Ok(tag)
    }

    pub(super) fn load_owner_claims(
        &self,
        root: &mut StateRootV3,
        owner: Option<&str>,
    ) -> Result<(), StoreError> {
        let selected = owner.map(|id| Self::connected_owners(root, id));
        for (session, tag) in &root.current_v31.branches {
            if selected.as_ref().is_some_and(|set| !set.contains(session)) {
                continue;
            }
            let bytes = self.read_owner(tag)?;
            let claim: super::super::super::store_schema::ClaimDependenciesV31 =
                canonical_json::from_slice(&bytes)
                    .map_err(|_| StoreError("decode current owner"))?;
            if !root.session_namespace_map.contains_key(session)
                || claim.endpoints.is_empty()
                || claim
                    .endpoints
                    .iter()
                    .any(|e| &e.orchestration_session_id != session)
                || root
                    .current_v31
                    .claims
                    .insert(session.clone(), claim.clone())
                    .is_some_and(|old| old != claim)
            {
                return Err(StoreError("current owner binding differs"));
            }
        }
        Ok(())
    }

    fn connected_owners(root: &StateRootV3, owner: &str) -> std::collections::BTreeSet<String> {
        let mut needed = std::collections::BTreeSet::from([owner.to_owned()]);
        // Descendants need the original source even after that source advances.
        // A source needs only the allocation's exact target contract.
        loop {
            let before = needed.len();
            for edge in root.fork_successor_allocation_map.values() {
                if needed.contains(&edge.request.target_orchestration_session_id) {
                    needed.insert(edge.request.source_orchestration_session_id.clone());
                }
            }
            if needed.len() == before {
                return needed;
            }
        }
    }

    fn read_archive(&self, tag: &str) -> Result<Vec<u8>, StoreError> {
        use sha2::{Digest, Sha256};
        let data = self
            .bootstrap
            .open_directory("authority-history-v31")
            .and_then(|d| d.open_file(tag))
            .and_then(|f| f.read_all())
            .map_err(|_| StoreError("open settled history"))?;
        if format!("{:x}", Sha256::digest(&data)) != tag {
            return Err(StoreError("settled archive commitment"));
        }
        Ok(data)
    }

    // Only called with the strict decoder's exact input. The wire MAC
    // covers those canonical bytes with the sole seal array emptied.
    // If the spelling is ever ambiguous, use the original typed encoder.
    fn unsigned_wire(bytes: &[u8], seal: &[u8]) -> Option<Vec<u8>> {
        if seal.len() != 32 {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?;
        let token = format!(r#""seal":{}"#, serde_json::to_string(seal).ok()?);
        let mut occurrences = text.match_indices(&token);
        let (at, _) = occurrences.next()?;
        if occurrences.next().is_some() {
            return None;
        }
        let mut unsigned = Vec::with_capacity(bytes.len());
        unsigned.extend_from_slice(&bytes[..at]);
        unsigned.extend_from_slice(br#""seal":[]"#);
        unsigned.extend_from_slice(&bytes[at + token.len()..]);
        Some(unsigned)
    }

    fn open_checked_wire(&self, bytes: &[u8]) -> Result<VersionedStateRoot, StoreError> {
        let version = VersionedStateRoot::decode(bytes)
            .map_err(|_| StoreError("decode versioned state root"))?;
        self.open_current_inner(version, Some(bytes))
    }

    // A supervisor transaction never publishes the HSA root. Compare
    // its original wire input under that same lock, but re-read the active
    // key, every selected claim commitment, object and key on each check.
    pub(super) fn verify_supervisor_root(
        &self,
        expected: &VersionedStateRoot,
        original: &[u8],
    ) -> Result<(), StoreError> {
        if self.bootstrap.current_only {
            if let VersionedStateRoot::V3(root) = expected {
                let seal = &root.current_v31.seal;
                if let Some(unsigned) = Self::unsigned_wire(original, seal) {
                    if self.read_versioned_root_bytes()? != original
                        || self.mac_current_bytes(root, &unsigned)? != *seal
                    {
                        return Err(StoreError("supervisor root changed"));
                    }
                    for session in root.current_v31.claims.keys() {
                        let tag = root
                            .current_v31
                            .branches
                            .get(session)
                            .ok_or(StoreError("supervisor owner absent"))?;
                        self.read_owner(tag)?;
                    }
                    return self
                        .validate_checked_versioned_root(expected, expected.bootstrap_home());
                }
            }
        }
        if &self.read_existing_versioned_without_reconciliation(expected.bootstrap_home())?
            != expected
        {
            return Err(StoreError("supervisor authority changed"));
        }
        Ok(())
    }

    pub(super) fn open_current(
        &self,
        version: VersionedStateRoot,
    ) -> Result<VersionedStateRoot, StoreError> {
        self.open_current_inner(version, None)
    }

    fn open_current_inner(
        &self,
        mut version: VersionedStateRoot,
        canonical: Option<&[u8]>,
    ) -> Result<VersionedStateRoot, StoreError> {
        let VersionedStateRoot::V3(root) = &mut version else {
            return Ok(version);
        };
        let seal = std::mem::take(&mut root.current_v31.seal);
        let expected = match canonical.and_then(|bytes| Self::unsigned_wire(bytes, &seal)) {
            Some(unsigned) => self.mac_current_bytes(root, &unsigned)?,
            None => self.root_mac(root)?,
        };
        if seal != expected
            || root.current_v31.archive.is_empty()
                != (root.current_v31.owners.is_empty() && root.current_v31.branches.is_empty())
            || !root.current_v31.claims.is_empty()
        {
            return Err(StoreError("invalid current authority seal"));
        }
        Self::expand_population(root)?;
        self.load_owner_claims(root, self.bootstrap.current_owner.as_deref())?;
        let mut handles = std::collections::BTreeSet::new();
        for (session, head) in &root.current_v31.owners {
            if session != &head.session
                || root.session_namespace_map.contains_key(session)
                || root
                    .retained_worker_registration_request_index
                    .contains_key(&head.start_request)
                || root
                    .retained_worker_registration_request_index
                    .values()
                    .any(|r| r.orchestration_session_id == *session)
                || !handles.insert(&head.produced.ref_id)
                || head.produced == head.consumed
                || root.object_index.contains_key(&head.produced.ref_id)
                || head
                    .producer
                    .post_turn_application
                    .as_ref()
                    .is_none_or(|post| post.authority_revision_after != head.revision)
            {
                return Err(StoreError("conflicting current ownership"));
            }
        }
        if self.bootstrap.current_only {
            root.current_v31.seal = seal;
            return Ok(version);
        }
        let partition = std::mem::take(&mut root.current_v31);
        if !partition.archive.is_empty() {
            let data = self.read_archive(&partition.archive)?;
            let archive: StateRootV3 = canonical_json::from_slice(&data)
                .map_err(|_| StoreError("decode settled history"))?;
            if root.authority_store_id != archive.authority_store_id
                || root.bootstrap_home != archive.bootstrap_home
                || archive.root_revision > root.root_revision
                || archive.session_namespace_map.len() != partition.owners.len()
            {
                return Err(StoreError("settled archive identity"));
            }
            for (session, claim) in &partition.claims {
                if !root.session_namespace_map.contains_key(session)
                    || archive
                        .successor_application_journal
                        .get(&claim.producer.intent_id)
                        != Some(&claim.producer)
                    || archive
                        .successor_transition_intent_map
                        .get(&claim.producer.intent_id)
                        .is_none_or(|t| {
                            &t.orchestration_session_id != session
                                || t.input_handoff != claim.input
                                || t.run_id != claim.run_id
                        })
                {
                    return Err(StoreError("archived claim producer mismatch"));
                }
            }
            for (session, head) in partition.owners {
                let Some(SessionNamespaceRecordV1::Authority(a)) =
                    archive.session_namespace_map.get(&session)
                else {
                    return Err(StoreError("archived owner absent"));
                };
                if a.authority_revision != head.revision
                    || a.internal_resume_handle_refs.last() != Some(&head.produced)
                    || a.active_authoritative_participant_id.as_ref() != Some(&head.participant)
                    || archive
                        .successor_application_journal
                        .get(&head.producer.intent_id)
                        != Some(&head.producer)
                {
                    return Err(StoreError("archive producer mismatch"));
                }
            }
            macro_rules! join {
                ($($field:ident),*)=>{$(for (k,v) in archive.$field {if root.$field.insert(k,v).is_some(){return Err(StoreError("settled row collision"));}})*}
            }
            join!(
                session_namespace_map,
                transition_intent_map,
                issuer_request_index,
                application_journal,
                successor_transition_intent_map,
                successor_issuer_request_index,
                successor_application_journal,
                start_transaction_map,
                object_index
            );
        }
        Ok(version)
    }

    pub(super) fn encode_current(
        &self,
        version: &VersionedStateRoot,
        temp: &str,
    ) -> Result<Vec<u8>, StoreError> {
        use sha2::{Digest, Sha256};
        let VersionedStateRoot::V3(base) = version else {
            return version
                .to_canonical_bytes()
                .map_err(|_| StoreError("encode authority"));
        };
        let mut root = base.as_ref().clone();
        if self.bootstrap.current_only {
            if root.current_v31.seal.is_empty() {
                return Err(StoreError("current publication lacks predecessor"));
            }
            root.current_v31.seal.clear();
        } else {
            if root.current_v31 != Default::default() {
                return Err(StoreError("partial audit publication"));
            }
            if let Some(archive) = self.split_settled(&mut root)? {
                let data = canonical_json::to_vec(&archive)
                    .map_err(|_| StoreError("encode settled history"))?;
                let tag = format!("{:x}", Sha256::digest(&data));
                let dir = self
                    .bootstrap
                    .create_directory("authority-history-v31")
                    .map_err(|_| StoreError("create history directory"))?;
                if dir
                    .entry_kind(&tag)
                    .map_err(|_| StoreError("inspect archive"))?
                    .is_none()
                {
                    let mut f = self
                        .tmp
                        .create_file(temp)
                        .map_err(|_| StoreError("create history temp"))?;
                    f.write_all(&data)
                        .map_err(|_| StoreError("write history"))?;
                    self.tmp
                        .rename_no_replace(temp, f, &dir, &tag)
                        .map_err(|_| StoreError("publish immutable history"))?;
                }
                if self.read_archive(&tag)? != data {
                    return Err(StoreError("history publication collision"));
                }
                root.current_v31.archive = tag;
            }
        }
        for (session, claim) in std::mem::take(&mut root.current_v31.claims) {
            let data = canonical_json::to_vec(&claim).map_err(|_| StoreError("encode owner"))?;
            if self.bootstrap.current_only {
                let tag = root
                    .current_v31
                    .branches
                    .get(&session)
                    .ok_or(StoreError("owner absent"))?;
                if self.read_owner(tag)? != data {
                    return Err(StoreError("owner changed across registration"));
                }
            } else {
                let tag = self.publish_owner(&data, temp)?;
                root.current_v31.branches.insert(session, tag);
            }
        }
        Self::pack_population(&mut root)?;
        root.current_v31.seal = self.root_mac(&root)?;
        canonical_json::to_vec(&root).map_err(|_| StoreError("encode signed current root"))
    }

    pub(super) fn verify_encoded_current(
        &self,
        bytes: &[u8],
        expected: &VersionedStateRoot,
    ) -> Result<(), StoreError> {
        if !matches!(expected, VersionedStateRoot::V3(_)) {
            return Ok(());
        }
        let mut observed = self.open_current(
            VersionedStateRoot::decode(bytes)
                .map_err(|_| StoreError("decode staged current root"))?,
        )?;
        if let (VersionedStateRoot::V3(root), VersionedStateRoot::V3(base)) =
            (&mut observed, expected)
        {
            if self.bootstrap.current_only {
                root.current_v31.seal.clone_from(&base.current_v31.seal);
            }
        }
        if &observed != expected {
            return Err(StoreError("staged current root differs from proposal"));
        }
        Ok(())
    }
}

// Only this refusal follows a verified current root with no selected session.
pub(super) const MISSING_CURRENT_OWNER: &str = "selected current owner missing";
