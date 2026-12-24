use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use substrate_common::WorldRootMode;

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "kebab-case")]
pub enum AnchorModeArg {
    Workspace,
    FollowCwd,
    Custom,
}

impl From<AnchorModeArg> for WorldRootMode {
    fn from(value: AnchorModeArg) -> Self {
        match value {
            AnchorModeArg::Workspace => WorldRootMode::Project,
            AnchorModeArg::FollowCwd => WorldRootMode::FollowCwd,
            AnchorModeArg::Custom => WorldRootMode::Custom,
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "substrate")]
#[command(version, about = "Substrate shell wrapper with comprehensive tracing", long_about = None)]
pub struct Cli {
    /// Execute a single command
    #[arg(
        short = 'c',
        long = "command",
        value_name = "CMD",
        conflicts_with = "script"
    )]
    pub command: Option<String>,

    /// Execute a script file
    #[arg(
        short = 'f',
        long = "file",
        value_name = "SCRIPT",
        conflicts_with = "command"
    )]
    pub script: Option<PathBuf>,

    /// Enable CI mode with strict error handling
    #[arg(long = "ci")]
    pub ci_mode: bool,

    /// Continue execution after errors (overrides CI mode behavior)
    #[arg(long = "no-exit-on-error")]
    pub no_exit_on_error: bool,

    /// Use PTY for full terminal emulation in interactive mode (Unix only)
    #[cfg_attr(not(unix), arg(hide = true))]
    #[arg(long = "pty")]
    pub use_pty: bool,

    /// Specify shell to use (defaults to $SHELL or /bin/bash)
    #[arg(long = "shell", value_name = "PATH")]
    pub shell: Option<String>,

    /// Select the installed Substrate prefix for this invocation.
    #[arg(long = "install-prefix", value_name = "PATH", global = true)]
    pub install_prefix: Option<PathBuf>,

    #[arg(
        long = "install-bootstrap-context-v1",
        value_name = "CARRIER",
        global = true,
        hide = true
    )]
    pub install_bootstrap_context_v1: Option<String>,

    #[arg(
        long = "install-bootstrap-home-v1",
        requires = "install_bootstrap_context_v1",
        hide = true
    )]
    pub install_bootstrap_home_v1: bool,

    /// Output version information as JSON
    #[arg(long = "version-json", conflicts_with_all = &["command", "script"])]
    pub version_json: bool,

    /// Show shim deployment status
    #[arg(long = "shim-status", conflicts_with_all = &["command", "script", "shim_deploy", "shim_remove"])]
    pub shim_status: bool,

    /// Show shim deployment status as JSON (CI-friendly)
    #[arg(long = "shim-status-json", conflicts_with_all = &["command", "script", "shim_deploy", "shim_remove"])]
    pub shim_status_json: bool,

    /// Skip shim deployment check
    #[arg(long = "shim-skip")]
    pub shim_skip: bool,

    /// Force deployment of command shims
    #[arg(long = "shim-deploy", conflicts_with_all = &["command", "script", "shim_remove", "shim_status"])]
    pub shim_deploy: bool,

    /// Remove all deployed shims
    #[arg(long = "shim-remove", conflicts_with_all = &["command", "script", "shim_deploy", "shim_status"])]
    pub shim_remove: bool,

    /// Force the async REPL loop (default)
    #[arg(long = "async-repl", conflicts_with_all = &["command", "script", "legacy_repl"])]
    pub async_repl: bool,

    /// Use the legacy synchronous REPL implementation
    #[arg(long = "legacy-repl", conflicts_with_all = &["command", "script", "async_repl"])]
    pub legacy_repl: bool,

    /// Enable the `:host <command>` escape hatch in the interactive REPL (disabled by default)
    #[arg(long = "repl-host-escape", action = ArgAction::SetTrue)]
    pub repl_host_escape: bool,

    /// Show trace information for a span ID
    #[arg(long = "trace", value_name = "SPAN_ID", conflicts_with_all = &["command", "script", "shim_deploy", "shim_status", "shim_remove", "replay"])]
    pub trace: Option<String>,

    /// Replay a traced command by span ID (agent-first on Linux with a single agent-to-local fallback warning; use --no-world or SUBSTRATE_REPLAY_USE_WORLD=disabled for host-only)
    #[arg(long = "replay", value_name = "SPAN_ID", conflicts_with_all = &["command", "script", "shim_deploy", "shim_status", "shim_remove", "trace"])]
    pub replay: Option<String>,

    /// Verbose replay diagnostics (command/cwd/mode, world toggles, capability warnings, world strategy + scopes)
    #[arg(long = "replay-verbose", requires = "replay")]
    pub replay_verbose: bool,

    #[arg(
        long = "replay-platform-bootstrap-input-v1",
        value_name = "INPUT",
        requires = "replay",
        hide = true
    )]
    pub replay_platform_bootstrap_input_v1: Option<String>,

    /// Flip the recorded execution origin (host/world) before applying other world toggles
    #[arg(long = "flip-world", visible_alias = "flip", requires = "replay")]
    pub flip_world: bool,

    /// Keep the shell anchored to the resolved root
    #[arg(long = "caged", action = ArgAction::SetTrue, conflicts_with = "uncaged")]
    pub caged: bool,

    /// Allow leaving the resolved root anchor
    #[arg(long = "uncaged", action = ArgAction::SetTrue, conflicts_with = "caged")]
    pub uncaged: bool,

    /// Control how the anchor root is selected (workspace, follow-cwd, or custom)
    #[arg(long = "anchor-mode", value_name = "MODE")]
    pub anchor_mode: Option<AnchorModeArg>,

    /// Explicit anchor path (used when --anchor-mode=custom)
    #[arg(long = "anchor-path", value_name = "PATH")]
    pub anchor_path: Option<PathBuf>,

    /// Force world isolation for this run (overrides disabled install/config/env)
    #[arg(
        long = "world",
        action = ArgAction::SetTrue,
        conflicts_with = "no_world",
        global = true
    )]
    pub world: bool,

    /// Disable world isolation (host pass-through)
    #[arg(
        long = "no-world",
        action = ArgAction::SetTrue,
        conflicts_with = "world",
        global = true
    )]
    pub no_world: bool,

    /// Graph commands (ingest/status/what-changed)
    #[command(subcommand)]
    pub sub: Option<SubCommands>,
}

