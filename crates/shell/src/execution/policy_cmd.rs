#[cfg(unix)]
use crate::execution::agent_runtime::host_session_authority::trusted_fs::TrustedAuthorityRoot;
#[cfg(unix)]
use crate::execution::agent_runtime::HostSessionAuthority;
use crate::execution::cli::{
    Cli, ConfigResetArgs, PolicyAction, PolicyCmd, PolicyCurrentAction, PolicyGlobalAction,
    PolicyGlobalCmd, PolicyInitArgs, PolicySetArgs, PolicyShowArgs, PolicyWorkspaceAction,
    PolicyWorkspaceCmd,
};
use crate::execution::config_model;
use crate::execution::policy_model::PolicyPatch;
use crate::execution::{policy_model, workspace};
use anyhow::{anyhow, Context, Result};
use serde::ser::SerializeMap;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use substrate_broker::{Policy, PolicyExplainV1, WorldFsDenyEnforcement};
use tempfile::NamedTempFile;
#[cfg(unix)]
use transport_api_types::InstallBootstrapContextCarrierV1;

const DEFAULT_GLOBAL_POLICY_PATCH_HEADER: &str = r#"# Substrate policy patch (sparse overrides; scope=global).
# - This file is a YAML mapping of global-scoped policy overrides.
# - Omitted keys inherit from defaults (and from workspace overrides when applicable).
# - View the effective merged policy with: `substrate policy current show --explain`
"#;

const DEFAULT_WORKSPACE_POLICY_PATCH_HEADER: &str = r#"# Substrate policy patch (sparse overrides; scope=workspace).
# - This file is a YAML mapping of workspace-scoped policy overrides.
# - Omitted keys inherit from global policy + defaults.
# - View the effective merged policy with: `substrate policy current show --explain`
"#;

