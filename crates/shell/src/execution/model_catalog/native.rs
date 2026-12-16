//! Explicit diagnostics for the provisioned Linux Codex CLI. No launch decisions.

use super::{v2_identity, Cache};
use crate::execution::cli::AgentCatalogInspectArgs;
use anyhow::{ensure, Context, Result};
use config_projection::{TrustedCodexReleaseV1, CODEX_MAIN_PATH_V1, CODEX_RELEASE_TARGET_V1};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, Permissions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SUBSCRIPTION: &str = "openai-codex";
const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

// Native instructions can exceed the public catalog's per-string bound. Decode only
// the fields needed for the diagnostic, never model messages or instructions.
#[derive(Deserialize)]
struct Bundle {
    models: Vec<NativeModel>,
}

#[derive(Deserialize, Serialize)]
struct NativeModel {
    #[serde(skip_serializing)]
    slug: String,
    visibility: String,
    context_window: Option<u64>,
    max_context_window: Option<u64>,
    effective_context_window_percent: Option<u8>,
    tool_mode: Option<String>,
    use_responses_lite: Option<bool>,
}

type Models = BTreeMap<String, NativeModel>;

fn parse_bundle(bytes: &[u8]) -> Result<Models> {
    ensure!(bytes.len() <= OUTPUT_LIMIT, "oversize Codex catalog");
    let bundle: Bundle = serde_json::from_slice(bytes)?;
    ensure!(!bundle.models.is_empty(), "empty Codex catalog");
    let mut models = Models::new();
    for model in bundle.models {
        v2_identity(&model.slug)?;
        ensure!(
            matches!(model.visibility.as_str(), "hide" | "list"),
            "unknown visibility"
        );
        if let Some(mode) = &model.tool_mode {
            v2_identity(mode)?;
        }
        ensure!(
            model
                .effective_context_window_percent
                .is_none_or(|n| n <= 100),
            "invalid percentage"
        );
        ensure!(
            models.insert(model.slug.clone(), model).is_none(),
            "duplicate Codex model"
        );
    }
    Ok(models)
}

// Never resolve a configured command, PATH entry or workspace executable. Check
// the compiled release digest and execute that same open file via procfs.
fn verify_runtime(file: &File, release: &TrustedCodexReleaseV1) -> Result<()> {
    let meta = file.metadata()?;
    let expected = &release.main().extracted;
    ensure!(
        meta.is_file()
            && meta.uid() == 0
            && meta.mode() & 0o6022 == 0
            && meta.len() == expected.byte_length,
        "unexpected Codex executable"
    );
    let mut sha = Sha256::new();
    io::copy(&mut file.take(expected.byte_length + 1), &mut sha)?;
    ensure!(
        format!("{:x}", sha.finalize()) == expected.sha256,
        "Codex digest mismatch"
    );
    Ok(())
}