pub(crate) fn print_version_json() -> anyhow::Result<()> {
    let version_info = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "build": std::env::var("SHIM_BUILD").unwrap_or_else(|_| "unknown".to_string()),
        "rust_version": option_env!("SHIM_RUSTC_VERSION").unwrap_or("unknown"),
        "features": {
            "pty": cfg!(unix),
            "windows": cfg!(windows),
        },
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    });
    println!("{}", serde_json::to_string_pretty(&version_info)?);
    Ok(())
}

#[derive(Subcommand, Debug)]
pub enum SubCommands {
    Graph(GraphCmd),
    Host(HostCmd),
    World(WorldCmd),
    Config(ConfigCmd),
    Policy(PolicyCmd),
    Workspace(WorkspaceCmd),
    Agent(AgentCmd),
    Agents(AgentsCmd),
    Shim(ShimCmd),
    Health(HealthCmd),
}

#[derive(Args, Debug)]
pub struct GraphCmd {
    #[command(subcommand)]
    pub action: GraphAction,
}

#[derive(Subcommand, Debug)]
pub enum GraphAction {
    Ingest {
        file: std::path::PathBuf,
    },
    Status,
    WhatChanged {
        span_id: String,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
}

#[derive(Args, Debug)]
pub struct WorldCmd {
    #[command(subcommand)]
    pub action: WorldAction,
}

#[derive(Args, Debug)]
pub struct WorldGatewayCmd {
    #[command(subcommand)]
    pub action: WorldGatewayAction,
}

#[derive(Args, Debug)]
pub struct HostCmd {
    #[command(subcommand)]
    pub action: HostAction,
}

#[derive(Args, Debug)]
pub struct ConfigCmd {
    #[command(subcommand)]
    pub action: ConfigAction,
}

#[derive(Args, Debug)]
pub struct ConfigCurrentCmd {
    #[command(subcommand)]
    pub action: ConfigCurrentAction,
}

#[derive(Subcommand, Debug)]
pub enum ConfigCurrentAction {
    /// Print the effective config for the current directory (YAML by default, JSON with --json)
    Show(ConfigShowArgs),
}

#[derive(Args, Debug)]
pub struct ConfigWorkspaceCmd {
    #[command(subcommand)]
    pub action: ConfigWorkspaceAction,
}

#[derive(Subcommand, Debug)]
pub enum ConfigWorkspaceAction {
    /// Print the workspace config patch (<workspace_root>/.substrate/workspace.yaml)
    Show(ConfigShowArgs),
    /// Update the workspace config via dotted updates (key=value, key+=value, key-=value)
    Set(ConfigSetArgs),
    /// Remove keys from the workspace config patch (restore inheritance from global+defaults)
    Reset(ConfigResetArgs),
}

#[derive(Args, Debug)]
pub struct PolicyCmd {
    #[command(subcommand)]
    pub action: PolicyAction,
}

#[derive(Args, Debug)]
pub struct PolicyCurrentCmd {
    #[command(subcommand)]
    pub action: PolicyCurrentAction,
}

#[derive(Subcommand, Debug)]
pub enum PolicyCurrentAction {
    /// Print the effective policy for the current workspace (YAML by default, JSON with --json)
    Show(PolicyShowArgs),
}

#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Config commands scoped to the current directory/workspace (alias for `show`)
    Current(ConfigCurrentCmd),
    /// Print the effective config for the current directory (YAML by default, JSON with --json)
    Show(ConfigShowArgs),
    /// Update the workspace config via dotted updates (key=value, key+=value, key-=value)
    Set(ConfigSetArgs),
    /// Global config commands ($SUBSTRATE_HOME/config.yaml)
    Global(ConfigGlobalCmd),
    /// Workspace-scoped config patch commands (<workspace_root>/.substrate/workspace.yaml)
    Workspace(ConfigWorkspaceCmd),
}

#[derive(Args, Debug)]
pub struct ConfigGlobalCmd {
    #[command(subcommand)]
    pub action: ConfigGlobalAction,
}

#[derive(Subcommand, Debug)]
pub enum ConfigGlobalAction {
    /// Initialize $SUBSTRATE_HOME/config.yaml (creates if missing; overwrites with --force)
    Init(ConfigInitArgs),
    /// Print the global config patch ($SUBSTRATE_HOME/config.yaml)
    Show(ConfigShowArgs),
    /// Update $SUBSTRATE_HOME/config.yaml via dotted updates (key=value, key+=value, key-=value)
    Set(ConfigSetArgs),
    /// Remove keys from the global config patch (restore inheritance from defaults)
    Reset(ConfigResetArgs),
}