pub(crate) fn handle_policy_command(
    cmd: &PolicyCmd,
    _cli: &Cli,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> i32 {
    let result = match &cmd.action {
        PolicyAction::Current(cmd) => match &cmd.action {
            PolicyCurrentAction::Show(args) => run_current_show(
                args,
                #[cfg(unix)]
                install_context,
            ),
        },
        PolicyAction::Init(args) => run_workspace_init(args),
        PolicyAction::Show(args) => run_current_show(
            args,
            #[cfg(unix)]
            install_context,
        ),
        PolicyAction::Set(args) => run_workspace_set(args),
        PolicyAction::Global(cmd) => run_global(cmd),
        PolicyAction::Workspace(cmd) => run_workspace(cmd),
    };

    match result {
        Ok(()) => 0,
        Err(err) if err.is::<ActionableError>() => {
            eprintln!("{:#}", err);
            2
        }
        Err(err) if config_model::is_user_error(&err) => {
            eprintln!("{err}");
            2
        }
        Err(err) => {
            eprintln!("{:#}", err);
            1
        }
    }
}

#[derive(Debug)]
struct ActionableError(String);

impl std::fmt::Display for ActionableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ActionableError {}

fn actionable(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(ActionableError(message.into()))
}

fn run_global(cmd: &PolicyGlobalCmd) -> Result<()> {
    match &cmd.action {
        PolicyGlobalAction::Init(args) => run_global_init(args),
        PolicyGlobalAction::Show(args) => run_global_show(args),
        PolicyGlobalAction::Set(args) => run_global_set(args),
        PolicyGlobalAction::Reset(args) => run_global_reset(args),
    }
}

fn run_workspace(cmd: &PolicyWorkspaceCmd) -> Result<()> {
    match &cmd.action {
        PolicyWorkspaceAction::Show(args) => run_workspace_show(args),
        PolicyWorkspaceAction::Set(args) => run_workspace_set(args),
        PolicyWorkspaceAction::Reset(args) => run_workspace_reset(args),
    }
}

fn run_global_init(args: &PolicyInitArgs) -> Result<()> {
    let path = policy_model::global_policy_path()?;
    let existed = path.exists();

    if existed && !args.force {
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let _ = policy_model::parse_policy_patch_yaml(&path, &raw)?;
        return Ok(());
    }

    let patch = PolicyPatch::default();
    write_atomic_patch_yaml(&path, DEFAULT_GLOBAL_POLICY_PATCH_HEADER, None, &patch)
        .with_context(|| format!("failed to write {}", path.display()))?;
    crate::execution::policy_snapshot::invalidate_policy_snapshot_cache();

    if existed {
        println!(
            "substrate: overwrote policy patch at {} (--force)",
            path.display()
        );
    } else {
        println!("substrate: wrote global policy patch to {}", path.display());
    }

    Ok(())
}

fn run_global_show(args: &PolicyShowArgs) -> Result<()> {
    if args.explain {
        return Err(config_model::user_error(
            "--explain is only supported for `substrate policy current show`",
        ));
    }

    let (patch, _) = policy_model::read_global_policy_patch_or_empty()?;
    if patch.is_empty() {
        eprintln!("substrate: note: global policy patch is empty (no overrides); run 'substrate policy current show --explain' to view the effective policy for this directory");
    }
    print_patch(&patch, args.json)?;
    Ok(())
}

fn run_global_set(args: &PolicySetArgs) -> Result<()> {
    let path = policy_model::global_policy_path()?;
    run_policy_patch_edit(&path, false, PolicyEdit::Set(args), args.json)
}

fn run_global_reset(args: &ConfigResetArgs) -> Result<()> {
    let path = policy_model::global_policy_path()?;
    run_policy_patch_edit(&path, false, PolicyEdit::Reset(args), false)
}

fn run_workspace_init(args: &PolicyInitArgs) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let workspace_root = require_workspace(&cwd)?;
    let path = policy_model::workspace_policy_path(&workspace_root);
    let existed = path.exists();

    if existed && !args.force {
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let _ = policy_model::parse_policy_patch_yaml(&path, &raw)?;
        return Ok(());
    }

    let patch = PolicyPatch::default();
    write_atomic_patch_yaml(
        &path,
        DEFAULT_WORKSPACE_POLICY_PATCH_HEADER,
        (if existed {
            Some(read_comment_header_prefix(&path)?)
        } else {
            None
        })
        .as_deref(),
        &patch,
    )
    .with_context(|| format!("failed to write {}", path.display()))?;
    crate::execution::policy_snapshot::invalidate_policy_snapshot_cache();

    if existed {
        println!(
            "substrate: overwrote workspace policy patch at {} (--force)",
            path.display()
        );
    } else {
        println!(
            "substrate: wrote workspace policy patch to {}",
            path.display()
        );
    }

    Ok(())
}

fn run_workspace_show(args: &PolicyShowArgs) -> Result<()> {
    if args.explain {
        return Err(config_model::user_error(
            "--explain is only supported for `substrate policy current show`",
        ));
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let workspace_root = require_workspace(&cwd)?;
    let path = policy_model::workspace_policy_path(&workspace_root);

    let raw = fs::read_to_string(&path).with_context(|| {
        format!(
            "failed to read {}; run `substrate workspace init --force` to repair the workspace",
            path.display()
        )
    })?;
    let patch = policy_model::parse_policy_patch_yaml(&path, &raw)?;
    if patch.is_empty() {
        eprintln!("substrate: note: workspace policy patch is empty (no overrides); run 'substrate policy current show --explain' to view the effective policy for this directory");
    }
    print_patch(&patch, args.json)?;
    Ok(())
}

fn run_current_show(
    args: &PolicyShowArgs,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if !args.explain {
        eprintln!(
            "substrate: note: showing effective merged policy; use --explain to view per-key sources"
        );
    }
    #[cfg(unix)]
    let (policy, explain) = {
        let root =
            TrustedAuthorityRoot::open(Path::new(&install_context.context.selected_host_prefix))
                .map_err(|error| anyhow!("failed to open selected policy root: {error}"))?;
        let authority = HostSessionAuthority::from_trusted_root(root)
            .map_err(|error| anyhow!("failed to bind selected policy root: {error}"))?;
        policy_model::resolve_effective_policy_with_explain_for_bootstrap_home(
            &cwd,
            &authority.bootstrap_home(),
            args.explain,
        )?
    };
    #[cfg(not(unix))]
    let (policy, explain) =
        substrate_broker::resolve_effective_policy_with_explain(&cwd, args.explain)
            .map_err(|err| config_model::user_error(err.to_string()))?;
    if let Some(explain) = explain {
        print_explain(&explain)?;
    }
    print_policy(&policy, args.json)?;
    Ok(())
}

fn run_workspace_set(args: &PolicySetArgs) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let root = require_workspace(&cwd)?;
    run_policy_patch_edit(
        &policy_model::workspace_policy_path(&root),
        true,
        PolicyEdit::Set(args),
        args.json,
    )
}

