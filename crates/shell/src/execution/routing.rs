use super::cli::*;
use super::invocation::{run_pipe_mode, run_script_mode, run_wrap_mode, ShellConfig, ShellMode};
mod builtin;
mod dispatch;
mod path_env;
mod replay;
mod telemetry;
#[cfg(test)]
pub(crate) mod test_utils;
mod world;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod world_env;
use super::shim_deploy::{DeploymentStatus, ShimDeployer};
use super::{configure_manager_init, log_manager_init_event, write_manager_env_script};
use crate::builtins as commands;
use crate::execution::config_model;
use crate::repl::async_repl;
use crate::scripts::write_bash_preexec_script;

use anyhow::Result;
use clap::Parser;
use std::env;
use std::fs;
use std::io::{self, IsTerminal};
#[cfg(unix)]
use std::path::{Path, PathBuf};
// (avoid unused: import Read/Write locally where needed)
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use substrate_broker::{set_global_broker, BrokerHandle};
use substrate_trace::{init_trace, set_global_trace_context, TraceContext};
use tracing::warn;
#[cfg(unix)]
use transport_api_types::InstallBootstrapContextCarrierV1;

// Reedline imports
#[cfg_attr(target_os = "windows", allow(unused_imports))]
use std::thread;
// use nu_ansi_term::{Color, Style}; // Unused for now
pub(crate) use self::world::initialize_world;
#[cfg(target_os = "linux")]
pub(crate) use dispatch::build_authenticated_world_deps_client_and_request;
#[cfg(target_os = "linux")]
pub(crate) use dispatch::build_ordinary_agent_client_and_member_dispatch_request_for_cwd;
#[cfg(target_os = "linux")]
pub(crate) use dispatch::world_persistent_session::ConfirmedReplBootstrapWorldRetirementV1;
pub(crate) use dispatch::world_persistent_session::{
    ReplPersistentSessionClient, ReplSessionStartParams, ReplStdinMode,
};
#[allow(unused_imports)]
pub(crate) use dispatch::{
    build_agent_client_and_member_dispatch_request,
    build_agent_client_and_member_dispatch_request_for_cwd,
    build_agent_client_and_pending_diff_request, build_agent_client_and_request, execute_command,
    needs_pty, ExactDispatchPolicySnapshotMaterialV1, MemberDispatchTransportRequest,
};
#[cfg(target_os = "linux")]
use nix::sys::termios::{
    self, ControlFlags, InputFlags, LocalFlags, OutputFlags, SetArg, SpecialCharacterIndices,
    Termios,
};
pub(crate) use path_env::{canonicalize_or, enforce_caged_destination};
pub use replay::replay_unknown_effective_disable_attribution_fixture;
pub(crate) use replay::{handle_replay_command, handle_trace_command};
#[cfg(target_os = "linux")]
use std::os::unix::io::AsRawFd;
#[allow(unused_imports)]
pub(crate) use telemetry::{
    is_shell_stream_event, log_command_event, ReplSessionTelemetry, SHELL_AGENT_ID,
};
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) use world_env::world_transport_to_meta;
#[cfg(target_os = "linux")]
pub(crate) fn get_term_size() -> (u16, u16) {
    // Try to read the current terminal size; fall back to 80x24
    let fd = std::io::stdout().as_raw_fd();
    let mut ws: libc::winsize = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe {
        if libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) == 0 {
            let cols = if ws.ws_col == 0 { 80 } else { ws.ws_col };
            let rows = if ws.ws_row == 0 { 24 } else { ws.ws_row };
            return (cols, rows);
        }
    }
    (80, 24)
}

#[cfg(target_os = "linux")]
pub(crate) struct RawModeGuard {
    file: std::fs::File,
    orig: Termios,
}