#[derive(Args, Debug)]
pub struct ConfigInitArgs {
    /// Overwrite the config even if it already exists
    #[arg(long)]
    pub force: bool,
}

#[derive(Args, Debug)]
pub struct ConfigShowArgs {
    /// Emit JSON instead of YAML
    #[arg(long)]
    pub json: bool,
    /// Emit deterministic explain JSON on stderr (Phase A/Phase B provenance)
    #[arg(long)]
    pub explain: bool,
}

#[derive(Args, Debug)]
pub struct ConfigSetArgs {
    /// Emit JSON summary instead of human output
    #[arg(long)]
    pub json: bool,
    /// One or more dotted updates (key=value, key+=value, key-=value)
    #[arg(value_name = "UPDATE", required = true)]
    pub updates: Vec<String>,
}

#[derive(Args, Debug)]
pub struct ConfigResetArgs {
    /// One or more dotted keys to remove from the patch file (e.g., world.deps.enabled); omit to reset the entire patch to {}
    #[arg(value_name = "KEY")]
    pub keys: Vec<String>,
}

#[derive(Subcommand, Debug)]
pub enum PolicyAction {
    /// Policy commands scoped to the current directory/workspace (alias for `show`)
    Current(PolicyCurrentCmd),
    /// Initialize <workspace_root>/.substrate/policy.yaml (creates if missing; overwrites with --force)
    Init(PolicyInitArgs),
    /// Print the effective policy for the current directory/workspace (alias for `current show`)
    Show(PolicyShowArgs),
    /// Update the workspace policy patch via dotted updates (alias for `workspace set`)
    Set(PolicySetArgs),
    /// Global policy commands ($SUBSTRATE_HOME/policy.yaml)
    Global(PolicyGlobalCmd),
    /// Workspace-scoped policy patch commands (<workspace_root>/.substrate/policy.yaml)
    Workspace(PolicyWorkspaceCmd),
}

#[derive(Args, Debug)]
pub struct PolicyWorkspaceCmd {
    #[command(subcommand)]
    pub action: PolicyWorkspaceAction,
}

#[derive(Subcommand, Debug)]
pub enum PolicyWorkspaceAction {
    /// Print the workspace policy patch (<workspace_root>/.substrate/policy.yaml)
    Show(PolicyShowArgs),
    /// Update the workspace policy patch via dotted updates (key=value, key+=value, key-=value)
    Set(PolicySetArgs),
    /// Remove keys from the workspace policy patch (restore inheritance from global+defaults)
    Reset(ConfigResetArgs),
}

#[derive(Args, Debug)]
pub struct PolicyGlobalCmd {
    #[command(subcommand)]
    pub action: PolicyGlobalAction,
}

#[derive(Subcommand, Debug)]
pub enum PolicyGlobalAction {
    /// Initialize $SUBSTRATE_HOME/policy.yaml (creates if missing; overwrites with --force)
    Init(PolicyInitArgs),
    /// Print the global policy patch ($SUBSTRATE_HOME/policy.yaml)
    Show(PolicyShowArgs),
    /// Update $SUBSTRATE_HOME/policy.yaml via dotted updates (key=value, key+=value, key-=value)
    Set(PolicySetArgs),
    /// Remove keys from the global policy patch (restore inheritance from defaults)
    Reset(ConfigResetArgs),
}

#[derive(Args, Debug)]
pub struct PolicyInitArgs {
    /// Overwrite the policy even if it already exists
    #[arg(long)]
    pub force: bool,
}

#[derive(Args, Debug)]
pub struct PolicyShowArgs {
    /// Emit JSON instead of YAML
    #[arg(long)]
    pub json: bool,
    /// Emit deterministic explain JSON on stderr (per-key provenance)
    #[arg(long)]
    pub explain: bool,
}

#[derive(Args, Debug)]
pub struct PolicySetArgs {
    /// Emit JSON instead of human output
    #[arg(long)]
    pub json: bool,
    /// One or more dotted updates (key=value, key+=value, key-=value)
    #[arg(value_name = "UPDATE", required = true)]
    pub updates: Vec<String>,
}

#[derive(Args, Debug)]
pub struct AgentCmd {
    #[command(subcommand)]
    pub action: AgentAction,
}

#[derive(Args, Debug, Default)]
#[group(id = "public_prompt_source", required = true, multiple = false)]
pub struct PublicPromptArgs {
    #[arg(long, group = "public_prompt_source", value_name = "TEXT")]
    pub prompt: Option<String>,
    #[arg(
        long = "prompt-file",
        group = "public_prompt_source",
        value_name = "PATH"
    )]
    pub prompt_file: Option<PathBuf>,
}

#[derive(Copy, Clone, Debug, Default, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "snake_case")]
pub enum AgentScopeArg {
    Host,
    World,
    #[default]
    Any,
}

impl AgentScopeArg {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::World => "world",
            Self::Any => "any",
        }
    }
}

#[derive(Copy, Clone, Debug, Default, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "snake_case")]
pub enum AgentStartScopeArg {
    #[default]
    Host,
    World,
}

impl AgentStartScopeArg {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::World => "world",
        }
    }
}

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "snake_case")]
pub enum AgentDisableCapabilityArg {
    SessionResume,
    SessionFork,
    SessionStop,
    StatusSnapshot,
    EventStream,
}

#[derive(Args, Debug, Default)]
pub struct AgentViewArgs {
    /// Emit JSON instead of human-readable output
    #[arg(long)]
    pub json: bool,
    /// Filter rows by execution scope
    #[arg(long, value_name = "host|world|any", default_value = "any")]
    pub scope: AgentScopeArg,
    /// Filter rows by role label
    #[arg(long, value_name = "ROLE")]
    pub role: Option<String>,
}