fn run_workspace_reset(args: &ConfigResetArgs) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let root = require_workspace(&cwd)?;
    run_policy_patch_edit(
        &policy_model::workspace_policy_path(&root),
        true,
        PolicyEdit::Reset(args),
        false,
    )
}

enum PolicyEdit<'a> {
    Set(&'a PolicySetArgs),
    Reset(&'a ConfigResetArgs),
}

fn run_policy_patch_edit(
    path: &Path,
    workspace_scope: bool,
    edit: PolicyEdit<'_>,
    json: bool,
) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("source parent absent"))?;
    fs::create_dir_all(parent)?;
    #[cfg(target_os = "linux")]
    let preimage = crate::execution::workspace_read_cut::settings_preimage(path)?;
    let legacy_read = || -> Result<Option<String>> {
        match fs::read_to_string(path) {
            Ok(raw) => Ok(Some(raw)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
    #[cfg(target_os = "linux")]
    let old_raw = match &preimage {
        Some(p) => p
            .bytes
            .as_ref()
            .map(|b| String::from_utf8(b.clone()))
            .transpose()?,
        None => legacy_read()?,
    };
    #[cfg(not(target_os = "linux"))]
    let old_raw = legacy_read()?;
    if workspace_scope && old_raw.is_none() {
        return Err(actionable(
            "Workspace policy is absent; initialize it explicitly",
        ));
    }
    let mut patch = match &old_raw {
        Some(raw) => policy_model::parse_policy_patch_yaml(path, raw)?,
        None => PolicyPatch::default(),
    };
    let reserved = |key: &str| key == "native_lanes" || key.starts_with("native_lanes.");
    let changed = match edit {
        PolicyEdit::Set(args) => {
            let updates = config_model::parse_updates(&args.updates)?;
            if workspace_scope && updates.iter().any(|u| reserved(&u.key)) {
                return Err(actionable(
                    "native_lanes requires an installed-home policy edit",
                ));
            }
            policy_model::apply_updates_to_policy_patch(&mut patch, &updates)?
        }
        PolicyEdit::Reset(args) => {
            if workspace_scope && args.keys.iter().any(|k| reserved(k)) {
                return Err(actionable(
                    "native_lanes requires an installed-home policy edit",
                ));
            }
            policy_model::reset_policy_patch_keys(&mut patch, &args.keys)?
        }
    };
    let published = changed || old_raw.is_none();
    #[cfg(target_os = "linux")]
    let mut receipt = None;
    if published {
        let header = old_raw
            .as_ref()
            .map(|raw| read_comment_header_prefix_from_raw(raw));
        let default_header = if workspace_scope {
            DEFAULT_WORKSPACE_POLICY_PATCH_HEADER
        } else {
            DEFAULT_GLOBAL_POLICY_PATCH_HEADER
        };
        #[cfg(target_os = "linux")]
        if let Some(preimage) = &preimage {
            let bytes = render_policy_patch(default_header, header.as_deref(), &patch)?;
            receipt = Some(
                crate::execution::workspace_read_cut::publish_settings_preimage(
                    path,
                    preimage,
                    Some(bytes.as_bytes()),
                )?,
            );
        } else {
            write_atomic_patch_yaml(path, default_header, header.as_deref(), &patch)?;
        }
        #[cfg(not(target_os = "linux"))]
        write_atomic_patch_yaml(path, default_header, header.as_deref(), &patch)?;
        crate::execution::policy_snapshot::invalidate_policy_snapshot_cache();
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (effective, _) = match substrate_broker::resolve_effective_policy_with_explain(&cwd, false)
    {
        Ok(value) => value,
        Err(error) => {
            if published {
                #[cfg(target_os = "linux")]
                if let Some(receipt) = &receipt {
                    // A concurrent revision or uncertain protected write is retained, never overwritten.
                    let _ = crate::execution::workspace_read_cut::publish_settings_preimage(
                        path,
                        receipt,
                        old_raw.as_deref().map(str::as_bytes),
                    );
                } else {
                    rollback_policy_file(path, old_raw.as_deref());
                }
                #[cfg(not(target_os = "linux"))]
                rollback_policy_file(path, old_raw.as_deref());
                crate::execution::policy_snapshot::invalidate_policy_snapshot_cache();
            }
            return Err(config_model::user_error(error.to_string()));
        }
    };
    print_policy(&effective, json)
}

fn require_workspace(cwd: &Path) -> Result<PathBuf> {
    workspace::find_workspace_root(cwd).ok_or_else(|| {
        actionable("substrate: not in a workspace; run `substrate workspace init`".to_string())
    })
}

#[derive(Debug, Clone)]
struct SortedMetadata<'a>(&'a HashMap<String, String>);

impl Serialize for SortedMetadata<'_> {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut entries: Vec<_> = self.0.iter().collect();
        entries.sort_by_key(|(key, _)| *key);

        let mut map = serializer.serialize_map(Some(entries.len()))?;
        for (key, value) in entries {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

#[derive(Debug)]
struct EffectivePolicyDisplayV3<'a> {
    policy: &'a Policy,
    world_fs: WorldFsEffectiveDisplayV3,
    llm: LlmEffectiveDisplayV1,
    agents: AgentsEffectiveDisplayV1,
    workflow: WorkflowEffectiveDisplayV1,
    metadata: SortedMetadata<'a>,
}

impl Serialize for EffectivePolicyDisplayV3<'_> {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let policy = self.policy;
        let mut map = serializer.serialize_map(Some(14))?;
        map.serialize_entry("id", &policy.id)?;
        map.serialize_entry("name", &policy.name)?;
        map.serialize_entry("world_fs", &self.world_fs)?;
        map.serialize_entry("llm", &self.llm)?;
        map.serialize_entry("agents", &self.agents)?;
        map.serialize_entry("workflow", &self.workflow)?;
        map.serialize_entry("net_allowed", &policy.net_allowed)?;
        map.serialize_entry("cmd_allowed", &policy.cmd_allowed)?;
        map.serialize_entry("cmd_denied", &policy.cmd_denied)?;
        map.serialize_entry("cmd_isolated", &policy.cmd_isolated)?;
        map.serialize_entry("require_approval", &policy.require_approval)?;
        map.serialize_entry("allow_shell_operators", &policy.allow_shell_operators)?;
        map.serialize_entry("limits", &policy.limits)?;
        map.serialize_entry("metadata", &self.metadata)?;
        map.end()
    }
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct WorldFsEffectiveDisplayV3 {
    host_visible: bool,
    fail_closed: WorldFsFailClosedEffectiveDisplayV3,
    #[serde(skip_serializing_if = "Option::is_none")]
    deny_enforcement: Option<WorldFsDenyEnforcement>,
    caged_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    discover: Option<WorldFsDimensionEffectiveDisplayV3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    read: Option<WorldFsDimensionEffectiveDisplayV3>,
    write: WorldFsWriteEffectiveDisplayV3,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct WorldFsFailClosedEffectiveDisplayV3 {
    routing: bool,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct WorldFsDimensionEffectiveDisplayV3 {
    allow_list: Vec<String>,
    deny_list: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct WorldFsWriteEffectiveDisplayV3 {
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    allow_list: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deny_list: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct LlmEffectiveDisplayV1 {
    fail_closed: LlmFailClosedEffectiveDisplayV1,
    require_approval: bool,
    allowed_backends: Vec<String>,
    constraints: LlmConstraintsEffectiveDisplayV1,
    secrets: LlmSecretsEffectiveDisplayV1,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct LlmFailClosedEffectiveDisplayV1 {
    routing: bool,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct LlmSecretsEffectiveDisplayV1 {
    env_allowed: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct LlmConstraintsEffectiveDisplayV1 {
    routers: Vec<String>,
    providers: Vec<String>,
    protocols: Vec<String>,
    auth_authorities: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsEffectiveDisplayV1 {
    allowed_backends: Vec<String>,
    fail_closed: AgentsFailClosedEffectiveDisplayV1,
    host_credentials: AgentsHostCredentialsEffectiveDisplayV1,
    world_dispatch: AgentsWorldDispatchEffectiveDisplayV1,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsFailClosedEffectiveDisplayV1 {
    routing: bool,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsHostCredentialsEffectiveDisplayV1 {
    read: AgentsHostCredentialsReadEffectiveDisplayV1,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsHostCredentialsReadEffectiveDisplayV1 {
    allowed_backends: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsWorldDispatchEffectiveDisplayV1 {
    enabled: bool,
    allowed_backends: Vec<String>,
    allowed_actions: Vec<String>,
    allowed_modes: Vec<String>,
    same_session_only: bool,
    same_world_binding_only: bool,
    allow_capability_narrowing: bool,
    max_live_retained_workers: u32,
    max_concurrent_ephemeral: u32,
    fork: AgentsWorldDispatchForkEffectiveDisplayV1,
    obligations: AgentsWorldDispatchObligationsEffectiveDisplayV1,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsWorldDispatchForkEffectiveDisplayV1 {
    requests_allowed: bool,
    recommendations_allowed: bool,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct AgentsWorldDispatchObligationsEffectiveDisplayV1 {
    approval_allowed: bool,
    approval_response_allowed: bool,
    follow_up_allowed: bool,
    blocked_allowed: bool,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkflowEffectiveDisplayV1 {
    router: WorkflowRouterEffectiveDisplayV1,
}

#[derive(Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkflowRouterEffectiveDisplayV1 {
    enabled: bool,
    allow_cross_workspace: bool,
    allowed_rule_ids: Vec<String>,
    allowed_workflow_ids: Vec<String>,
    allowed_target_workspace_ids: Vec<String>,
}

fn display_policy_v3(policy: &Policy) -> Result<EffectivePolicyDisplayV3<'_>> {
    let (discover, read, write_allow_list, write_deny_list) = if policy.world_fs_host_visible {
        (None, None, None, None)
    } else {
        let read = policy
            .world_fs_read
            .as_ref()
            .context("effective policy was missing world_fs.read in full isolation")?;
        let discover = policy
            .world_fs_discover
            .as_ref()
            .or(policy.world_fs_read.as_ref())
            .context("effective policy was missing world_fs.discover in full isolation")?;

        let read = Some(WorldFsDimensionEffectiveDisplayV3 {
            allow_list: read.allow_list.clone(),
            deny_list: read.deny_list.clone(),
        });
        let discover = Some(WorldFsDimensionEffectiveDisplayV3 {
            allow_list: discover.allow_list.clone(),
            deny_list: discover.deny_list.clone(),
        });

        if policy.world_fs_write_enabled {
            let write = policy
                .world_fs_write
                .as_ref()
                .context("effective policy was missing world_fs.write in full isolation")?;
            (
                discover,
                read,
                Some(write.allow_list.clone()),
                Some(write.deny_list.clone()),
            )
        } else {
            // When writes are disabled, keep the V3 shape stable by rendering empty lists.
            (discover, read, Some(Vec::new()), Some(Vec::new()))
        }
    };

    Ok(EffectivePolicyDisplayV3 {
        policy,
        world_fs: WorldFsEffectiveDisplayV3 {
            host_visible: policy.world_fs_host_visible,
            fail_closed: WorldFsFailClosedEffectiveDisplayV3 {
                routing: policy.world_fs_fail_closed_routing,
            },
            deny_enforcement: policy.world_fs_deny_enforcement,
            caged_required: policy.world_fs_caged_required,
            discover,
            read,
            write: WorldFsWriteEffectiveDisplayV3 {
                enabled: policy.world_fs_write_enabled,
                allow_list: write_allow_list,
                deny_list: write_deny_list,
            },
        },
        llm: LlmEffectiveDisplayV1 {
            fail_closed: LlmFailClosedEffectiveDisplayV1 {
                routing: policy.llm_fail_closed_routing,
            },
            require_approval: policy.llm_require_approval,
            allowed_backends: policy.llm_allowed_backends.clone(),
            constraints: LlmConstraintsEffectiveDisplayV1 {
                routers: policy.llm_constraints_routers.clone(),
                providers: policy.llm_constraints_providers.clone(),
                protocols: policy.llm_constraints_protocols.clone(),
                auth_authorities: policy.llm_constraints_auth_authorities.clone(),
            },
            secrets: LlmSecretsEffectiveDisplayV1 {
                env_allowed: policy.llm_secrets_env_allowed.clone(),
            },
        },
        agents: AgentsEffectiveDisplayV1 {
            allowed_backends: policy.agents_allowed_backends.clone(),
            fail_closed: AgentsFailClosedEffectiveDisplayV1 {
                routing: policy.agents_fail_closed_routing,
            },
            host_credentials: AgentsHostCredentialsEffectiveDisplayV1 {
                read: AgentsHostCredentialsReadEffectiveDisplayV1 {
                    allowed_backends: policy.agents_host_credentials_read_allowed_backends.clone(),
                },
            },
            world_dispatch: AgentsWorldDispatchEffectiveDisplayV1 {
                enabled: policy.agents_world_dispatch_enabled,
                allowed_backends: policy.agents_world_dispatch_allowed_backends.clone(),
                allowed_actions: policy.agents_world_dispatch_allowed_actions.clone(),
                allowed_modes: policy.agents_world_dispatch_allowed_modes.clone(),
                same_session_only: policy.agents_world_dispatch_same_session_only,
                same_world_binding_only: policy.agents_world_dispatch_same_world_binding_only,
                allow_capability_narrowing: policy.agents_world_dispatch_allow_capability_narrowing,
                max_live_retained_workers: policy.agents_world_dispatch_max_live_retained_workers,
                max_concurrent_ephemeral: policy.agents_world_dispatch_max_concurrent_ephemeral,
                fork: AgentsWorldDispatchForkEffectiveDisplayV1 {
                    requests_allowed: policy.agents_world_dispatch_fork_requests_allowed,
                    recommendations_allowed: policy
                        .agents_world_dispatch_fork_recommendations_allowed,
                },
                obligations: AgentsWorldDispatchObligationsEffectiveDisplayV1 {
                    approval_allowed: policy.agents_world_dispatch_obligations_approval_allowed,
                    approval_response_allowed: policy
                        .agents_world_dispatch_obligations_approval_response_allowed,
                    follow_up_allowed: policy.agents_world_dispatch_obligations_follow_up_allowed,
                    blocked_allowed: policy.agents_world_dispatch_obligations_blocked_allowed,
                },
            },
        },
        workflow: WorkflowEffectiveDisplayV1 {
            router: WorkflowRouterEffectiveDisplayV1 {
                enabled: policy.workflow_router_enabled,
                allow_cross_workspace: policy.workflow_router_allow_cross_workspace,
                allowed_rule_ids: policy.workflow_router_allowed_rule_ids.clone(),
                allowed_workflow_ids: policy.workflow_router_allowed_workflow_ids.clone(),
                allowed_target_workspace_ids: policy
                    .workflow_router_allowed_target_workspace_ids
                    .clone(),
            },
        },
        metadata: SortedMetadata(&policy.metadata),
    })
}

fn print_policy(policy: &Policy, json: bool) -> Result<()> {
    let display = display_policy_v3(policy)?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&display).context("failed to serialize JSON")?
        );
        return Ok(());
    }
    println!(
        "{}",
        serde_yaml::to_string(&display).context("failed to serialize YAML")?
    );
    Ok(())
}

fn print_patch(patch: &PolicyPatch, json: bool) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string(patch).context("failed to serialize JSON")?
        );
        return Ok(());
    }
    println!(
        "{}",
        serde_yaml::to_string(patch).context("failed to serialize YAML")?
    );
    Ok(())
}

fn print_explain(explain: &PolicyExplainV1) -> Result<()> {
    eprintln!(
        "{}",
        serde_json::to_string(explain).context("failed to serialize explain JSON")?
    );
    Ok(())
}

fn read_comment_header_prefix(path: &Path) -> Result<String> {
    let raw =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    Ok(read_comment_header_prefix_from_raw(&raw))
}

fn read_comment_header_prefix_from_raw(raw: &str) -> String {
    let mut out = String::new();
    for line in raw.split_inclusive('\n') {
        let check = line.trim_end_matches('\n');
        let check = check.trim_start();
        if check.is_empty() || check.starts_with('#') {
            out.push_str(line);
            continue;
        }
        break;
    }
    out
}

fn render_policy_patch<T: serde::Serialize>(
    default_header: &str,
    existing_header: Option<&str>,
    patch: &T,
) -> Result<String> {
    let header = existing_header.unwrap_or(default_header);
    let mut body = serde_yaml::to_string(patch)?;
    if let Some(rest) = body.strip_prefix("---\n") {
        body = rest.to_string();
    }

    let mut out = String::new();
    out.push_str(header);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&body);
    if !out.ends_with('\n') {
        out.push('\n');
    }

    Ok(out)
}

fn write_atomic_patch_yaml<T: serde::Serialize>(
    path: &Path,
    default_header: &str,
    existing_header: Option<&str>,
    patch: &T,
) -> Result<()> {
    let out = render_policy_patch(default_header, existing_header, patch)?;

    #[cfg(target_os = "linux")]
    {
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("source parent absent"))?;
        fs::create_dir_all(parent)?;
        if crate::execution::workspace_read_cut::try_write_legacy_settings(
            path,
            Some(out.as_bytes()),
        )? == crate::execution::workspace_read_cut::LegacySettingsWriteV1::Revisioned
        {
            return Ok(());
        }
    }
    {
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("path {} has no parent", path.display()))?;
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
        let mut tmp = NamedTempFile::new_in(parent)
            .with_context(|| format!("failed to create temp file near {}", path.display()))?;
        tmp.write_all(out.as_bytes())
            .with_context(|| format!("failed to write {}", path.display()))?;
        tmp.flush()?;
        tmp.persist(path)
            .map_err(|err| anyhow!("failed to persist {}: {}", path.display(), err.error))?;
        Ok(())
    }
}

fn rollback_policy_file(patch_path: &Path, old_patch_raw: Option<&str>) {
    #[cfg(target_os = "linux")]
    {
        // A rollback is an owner write even when it restores identical bytes.
        // An incomplete earlier write remains diagnosable; it is never repaired here.
        match crate::execution::workspace_read_cut::try_write_legacy_settings(
            patch_path,
            old_patch_raw.map(str::as_bytes),
        ) {
            Ok(crate::execution::workspace_read_cut::LegacySettingsWriteV1::UnsupportedCustody) => {
            }
            Ok(crate::execution::workspace_read_cut::LegacySettingsWriteV1::Revisioned)
            | Err(_) => return,
        }
    }
    match old_patch_raw {
        Some(raw) => {
            let _ = fs::write(patch_path, raw);
        }
        None => {
            let _ = fs::remove_file(patch_path);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod workspace_read_cut_rollback_tests {
    use super::*;
    #[test]
    fn workspace_read_cut_policy_actual_rollback_same_bytes_advances_revision() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("policy.yaml");
        crate::execution::workspace_read_cut::write_settings(&path, Some(b"{}\n")).unwrap();
        let directory = crate::execution::workspace_read_cut::directory(temp.path(), unsafe {
            libc::geteuid()
        })
        .unwrap();
        let before = crate::execution::workspace_read_cut::read_revision(
            &directory,
            "policy.yaml",
            unsafe { libc::geteuid() },
        )
        .unwrap();
        let patch =
            policy_model::parse_policy_patch_yaml(&path, "cmd_allowed: [temporary]\n").unwrap();
        write_atomic_patch_yaml(&path, "", None, &patch).unwrap();
        rollback_policy_file(&path, Some("{}\n"));
        let after = crate::execution::workspace_read_cut::read_revision(
            &directory,
            "policy.yaml",
            unsafe { libc::geteuid() },
        )
        .unwrap();
        assert_eq!(after.revision, before.revision + 2);
        assert_eq!(fs::read(&path).unwrap(), b"{}\n");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod legacy_custody_remediation_tests {
    use super::*;
    #[test]
    fn workspace_read_cut_legacy_policy_tmp_write_and_rollback_without_coverage() {
        let temp = tempfile::tempdir_in("/tmp").unwrap();
        let path = temp.path().join("policy.yaml");
        let patch =
            policy_model::parse_policy_patch_yaml(&path, "cmd_allowed: [temporary]\n").unwrap();
        write_atomic_patch_yaml(&path, "", None, &patch).unwrap();
        rollback_policy_file(&path, Some("{}\n"));
        assert_eq!(fs::read(&path).unwrap(), b"{}\n");
        assert!(!temp
            .path()
            .join(".policy.yaml.owner-revision.v1.json")
            .exists());
        assert!(
            crate::execution::workspace_read_cut::directory(temp.path(), unsafe {
                libc::geteuid()
            })
            .is_err()
        );
    }
    #[test]
    fn workspace_read_cut_legacy_rollback_never_replays_pending_protected_write() {
        let parent = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        let temp = tempfile::tempdir_in(parent).unwrap();
        let path = temp.path().join("policy.yaml");
        crate::execution::workspace_read_cut::write_settings(&path, Some(b"original\n")).unwrap();
        fs::write(
            temp.path().join(".policy.yaml.owner-revision.v1.pending"),
            b"incomplete",
        )
        .unwrap();
        rollback_policy_file(&path, Some("must not replay\n"));
        assert_eq!(fs::read(&path).unwrap(), b"original\n");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod stage51_grant_writer_tests {
    use super::*;
    use crate::execution::workspace_read_cut as cut;
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir_in(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).unwrap();
        let path = temp.path().join("policy.yaml");
        let bytes=format!("native_lanes:\n- workspace_ref: ws_{}\n  workspace_incarnation: wsi_{}\n  read: allow\n  create: allow\n", "a".repeat(64),"b".repeat(64));
        cut::write_settings(&path, Some(bytes.as_bytes())).unwrap();
        (temp, path)
    }
    #[test]
    fn test_stage51_policy_stale_edit_and_rollback_cannot_revive_revocation() {
        let (_temp, path) = fixture();
        let old = cut::settings_preimage(&path).unwrap().unwrap();
        let revoked = cut::publish_settings_preimage(&path, &old, Some(b"{}\n")).unwrap();
        assert!(cut::publish_settings_preimage(&path, &old, old.bytes.as_deref()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{}\n");
        // Even byte-identical intervening publications fence a stale rollback receipt.
        let newer = cut::publish_settings_preimage(&path, &revoked, Some(b"{}\n")).unwrap();
        assert!(cut::publish_settings_preimage(&path, &revoked, old.bytes.as_deref()).is_err());
        assert_eq!(cut::settings_preimage(&path).unwrap(), Some(newer));
    }
    #[test]
    fn test_stage51_policy_workspace_scope_cannot_mutate_native_grants_even_on_alias() {
        let (_temp, path) = fixture();
        let before = cut::settings_preimage(&path).unwrap();
        let set = PolicySetArgs {
            json: false,
            updates: vec!["native_lanes=[]".into()],
        };
        assert!(run_policy_patch_edit(&path, true, PolicyEdit::Set(&set), false).is_err());
        let reset = ConfigResetArgs {
            keys: vec!["native_lanes".into()],
        };
        assert!(run_policy_patch_edit(&path, true, PolicyEdit::Reset(&reset), false).is_err());
        assert_eq!(cut::settings_preimage(&path).unwrap(), before);
    }
}