#[cfg(target_os = "linux")]
impl RawModeGuard {
    fn new_for_tty() -> anyhow::Result<Self> {
        // Open controlling terminal
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")?;
        let mut tio = termios::tcgetattr(&file).map_err(|e| anyhow::anyhow!("tcgetattr: {}", e))?;
        let orig = tio.clone();
        // Configure raw mode (manual equivalent of cfmakeraw)
        tio.input_flags.remove(
            InputFlags::BRKINT
                | InputFlags::ICRNL
                | InputFlags::INPCK
                | InputFlags::ISTRIP
                | InputFlags::IXON,
        );
        tio.control_flags.insert(ControlFlags::CS8);
        tio.local_flags
            .remove(LocalFlags::ECHO | LocalFlags::ICANON | LocalFlags::IEXTEN | LocalFlags::ISIG);
        tio.output_flags.remove(OutputFlags::OPOST);
        // Set read to return as soon as 1 byte is available
        let vmin = SpecialCharacterIndices::VMIN as usize;
        let vtime = SpecialCharacterIndices::VTIME as usize;
        tio.control_chars[vmin] = 1;
        tio.control_chars[vtime] = 0;
        termios::tcsetattr(&file, SetArg::TCSANOW, &tio)
            .map_err(|e| anyhow::anyhow!("tcsetattr: {}", e))?;
        Ok(Self { file, orig })
    }