#[derive(Args, Debug, Default)]
pub struct AgentDoctorArgs {
    /// Emit JSON instead of human-readable output
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct AgentOwnerHelperArgs {
    #[arg(long = "plan-file", value_name = "PATH")]
    pub plan_file: PathBuf,
}

#[derive(Args, Debug, Default)]
pub struct AgentStartArgs {
    #[arg(long = "agent", value_name = "AGENT_ID")]
    pub agent: Option<String>,
    #[arg(long = "backend", value_name = "BACKEND_ID")]
    pub backend: Option<String>,
    #[arg(long, value_name = "host|world")]
    pub scope: Option<AgentStartScopeArg>,
    #[arg(
        long = "disable-capability",
        visible_alias = "disable-cap",
        value_name = "CAPABILITY"
    )]
    pub disable_capability: Vec<AgentDisableCapabilityArg>,
    #[command(flatten)]
    pub prompt_source: PublicPromptArgs,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Default)]
pub struct AgentSessionControlArgs {
    #[arg(long = "session", value_name = "ORCHESTRATION_SESSION_ID")]
    pub session: String,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct AgentStopArgs {
    #[command(flatten)]
    pub session: AgentSessionControlArgs,
    /// Exact retained worker to recover before receiver admission (Linux)
    #[arg(long, requires = "pending_stop")]
    pub worker: Option<String>,
    /// Exact ID of the already recorded worker Stop
    #[arg(long, requires = "worker")]
    pub pending_stop: Option<String>,
}

#[derive(Args, Debug, Default)]
pub struct AgentTurnArgs {
    #[arg(long = "session", value_name = "ORCHESTRATION_SESSION_ID")]
    pub session: String,
    #[arg(long = "backend", value_name = "BACKEND_ID")]
    pub backend: String,
    #[command(flatten)]
    pub prompt_source: PublicPromptArgs,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct AgentToolboxCmd {
    #[command(subcommand)]
    pub action: AgentToolboxAction,
}

#[derive(Args, Debug, Default)]
pub struct AgentToolboxViewArgs {
    /// Emit JSON instead of human-readable output
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand, Debug)]
pub enum AgentToolboxAction {
    /// Show the current orchestration toolbox posture and projected endpoint
    Status(AgentToolboxViewArgs),
    /// Emit environment hints for connecting the orchestrator to the toolbox
    Env(AgentToolboxViewArgs),
}

#[derive(Subcommand, Debug)]
pub enum AgentAction {
    /// List the effective agent inventory
    List(AgentViewArgs),
    /// Show the current pure-agent and nested gateway-backed status view
    Status(AgentViewArgs),
    /// Read checked World completion notices for an exact Host session
    #[cfg(target_os = "linux")]
    Inbox(AgentSessionControlArgs),
    /// Check pending automatic Host attachment once, without submitting input
    #[cfg(target_os = "linux")]
    RecoverAttach(AgentSessionControlArgs),
    /// Reconcile pending automatic Host work for one exact session
    #[cfg(target_os = "linux")]
    #[command(name = "continue-pending")]
    HostContinuation(AgentSessionControlArgs),
    /// Validate deterministic startability of the agent control plane
    Doctor(AgentDoctorArgs),
    /// Start a new orchestration session from an exact backend id
    Start(AgentStartArgs),
    /// Submit a follow-up prompt to the exact backend in an orchestration session
    Turn(AgentTurnArgs),
    /// Reattach a retained owner loop to the exact orchestration session
    #[command(name = "reattach", alias = "resume")]
    Reattach(AgentSessionControlArgs),
    /// Fork a new orchestration session from the exact orchestration session
    Fork(AgentSessionControlArgs),
    /// Stop a session, or reconcile an exact pending worker Stop
    Stop(AgentStopArgs),
    #[command(name = "__owner-helper", hide = true)]
    OwnerHelper(AgentOwnerHelperArgs),
    /// Inspect the internal orchestration toolbox surface
    Toolbox(AgentToolboxCmd),
}

#[derive(Args, Debug)]
pub struct WorkspaceCmd {
    #[command(subcommand)]
    pub action: WorkspaceAction,
}

#[derive(Args, Debug)]
pub struct AgentsCmd {
    #[command(subcommand)]
    pub action: AgentsAction,
}

#[derive(Subcommand, Debug)]
pub enum AgentsAction {
    /// Validate discovered agent inventory files
    Validate,
    /// Explicitly refresh or inspect descriptive models.dev metadata
    Catalog(AgentCatalogCmd),
}

#[derive(Args, Debug)]
pub struct AgentCatalogCmd {
    #[command(subcommand)]
    pub action: AgentCatalogAction,
}

#[derive(Subcommand, Debug)]
pub enum AgentCatalogAction {
    /// Fetch and atomically publish validated public metadata (no provider calls)
    Refresh(AgentCatalogOutputArgs),
    /// Read cached metadata freshness without refreshing or creating files
    Status(AgentCatalogOutputArgs),
    /// List cached providers, or offerings for one exact provider, without network access
    List(AgentCatalogListArgs),
    /// Compare cached offerings with the provisioned Linux Codex bundle offline
    Inspect(AgentCatalogInspectArgs),
}

#[derive(Args, Debug)]
pub struct AgentCatalogInspectArgs {
    /// Exact public provider ID. Only openai-codex has a native subscription comparison
    #[arg(long, default_value = "openai-codex")]
    pub provider: String,
    /// Exact offering ID. Omit to inspect the union of public and bundled IDs
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct AgentCatalogListArgs {
    /// Exact models.dev provider ID (for example, openai-codex)
    #[arg(long)]
    pub provider: Option<String>,
    /// Look up this exact offering ID within the selected provider
    #[arg(long, requires = "provider")]
    pub model: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct AgentCatalogOutputArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand, Debug)]
pub enum WorkspaceAction {
    /// Read or explicitly mutate durable native Lane metadata, without World effects
    Lanes(WorkspaceCurrentArgs),
    /// Create, bind, inspect or recover a native read-only Lane World
    LaneWorlds(WorkspaceCurrentArgs),
    /// Initialize a workspace at PATH (defaults to .)
    Init(WorkspaceInitArgs),
    /// Open a genuine configured Workspace, or offer exact absent-only initialization
    Open(WorkspacePathArgs),
    /// Apply an exact typed initialization decision from a protected request file
    InitializeApproved(WorkspaceCurrentArgs),
    /// Observe an exact current destination without any send or execution effect
    Preflight(WorkspaceCurrentArgs),
    /// Publish a per-World association update with independent owner permission
    PublishWorldAssociation(WorkspaceCurrentArgs),
    /// Observe the native Workspace owner identity without repair or execution
    Status(WorkspaceStatusArgs),
    /// Read one exact existing associated World's nonsecret current actor
    CurrentActor(WorkspaceCurrentArgs),
    /// Publish the first association of one exact already-existing World
    PublishAssociation(WorkspaceCurrentArgs),
    /// Disable workspace discovery at PATH (defaults to .)
    Disable(WorkspacePathArgs),
    /// Enable workspace discovery at PATH (defaults to .)
    Enable(WorkspacePathArgs),
    /// Apply pending world diffs to the host workspace
    Sync(WorkspaceSyncArgs),
    /// Record an internal checkpoint for the current workspace
    Checkpoint(WorkspaceCheckpointArgs),
    /// Restore the workspace to an internal checkpoint
    Rollback(WorkspaceRollbackArgs),
}

#[cfg(test)]
mod tests {
    use super::{
        AgentAction, AgentCmd, AgentDisableCapabilityArg, AgentStartScopeArg, Cli, SubCommands,
        WorldAction, WorldCmd,
    };
    use clap::{CommandFactory, Parser};
    use serde_json::json;

