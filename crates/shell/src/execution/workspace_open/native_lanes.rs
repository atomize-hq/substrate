//! Native-account Lane metadata authority; live-World coordination is a separate surface.
use super::*;

#[cfg(target_pointer_width = "64")]
pub(crate) mod worlds;
use crate::execution::workspace_read_cut as cut;
use std::os::unix::fs::MetadataExt;
use substrate_broker::{NativeLaneGrantV1, WorkspaceAuthorityDecisionV1::Allow};
use transport_api_types::{
    WorkspaceLaneResourceV1, WorkspaceLanesOperationV1 as O, WorkspaceLanesRefusalV1 as F,
    WorkspaceLanesRequestV1, WorkspaceLanesResponseV1 as R,
};

/// Only this native boundary can construct a current, exact-resource metadata permit.
/// A declaration or request body alone cannot supply this value.
pub(crate) struct NativeLaneAuthorizationV1 {
    native: NativeOwnerBindingV1,
    resource: WorkspaceLaneResourceV1,
    parent: File,
    revision: cut::SettingsRevisionV1,
    source: cut::SourceIdentityV1,
    grant: NativeLaneGrantV1,
    exclusive: bool,
}

impl NativeLaneAuthorizationV1 {
    fn hold(
        context: &WorkspaceNativeSettingsContextV1,
        request: &WorkspaceLanesRequestV1,
    ) -> Result<Self, F> {
        Self::hold_resource(
            context,
            &request.resource,
            matches!(
                request.operation,
                O::Create { .. } | O::Update { .. } | O::Recover { .. }
            ),
        )
    }

    fn hold_resource(
        context: &WorkspaceNativeSettingsContextV1,
        resource: &WorkspaceLaneResourceV1,
        write: bool,
    ) -> Result<Self, F> {
        let native = context.owner_binding().map_err(|_| F::Denied)?;
        let parent = cut::directory(Path::new(&native.home.physical_path), native.owner.uid)
            .map_err(|_| F::Denied)?;
        let meta = parent.metadata().map_err(|_| F::Unavailable)?;
        if (meta.dev(), meta.ino()) != (native.home.device_id, native.home.inode) {
            return Err(F::Denied);
        }
        let aliases_control =
            std::fs::symlink_metadata(Path::new(&resource.workspace_path).join(".substrate"))
                .is_ok_and(|m| m.is_dir() && (m.dev(), m.ino()) == (meta.dev(), meta.ino()));
        let exclusive = write && aliases_control;
        if unsafe {
            libc::flock(
                parent.as_raw_fd(),
                if exclusive {
                    libc::LOCK_EX
                } else {
                    libc::LOCK_SH
                },
            )
        } != 0
        {
            return Err(F::Unavailable);
        }
        let revision =
            cut::read_revision(&parent, "policy.yaml", native.owner.uid).map_err(|_| F::Denied)?;
        let (bytes, source) = cut::source_bytes(&parent, "policy.yaml", native.owner.uid)
            .map_err(|_| F::Denied)?
            .ok_or(F::Denied)?;
        let declarations = crate::execution::policy_model::parse_policy_patch_yaml(
            &Path::new(&native.home.physical_path).join("policy.yaml"),
            std::str::from_utf8(&bytes).map_err(|_| F::Denied)?,
        )
        .map_err(|_| F::Denied)?;
        let grant = declarations
            .native_lanes
            .for_workspace(&resource.workspace_ref, &resource.workspace_incarnation)
            .cloned()
            .ok_or(F::Denied)?;
        // Result lookup/disclosure is independent from permission to publish a new mutation.
        if grant.read != Some(Allow) {
            return Err(F::Denied);
        }
        let guard = Self {
            native,
            resource: resource.clone(),
            parent,
            revision,
            source,
            grant,
            exclusive,
        };
        guard.revalidate(context, resource)?;
        Ok(guard)
    }

    pub(crate) fn revalidate(
        &self,
        context: &WorkspaceNativeSettingsContextV1,
        resource: &WorkspaceLaneResourceV1,
    ) -> Result<(), F> {
        if resource != &self.resource
            || context.owner_binding().map_err(|_| F::Denied)? != self.native
        {
            return Err(F::Denied);
        }
        let meta = self.parent.metadata().map_err(|_| F::Changed)?;
        if (meta.dev(), meta.ino()) != (self.native.home.device_id, self.native.home.inode)
            || cut::read_revision(&self.parent, "policy.yaml", self.native.owner.uid)
                .map_err(|_| F::Changed)?
                != self.revision
            || cut::source_identity(&self.parent, "policy.yaml", self.native.owner.uid)
                .map_err(|_| F::Changed)?
                .as_ref()
                != Some(&self.source)
        {
            return Err(F::Changed);
        }
        Ok(())
    }

    pub(crate) fn allows_mutation(&self, operation: &O) -> bool {
        match operation {
            O::Create { .. } => self.grant.create == Some(Allow),
            O::Update { .. } => self.grant.update == Some(Allow),
            _ => false,
        }
    }

    pub(crate) fn protects_control(&self, control: &File, write: bool) -> Result<bool, F> {
        let meta = control.metadata().map_err(|_| F::Changed)?;
        let same = (meta.dev(), meta.ino()) == (self.native.home.device_id, self.native.home.inode);
        if same && write && !self.exclusive {
            return Err(F::Changed);
        }
        Ok(same)
    }
}

pub(crate) fn run_native_workspace_lanes_request_v1(
    carrier: &InstallBootstrapContextCarrierV1,
    request: &WorkspaceLanesRequestV1,
) -> R {
    if request.validate().is_err() {
        return R::Refused {
            reason: F::InvalidRequest,
        };
    }
    let context = match WorkspaceNativeSettingsContextV1::from_native_invocation(carrier) {
        Ok(context) => context,
        Err(_) => return R::Refused { reason: F::Denied },
    };
    let authorization = match NativeLaneAuthorizationV1::hold(&context, request) {
        Ok(guard) => guard,
        Err(reason) => return R::Refused { reason },
    };
    let mut output = R::Refused {
        reason: F::Unavailable,
    };
    let settings = WorkspaceOpenAdapter::with_native_operation_v1(
        Path::new(&request.resource.workspace_path),
        &context,
        &mut |_, boundary, sources_current| {
            output = owner::native_lanes::operate(
                boundary,
                &context,
                &authorization,
                request,
                sources_current,
            );
            Ok(())
        },
    );
    if !matches!(settings, WorkspaceSettingsLoadV1::SettingsObserved(_))
        || authorization
            .revalidate(&context, &request.resource)
            .is_err()
    {
        match (&request.operation, &output) {
            (
                O::Create { operation_key, .. }
                | O::Update { operation_key, .. }
                | O::Recover { operation_key },
                R::Applied { .. } | R::Uncertain { .. },
            ) => R::Uncertain {
                operation_key: operation_key.clone(),
            },
            _ => R::Refused { reason: F::Changed },
        }
    } else {
        output
    }
}