    pub(crate) fn for_stdin_if_tty() -> anyhow::Result<Option<Self>> {
        if !io::stdin().is_terminal() {
            return Ok(None);
        }
        match Self::new_for_tty() {
            Ok(g) => Ok(Some(g)),
            Err(e) => Err(e),
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(&self.file, SetArg::TCSANOW, &self.orig);
    }
}

// Global flag to prevent double SIGINT handling - must be pub(crate) for pty access
pub(crate) static PTY_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn handle_graph_command(cmd: &GraphCmd) -> Result<()> {
    use substrate_graph::{connect_mock, GraphConfig, GraphService};
    let cfg = GraphConfig {
        backend: "mock".into(),
        db_path: substrate_graph::default_graph_path()?,
    };
    let mut svc = connect_mock(cfg).map_err(|e| anyhow::anyhow!(e.to_string()))?;
    svc.ensure_schema()
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    match &cmd.action {
        GraphAction::Status => {
            let s = svc.status().map_err(|e| anyhow::anyhow!(e.to_string()))?;
            println!("graph status: {}", s);
        }
        GraphAction::Ingest { file } => {
            use std::io::{BufRead, BufReader};
            let f = std::fs::File::open(file)?;
            let reader = BufReader::new(f);
            let mut n = 0usize;
            for line in reader.lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                if let Ok(span) = serde_json::from_str::<substrate_trace::Span>(&line) {
                    svc.ingest_span(&span)
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                    n += 1;
                }
            }
            println!("ingested {} spans (mock)", n);
        }
        GraphAction::WhatChanged { span_id, limit } => {
            let items = svc
                .what_changed(span_id, *limit)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            if items.is_empty() {
                println!("no changes recorded for span {}", span_id);
            } else {
                for fc in items {
                    println!("{}\t{}", fc.change, fc.path);
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_shim_command(
    cmd: &ShimCmd,
    cli: &Cli,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> ! {
    match &cmd.action {
        ShimAction::Doctor { json } => {
            #[cfg(unix)]
            let result =
                commands::shim_doctor::run_doctor(*json, cli.no_world, cli.world, install_context);
            #[cfg(not(unix))]
            let result = commands::shim_doctor::run_doctor(*json, cli.no_world, cli.world);
            let exit = match result {
                Ok(_) => 0,
                Err(err) if config_model::is_user_error(&err) => {
                    eprintln!("substrate shim doctor failed: {:#}", err);
                    2
                }
                Err(err) => {
                    eprintln!("substrate shim doctor failed: {:#}", err);
                    1
                }
            };
            std::process::exit(exit);
        }
        ShimAction::Repair { manager, yes } => {
            #[cfg(unix)]
            {
                println!(
                    "Install prefix: {}",
                    install_context.context.selected_host_prefix
                );
                println!(
                    "Host context commitment: {}",
                    install_context.host_context_commitment
                );
            }
            #[cfg(unix)]
            let result = commands::shim_doctor::run_repair(manager, *yes, install_context);
            #[cfg(not(unix))]
            let result = commands::shim_doctor::run_repair(manager, *yes);
            let exit = match result {
                Ok(commands::shim_doctor::RepairOutcome::Applied {
                    manager,
                    bashenv_path,
                    backup_path,
                }) => {
                    if let Some(backup) = &backup_path {
                        println!(
                            "Updated {} with repair snippet for `{}` (backup at {})",
                            bashenv_path.display(),
                            manager,
                            backup.display()
                        );
                    } else {
                        println!(
                            "Created {} with repair snippet for `{}`",
                            bashenv_path.display(),
                            manager
                        );
                    }
                    0
                }
                Ok(commands::shim_doctor::RepairOutcome::Skipped { manager, reason }) => {
                    println!("No changes applied for `{}`: {}", manager, reason);
                    0
                }
                Err(err) => {
                    eprintln!("substrate shim repair failed: {:#}", err);
                    1
                }
            };
            std::process::exit(exit);
        }
    }
}

pub fn run_shell() -> Result<i32> {
    match Cli::try_parse() {
        Ok(cli) => run_shell_with_cli(cli),
        Err(err) => {
            let exit_code = err.exit_code();
            let _ = err.print();
            Ok(exit_code)
        }
    }
}

pub fn run_shell_with_cli(cli: Cli) -> Result<i32> {
    let internal_passive_world_doctor_v1 = matches!(
        &cli.sub,
        Some(SubCommands::World(WorldCmd {
            action: WorldAction::Doctor {
                internal_passive_world_doctor_v1: true,
                ..
            },
        }))
    );

    #[cfg(target_os = "linux")]
    if internal_passive_world_doctor_v1
        && (cli.install_bootstrap_context_v1.is_none()
            || !passive_world_doctor_action_is_exclusive(&cli))
    {
        eprintln!("substrate: invalid passive world doctor action");
        return Ok(2);
    }

    #[cfg(not(target_os = "linux"))]
    if internal_passive_world_doctor_v1 {
        eprintln!("substrate: passive world doctor is unavailable on this platform");
        return Ok(2);
    }

    #[cfg(unix)]
    if cli.install_bootstrap_home_v1
        && (cli.install_bootstrap_context_v1.is_none()
            || !install_bootstrap_home_action_is_exclusive(&cli))
    {
        eprintln!("substrate: invalid install bootstrap action");
        return Ok(2);
    }

    if cli.version_json {
        print_version_json()?;
        return Ok(0);
    }

    #[cfg(not(unix))]
    if cli.install_bootstrap_home_v1
        || cli.install_bootstrap_context_v1.is_some()
        || cli.install_prefix.is_some()
    {
        eprintln!("substrate: install bootstrap context is supported only on Unix");
        return Ok(2);
    }

    #[cfg(unix)]
    let declared_install_prefix = {
        let nested_world_enable_home = match &cli.sub {
            Some(SubCommands::World(WorldCmd {
                action: WorldAction::Enable(args),
            })) => args.home.as_deref(),
            _ => None,
        };
        let normalize_selector = |path: &Path| {
            path.to_str()
                .ok_or(())
                .and_then(|raw| {
                    transport_api_types::normalize_unix_install_bootstrap_path(raw).map_err(|_| ())
                })
                .map(PathBuf::from)
        };

        match (cli.install_prefix.as_deref(), nested_world_enable_home) {
            (Some(global), Some(nested)) => {
                let global = match normalize_selector(global) {
                    Ok(prefix) => prefix,
                    Err(()) => {
                        eprintln!("substrate: invalid --install-prefix selector");
                        return Ok(2);
                    }
                };
                let nested = match normalize_selector(nested) {
                    Ok(prefix) => prefix,
                    Err(()) => {
                        eprintln!("substrate: invalid world enable --home selector");
                        return Ok(2);
                    }
                };
                if global != nested {
                    eprintln!(
                        "substrate: --install-prefix and world enable --home must select the same installation prefix"
                    );
                    return Ok(2);
                }
                Some(global)
            }
            (Some(global), None) => match normalize_selector(global) {
                Ok(prefix) => Some(prefix),
                Err(()) => {
                    eprintln!("substrate: invalid --install-prefix selector");
                    return Ok(2);
                }
            },
            (None, Some(nested)) => match normalize_selector(nested) {
                Ok(prefix) => Some(prefix),
                Err(()) => {
                    eprintln!("substrate: invalid world enable --home selector");
                    return Ok(2);
                }
            },
            (None, None) => None,
        }
    };

    #[cfg(unix)]
    let install_context = if let Some(encoded) = cli.install_bootstrap_context_v1.as_deref() {
        match super::install_bootstrap::decode_and_bind_unix_install_bootstrap_context(
            encoded,
            declared_install_prefix.as_deref(),
        ) {
            Ok(context) => context,
            Err(_) => {
                eprintln!("substrate: invalid install bootstrap context");
                return Ok(2);
            }
        }
    } else {
        let argv0 = env::args_os().next().unwrap_or_default();
        let running_executable = env::current_exe()?;
        let cwd = env::current_dir()?;
        match super::install_bootstrap::construct_unix_install_bootstrap_context(
            declared_install_prefix.as_deref(),
            &argv0,
            &running_executable,
            env::var_os("PATH").as_deref(),
            &cwd,
        ) {
            Ok(context) => context,
            Err(_) => {
                eprintln!(
                    "substrate: an installed-product invocation witness or --install-prefix is required"
                );
                return Ok(2);
            }
        }
    };

    #[cfg(target_os = "linux")]
    if internal_passive_world_doctor_v1 {
        return super::platform::emit_authenticated_passive_world_doctor_v1(&install_context);
    }

    #[cfg(unix)]
    if super::install_bootstrap::install_bootstrap_projections(&install_context).is_err() {
        eprintln!("substrate: invalid install bootstrap context");
        return Ok(2);
    }

    if matches!(
        &cli.sub,
        Some(SubCommands::Agents(AgentsCmd {
            action: AgentsAction::Catalog(_),
        }))
    ) {
        if cli.command.is_some()
            || cli.script.is_some()
            || cli.ci_mode
            || cli.no_exit_on_error
            || cli.use_pty
            || cli.shell.is_some()
            || cli.shim_status
            || cli.shim_status_json
            || cli.shim_skip
            || cli.shim_deploy
            || cli.shim_remove
            || cli.async_repl
            || cli.legacy_repl
            || cli.repl_host_escape
            || cli.trace.is_some()
            || cli.replay.is_some()
            || cli.replay_verbose
            || cli.replay_platform_bootstrap_input_v1.is_some()
            || cli.flip_world
            || cli.caged
            || cli.uncaged
            || cli.anchor_mode.is_some()
            || cli.anchor_path.is_some()
            || cli.world
            || cli.no_world
        {
            eprintln!("substrate: catalog action must be exclusive");
            return Ok(2);
        }
        #[cfg(target_os = "linux")]
        if let Some(code) = super::model_catalog::try_handle_catalog_command(&cli, &install_context)
        {
            return Ok(code);
        }
        #[cfg(not(target_os = "linux"))]
        {
            eprintln!("substrate: model catalog is unsupported on this platform");
            return Ok(2);
        }
    }

    #[cfg(target_os = "linux")]
    if let Some(code) =
        super::workspace_cmd::try_handle_workspace_owner_command(&cli, &install_context)
    {
        return Ok(code);
    }
    #[cfg(not(target_os = "linux"))]
    if super::workspace_cmd::is_workspace_owner_action(&cli) {
        eprintln!("substrate: Workspace owner publication/status is unsupported on this platform");
        return Ok(2);
    }

    #[cfg(unix)]
    if cli.install_bootstrap_home_v1 {
        return match super::home_bootstrap::ensure_substrate_home_deps_scaffold_for_context(
            &install_context,
        ) {
            Ok(()) => Ok(0),
            Err(err) => {
                eprintln!("{err}");
                Ok(err.exit_code())
            }
        };
    }

    #[cfg(unix)]
    if let Err(err) =
        super::home_bootstrap::ensure_substrate_home_deps_scaffold_for_context(&install_context)
    {
        eprintln!("{err}");
        return Ok(err.exit_code());
    }

    #[cfg(unix)]
    {
        let trace_context = TraceContext::explicit_product(Path::new(
            &install_context.context.selected_host_prefix,
        ))?;
        let _ = set_global_trace_context(trace_context);
        if let Err(e) = init_trace(None) {
            eprintln!("substrate: warning: failed to initialize trace: {}", e);
        }
    }

    #[cfg(not(unix))]
    if let Err(err) = super::home_bootstrap::ensure_substrate_home_deps_scaffold() {
        eprintln!("{err}");
        return Ok(err.exit_code());
    }

    #[cfg(unix)]
    let config_result = ShellConfig::from_cli(cli, &install_context);
    #[cfg(not(unix))]
    let config_result = ShellConfig::from_cli(cli);
    let mut config = match config_result {
        Ok(config) => config,
        Err(err) if config_model::is_user_error(&err) => {
            eprintln!("{err}");
            return Ok(2);
        }
        Err(err) => return Err(err),
    };

    if matches!(config.mode, ShellMode::Interactive { .. }) {
        let stdin_is_tty = io::stdin().is_terminal();
        let stdout_is_tty = io::stdout().is_terminal();
        if !(stdin_is_tty && stdout_is_tty) {
            eprintln!(
                "substrate: no interactive TTY detected on stdin/stdout; exiting. Use -c, --script, or pipe commands instead."
            );
            return Ok(0);
        }
    }

    let _ = set_global_broker(BrokerHandle::new());
    #[cfg(not(unix))]
    {
        let _ = set_global_trace_context(TraceContext::default());
        if let Err(e) = init_trace(None) {
            eprintln!("substrate: warning: failed to initialize trace: {}", e);
        }
    }

    let manager_init_result = if config.no_world {
        None
    } else {
        #[cfg(unix)]
        {
            configure_manager_init(&config, &install_context)
        }
        #[cfg(not(unix))]
        {
            configure_manager_init(&config)
        }
    };

    if let Some(result) = &manager_init_result {
        if let Err(err) = log_manager_init_event(&config, result) {
            warn!(
                target = "substrate::shell",
                error = %err,
                "failed to record manager init telemetry"
            );
        }
    }

    if config.no_world {
        env::remove_var("SUBSTRATE_MANAGER_INIT");
        env::remove_var("SUBSTRATE_MANAGER_ENV");
    } else {
        env::remove_var("SUBSTRATE_MANAGER_ENV");
        if !config.skip_shims {
            #[cfg(unix)]
            let write_result = write_manager_env_script(&config, &install_context);
            #[cfg(not(unix))]
            let write_result = write_manager_env_script(&config);
            if let Err(err) = write_result {
                warn!(
                    target = "substrate::shell",
                    error = %err,
                    "failed to write manager_env.sh"
                );
            }
        }
        if let Some(parent) = config.bash_preexec_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        #[cfg(unix)]
        let write_result = write_bash_preexec_script(&config.bash_preexec_path, &install_context);
        #[cfg(not(unix))]
        let write_result = write_bash_preexec_script(&config.bash_preexec_path);
        match write_result {
            Ok(()) => config.preexec_available = true,
            Err(err) => {
                config.preexec_available = false;
                warn!(
                    target = "substrate::shell",
                    error = %err,
                    "failed to write BASH preexec script"
                );
            }
        }
    }

    initialize_world(&config);

    // Deploy shims if needed (non-blocking, continues on error)
    // Skip if either the CLI flag is set or the environment variable is set
    let skip_shims = config.skip_shims;
    #[cfg(unix)]
    let deployment = ShimDeployer::with_context(&install_context, skip_shims)?.ensure_deployed();
    #[cfg(not(unix))]
    let deployment = ShimDeployer::with_skip(skip_shims)?.ensure_deployed();
    match deployment {
        Ok(DeploymentStatus::Deployed) => {
            // Shims were deployed, no additional action needed
        }
        Ok(DeploymentStatus::Failed(msg)) => {
            eprintln!("Warning: Shim deployment failed: {msg}");
            // Continue without shims
        }
        Ok(_) => {
            // Current, Skipped - no action needed
        }
        Err(e) => {
            eprintln!("Warning: Error checking shim deployment: {e}");
            // Continue without shims
        }
    }

    // Set up environment for child processes
    env::set_var("SHIM_SESSION_ID", &config.session_id);
    env::set_var("SHIM_ORIGINAL_PATH", &config.original_path);
    env::set_var("SHIM_TRACE_LOG", &config.trace_log_file);

    // Clear SHIM_ACTIVE to allow shims to work properly
    // The substrate shell itself should not be considered "active" shimming
    env::remove_var("SHIM_ACTIVE");

    let result = match &config.mode {
        ShellMode::Interactive { use_pty: _ } => {
            // World-first REPL routing is implemented in the async REPL loop.
            // The legacy synchronous REPL remains as an implementation detail but is not used.
            async_repl::run_async_repl(
                &config,
                #[cfg(target_os = "linux")]
                install_context.context.intended_host_principal.clone(),
                #[cfg(target_os = "linux")]
                install_context.clone(),
            )
        }
        ShellMode::Wrap(cmd) => run_wrap_mode(&config, cmd),
        ShellMode::Script(path) => run_script_mode(&config, path),
        ShellMode::Pipe => run_pipe_mode(&config),
    };

    match result {
        Ok(code) => Ok(code),
        Err(err) if async_repl::is_world_restart_required_error(&err) => {
            eprintln!("{err}");
            Ok(3)
        }
        Err(err) if config_model::is_user_error(&err) => {
            eprintln!("{err}");
            Ok(2)
        }
        Err(err) => Err(err),
    }
}

#[cfg(unix)]
fn install_bootstrap_home_action_is_exclusive(cli: &Cli) -> bool {
    cli.command.is_none()
        && cli.script.is_none()
        && !cli.ci_mode
        && !cli.no_exit_on_error
        && !cli.use_pty
        && cli.shell.is_none()
        && !cli.version_json
        && !cli.shim_status
        && !cli.shim_status_json
        && !cli.shim_skip
        && !cli.shim_deploy
        && !cli.shim_remove
        && !cli.async_repl
        && !cli.legacy_repl
        && !cli.repl_host_escape
        && cli.trace.is_none()
        && cli.replay.is_none()
        && !cli.replay_verbose
        && !cli.flip_world
        && !cli.caged
        && !cli.uncaged
        && cli.anchor_mode.is_none()
        && cli.anchor_path.is_none()
        && !cli.world
        && !cli.no_world
        && cli.sub.is_none()
}

#[cfg(target_os = "linux")]
fn passive_world_doctor_action_is_exclusive(cli: &Cli) -> bool {
    cli.command.is_none()
        && cli.script.is_none()
        && !cli.ci_mode
        && !cli.no_exit_on_error
        && !cli.use_pty
        && cli.shell.is_none()
        && cli.install_bootstrap_context_v1.is_some()
        && !cli.install_bootstrap_home_v1
        && !cli.version_json
        && !cli.shim_status
        && !cli.shim_status_json
        && !cli.shim_skip
        && !cli.shim_deploy
        && !cli.shim_remove
        && !cli.async_repl
        && !cli.legacy_repl
        && !cli.repl_host_escape
        && cli.trace.is_none()
        && cli.replay.is_none()
        && !cli.replay_verbose
        && !cli.flip_world
        && !cli.caged
        && !cli.uncaged
        && cli.anchor_mode.is_none()
        && cli.anchor_path.is_none()
        && !cli.world
        && !cli.no_world
        && matches!(
            &cli.sub,
            Some(SubCommands::World(WorldCmd {
                action: WorldAction::Doctor {
                    json: true,
                    internal_passive_world_doctor_v1: true,
                },
            }))
        )
}

#[cfg(all(test, target_os = "linux"))]
mod passive_world_doctor_tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(args).expect("test CLI should parse")
    }

    #[test]
    fn passive_world_doctor_action_requires_the_exact_authenticated_json_action() {
        let exact = parse(&[
            "substrate",
            "--install-bootstrap-context-v1",
            "canonical-carrier",
            "world",
            "doctor",
            "--json",
            "--internal-passive-world-doctor-v1",
        ]);
        assert!(passive_world_doctor_action_is_exclusive(&exact));

        let selected = parse(&[
            "substrate",
            "--install-prefix",
            "/selected-a",
            "--install-bootstrap-context-v1",
            "canonical-carrier",
            "world",
            "doctor",
            "--json",
            "--internal-passive-world-doctor-v1",
        ]);
        assert!(passive_world_doctor_action_is_exclusive(&selected));

        for incompatible in [
            vec![
                "substrate",
                "world",
                "doctor",
                "--json",
                "--internal-passive-world-doctor-v1",
            ],
            vec![
                "substrate",
                "--install-bootstrap-context-v1",
                "canonical-carrier",
                "world",
                "doctor",
                "--internal-passive-world-doctor-v1",
            ],
            vec![
                "substrate",
                "--install-bootstrap-context-v1",
                "canonical-carrier",
                "--world",
                "world",
                "doctor",
                "--json",
                "--internal-passive-world-doctor-v1",
            ],
            vec![
                "substrate",
                "--install-bootstrap-context-v1",
                "canonical-carrier",
                "--shim-skip",
                "world",
                "doctor",
                "--json",
                "--internal-passive-world-doctor-v1",
            ],
        ] {
            assert!(
                !passive_world_doctor_action_is_exclusive(&parse(&incompatible)),
                "incompatible action was accepted: {incompatible:?}"
            );
        }
    }

    #[test]
    fn ordinary_public_world_doctor_is_not_passive() {
        let public = parse(&["substrate", "world", "doctor", "--json"]);
        assert!(!passive_world_doctor_action_is_exclusive(&public));
    }
}

// Helper function to setup signal handlers
pub(crate) fn setup_signal_handlers(running_child_pid: Arc<AtomicI32>) -> Result<()> {
    // Set up Ctrl-C handler with PTY awareness
    {
        let running = running_child_pid.clone();
        ctrlc::set_handler(move || {
            // Check if PTY is active - if so, let PTY handle the signal
            if PTY_ACTIVE.load(Ordering::Relaxed) {
                // No-op: PTY is handling signals
                return;
            }

            let pid = running.load(Ordering::SeqCst);
            if pid > 0 {
                // Forward signal to entire process group
                #[cfg(unix)]
                {
                    use nix::sys::signal::{killpg, Signal};
                    use nix::unistd::{getpgid, Pid};
                    if let Ok(pgid) = getpgid(Some(Pid::from_raw(pid))) {
                        let _ = killpg(pgid, Signal::SIGINT);
                    }
                }
            }
            // If no child is running, the signal is dropped and REPL continues
        })?;
    }

    // Set up additional signal forwarding for non-PTY path (SIGTERM, SIGQUIT, SIGHUP)
    #[cfg(unix)]
    {
        use signal_hook::{
            consts::{SIGHUP, SIGQUIT, SIGTERM},
            iterator::Signals,
        };

        let running = running_child_pid.clone();
        thread::spawn(move || {
            let mut signals = match Signals::new([SIGTERM, SIGQUIT, SIGHUP]) {
                Ok(s) => s,
                Err(e) => {
                    log::warn!("Failed to register additional signal handlers: {e}");
                    return;
                }
            };

            for sig in signals.forever() {
                // Only forward if PTY is not active (PTY gets kernel-side job control)
                if !PTY_ACTIVE.load(Ordering::Relaxed) {
                    let pid = running.load(Ordering::SeqCst);
                    if pid > 0 {
                        use nix::sys::signal::{killpg, Signal};
                        use nix::unistd::{getpgid, Pid};

                        let signal = match sig {
                            SIGTERM => Signal::SIGTERM,
                            SIGQUIT => Signal::SIGQUIT,
                            SIGHUP => Signal::SIGHUP,
                            _ => continue,
                        };

                        if let Ok(pgid) = getpgid(Some(Pid::from_raw(pid))) {
                            let _ = killpg(pgid, signal);
                        }
                    }
                }

                if sig == SIGTERM || sig == SIGQUIT {
                    std::process::exit(128 + sig);
                }
            }
        });
    }

    Ok(())
}