    #[test]
    fn test_agent_stop_worker_recovery_requires_both_exact_ids() {
        let valid = [
            "substrate",
            "agent",
            "stop",
            "--session",
            "session",
            "--worker",
            "worker",
            "--pending-stop",
            "request",
        ];
        let parsed = Cli::try_parse_from(valid).unwrap();
        let Some(SubCommands::Agent(AgentCmd {
            action: AgentAction::Stop(args),
        })) = parsed.sub
        else {
            panic!("expected agent stop");
        };
        assert_eq!(args.worker.as_deref(), Some("worker"));
        assert_eq!(args.pending_stop.as_deref(), Some("request"));
        assert!(Cli::try_parse_from(&valid[..7]).is_err());
        assert!(Cli::try_parse_from([
            "substrate",
            "agent",
            "stop",
            "--session",
            "session",
            "--pending-stop",
            "request"
        ])
        .is_err());
        assert!(Cli::try_parse_from(&valid[..5]).is_ok());
    }

    fn parse_start_args(args: &[&str]) -> super::AgentStartArgs {
        let cli = Cli::try_parse_from(args).expect("agent start should parse");
        let Some(SubCommands::Agent(AgentCmd {
            action: AgentAction::Start(start),
        })) = cli.sub
        else {
            panic!("expected agent start command");
        };
        start
    }

    #[test]
    fn test_agent_start_accepts_configured_selection_without_explicit_agent_or_backend() {
        let start = parse_start_args(&["substrate", "agent", "start", "--prompt", "hello"]);
        assert_eq!(start.agent, None);
        assert_eq!(start.backend, None);
        assert_eq!(start.scope, None);
    }

    #[test]
    fn test_agent_start_retains_explicit_agent_and_backend_for_joint_validation() {
        let start = parse_start_args(&[
            "substrate",
            "agent",
            "start",
            "--agent",
            "custom",
            "--backend",
            "cli:custom-host",
            "--scope",
            "host",
            "--prompt",
            "hello",
        ]);
        assert_eq!(start.agent.as_deref(), Some("custom"));
        assert_eq!(start.backend.as_deref(), Some("cli:custom-host"));
        assert_eq!(start.scope, Some(AgentStartScopeArg::Host));
    }

    #[test]
    fn test_agent_start_retains_explicit_empty_backend_for_runtime_refusal() {
        let start = parse_start_args(&[
            "substrate",
            "agent",
            "start",
            "--backend",
            "",
            "--prompt",
            "hello",
        ]);
        assert_eq!(start.backend.as_deref(), Some(""));
    }

    #[test]
    fn agent_start_leaves_scope_unset_when_omitted() {
        let start = parse_start_args(&[
            "substrate",
            "agent",
            "start",
            "--backend",
            "cli:codex",
            "--prompt",
            "hello",
        ]);

        assert_eq!(start.scope, None);
        assert!(start.disable_capability.is_empty());
    }

