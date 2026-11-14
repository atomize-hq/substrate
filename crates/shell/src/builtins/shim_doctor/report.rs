use crate::builtins::world_deps::{self, WorldDepsDoctorSnapshotV1};
#[cfg(unix)]
use crate::execution::agent_runtime::host_session_authority::trusted_fs::TrustedAuthorityRoot;
#[cfg(unix)]
use crate::execution::agent_runtime::HostSessionAuthority;
#[cfg(unix)]
use crate::execution::install_bootstrap::{
    bind_unix_install_bootstrap_context, checked_install_bootstrap_context_from_projections,
    expected_install_bootstrap_projections, unix_account_home_for_principal,
};
use crate::execution::{
    config_model::{self, CliConfigOverrides},
    current_platform,
    manager_init::{self, ManagerInitConfig, ManifestPaths},
    manager_manifest_base_path,
};
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
#[cfg(target_os = "linux")]
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::Command,
};
use substrate_common::manager_manifest::{ManagerManifest, ManagerSpec};
#[cfg(not(unix))]
use substrate_common::paths as substrate_paths;
#[cfg(unix)]
use transport_api_types::InstallBootstrapContextCarrierV1;

#[derive(Debug, Serialize, Clone)]
pub struct ShimDoctorReport {
    #[cfg(unix)]
    pub selected_host_prefix: PathBuf,
    #[cfg(unix)]
    pub host_context_commitment: String,
    #[cfg(unix)]
    pub install_context_source: &'static str,
    pub manifest: ManifestInfo,
    pub path: PathDoctorStatus,
    pub trace_log: PathBuf,
    pub skip_all_requested: bool,
    pub states: Vec<ManagerDoctorState>,
    pub hints: Vec<HintRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<WorldDoctorSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_deps: Option<WorldDepsDoctorSection>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ManifestInfo {
    pub base: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<PathBuf>,
    pub overlay_exists: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct PathDoctorStatus {
    pub shim_dir: PathBuf,
    pub shim_dir_exists: bool,
    pub path_first_entry: Option<String>,
    pub host_contains_shims: bool,
    pub shim_first_in_path: bool,
    pub bashenv_path: PathBuf,
    pub bashenv_exists: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct ManagerDoctorState {
    pub name: String,
    pub detected: bool,
    pub reason: Option<String>,
    pub init_sourced: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    pub repair_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_hint: Option<HintRecord>,
}

#[derive(Debug, Serialize, Clone)]
pub struct HintRecord {
    pub name: String,
    pub hint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    pub last_seen: DateTime<Utc>,
}

#[derive(Debug, Serialize, Clone)]
pub struct WorldDoctorSnapshot {
    pub status: WorldDoctorStatus,
    pub ok: bool,
    pub platform: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_disable_reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_disable_source: Option<config_model::DoctorDisableSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PassiveWorldDoctorChildV1 {
    schema_version: u64,
    platform: String,
    ok: bool,
    host: PassiveWorldDoctorHostV1,
    world: PassiveWorldDoctorWorldV1,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PassiveWorldDoctorHostV1 {
    platform: String,
    ok: bool,
    selected_host_prefix: String,
    host_context_commitment: String,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PassiveWorldDoctorWorldV1 {
    status: String,
    ok: bool,
    selected_host_prefix: String,
    host_context_commitment: String,
}

#[cfg(target_os = "linux")]
fn decode_passive_world_doctor_child_v1(
    raw: &[u8],
    expected_prefix: &str,
    expected_commitment: &str,
) -> Result<PassiveWorldDoctorChildV1> {
    let mut deserializer = serde_json::Deserializer::from_slice(raw);
    let child = PassiveWorldDoctorChildV1::deserialize(&mut deserializer)
        .map_err(|_| anyhow!("passive world doctor incoherent"))?;
    deserializer
        .end()
        .map_err(|_| anyhow!("passive world doctor incoherent"))?;
    if child.schema_version != 1
        || child.platform != env::consts::OS
        || child.ok
        || child.host.platform != env::consts::OS
        || child.host.ok
        || child.host.selected_host_prefix != expected_prefix
        || child.host.host_context_commitment != expected_commitment
        || child.world.status != "unavailable"
        || child.world.ok
        || child.world.selected_host_prefix != expected_prefix
        || child.world.host_context_commitment != expected_commitment
    {
        return Err(anyhow!("passive world doctor incoherent"));
    }
    Ok(child)
}

#[cfg(target_os = "linux")]
fn validate_passive_world_doctor_child_v1(
    value: &Value,
    expected_prefix: &str,
    expected_commitment: &str,
) -> bool {
    let mut pending = vec![value];
    while let Some(current) = pending.pop() {
        match current {
            Value::Object(object) => {
                for (key, nested) in object {
                    let normalized = key
                        .chars()
                        .filter(|character| character.is_ascii_alphanumeric())
                        .flat_map(char::to_lowercase)
                        .collect::<String>();
                    if [
                        "credential",
                        "token",
                        "apikey",
                        "privatekey",
                        "authorization",
                        "password",
                        "secret",
                        "prompt",
                        "request",
                        "body",
                        "bytes",
                        "input",
                        "carrier",
                        "authbundle",
                        "parent",
                        "fullenvironment",
                        "fullenv",
                        "commitmentpreimage",
                        "preimage",
                    ]
                    .iter()
                    .any(|forbidden| normalized.contains(forbidden))
                    {
                        return false;
                    }
                    pending.push(nested);
                }
            }
            Value::Array(values) => pending.extend(values),
            _ => {}
        }
    }

    let Ok(child) = serde_json::from_value::<PassiveWorldDoctorChildV1>(value.clone()) else {
        return false;
    };
    child.schema_version == 1
        && child.platform == env::consts::OS
        && !child.ok
        && child.host.platform == env::consts::OS
        && !child.host.ok
        && child.host.selected_host_prefix == expected_prefix
        && child.host.host_context_commitment == expected_commitment
        && child.world.status == "unavailable"
        && !child.world.ok
        && child.world.selected_host_prefix == expected_prefix
        && child.world.host_context_commitment == expected_commitment
}

#[derive(Debug, Serialize, Clone)]
pub struct WorldDepsDoctorSection {
    pub status: WorldDepsDoctorStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<WorldDepsDoctorSnapshotV1>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorldDoctorStatus {
    Healthy,
    NeedsAttention,
    Disabled,
    Unknown,
}

#[allow(dead_code)]
#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorldDepsDoctorStatus {
    Ok,
    Error,
    SkippedDisabled,
    Unknown,
}

#[cfg_attr(
    unix,
    allow(
        dead_code,
        reason = "Unix checked-projection compatibility is retained until the R2-3 migration"
    )
)]
pub(crate) fn collect_report(
    cli_no_world: bool,
    cli_force_world: bool,
) -> Result<ShimDoctorReport> {
    #[cfg(unix)]
    {
        let install_context = checked_install_bootstrap_context_from_projections()?;
        collect_report_for_context(cli_no_world, cli_force_world, &install_context)
    }
    #[cfg(not(unix))]
    {
        build_report(cli_no_world, cli_force_world)
    }
}

#[cfg(unix)]
pub(crate) fn collect_report_for_context(
    cli_no_world: bool,
    cli_force_world: bool,
    install_context: &InstallBootstrapContextCarrierV1,
) -> Result<ShimDoctorReport> {
    bind_unix_install_bootstrap_context(install_context)?;
    build_report(cli_no_world, cli_force_world, install_context)
}

pub(crate) fn build_manifest_paths(
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<(ManifestInfo, ManifestPaths)> {
    #[cfg(unix)]
    {
        bind_unix_install_bootstrap_context(install_context)?;
        let base = manager_manifest_base_path(install_context);
        let substrate_home = PathBuf::from(&install_context.context.selected_host_prefix);
        build_manifest_paths_at(base, substrate_home)
    }
    #[cfg(not(unix))]
    {
        build_manifest_paths_at(
            manager_manifest_base_path(),
            substrate_paths::substrate_home()?,
        )
    }
}

fn build_manifest_paths_at(
    base: PathBuf,
    substrate_home: PathBuf,
) -> Result<(ManifestInfo, ManifestPaths)> {
    let overlay_path = substrate_home.join("manager_hooks.local.yaml");
    let overlay_exists = overlay_path.exists();
    let manifest_info = ManifestInfo {
        base: base.clone(),
        overlay: Some(overlay_path.clone()),
        overlay_exists,
    };
    let manifest_paths = ManifestPaths {
        base,
        overlay: Some(overlay_path),
    };
    Ok((manifest_info, manifest_paths))
}

pub(crate) fn manifest_spec_map(manifest: ManagerManifest) -> HashMap<String, ManagerSpec> {
    manifest
        .resolve_for_platform(current_platform())
        .into_iter()
        .map(|spec| (spec.name.clone(), spec))
        .collect()
}

pub(crate) fn legacy_bashenv_path(
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<PathBuf> {
    #[cfg(unix)]
    {
        bind_unix_install_bootstrap_context(install_context)?;
        Ok(
            unix_account_home_for_principal(&install_context.context.intended_host_principal)?
                .join(".substrate_bashenv"),
        )
    }
    #[cfg(not(unix))]
    {
        dirs::home_dir()
            .map(|home| home.join(".substrate_bashenv"))
            .ok_or_else(|| anyhow!("unable to determine home directory for ~/.substrate_bashenv"))
    }
}

pub(crate) fn path_separator() -> char {
    if cfg!(windows) {
        ';'
    } else {
        ':'
    }
}

pub(crate) fn same_path(lhs: &str, rhs: &str) -> bool {
    let left = normalize_path(lhs);
    let right = normalize_path(rhs);
    if cfg!(windows) {
        left.eq_ignore_ascii_case(&right)
    } else {
        left == right
    }
}

pub(crate) fn normalize_path(segment: &str) -> String {
    let trimmed = segment.trim();
    let without_sep = trimmed.trim_end_matches(['/', '\\']).to_string();
    if without_sep.is_empty() {
        trimmed.to_string()
    } else {
        without_sep
    }
}

fn build_report(
    cli_no_world: bool,
    cli_force_world: bool,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<ShimDoctorReport> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let cli_world_enabled = if cli_force_world {
        Some(true)
    } else if cli_no_world {
        Some(false)
    } else {
        None
    };
    let config_overrides = CliConfigOverrides {
        world_enabled: cli_world_enabled,
        ..Default::default()
    };
    #[cfg(unix)]
    let (effective, explain) = {
        bind_unix_install_bootstrap_context(install_context)?;
        let root =
            TrustedAuthorityRoot::open(Path::new(&install_context.context.selected_host_prefix))
                .map_err(|error| anyhow!("failed to open selected config root: {error}"))?;
        let authority = HostSessionAuthority::from_trusted_root(root)
            .map_err(|error| anyhow!("failed to bind selected config root: {error}"))?;
        config_model::resolve_effective_config_with_explain_for_bootstrap_home(
            &cwd,
            &config_overrides,
            &authority.bootstrap_home(),
            true,
        )?
    };
    #[cfg(not(unix))]
    let (effective, explain) =
        config_model::resolve_effective_config_with_explain(&cwd, &config_overrides, true)?;
    let world_enabled = effective.world.enabled;
    let disable_attribution = if world_enabled {
        None
    } else {
        config_model::world_disable_attribution(
            world_enabled,
            explain
                .as_ref()
                .and_then(|explain| explain.world_enabled_explain()),
        )
    };

    #[cfg(unix)]
    let (manifest_info, manifest_paths) = build_manifest_paths(install_context)?;
    #[cfg(not(unix))]
    let (manifest_info, manifest_paths) = build_manifest_paths()?;
    let manifest = ManagerManifest::load(&manifest_info.base, manifest_info.overlay.as_deref())?;
    let spec_map = manifest_spec_map(manifest);
    let (mut states, skip_requested) = collect_states(&manifest_paths, &spec_map)?;
    #[cfg(unix)]
    let trace_log = trace_log_path(install_context)?;
    #[cfg(not(unix))]
    let trace_log = trace_log_path()?;
    let mut hints = read_hint_records(&trace_log)?;
    hints.sort_by(|a, b| a.name.cmp(&b.name));
    let mut hint_lookup = HashMap::new();
    for hint in &hints {
        hint_lookup.insert(hint.name.to_ascii_lowercase(), hint.clone());
    }

    for state in &mut states {
        if let Some(hint) = hint_lookup.get(&state.name.to_ascii_lowercase()) {
            state.last_hint = Some(hint.clone());
        }
    }

    Ok(ShimDoctorReport {
        #[cfg(unix)]
        selected_host_prefix: PathBuf::from(&install_context.context.selected_host_prefix),
        #[cfg(unix)]
        host_context_commitment: install_context.host_context_commitment.clone(),
        #[cfg(unix)]
        install_context_source: "install_context",
        manifest: manifest_info,
        #[cfg(unix)]
        path: build_path_status(install_context)?,
        #[cfg(not(unix))]
        path: build_path_status()?,
        trace_log,
        skip_all_requested: skip_requested,
        states,
        hints,
        world: Some(if world_enabled {
            gather_world_doctor_snapshot(
                #[cfg(unix)]
                install_context,
            )
        } else {
            disabled_world_doctor_snapshot(disable_attribution.as_ref())
        }),
        world_deps: Some(if world_enabled {
            gather_world_deps_section(
                cli_no_world,
                cli_force_world,
                #[cfg(unix)]
                install_context,
            )
        } else {
            disabled_world_deps_section()
        }),
    })
}

fn collect_states(
    manifest_paths: &ManifestPaths,
    spec_map: &HashMap<String, ManagerSpec>,
) -> Result<(Vec<ManagerDoctorState>, bool)> {
    let mut init_cfg = ManagerInitConfig::from_env(current_platform());
    let skip_all_requested = init_cfg.skip_all;
    init_cfg.skip_all = false;
    let result = manager_init::detect_and_generate(manifest_paths.clone(), init_cfg)?;

    let mut states = Vec::with_capacity(result.states.len());
    for state in result.states {
        let snippet_present = state
            .snippet
            .as_ref()
            .map(|snippet| !snippet.trim().is_empty())
            .unwrap_or(false);
        let spec = spec_map.get(&state.name);
        let repair_available = spec
            .and_then(|spec| spec.repair_hint.as_ref())
            .map(|hint| !hint.trim().is_empty())
            .unwrap_or(false);
        states.push(ManagerDoctorState {
            name: state.name,
            detected: state.detected,
            reason: state.reason,
            init_sourced: snippet_present && state.detected,
            snippet: state.snippet,
            repair_available,
            last_hint: None,
        });
    }

    Ok((states, skip_all_requested))
}

fn build_path_status(
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<PathDoctorStatus> {
    #[cfg(unix)]
    let (shim_dir, bashenv_path) = {
        bind_unix_install_bootstrap_context(install_context)?;
        let shim_dir = PathBuf::from(&install_context.context.selected_host_prefix).join("shims");
        let bashenv_path = legacy_bashenv_path(install_context)?;
        (shim_dir, bashenv_path)
    };
    #[cfg(not(unix))]
    let (shim_dir, bashenv_path) = (substrate_paths::shims_dir()?, legacy_bashenv_path()?);
    let path_value = env::var("PATH").unwrap_or_default();
    let separator = path_separator();
    let shim_dir_str = shim_dir.display().to_string();
    let path_segments: Vec<String> = path_value
        .split(separator)
        .map(|segment| segment.to_string())
        .collect();
    let host_contains_shims = path_segments
        .iter()
        .any(|segment| same_path(segment, &shim_dir_str));
    let path_first_entry = path_segments.first().cloned().filter(|s| !s.is_empty());
    let shim_first_in_path = path_first_entry
        .as_deref()
        .map(|entry| same_path(entry, &shim_dir_str))
        .unwrap_or(false);

    let shim_dir_exists = shim_dir.exists();
    let bashenv_exists = bashenv_path.exists();
    Ok(PathDoctorStatus {
        shim_dir,
        shim_dir_exists,
        path_first_entry,
        host_contains_shims,
        shim_first_in_path,
        bashenv_path,
        bashenv_exists,
    })
}

fn trace_log_path(
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<PathBuf> {
    #[cfg(unix)]
    {
        bind_unix_install_bootstrap_context(install_context)?;
        Ok(PathBuf::from(&install_context.context.selected_host_prefix).join("trace.jsonl"))
    }
    #[cfg(not(unix))]
    {
        if let Ok(path) = env::var("SHIM_TRACE_LOG") {
            return Ok(PathBuf::from(path));
        }
        dirs::home_dir()
            .map(|home| home.join(".substrate/trace.jsonl"))
            .ok_or_else(|| anyhow!("unable to determine home directory for trace log"))
    }
}

fn read_hint_records(trace_path: &Path) -> Result<Vec<HintRecord>> {
    let file = match File::open(trace_path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(err)
                .with_context(|| format!("failed to read trace log at {}", trace_path.display()))
        }
    };

    let reader = BufReader::new(file);
    let mut latest: HashMap<String, HintRecord> = HashMap::new();
    for line in reader.lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        let value: serde_json::Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let Some(hint_obj) = value.get("manager_hint") else {
            continue;
        };
        let Some(obj) = hint_obj.as_object() else {
            continue;
        };
        let Some(name) = obj.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(hint_text) = obj.get("hint").and_then(|v| v.as_str()) else {
            continue;
        };
        if name.is_empty() || hint_text.is_empty() {
            continue;
        }
        let pattern = obj
            .get("pattern")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let ts_raw = obj
            .get("ts")
            .and_then(|v| v.as_str())
            .or_else(|| value.get("ts").and_then(|v| v.as_str()));
        let Some(last_seen) = ts_raw.and_then(parse_ts) else {
            continue;
        };
        let record = HintRecord {
            name: name.to_string(),
            hint: hint_text.to_string(),
            pattern,
            last_seen,
        };
        let key = name.to_ascii_lowercase();
        let should_insert = match latest.get(&key) {
            Some(existing) => record.last_seen >= existing.last_seen,
            None => true,
        };
        if should_insert {
            latest.insert(key, record);
        }
    }

    Ok(latest.into_values().collect())
}

fn parse_ts(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .ok()
}

fn disabled_world_doctor_snapshot(
    disable_attribution: Option<&config_model::DoctorDisableAttribution>,
) -> WorldDoctorSnapshot {
    WorldDoctorSnapshot {
        status: WorldDoctorStatus::Disabled,
        ok: false,
        platform: env::consts::OS.to_string(),
        world_disable_reason: disable_attribution.map(|attribution| attribution.reason),
        world_disable_source: disable_attribution.map(|attribution| attribution.source.clone()),
        source: None,
        exit_code: None,
        stderr: None,
        error: None,
        details: None,
    }
}

fn disabled_world_deps_section() -> WorldDepsDoctorSection {
    WorldDepsDoctorSection {
        status: WorldDepsDoctorStatus::SkippedDisabled,
        report: None,
        error: None,
        source: Some("disabled".to_string()),
    }
}

#[cfg(target_os = "linux")]
fn gather_world_doctor_snapshot(
    install_context: &InstallBootstrapContextCarrierV1,
) -> WorldDoctorSnapshot {
    match run_json_subcommand(
        &[
            "world",
            "doctor",
            "--json",
            "--internal-passive-world-doctor-v1",
        ],
        install_context,
    ) {
        Ok(output) => snapshot_from_command(
            output,
            &install_context.context.selected_host_prefix,
            &install_context.host_context_commitment,
        ),
        Err(_) => WorldDoctorSnapshot {
            status: WorldDoctorStatus::NeedsAttention,
            ok: false,
            platform: env::consts::OS.to_string(),
            world_disable_reason: None,
            world_disable_source: None,
            source: Some("command".to_string()),
            exit_code: Some(4),
            stderr: None,
            error: Some("passive world doctor incoherent".to_string()),
            details: None,
        },
    }
}

#[cfg(not(target_os = "linux"))]
fn gather_world_doctor_snapshot(
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> WorldDoctorSnapshot {
    match try_load_health_fixture(
        "world_doctor.json",
        #[cfg(unix)]
        install_context,
    ) {
        Ok(Some(value)) => {
            let snapshot = snapshot_from_value(value, "fixture");
            return snapshot;
        }
        Err(err) => {
            return WorldDoctorSnapshot {
                status: WorldDoctorStatus::NeedsAttention,
                ok: false,
                platform: env::consts::OS.to_string(),
                world_disable_reason: None,
                world_disable_source: None,
                source: Some("fixture".to_string()),
                exit_code: None,
                stderr: None,
                error: Some(format!("failed to read world doctor fixture: {err}")),
                details: None,
            };
        }
        Ok(None) => {}
    }

    match run_json_subcommand(
        &["world", "doctor", "--json"],
        #[cfg(unix)]
        install_context,
    ) {
        Ok(output) => snapshot_from_command(output),
        Err(err) => WorldDoctorSnapshot {
            status: WorldDoctorStatus::NeedsAttention,
            ok: false,
            platform: env::consts::OS.to_string(),
            world_disable_reason: None,
            world_disable_source: None,
            source: Some("command".to_string()),
            exit_code: None,
            stderr: None,
            error: Some(format!("failed to gather world doctor output: {err}")),
            details: None,
        },
    }
}

#[cfg(target_os = "linux")]
fn gather_world_deps_section(
    cli_no_world: bool,
    cli_force_world: bool,
    install_context: &InstallBootstrapContextCarrierV1,
) -> WorldDepsDoctorSection {
    // Keep the frozen non-Linux compatibility loader linked without using its
    // lossy Value path for authenticated Linux dependency evidence.
    let _non_linux_compatibility_loader = try_load_health_fixture;
    if cli_no_world && !cli_force_world {
        return disabled_world_deps_section();
    }

    let cwd = match env::current_dir() {
        Ok(cwd) => cwd,
        Err(_) => {
            return WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some("world deps evidence unavailable".to_string()),
                source: Some("command".to_string()),
            };
        }
    };

    let fixture_path = match health_fixture_path("world_deps.json", install_context) {
        Ok(path) => path,
        Err(_) => {
            return WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some("world deps evidence unavailable".to_string()),
                source: Some("fixture".to_string()),
            };
        }
    };
    if let Some(path) = fixture_path {
        let selected_root = match fs::canonicalize(&install_context.context.selected_host_prefix) {
            Ok(path) => path,
            Err(_) => {
                return WorldDepsDoctorSection {
                    status: WorldDepsDoctorStatus::Error,
                    report: None,
                    error: Some("world deps evidence unavailable".to_string()),
                    source: Some("fixture".to_string()),
                };
            }
        };
        let expected_path = selected_root.join("health/world_deps.json");
        let canonical_path = match fs::canonicalize(&path) {
            Ok(path) if path == expected_path => path,
            _ => {
                return WorldDepsDoctorSection {
                    status: WorldDepsDoctorStatus::Error,
                    report: None,
                    error: Some("world deps evidence incoherent".to_string()),
                    source: Some("fixture".to_string()),
                };
            }
        };
        let raw = match fs::read(canonical_path) {
            Ok(raw) => raw,
            Err(_) => {
                return WorldDepsDoctorSection {
                    status: WorldDepsDoctorStatus::Error,
                    report: None,
                    error: Some("world deps evidence unavailable".to_string()),
                    source: Some("fixture".to_string()),
                };
            }
        };
        let mut deserializer = serde_json::Deserializer::from_slice(&raw);
        let report = WorldDepsDoctorSnapshotV1::deserialize(&mut deserializer)
            .and_then(|report| deserializer.end().map(|()| report));
        let Ok(mut report) = report else {
            return WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some("invalid world deps fixture: incoherent evidence".to_string()),
                source: Some("fixture".to_string()),
            };
        };
        let nested_shape_is_exact = serde_json::from_slice::<Value>(&raw)
            .ok()
            .and_then(|value| value.get("applied").and_then(Value::as_array).cloned())
            .is_some_and(|items| {
                items.iter().all(|item| {
                    item.as_object().is_some_and(|object| {
                        object.keys().all(|key| {
                            matches!(
                                key.as_str(),
                                "kind"
                                    | "name"
                                    | "enabled"
                                    | "world"
                                    | "remediation"
                                    | "runnable"
                                    | "method"
                                    | "entrypoints"
                                    | "platforms"
                                    | "description"
                            )
                        })
                    })
                })
            });
        if !nested_shape_is_exact {
            return WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some("invalid world deps fixture: incoherent evidence".to_string()),
                source: Some("fixture".to_string()),
            };
        }
        if let Err(classification) =
            status_for_world_deps_report(&mut report, &cwd, install_context, true)
        {
            return WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some(format!("world deps evidence {classification}")),
                source: Some("fixture".to_string()),
            };
        }
        return match world_deps::collect_doctor_snapshot_v1(&cwd, false, install_context) {
            Ok(mut canonical) => {
                match status_for_world_deps_report(&mut canonical, &cwd, install_context, false) {
                    Ok(status) => WorldDepsDoctorSection {
                        status,
                        report: Some(canonical),
                        error: None,
                        source: Some("fixture".to_string()),
                    },
                    Err(classification) => WorldDepsDoctorSection {
                        status: WorldDepsDoctorStatus::Error,
                        report: None,
                        error: Some(format!("world deps evidence {classification}")),
                        source: Some("fixture".to_string()),
                    },
                }
            }
            Err(_) => WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some("world deps evidence unavailable".to_string()),
                source: Some("fixture".to_string()),
            },
        };
    }

    match world_deps::collect_doctor_snapshot_v1(&cwd, false, install_context) {
        Ok(mut report) => {
            match status_for_world_deps_report(&mut report, &cwd, install_context, false) {
                Ok(status) => WorldDepsDoctorSection {
                    status,
                    report: Some(report),
                    error: None,
                    source: Some("command".to_string()),
                },
                Err(classification) => WorldDepsDoctorSection {
                    status: WorldDepsDoctorStatus::Error,
                    report: None,
                    error: Some(format!("world deps evidence {classification}")),
                    source: Some("command".to_string()),
                },
            }
        }
        Err(_) => WorldDepsDoctorSection {
            status: WorldDepsDoctorStatus::Error,
            report: None,
            error: Some("world deps evidence unavailable".to_string()),
            source: Some("command".to_string()),
        },
    }
}

#[cfg(target_os = "linux")]
fn status_for_world_deps_report(
    report: &mut WorldDepsDoctorSnapshotV1,
    expected_cwd: &Path,
    install_context: &InstallBootstrapContextCarrierV1,
    fixture_evidence: bool,
) -> std::result::Result<WorldDepsDoctorStatus, &'static str> {
    let fixture_claims_runtime_evidence =
        fixture_evidence && (!report.enabled.is_empty() || !report.applied.is_empty());
    if report.schema_version != 1
        || report.selected_host_prefix != install_context.context.selected_host_prefix
        || report.host_context_commitment != install_context.host_context_commitment
        || report.cwd != expected_cwd
        || !matches!(report.inventory_mode.as_str(), "merged" | "workspace_only")
        || !matches!(report.builtins.as_str(), "enabled" | "disabled")
        || report.enabled.iter().enumerate().any(|(index, name)| {
            name.is_empty() || report.enabled[..index].iter().any(|prior| prior == name)
        })
        || report.applied.iter().enumerate().any(|(index, item)| {
            !matches!(item.kind.as_str(), "package" | "bundle")
                || item.name.is_empty()
                || item.enabled.is_none()
                || item
                    .world
                    .as_deref()
                    .is_some_and(|world| !matches!(world, "present" | "missing" | "blocked"))
                || report.applied[..index]
                    .iter()
                    .any(|prior| prior.kind == item.kind && prior.name == item.name)
        })
    {
        return Err("incoherent");
    }
    if fixture_claims_runtime_evidence {
        return Err("incoherent");
    }
    if report.applied_error.is_some() || report.applied.is_empty() {
        report.applied_error = Some("passive runtime health evidence unavailable".to_string());
        return Ok(WorldDepsDoctorStatus::Error);
    }
    Ok(WorldDepsDoctorStatus::Ok)
}