fn read_bounded(command: &mut Command, timeout: Duration, limit: usize) -> Result<Vec<u8>> {
    use nix::fcntl::{fcntl, FcntlArg, OFlag};
    use nix::sys::signal::{killpg, Signal};
    use nix::unistd::Pid;

    let deadline = Instant::now() + timeout;
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    let result = (|| -> Result<_> {
        let mut stdout = child.stdout.take().context("missing stdout")?;
        fcntl(stdout.as_raw_fd(), FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
        let mut buf = [0; 16384];
        loop {
            ensure!(Instant::now() < deadline, "Codex catalog timeout");
            match stdout.read(&mut buf) {
                Ok(0) => {
                    if let Some(status) = child.try_wait()? {
                        return Ok(status);
                    }
                }
                Ok(n) => {
                    ensure!(bytes.len() + n <= limit, "Codex catalog output limit");
                    bytes.extend_from_slice(&buf[..n]);
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })();
    if result.is_err() {
        let _ = killpg(Pid::from_raw(child.id() as i32), Signal::SIGKILL);
        let _ = child.kill();
        let _ = child.wait();
    }
    ensure!(result?.success(), "Codex catalog command failed");
    Ok(bytes)
}

fn probe_native(file: &File) -> Result<Models> {
    let home = tempfile::Builder::new()
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in("/tmp")?;
    let mut command = Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()));
    command
        .arg0("codex")
        .args(["debug", "models", "--bundled"])
        .current_dir(home.path())
        .env_clear()
        .env("HOME", home.path())
        .env("CODEX_HOME", home.path())
        .env("TMPDIR", home.path())
        .env("PATH", "/usr/bin:/bin");
    let bytes = read_bounded(&mut command, Duration::from_secs(5), OUTPUT_LIMIT)?;
    parse_bundle(&bytes)
}

fn compare_models<'a>(
    requested: Option<&'a str>,
    public: Option<&BTreeSet<&'a str>>,
    native: Option<&'a Models>,
) -> Vec<Value> {
    let ids: BTreeSet<_> = match requested {
        Some(id) => BTreeSet::from([id]),
        None => public
            .into_iter()
            .flatten()
            .copied()
            .chain(
                native
                    .into_iter()
                    .flat_map(|models| models.keys().map(String::as_str)),
            )
            .collect(),
    };
    ids.into_iter()
        .map(|id| {
            let entry = native.and_then(|models| models.get(id));
            let bundled = native.map(|_| entry.is_some());
            json!({
                "model_id": id,
                "public_listed": public.map(|ids| ids.contains(id)),
                "bundled": bundled,
                "native": entry,
                "diagnostic": match bundled {
                    None => "unknown",
                    Some(true) => "exact_metadata_present",
                    Some(false) => "exact_metadata_missing",
                },
            })
        })
        .collect()
}

pub(super) fn inspect(cache: Option<&Cache>, args: &AgentCatalogInspectArgs) -> Result<Value> {
    v2_identity(&args.provider)?;
    if let Some(id) = &args.model {
        v2_identity(id)?;
    }
    let (mut report, catalog) = match cache {
        Some(cache) => cache.read_status(chrono::Utc::now())?,
        None => (super::empty_status(), None),
    };
    let provider = catalog
        .as_ref()
        .and_then(|c| c.providers.get(&args.provider));
    let ids = catalog.as_ref().map(|_| {
        provider
            .into_iter()
            .flat_map(|p| p.models.keys().map(String::as_str))
            .collect()
    });
    report["provider_id"] = json!(args.provider);
    report["provider_listed"] = json!(catalog.as_ref().map(|_| provider.is_some()));
    report["account_access"] = json!("unknown");
    report["runtime_compatibility"] = json!("unknown");

    let mut models = None;
    let mut runtime = json!({"status":"not_applicable", "verified_version":null});
    if args.provider == SUBSCRIPTION {
        let release = TrustedCodexReleaseV1::selected(CODEX_RELEASE_TARGET_V1)
            .map_err(|_| anyhow::anyhow!("Codex release record unavailable"))?;
        runtime["expected_version"] = json!(release.record().version);
        runtime["path"] = json!(CODEX_MAIN_PATH_V1);
        runtime["source"] = json!("bundled");
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(CODEX_MAIN_PATH_V1);
        let status = match file {
            Err(_) => "unavailable",
            Ok(file) if verify_runtime(&file, &release).is_err() => "unverified",
            Ok(file) => {
                runtime["verified_version"] = json!(release.record().version);
                match probe_native(&file) {
                    Ok(bundle) => {
                        runtime["model_count"] = json!(bundle.len());
                        models = Some(bundle);
                        "inspected"
                    }
                    Err(_) => "probe_failed",
                }
            }
        };
        runtime["status"] = json!(status);
    }
    report["runtime"] = runtime;
    report["models"] = Value::Array(compare_models(
        args.model.as_deref(),
        ids.as_ref(),
        models.as_ref(),
    ));
    Ok(report)
}

pub(super) fn render(report: &Value) {
    let runtime = &report["runtime"];
    let provider = report["provider_id"].as_str().unwrap_or_default();
    if provider != SUBSCRIPTION {
        println!("Provider {provider:?} has no Codex subscription comparison.");
    } else {
        println!(
            "Codex bundle: {} (verified version {}, expected {})",
            runtime["status"], runtime["verified_version"], runtime["expected_version"]
        );
        if runtime["status"] != "inspected" {
            println!(
                "Native metadata unknown. Check the provisioned Codex release at {}.",
                runtime["path"]
            );
        }
    }
    for row in report["models"].as_array().into_iter().flatten() {
        let id = row["model_id"].as_str().unwrap_or_default();
        let status = match row["bundled"].as_bool() {
            Some(true) => match row["native"]["visibility"].as_str() {
                Some("hide") => "bundled (hidden)",
                _ => "bundled (list)",
            },
            Some(false) => "no exact bundled metadata, Codex may use fallback defaults",
            None => "native metadata unknown",
        };
        println!(
            "{provider:?}  {id:?}  public={}  {status}",
            row["public_listed"]
        );
    }
    println!("Account access and runtime compatibility remain unverified.");
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = br#"{"models":[
        {"slug":"shared","visibility":"list","context_window":500000,"use_responses_lite":true,
         "tool_mode":"code_mode_only","base_instructions":"never expose this"},
        {"slug":"private/id","visibility":"hide"}
    ]}"#;

    #[test]
    fn test_native_exact_comparison() {
        let models = parse_bundle(SAMPLE).unwrap();
        let cached = ["shared", "shared-v2"].into_iter().collect();
        let rows = compare_models(None, Some(&cached), Some(&models));
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["model_id"], "private/id");
        assert_eq!(rows[0]["public_listed"], false);
        assert_eq!(rows[0]["native"]["visibility"], "hide");
        assert_eq!(rows[1]["native"]["tool_mode"], "code_mode_only");
        assert_eq!(rows[1]["native"]["use_responses_lite"], true);
        assert_eq!(rows[1]["diagnostic"], "exact_metadata_present");
        assert!(!serde_json::to_string(&rows)
            .unwrap()
            .contains("never expose"));
        assert_eq!(rows[2]["public_listed"], true);
        assert_eq!(rows[2]["diagnostic"], "exact_metadata_missing");
        assert_eq!(
            compare_models(Some("shared "), None, Some(&models))[0]["bundled"],
            false
        );
    }

    #[test]
    fn test_native_unavailable() {
        let rows = compare_models(Some("manual/model"), None, None);
        assert_eq!(rows[0].get("public_listed"), Some(&Value::Null));
        assert_eq!(rows[0].get("bundled"), Some(&Value::Null));
        assert_eq!(rows[0]["diagnostic"], "unknown");
        let models = parse_bundle(SAMPLE).unwrap();
        let rows = compare_models(Some("shared"), None, Some(&models));
        assert_eq!(rows[0]["bundled"], true);
        assert_eq!(rows[0]["public_listed"], Value::Null);
    }

    #[test]
    fn test_native_malformed() {
        for raw in [
            r#"{"models":[]}"#,
            r#"{"models":[{"slug":"a"}]}"#,
            r#"{"models":[{"slug":"a","visibility":"list"},{"slug":"a","visibility":"hide"}]}"#,
            r#"{"models":[{"slug":"a","slug":"b","visibility":"list"}]}"#,
            r#"{"models":[{"slug":"a\n","visibility":"list"}]}"#,
            r#"{"models":[{"slug":"a","visibility":"unknown"}]}"#,
            r#"{"models":[{"slug":"a","visibility":"list","context_window":-1}]}"#,
        ] {
            assert!(parse_bundle(raw.as_bytes()).is_err(), "{raw}");
        }
    }

    #[test]
    fn test_native_probe_bounds() {
        for args in [["-c", "sleep 10"], ["-c", "yes X"], ["-c", "exit 1"]] {
            let mut command = Command::new("/bin/sh");
            command.args(args);
            let start = Instant::now();
            assert!(read_bounded(&mut command, Duration::from_millis(250), 512).is_err());
            assert!(start.elapsed() < Duration::from_secs(4));
        }
    }

    #[test]
    #[ignore = "requires local raw Codex debug models --bundled captures for both CLI versions"]
    fn test_native_recorded_catalogs() {
        let dir =
            std::path::PathBuf::from(std::env::var_os("SUBSTRATE_TEST_CODEX_BUNDLES").unwrap());
        for (version, count, listed) in [("0.156.1", 11, false), ("0.167.1", 12, true)] {
            let raw = std::fs::read(dir.join(format!("{version}.json"))).unwrap();
            let models = parse_bundle(&raw).unwrap();
            assert_eq!(models.len(), count);
            let rows = compare_models(Some("gpt-6.1-terra"), None, Some(&models));
            assert_eq!(rows[0]["bundled"], listed);
            if listed {
                assert_eq!(rows[0]["native"]["context_window"], 500000);
                assert_eq!(rows[0]["native"]["tool_mode"], "code_mode_only");
                assert_eq!(rows[0]["native"]["use_responses_lite"], true);
            }
        }
    }
}