    #[test]
    fn agent_start_accepts_scope_and_repeatable_disable_capability_flags() {
        let start = parse_start_args(&[
            "substrate",
            "agent",
            "start",
            "--backend",
            "cli:codex",
            "--scope",
            "world",
            "--disable-capability",
            "event_stream",
            "--disable-cap",
            "session_resume",
            "--prompt",
            "hello",
        ]);

        assert_eq!(start.scope, Some(AgentStartScopeArg::World));
        assert_eq!(
            start.disable_capability,
            vec![
                AgentDisableCapabilityArg::EventStream,
                AgentDisableCapabilityArg::SessionResume,
            ]
        );
    }

    #[test]
    fn agent_start_rejects_unsupported_disable_capability_names_at_parse_time() {
        let err = Cli::try_parse_from([
            "substrate",
            "agent",
            "start",
            "--backend",
            "cli:codex",
            "--disable-capability",
            "llm",
            "--prompt",
            "hello",
        ])
        .expect_err("unsupported disable capability must fail at parse time");

        let rendered = err.to_string();
        assert!(rendered.contains("llm"));
        assert!(rendered.contains("session_resume"));
        assert!(rendered.contains("event_stream"));
    }

    #[test]
    fn world_doctor_public_and_internal_passive_selectors_parse_independently() {
        let public = Cli::try_parse_from(["substrate", "world", "doctor", "--json"])
            .expect("public world doctor should parse");
        let Some(SubCommands::World(WorldCmd {
            action:
                WorldAction::Doctor {
                    json,
                    internal_passive_world_doctor_v1,
                },
        })) = public.sub
        else {
            panic!("expected public world doctor command");
        };
        assert!(json);
        assert!(!internal_passive_world_doctor_v1);

        let internal = Cli::try_parse_from([
            "substrate",
            "world",
            "doctor",
            "--json",
            "--internal-passive-world-doctor-v1",
        ])
        .expect("internal passive world doctor should parse");
        let Some(SubCommands::World(WorldCmd {
            action:
                WorldAction::Doctor {
                    json,
                    internal_passive_world_doctor_v1,
                },
        })) = internal.sub
        else {
            panic!("expected internal passive world doctor command");
        };
        assert!(json);
        assert!(internal_passive_world_doctor_v1);
    }

    #[test]
    fn internal_passive_world_doctor_selector_is_hidden_from_public_help() {
        let mut command = Cli::command();
        let world = command
            .find_subcommand_mut("world")
            .expect("world subcommand");
        let doctor = world
            .find_subcommand_mut("doctor")
            .expect("world doctor subcommand");
        let mut help = Vec::new();
        doctor
            .write_long_help(&mut help)
            .expect("render world doctor help");
        let help = String::from_utf8(help).expect("UTF-8 help");
        assert!(help.contains("--json"));
        assert!(!help.contains("internal-passive-world-doctor-v1"));
    }

    #[test]
    fn replay_platform_bootstrap_input_defaults_absent() {
        let cli = Cli::try_parse_from(["substrate", "--replay", "span-123"])
            .expect("replay command should parse");
        assert!(cli.replay_platform_bootstrap_input_v1.is_none());
    }

    #[test]
    fn replay_platform_bootstrap_input_parses_when_replay_is_selected() {
        let input = json!({
            "host_carrier": {
                "context": {
                    "selected_host_prefix": "/tmp/substrate",
                    "host_substrate_home": "/tmp/substrate",
                    "host_substrate_root": "/tmp/substrate",
                    "intended_host_principal": {
                        "kind": "unix",
                        "account": "alice",
                        "uid": 1000
                    }
                },
                "host_context_commitment": "544d04a3e88530f5c5bc5f2af6d139e9c5c1819c5ff0c954a71d104445f8dfdb"
            },
            "platform_bootstrap_mapping": {
                "host_context_commitment": "544d04a3e88530f5c5bc5f2af6d139e9c5c1819c5ff0c954a71d104445f8dfdb",
                "platform_instance": {
                    "kind": "lima",
                    "vm_name": "substrate",
                    "guest_machine_id": "0123456789abcdef0123456789abcdef"
                },
                "host_platform_control_root": "/Users/alice/.lima",
                "realized_substrate_home": "/home/substrate/.substrate",
                "realized_principal": {
                    "kind": "unix",
                    "account": "substrate",
                    "uid": 1000
                },
                "realized_transport": {
                    "kind": "lima",
                    "host_socket": "/tmp/substrate/sock/agent.sock",
                    "guest_socket": "/run/substrate.sock"
                }
            }
        })
        .to_string();

        let cli = Cli::try_parse_from([
            "substrate",
            "--replay",
            "span-123",
            "--replay-platform-bootstrap-input-v1",
            &input,
        ])
        .expect("replay command with hidden authority input should parse");

        assert_eq!(
            cli.replay_platform_bootstrap_input_v1.as_deref(),
            Some(input.as_str())
        );
    }

    #[test]
    fn replay_platform_bootstrap_input_flag_is_hidden_from_public_help() {
        let mut command = Cli::command();
        let mut help = Vec::new();
        command.write_long_help(&mut help).expect("render CLI help");
        let help = String::from_utf8(help).expect("UTF-8 help");
        assert!(!help.contains("--replay-platform-bootstrap-input-v1"));
    }
}

#[derive(Args, Debug)]
pub struct WorkspaceInitArgs {
    /// Workspace root path (defaults to .)
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
    /// Repair missing directories/files without overwriting existing files
    #[arg(long)]
    pub force: bool,
    /// Create .substrate/workspace.example.yaml and .substrate/policy.example.yaml
    #[arg(long)]
    pub examples: bool,
    /// Publish owner identity for an existing configured Workspace (Linux)
    #[arg(long, conflicts_with_all = ["force", "examples"])]
    pub publish_owner: bool,
}

#[derive(Args, Debug)]
pub struct WorkspaceStatusArgs {
    /// Path within an existing Workspace (defaults to .)
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
    /// Print bounded owner status as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct WorkspacePathArgs {
    /// Path within the workspace (defaults to .)
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
}

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "snake_case")]
pub enum SyncDirectionArg {
    FromWorld,
    FromHost,
    Both,
}