#[cfg(not(target_os = "linux"))]
fn gather_world_deps_section(
    cli_no_world: bool,
    cli_force_world: bool,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> WorldDepsDoctorSection {
    if cli_no_world && !cli_force_world {
        return disabled_world_deps_section();
    }

    match try_load_health_fixture(
        "world_deps.json",
        #[cfg(unix)]
        install_context,
    ) {
        Ok(Some(value)) => match serde_json::from_value::<WorldDepsDoctorSnapshotV1>(value.clone())
        {
            Ok(report) => {
                return WorldDepsDoctorSection {
                    status: status_for_world_deps_report(&report),
                    report: Some(report),
                    error: None,
                    source: Some("fixture".to_string()),
                };
            }
            Err(err) => {
                return WorldDepsDoctorSection {
                    status: WorldDepsDoctorStatus::Error,
                    report: None,
                    error: Some(format!("invalid world deps fixture: {err}")),
                    source: Some("fixture".to_string()),
                };
            }
        },
        Err(err) => {
            return WorldDepsDoctorSection {
                status: WorldDepsDoctorStatus::Error,
                report: None,
                error: Some(format!("failed to read world deps fixture: {err}")),
                source: Some("fixture".to_string()),
            };
        }
        Ok(None) => {}
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match world_deps::collect_doctor_snapshot_v1(
        &cwd,
        false,
        #[cfg(unix)]
        install_context,
    ) {
        Ok(report) => WorldDepsDoctorSection {
            status: status_for_world_deps_report(&report),
            report: Some(report),
            error: None,
            source: Some("command".to_string()),
        },
        Err(err) => WorldDepsDoctorSection {
            status: WorldDepsDoctorStatus::Error,
            report: None,
            error: Some(format!("failed to collect world deps snapshot: {:#}", err)),
            source: Some("command".to_string()),
        },
    }
}

#[cfg(not(target_os = "linux"))]
fn status_for_world_deps_report(report: &WorldDepsDoctorSnapshotV1) -> WorldDepsDoctorStatus {
    if report.applied_error.is_some() {
        WorldDepsDoctorStatus::Error
    } else {
        WorldDepsDoctorStatus::Ok
    }
}

#[cfg(not(target_os = "linux"))]
fn snapshot_from_value(value: Value, source: &str) -> WorldDoctorSnapshot {
    let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(true);
    let platform = value
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or(env::consts::OS)
        .to_string();
    WorldDoctorSnapshot {
        status: if ok {
            WorldDoctorStatus::Healthy
        } else {
            WorldDoctorStatus::NeedsAttention
        },
        ok,
        platform,
        world_disable_reason: None,
        world_disable_source: None,
        source: Some(source.to_string()),
        exit_code: None,
        stderr: None,
        error: None,
        details: Some(value),
    }
}

#[cfg(all(test, target_os = "linux"))]
fn snapshot_from_value(
    value: Value,
    source: &str,
    expected_prefix: &str,
    expected_commitment: &str,
) -> WorldDoctorSnapshot {
    let coherent =
        validate_passive_world_doctor_child_v1(&value, expected_prefix, expected_commitment);
    WorldDoctorSnapshot {
        status: WorldDoctorStatus::NeedsAttention,
        ok: false,
        platform: env::consts::OS.to_string(),
        world_disable_reason: None,
        world_disable_source: None,
        source: Some(source.to_string()),
        exit_code: None,
        stderr: None,
        error: Some(
            if coherent {
                "passive world doctor unavailable"
            } else {
                "passive world doctor incoherent"
            }
            .to_string(),
        ),
        details: None,
    }
}

#[cfg(not(target_os = "linux"))]
fn snapshot_from_command(output: JsonCommandOutput) -> WorldDoctorSnapshot {
    let mut ok = output
        .value
        .get("ok")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| output.exit_code.unwrap_or(0) == 0);
    if let Some(code) = output.exit_code {
        if code != 0 {
            ok = false;
        }
    }
    let platform = output
        .value
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or(env::consts::OS)
        .to_string();
    let stderr = if output.stderr.is_empty() {
        None
    } else {
        Some(output.stderr)
    };
    WorldDoctorSnapshot {
        status: if ok {
            WorldDoctorStatus::Healthy
        } else {
            WorldDoctorStatus::NeedsAttention
        },
        ok,
        platform,
        world_disable_reason: None,
        world_disable_source: None,
        source: Some("command".to_string()),
        exit_code: output.exit_code,
        stderr,
        error: None,
        details: Some(output.value),
    }
}

#[cfg(target_os = "linux")]
fn snapshot_from_command(
    output: JsonCommandOutput,
    expected_prefix: &str,
    expected_commitment: &str,
) -> WorldDoctorSnapshot {
    let coherent = output.exit_code == Some(4)
        && output.stderr.is_empty()
        && validate_passive_world_doctor_child_v1(
            &output.value,
            expected_prefix,
            expected_commitment,
        );
    WorldDoctorSnapshot {
        status: WorldDoctorStatus::NeedsAttention,
        ok: false,
        platform: env::consts::OS.to_string(),
        world_disable_reason: None,
        world_disable_source: None,
        source: Some("command".to_string()),
        exit_code: Some(4),
        stderr: None,
        error: Some(
            if coherent {
                "passive world doctor unavailable"
            } else {
                "passive world doctor incoherent"
            }
            .to_string(),
        ),
        details: None,
    }
}

fn try_load_health_fixture(
    name: &str,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<Option<Value>> {
    let Some(path) = health_fixture_path(
        name,
        #[cfg(unix)]
        install_context,
    )?
    else {
        return Ok(None);
    };
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("failed to read health fixture {}", path.display()))?;
    let value = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse health fixture {}", path.display()))?;
    Ok(Some(value))
}

fn health_fixture_path(
    name: &str,
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<Option<PathBuf>> {
    #[cfg(unix)]
    let base = {
        bind_unix_install_bootstrap_context(install_context)?;
        PathBuf::from(&install_context.context.selected_host_prefix)
    };
    #[cfg(not(unix))]
    let Some(base) = substrate_paths::substrate_home().ok() else {
        return Ok(None);
    };
    let path = base.join("health").join(name);
    if path.exists() {
        Ok(Some(path))
    } else {
        Ok(None)
    }
}

struct JsonCommandOutput {
    value: Value,
    exit_code: Option<i32>,
    stderr: String,
}

fn run_json_subcommand(
    args: &[&str],
    #[cfg(unix)] install_context: &InstallBootstrapContextCarrierV1,
) -> Result<JsonCommandOutput> {
    let exe = env::current_exe().with_context(|| "failed to locate substrate binary")?;
    let mut command = Command::new(&exe);
    #[cfg(unix)]
    {
        bind_unix_install_bootstrap_context(install_context)?;
        let encoded = install_context
            .encode()
            .context("failed to encode authenticated install context")?;
        command.arg("--install-bootstrap-context-v1").arg(&encoded);
        for (key, value) in expected_install_bootstrap_projections(install_context, &encoded)? {
            command.env(key, value);
        }
    }
    let output = command
        .args(args)
        .output()
        .with_context(|| format!("failed to execute `{}`", args.join(" ")))?;
    if output.stdout.is_empty() {
        return Err(anyhow!("`{}` produced no JSON output", args.join(" ")));
    }
    #[cfg(target_os = "linux")]
    let mut value: Value = serde_json::to_value(decode_passive_world_doctor_child_v1(
        &output.stdout,
        &install_context.context.selected_host_prefix,
        &install_context.host_context_commitment,
    )?)
    .map_err(|_| anyhow!("passive world doctor incoherent"))?;
    #[cfg(all(unix, not(target_os = "linux")))]
    let mut value: Value = serde_json::from_slice(&output.stdout)
        .with_context(|| format!("failed to parse JSON output from `{}`", args.join(" ")))?;
    #[cfg(not(unix))]
    let value: Value = serde_json::from_slice(&output.stdout).with_context(|| {
        format!(
            "failed to parse JSON output from `{}`: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stdout)
        )
    })?;
    #[cfg(unix)]
    if let Some(access) = value
        .pointer_mut("/host/world_socket/access")
        .and_then(Value::as_object_mut)
    {
        access.remove("current_user");
        access.remove("current_uid");
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Ok(JsonCommandOutput {
        value,
        exit_code: output.status.code(),
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::execution::config_model::WorldDepsBuiltinsMode;
    #[cfg(unix)]
    use crate::execution::install_bootstrap::current_unix_principal_and_home;
    #[cfg(unix)]
    use serial_test::serial;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    use tempfile::Builder;
    #[cfg(unix)]
    use transport_api_types::InstallBootstrapContextV1;

    #[cfg(unix)]
    struct ProcessStateGuard {
        _process_cwd: crate::execution::ProcessCwdTestGuard,
    }

    #[cfg(unix)]
    impl ProcessStateGuard {
        fn set(cwd: &Path, values: &[(&'static str, &Path)]) -> Self {
            let process_cwd = crate::execution::ProcessCwdTestGuard::change_to(cwd);
            for (key, value) in values {
                std::env::set_var(key, value);
            }
            Self {
                _process_cwd: process_cwd,
            }
        }
    }

    #[cfg(unix)]
    fn prepare_route_d_prefix(
        root: &Path,
        name: &str,
        builtins: WorldDepsBuiltinsMode,
        packages: &[&str],
    ) -> PathBuf {
        let prefix = root.join(name);
        fs::create_dir(&prefix).expect("create Route D report prefix");
        fs::set_permissions(&prefix, fs::Permissions::from_mode(0o700))
            .expect("secure Route D report prefix");
        let builtins = match builtins {
            WorldDepsBuiltinsMode::Enabled => "enabled",
            WorldDepsBuiltinsMode::Disabled => "disabled",
        };
        fs::write(
            prefix.join("config.yaml"),
            format!(
                "world:\n  enabled: true\n  deps:\n    builtins: {builtins}\n    inventory_mode: merged\n    enabled: []\n"
            ),
        )
        .expect("write Route D report config");
        fs::set_permissions(
            prefix.join("config.yaml"),
            fs::Permissions::from_mode(0o600),
        )
        .expect("secure Route D report config");
        let package_dir = prefix.join("deps/packages");
        fs::create_dir_all(&package_dir).expect("create Route D report inventory");
        for package in packages {
            fs::write(
                package_dir.join(format!("{package}.yaml")),
                format!(
                    "version: 1\nname: {package}\nrunnable: false\ninstall:\n  method: manual\n  manual_instructions: test only\n"
                ),
            )
            .expect("write Route D report package");
        }
        prefix
    }

    #[cfg(unix)]
    fn route_d_carrier(prefix: &Path) -> InstallBootstrapContextCarrierV1 {
        let (principal, _) = current_unix_principal_and_home().expect("current Unix principal");
        let transport_api_types::PlatformPrincipalV1::Unix { account, uid } = principal else {
            panic!("expected Unix principal");
        };
        let context = InstallBootstrapContextV1::new_unix(
            prefix.to_str().expect("UTF-8 Route D prefix"),
            &account,
            uid,
        )
        .expect("valid Route D report context");
        InstallBootstrapContextCarrierV1::from_context(context)
            .expect("committed Route D report context")
    }

    #[test]
    fn normalize_path_trims_trailing_separators() {
        assert_eq!(normalize_path("/tmp/"), "/tmp");
        assert_eq!(normalize_path(r"C:\\bin\\"), r"C:\\bin");
    }

    #[cfg(unix)]
    #[test]
    #[serial]
    fn world_deps_section_forwards_authenticated_a_under_conflicting_ambient_b() {
        let _authority_env = crate::execution::AuthorityEnvTestGuard::preserve();
        let (_, account_home) = current_unix_principal_and_home().expect("current Unix home");
        let temp = Builder::new()
            .prefix("substrate-route-d-report-")
            .tempdir_in(account_home)
            .expect("secure Route D report fixture");
        let selected_a = prepare_route_d_prefix(
            temp.path(),
            "selected-a",
            WorldDepsBuiltinsMode::Enabled,
            &["selected-only"],
        );
        let ambient_b = prepare_route_d_prefix(
            temp.path(),
            "ambient-b",
            WorldDepsBuiltinsMode::Disabled,
            &["ambient-one", "ambient-two"],
        );
        let ambient_health = ambient_b.join("health");
        fs::create_dir(&ambient_health).expect("create conflicting ambient health fixtures");
        fs::write(
            ambient_health.join("world_deps.json"),
            serde_json::json!({
                "schema_version": 1,
                "cwd": ambient_b,
                "inventory_packages": 99,
                "inventory_bundles": 0,
                "inventory_mode": "merged",
                "builtins": "disabled",
                "enabled": [],
                "applied": []
            })
            .to_string(),
        )
        .expect("write conflicting ambient world deps fixture");
        let carrier = route_d_carrier(&selected_a);
        let _state = ProcessStateGuard::set(
            temp.path(),
            &[
                ("SUBSTRATE_HOME", &ambient_b),
                ("SUBSTRATE_ROOT", &ambient_b),
            ],
        );

        let section = gather_world_deps_section(false, true, &carrier);
        let snapshot = section.report.expect("typed Route D report snapshot");

        assert_eq!(section.source.as_deref(), Some("command"));
        // The four shipped packages remain visible alongside the selected custom package.
        assert_eq!(snapshot.inventory_packages, 5);
        assert_eq!(snapshot.inventory_bundles, 1);
        assert_eq!(snapshot.builtins, "enabled");
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[serial]
    fn world_deps_fixture_cannot_establish_runtime_health_or_cross_a() {
        let _authority_env = crate::execution::AuthorityEnvTestGuard::preserve();
        let (_, account_home) = current_unix_principal_and_home().expect("current Unix home");
        let temp = Builder::new()
            .prefix("substrate-f5-world-deps-")
            .tempdir_in(account_home)
            .expect("secure F5 dependency fixture");
        let selected_a = prepare_route_d_prefix(
            temp.path(),
            "selected-a",
            WorldDepsBuiltinsMode::Enabled,
            &[],
        );
        let health = selected_a.join("health");
        fs::create_dir(&health).expect("create selected health fixture directory");
        let carrier = route_d_carrier(&selected_a);
        let _state = ProcessStateGuard::set(temp.path(), &[]);

        let valid = serde_json::json!({
            "schema_version": 1,
            "selected_host_prefix": carrier.context.selected_host_prefix,
            "host_context_commitment": carrier.host_context_commitment,
            "cwd": temp.path(),
            "inventory_packages": 777,
            "inventory_bundles": 0,
            "inventory_mode": "merged",
            "builtins": "disabled",
            "enabled": [],
            "applied": []
        });
        fs::write(health.join("world_deps.json"), valid.to_string())
            .expect("write complete exact-A dependency evidence");

        let section = gather_world_deps_section(false, true, &carrier);
        assert_eq!(section.status, WorldDepsDoctorStatus::Error);
        assert_eq!(section.source.as_deref(), Some("fixture"));
        assert!(section.error.is_none());
        let report = section
            .report
            .expect("bounded exact-A compatibility report");
        assert_eq!(
            report.selected_host_prefix,
            carrier.context.selected_host_prefix
        );
        assert_eq!(
            report.host_context_commitment,
            carrier.host_context_commitment
        );
        assert_eq!(
            report.inventory_packages, 4,
            "fixture inventory claims must not become production truth"
        );
        assert_eq!(report.builtins, "enabled");
        assert_eq!(
            report.applied_error.as_deref(),
            Some("passive runtime health evidence unavailable")
        );

        let mut invalid = Vec::new();
        let mut missing_identity = valid.clone();
        missing_identity
            .as_object_mut()
            .expect("dependency object")
            .remove("host_context_commitment");
        invalid.push(missing_identity.to_string());

        let mut mixed_identity = valid.clone();
        mixed_identity["selected_host_prefix"] = serde_json::json!("/ambient-b");
        invalid.push(mixed_identity.to_string());

        let mut mismatched_commitment = valid.clone();
        mismatched_commitment["host_context_commitment"] = serde_json::json!("tampered-commitment");
        invalid.push(mismatched_commitment.to_string());

        let mut stale_scope = valid.clone();
        stale_scope["cwd"] = serde_json::json!(selected_a);
        invalid.push(stale_scope.to_string());

        let mut unknown_secret = valid.clone();
        unknown_secret["provider_token"] = serde_json::json!("f5-provider-token-must-not-leak");
        invalid.push(unknown_secret.to_string());

        let mut partial = valid.clone();
        partial["enabled"] = serde_json::json!(["partial-marker"]);
        partial["applied"] = serde_json::json!([{
            "kind": "package",
            "name": "partial-marker",
            "enabled": true
        }]);
        invalid.push(partial.to_string());

        let mut nested_unknown = valid.clone();
        nested_unknown["enabled"] = serde_json::json!(["nested-marker"]);
        nested_unknown["applied"] = serde_json::json!([{
            "kind": "package",
            "name": "nested-marker",
            "enabled": true,
            "world": "present",
            "provider_token": "nested-provider-token-must-not-leak"
        }]);
        invalid.push(nested_unknown.to_string());

        let mut known_secret = valid.clone();
        known_secret["enabled"] = serde_json::json!(["known-secret-marker"]);
        known_secret["applied"] = serde_json::json!([{
            "kind": "package",
            "name": "known-secret-marker",
            "enabled": true,
            "world": "present",
            "description": "prompt-request-carrier-preimage-must-not-leak",
            "entrypoints": ["private-host-path-must-not-leak"],
            "platforms": ["fixture-only-secret-must-not-leak"]
        }]);
        invalid.push(known_secret.to_string());

        invalid.push(valid.to_string().replacen(
            "\"schema_version\":1",
            "\"schema_version\":1,\"schema_version\":1",
            1,
        ));

        for raw in invalid {
            fs::write(health.join("world_deps.json"), raw)
                .expect("write rejected dependency evidence");
            let rejected = gather_world_deps_section(false, true, &carrier);
            assert_eq!(rejected.status, WorldDepsDoctorStatus::Error);
            assert!(rejected.report.is_none());
            assert_eq!(rejected.source.as_deref(), Some("fixture"));
            let rendered = serde_json::to_string(&rejected).expect("serialize bounded rejection");
            for marker in [
                "ambient-b",
                "tampered-commitment",
                "f5-provider-token-must-not-leak",
                "partial-marker",
                "nested-marker",
                "nested-provider-token-must-not-leak",
                "known-secret-marker",
                "prompt-request-carrier-preimage-must-not-leak",
                "private-host-path-must-not-leak",
                "fixture-only-secret-must-not-leak",
            ] {
                assert!(!rendered.contains(marker), "rejection leaked {marker}");
            }
        }

        let ambient_b = temp.path().join("ambient-b-world-deps.json");
        let mut forged = valid;
        forged["provider_token"] = serde_json::json!("symlinked-b-secret-must-not-leak");
        fs::write(&ambient_b, forged.to_string()).expect("write forged B dependency evidence");
        fs::remove_file(health.join("world_deps.json")).expect("remove selected fixture");
        std::os::unix::fs::symlink(&ambient_b, health.join("world_deps.json"))
            .expect("link selected fixture to B");
        let rejected = gather_world_deps_section(false, true, &carrier);
        assert_eq!(rejected.status, WorldDepsDoctorStatus::Error);
        assert!(rejected.report.is_none());
        let rendered = serde_json::to_string(&rejected).expect("serialize symlink rejection");
        assert!(!rendered.contains("symlinked-b-secret-must-not-leak"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[serial]
    fn world_deps_section_drops_unavailable_application_payloads() {
        let _authority_env = crate::execution::AuthorityEnvTestGuard::preserve();
        let (_, account_home) = current_unix_principal_and_home().expect("current Unix home");
        let temp = Builder::new()
            .prefix("substrate-f5-world-deps-unavailable-")
            .tempdir_in(account_home)
            .expect("secure F5 unavailable fixture");
        let selected_a = prepare_route_d_prefix(
            temp.path(),
            "selected-a",
            WorldDepsBuiltinsMode::Disabled,
            &[],
        );
        let health = selected_a.join("health");
        fs::create_dir(&health).expect("create selected health fixture directory");
        let carrier = route_d_carrier(&selected_a);
        let _state = ProcessStateGuard::set(temp.path(), &[]);
        fs::write(
            health.join("world_deps.json"),
            serde_json::json!({
                "schema_version": 1,
                "selected_host_prefix": carrier.context.selected_host_prefix,
                "host_context_commitment": carrier.host_context_commitment,
                "cwd": temp.path(),
                "inventory_packages": 0,
                "inventory_bundles": 0,
                "inventory_mode": "merged",
                "builtins": "disabled",
                "enabled": [],
                "applied": [],
                "applied_error": "credential-marker-and-private-path-must-not-leak"
            })
            .to_string(),
        )
        .expect("write unavailable dependency fixture");

        let section = gather_world_deps_section(false, true, &carrier);
        assert_eq!(section.status, WorldDepsDoctorStatus::Error);
        assert!(section.error.is_none());
        assert_eq!(
            section
                .report
                .as_ref()
                .and_then(|report| report.applied_error.as_deref()),
            Some("passive runtime health evidence unavailable")
        );
        let rendered = serde_json::to_string(&section).expect("serialize bounded unavailable");
        assert!(!rendered.contains("credential-marker"));
        assert!(!rendered.contains("private-path"));
    }

    #[cfg(target_os = "linux")]
    fn passive_world_doctor_value(prefix: &str, commitment: &str) -> Value {
        serde_json::json!({
            "schema_version": 1,
            "platform": env::consts::OS,
            "ok": false,
            "host": {
                "platform": env::consts::OS,
                "ok": false,
                "selected_host_prefix": prefix,
                "host_context_commitment": commitment
            },
            "world": {
                "status": "unavailable",
                "ok": false,
                "selected_host_prefix": prefix,
                "host_context_commitment": commitment
            }
        })
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn passive_world_doctor_decoder_accepts_only_the_exact_private_wire_shape() {
        let prefix = "/selected-a";
        let commitment = "commitment-a";
        let valid = passive_world_doctor_value(prefix, commitment).to_string();
        let decoded = decode_passive_world_doctor_child_v1(valid.as_bytes(), prefix, commitment)
            .expect("exact passive child should decode");
        let value = serde_json::to_value(decoded).expect("decoded passive child to value");
        assert!(validate_passive_world_doctor_child_v1(
            &value, prefix, commitment
        ));

        let invalid_raw = [
            "not-json".to_string(),
            format!("{valid} trailing"),
            format!("{valid}{valid}"),
            format!(
                r#"{{"schema_version":1,"schema_version":1,"platform":"{}","ok":false,"host":{{"platform":"{}","ok":false,"selected_host_prefix":"{prefix}","host_context_commitment":"{commitment}"}},"world":{{"status":"unavailable","ok":false,"selected_host_prefix":"{prefix}","host_context_commitment":"{commitment}"}}}}"#,
                env::consts::OS,
                env::consts::OS
            ),
            format!(
                r#"{{"schema_version":1,"platform":"{}","ok":false,"host":{{"platform":"{}","ok":false,"selected_host_prefix":"/ambient-b","selected_host_prefix":"{prefix}","host_context_commitment":"{commitment}"}},"world":{{"status":"unavailable","ok":false,"selected_host_prefix":"{prefix}","host_context_commitment":"{commitment}"}}}}"#,
                env::consts::OS,
                env::consts::OS
            ),
            valid.replacen("\"ok\":false", "\"ok\":false,\"unknown_field\":1", 1),
            valid.replacen("\"schema_version\":1,", "", 1),
            valid.replacen("\"schema_version\":1", "\"schema_version\":\"1\"", 1),
            valid.replacen("\"status\":\"unavailable\"", "\"status\":\"healthy\"", 1),
            valid.replacen(
                &format!("\"selected_host_prefix\":\"{prefix}\""),
                "\"selected_host_prefix\":\"/ambient-b\"",
                1,
            ),
            valid.replacen(
                &format!("\"host_context_commitment\":\"{commitment}\""),
                "\"host_context_commitment\":\"tampered-commitment\"",
                1,
            ),
            valid.replacen(
                "\"selected_host_prefix\"",
                "\"Credential-Bytes\":\"credential-marker\",\"selected_host_prefix\"",
                1,
            ),
        ];
        for raw in invalid_raw {
            let err = decode_passive_world_doctor_child_v1(raw.as_bytes(), prefix, commitment)
                .expect_err(
                    "malformed, duplicate, unknown, trailing, mixed, or tampered bytes must reject",
                );
            let rendered = err.to_string();
            assert_eq!(rendered, "passive world doctor incoherent");
            assert!(!rendered.contains("credential-marker"));
            assert!(!rendered.contains("ambient-b"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn passive_world_doctor_validator_rejects_semantic_and_secret_bearing_evidence() {
        let prefix = "/selected-a";
        let commitment = "commitment-a";
        let valid = passive_world_doctor_value(prefix, commitment);
        let mut invalid = Vec::new();

        for pointer in [
            "/schema_version",
            "/platform",
            "/ok",
            "/host/platform",
            "/host/ok",
            "/host/selected_host_prefix",
            "/host/host_context_commitment",
            "/world/status",
            "/world/ok",
            "/world/selected_host_prefix",
            "/world/host_context_commitment",
        ] {
            let mut missing = valid.clone();
            let (parent, key) = pointer.rsplit_once('/').expect("object pointer");
            let object = if parent.is_empty() {
                missing.as_object_mut()
            } else {
                missing.pointer_mut(parent).and_then(Value::as_object_mut)
            }
            .expect("object parent");
            object.remove(key);
            invalid.push(missing);
        }

        let mut wrong_type = valid.clone();
        wrong_type["ok"] = serde_json::json!("false");
        invalid.push(wrong_type);
        let mut invalid_status = valid.clone();
        invalid_status["world"]["status"] = serde_json::json!("healthy");
        invalid.push(invalid_status);
        let mut mixed = valid.clone();
        mixed["world"]["selected_host_prefix"] = serde_json::json!("/ambient-b");
        invalid.push(mixed);
        let mut tampered = valid.clone();
        tampered["host"]["host_context_commitment"] = serde_json::json!("tampered");
        invalid.push(tampered);

        for key in [
            "Credential_Bytes",
            "provider-token",
            "API.KEY",
            "private_key",
            "Authorization",
            "pass-word",
            "SECRET",
            "prompt_material",
            "request/body/bytes/input",
            "bootstrap-shim-carrier",
            "auth_bundle",
            "parent_full_environment",
            "commitment-preimage",
        ] {
            let mut secret_bearing = valid.clone();
            secret_bearing["world"][key] = serde_json::json!("unique-secret-marker");
            invalid.push(secret_bearing);
        }

        for value in invalid {
            assert!(
                !validate_passive_world_doctor_child_v1(&value, prefix, commitment),
                "invalid passive evidence was accepted: {value}"
            );
            let snapshot = snapshot_from_value(value, "fixture", prefix, commitment);
            assert_eq!(snapshot.status, WorldDoctorStatus::NeedsAttention);
            assert!(!snapshot.ok);
            assert_eq!(
                snapshot.error.as_deref(),
                Some("passive world doctor incoherent")
            );
            assert!(snapshot.stderr.is_none());
            assert!(snapshot.details.is_none());
            let rendered = serde_json::to_string(&snapshot).expect("serialize bounded snapshot");
            assert!(!rendered.contains("unique-secret-marker"));
            assert!(!rendered.contains("ambient-b"));
            assert!(!rendered.contains("tampered"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn passive_world_doctor_command_maps_valid_and_invalid_children_to_bounded_snapshots() {
        let prefix = "/selected-a";
        let commitment = "commitment-a";
        let valid = snapshot_from_command(
            JsonCommandOutput {
                value: passive_world_doctor_value(prefix, commitment),
                exit_code: Some(4),
                stderr: String::new(),
            },
            prefix,
            commitment,
        );
        assert_eq!(valid.status, WorldDoctorStatus::NeedsAttention);
        assert!(!valid.ok);
        assert_eq!(valid.platform, env::consts::OS);
        assert_eq!(valid.source.as_deref(), Some("command"));
        assert_eq!(valid.exit_code, Some(4));
        assert!(valid.stderr.is_none());
        assert!(valid.details.is_none());
        assert_eq!(
            valid.error.as_deref(),
            Some("passive world doctor unavailable")
        );

        for output in [
            JsonCommandOutput {
                value: passive_world_doctor_value(prefix, commitment),
                exit_code: Some(0),
                stderr: String::new(),
            },
            JsonCommandOutput {
                value: passive_world_doctor_value(prefix, commitment),
                exit_code: Some(4),
                stderr: "request-marker".to_string(),
            },
        ] {
            let invalid = snapshot_from_command(output, prefix, commitment);
            assert_eq!(invalid.status, WorldDoctorStatus::NeedsAttention);
            assert!(!invalid.ok);
            assert_eq!(invalid.platform, env::consts::OS);
            assert_eq!(invalid.source.as_deref(), Some("command"));
            assert_eq!(invalid.exit_code, Some(4));
            assert!(invalid.stderr.is_none());
            assert!(invalid.details.is_none());
            assert_eq!(
                invalid.error.as_deref(),
                Some("passive world doctor incoherent")
            );
            assert!(!serde_json::to_string(&invalid)
                .expect("serialize bounded snapshot")
                .contains("request-marker"));
        }
    }
}
