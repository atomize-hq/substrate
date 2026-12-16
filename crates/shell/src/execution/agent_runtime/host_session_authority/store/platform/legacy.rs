use super::{DirectoryEntry, EntryKind, StoreError, TrustedDirectory};

pub(super) struct LegacyObservation {
    pub(super) sessions: LegacyCollectionObservation,
    pub(super) participants: LegacyCollectionObservation,
    pub(super) has_artifact: bool,
}

impl LegacyObservation {
    pub(super) fn capture(root: &TrustedDirectory) -> Result<Self, StoreError> {
        let sessions =
            LegacyCollectionObservation::capture(root, &["run", "agent-hub", "sessions"], true)?;
        let participants = LegacyCollectionObservation::capture(
            root,
            &["run", "agent-hub", "participants"],
            false,
        )?;
        Ok(Self {
            has_artifact: sessions.has_artifact || participants.has_artifact,
            sessions,
            participants,
        })
    }

    pub(super) fn revalidate(&self, root: &TrustedDirectory) -> Result<(), StoreError> {
        if self.has_artifact {
            return Err(StoreError("pre-A1 authority state was observed"));
        }
        self.sessions.revalidate(root)?;
        self.participants.revalidate(root)
    }
}

pub(super) struct LegacyCollectionObservation {
    pub(super) components: Vec<ObservedLegacyDirectory>,
    pub(super) missing_suffix: Vec<String>,
    recursive: bool,
    has_artifact: bool,
}

pub(super) struct ObservedLegacyDirectory {
    pub(super) entry: DirectoryEntry,
    pub(super) directory: TrustedDirectory,
}

impl LegacyCollectionObservation {
    fn capture(
        root: &TrustedDirectory,
        names: &[&str],
        recursive: bool,
    ) -> Result<Self, StoreError> {
        let mut components = Vec::new();
        let mut missing_suffix = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let parent = components
                .last()
                .map(|value: &ObservedLegacyDirectory| &value.directory)
                .unwrap_or(root);
            let entry = parent
                .named_entry(name)
                .map_err(|_| StoreError("inspect exact legacy authority path"))?;
            let Some(entry) = entry else {
                missing_suffix.extend(names[index..].iter().map(|value| (*value).to_string()));
                break;
            };
            let directory = parent
                .open_controlled_directory_entry(&entry)
                .map_err(|_| StoreError("open legacy authority path"))?;
            components.push(ObservedLegacyDirectory { entry, directory });
        }
        let has_artifact = if missing_suffix.is_empty() {
            let collection = &components
                .last()
                .ok_or(StoreError("legacy collection observation is empty"))?
                .directory;
            if recursive {
                inspect_legacy_tree(collection)?
            } else {
                inspect_legacy_level(collection)?
            }
        } else {
            false
        };
        Ok(Self {
            components,
            missing_suffix,
            recursive,
            has_artifact,
        })
    }

    fn revalidate(&self, root: &TrustedDirectory) -> Result<(), StoreError> {
        let mut parent = root;
        for component in &self.components {
            parent
                .revalidate_entry(&component.entry)
                .map_err(|_| StoreError("legacy authority directory identity changed"))?;
            let reopened = parent
                .open_controlled_directory_entry(&component.entry)
                .map_err(|_| StoreError("reopen observed legacy authority directory"))?;
            drop(reopened);
            parent = &component.directory;
        }
        if let Some(first_missing) = self.missing_suffix.first() {
            if parent
                .entry_kind(first_missing)
                .map_err(|_| StoreError("revalidate missing legacy authority suffix"))?
                .is_some()
            {
                return Err(StoreError("missing legacy authority suffix appeared"));
            }
            return Ok(());
        }
        let has_artifact = if self.recursive {
            inspect_legacy_tree(parent)?
        } else {
            inspect_legacy_level(parent)?
        };
        if has_artifact {
            Err(StoreError("pre-A1 authority state appeared"))
        } else {
            Ok(())
        }
    }
}

fn inspect_legacy_tree(directory: &TrustedDirectory) -> Result<bool, StoreError> {
    let entries = directory
        .entries()
        .map_err(|_| StoreError("enumerate legacy session state"))?;
    let mut found = false;
    for entry in entries {
        found = true;
        match entry.kind {
            EntryKind::Directory => {
                let child = directory
                    .open_controlled_directory_entry(&entry)
                    .map_err(|_| StoreError("open legacy session directory"))?;
                inspect_legacy_tree(&child)?;
            }
            EntryKind::RegularFile => directory
                .revalidate_entry(&entry)
                .map_err(|_| StoreError("validate legacy session record"))?,
            EntryKind::Symlink | EntryKind::Other => {
                return Err(StoreError("legacy session state is unsafe"));
            }
        }
    }
    Ok(found)
}

fn inspect_legacy_level(directory: &TrustedDirectory) -> Result<bool, StoreError> {
    let entries = directory
        .entries()
        .map_err(|_| StoreError("enumerate legacy participant state"))?;
    for entry in &entries {
        match entry.kind {
            EntryKind::Directory => {
                directory
                    .open_controlled_directory_entry(entry)
                    .map_err(|_| StoreError("validate legacy participant directory"))?;
            }
            EntryKind::RegularFile => directory
                .revalidate_entry(entry)
                .map_err(|_| StoreError("validate legacy participant record"))?,
            EntryKind::Symlink | EntryKind::Other => {
                return Err(StoreError("legacy participant state is unsafe"));
            }
        }
    }
    Ok(!entries.is_empty())
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use super::LegacyObservation;
    use crate::execution::agent_runtime::host_session_authority::trusted_fs::TrustedAuthorityRoot;
    use std::{
        ffi::OsStr,
        fs,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    };

    #[test]
    fn test_legacy_exclusion_checks_exact_paths_and_revalidates_absence() {
        let home = tempfile::tempdir_in(std::env::var_os("HOME").unwrap()).unwrap();
        fs::set_permissions(home.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let trusted = TrustedAuthorityRoot::open(home.path()).unwrap();
        let run = trusted
            .directory()
            .create_directory_entry_exclusive("run")
            .unwrap()
            .1;
        run.create_directory_entry_exclusive("agent-hub").unwrap();
        let hub = home.path().join("run/agent-hub");
        // A name that a full inventory refuses must not affect exact exclusion.
        fs::write(hub.join(OsStr::from_bytes(b"unrelated-\xff")), b"").unwrap();
        let observed = LegacyObservation::capture(trusted.directory()).unwrap();
        assert!(!observed.has_artifact);
        observed.revalidate(trusted.directory()).unwrap();

        fs::create_dir(hub.join("participants")).unwrap();
        assert!(observed.revalidate(trusted.directory()).is_err());
        let entry = hub.join("participants/legacy-record.json");
        fs::write(&entry, b"{}").unwrap();
        fs::set_permissions(&entry, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(
            LegacyObservation::capture(trusted.directory())
                .unwrap()
                .has_artifact
        );

        std::os::unix::fs::symlink("participants", hub.join("sessions")).unwrap();
        assert!(LegacyObservation::capture(trusted.directory()).is_err());
    }
}