impl SyncDirectionArg {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::FromWorld => "from_world",
            Self::FromHost => "from_host",
            Self::Both => "both",
        }
    }
}

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "snake_case")]
pub enum SyncConflictPolicyArg {
    PreferHost,
    PreferWorld,
    Abort,
}

impl SyncConflictPolicyArg {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PreferHost => "prefer_host",
            Self::PreferWorld => "prefer_world",
            Self::Abort => "abort",
        }
    }
}

#[derive(Args, Debug)]
pub struct WorkspaceSyncArgs {
    /// Print a dry-run preview (no mutations); for `--direction from_world`, includes pending diff summary
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Override effective sync direction for this invocation
    #[arg(long = "direction", value_name = "from_world|from_host|both")]
    pub direction: Option<SyncDirectionArg>,

    /// Override effective conflict policy for this invocation
    #[arg(
        long = "conflict-policy",
        value_name = "prefer_host|prefer_world|abort"
    )]
    pub conflict_policy: Option<SyncConflictPolicyArg>,

    /// Append an exclude pattern for this invocation (repeatable)
    #[arg(long = "exclude", value_name = "PATTERN", action = ArgAction::Append)]
    pub exclude: Vec<String>,

    /// Print additional details (includes session_started_at + diff_id for pending diff discovery)
    #[arg(long = "verbose")]
    pub verbose: bool,
}

#[derive(Args, Debug)]
pub struct WorkspaceCheckpointArgs {
    /// Optional checkpoint message
    #[arg(long = "message", value_name = "TEXT")]
    pub message: Option<String>,

    /// Print additional details
    #[arg(long = "verbose")]
    pub verbose: bool,
}

#[derive(Args, Debug)]
pub struct WorkspaceRollbackArgs {
    /// Rollback target (`last` or a checkpoint id)
    #[arg(value_name = "TARGET")]
    pub target: Option<String>,

    /// Force rollback in the presence of safety-rail conditions
    #[arg(long = "force")]
    pub force: bool,

    /// Print additional details
    #[arg(long = "verbose")]
    pub verbose: bool,
}

#[derive(Subcommand, Debug)]
pub enum WorldAction {
    Doctor {
        /// Output machine-readable JSON for CI
        #[arg(long)]
        json: bool,
        #[arg(long = "internal-passive-world-doctor-v1", hide = true)]
        internal_passive_world_doctor_v1: bool,
    },
    /// Gateway lifecycle and status commands.
    Gateway(WorldGatewayCmd),
    Enable(WorldEnableArgs),
    Deps(WorldDepsCmd),
    Cleanup(WorldCleanupArgs),
    /// Run end-to-end world_fs enforcement verification (read_only + full isolation).
    Verify(WorldVerifyArgs),
}

#[derive(Subcommand, Debug)]
pub enum HostAction {
    Doctor {
        /// Output machine-readable JSON for CI
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args, Debug, Clone)]
pub struct WorldEnableArgs {
    /// Substrate home directory for this operation (defaults to ~/.substrate or $SUBSTRATE_HOME)
    #[arg(long = "home", value_name = "PATH")]
    pub home: Option<PathBuf>,
    /// Provisioning profile label passed to the helper script
    #[arg(long = "profile", value_name = "NAME", default_value = "release")]
    pub profile: String,
    /// Provision APT-backed world deps during world enable instead of at runtime.
    #[arg(long = "provision-deps")]
    pub provision_deps: bool,
    /// Show provisioning actions without executing them
    #[arg(long = "dry-run")]
    pub dry_run: bool,
    /// Stream helper output to stdout/stderr in addition to the log file
    #[arg(long = "verbose")]
    pub verbose: bool,
    /// Re-run provisioning even if metadata reports the world is already enabled
    #[arg(long = "force")]
    pub force: bool,
    /// Seconds to wait for the world socket/doctor health checks
    #[arg(long = "timeout", value_name = "SECONDS", default_value_t = 120)]
    pub timeout: u64,
}

#[derive(Subcommand, Debug)]
pub enum WorldGatewayAction {
    /// Ensure the gateway command family is wired and report its status entrypoint.
    Sync,
    /// Report gateway status.
    Status(WorldGatewayStatusArgs),
    /// Restart the gateway lifecycle.
    Restart,
}

#[derive(Args, Debug, Clone)]
pub struct WorldGatewayStatusArgs {
    /// Output machine-readable JSON for the status leaf entry surface.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct WorldCleanupArgs {
    /// Attempt to delete detected namespaces/nft tables/cgroups
    #[arg(long, help = "Apply cleanup actions instead of just reporting")]
    pub purge: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldVerifyArgs {
    /// Emit a structured JSON report (stable fields for CI)
    #[arg(long)]
    pub json: bool,

    /// Treat skipped checks (unsupported/prereq-missing) as failures
    #[arg(long)]
    pub strict: bool,

    /// Directory to write logs/artifacts under (defaults to the OS temp directory)
    #[arg(long = "root", value_name = "PATH")]
    pub root: Option<PathBuf>,

    /// Keep temporary projects instead of deleting them at exit
    #[arg(long = "keep-temp")]
    pub keep_temp: bool,
}

#[derive(Args, Debug)]
pub struct WorldDepsCmd {
    #[command(subcommand)]
    pub action: WorldDepsAction,
}

#[derive(Subcommand, Debug)]
pub enum WorldDepsAction {
    /// Current effective deps views for this directory.
    Current(WorldDepsCurrentCmd),
    /// Global patch-scoped deps surfaces ($SUBSTRATE_HOME).
    Global(WorldDepsGlobalCmd),
    /// Workspace patch-scoped deps surfaces (<workspace_root>/.substrate).
    Workspace(WorldDepsWorkspaceCmd),
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsCurrentCmd {
    #[command(subcommand)]
    pub action: WorldDepsCurrentAction,
}

#[derive(Subcommand, Debug, Clone)]
pub enum WorldDepsCurrentAction {
    /// Show the effective deps views for this directory.
    List(WorldDepsCurrentListArgs),
    /// Show the effective (merged) definition for a single item.
    Show(WorldDepsCurrentShowArgs),
    /// Compute and apply an install plan immediately (does not modify enabled list).
    Install(WorldDepsCurrentInstallArgs),
    /// Apply the current effective enabled list for this directory.
    Sync(WorldDepsCurrentSyncArgs),
}

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "kebab-case")]
pub enum WorldDepsCurrentListViewArg {
    Available,
    Enabled,
    Applied,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsCurrentListArgs {
    /// View to show (default: available).
    #[arg(value_name = "VIEW", default_value = "available")]
    pub view: WorldDepsCurrentListViewArg,

    /// Include every visible inventory item (valid only for applied; debug/bring-up only).
    #[arg(long = "all")]
    pub all: bool,

    /// Output machine-readable JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsCurrentShowArgs {
    /// Inventory item name (package or bundle).
    #[arg(value_name = "ITEM")]
    pub item_name: String,

    /// Output machine-readable JSON.
    #[arg(long)]
    pub json: bool,

    /// Show provenance and world-backed status.
    #[arg(long)]
    pub explain: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsCurrentInstallArgs {
    /// Inventory item name(s) (package or bundle).
    #[arg(value_name = "ITEM", required = true)]
    pub item_names: Vec<String>,

    /// Print a dry-run preview (no mutations).
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Include additional debug output.
    #[arg(long = "verbose")]
    pub verbose: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsCurrentSyncArgs {
    /// Print a dry-run preview (no mutations).
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Include additional debug output.
    #[arg(long = "verbose")]
    pub verbose: bool,

    /// Ignore enabled list and use the full inventory scope (debug/bring-up only).
    #[arg(long = "all")]
    pub all: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsGlobalCmd {
    #[command(subcommand)]
    pub action: WorldDepsGlobalAction,
}

#[derive(Subcommand, Debug, Clone)]
pub enum WorldDepsGlobalAction {
    /// Show the global patch-scoped deps views.
    List(WorldDepsScopedListArgs),
    /// Add items to the global enabled patch (does not install).
    Add(WorldDepsScopedMutateArgs),
    /// Remove items from the global enabled patch (does not uninstall).
    Remove(WorldDepsScopedMutateArgs),
    /// Reset the global enabled patch to inherited defaults.
    Reset(WorldDepsScopedResetArgs),
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsWorkspaceCmd {
    #[command(subcommand)]
    pub action: WorldDepsWorkspaceAction,
}

#[derive(Subcommand, Debug, Clone)]
pub enum WorldDepsWorkspaceAction {
    /// Show the workspace patch-scoped deps views.
    List(WorldDepsScopedListArgs),
    /// Add items to the workspace enabled patch (does not install).
    Add(WorldDepsScopedMutateArgs),
    /// Remove items from the workspace enabled patch (does not uninstall).
    Remove(WorldDepsScopedMutateArgs),
    /// Reset the workspace enabled patch to inherited defaults.
    Reset(WorldDepsScopedResetArgs),
}

#[derive(Copy, Clone, Debug, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "kebab-case")]
pub enum WorldDepsScopedListViewArg {
    Available,
    Enabled,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsScopedListArgs {
    /// View to show (default: available).
    #[arg(value_name = "VIEW", default_value = "available")]
    pub view: WorldDepsScopedListViewArg,

    /// Output machine-readable JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsScopedMutateArgs {
    /// Inventory item name(s) (package or bundle).
    #[arg(value_name = "ITEM", required = true)]
    pub item_names: Vec<String>,

    /// Output machine-readable JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WorldDepsScopedResetArgs {
    /// Output machine-readable JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct ShimCmd {
    #[command(subcommand)]
    pub action: ShimAction,
}

#[derive(Args, Debug)]
pub struct HealthCmd {
    /// Output machine-readable JSON summary
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand, Debug)]
pub enum ShimAction {
    Doctor {
        /// Output machine-readable JSON instead of the text report
        #[arg(long)]
        json: bool,
    },
    Repair {
        /// Manager name as defined in the manifest
        #[arg(long = "manager", value_name = "NAME")]
        manager: String,
        /// Apply the repair snippet without prompting
        #[arg(short = 'y', long = "yes")]
        yes: bool,
    },
}

#[derive(Args, Debug)]
pub struct WorkspaceCurrentArgs {
    /// Bounded strict version-1 exact selectors and mandatory held observation JSON
    #[arg(long)]
    pub request: PathBuf,
}
