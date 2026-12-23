//! Hold the last Worker response across a genuine REPL exit. Check the
//! authoritative journal, inbox, owner and receipt before explicit cleanup.
use super::*;

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_early_delivery() {
    exercise_fork("disconnect_early");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_restores_host() {
    exercise_fork("disconnect_auto");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_manual_recovery() {
    exercise_fork("disconnect_manual");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_revocation() {
    exercise_fork("disconnect_revoke");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_coalesces_workers() {
    exercise_fork("disconnect_pair");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_late_delivery() {
    exercise_fork("disconnect_late_auto");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_router_late_revocation() {
    exercise_fork("disconnect_late_revoke");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_public_host_turn_permission_revoked() {
    exercise_fork("disconnect_public_revocation");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_public_host_turn_concurrent_duplicate() {
    exercise_fork("disconnect_public_duplicate");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_public_host_turn_interrupted_response() {
    exercise_fork("disconnect_public_interrupted");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_public_host_stop_during_native_turn() {
    exercise_fork("disconnect_public_stop");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_public_host_turn_revoked_after_issuance() {
    exercise_fork("disconnect_public_issued_revoke");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_disconnected_public_host_stop_before_effect() {
    exercise_fork("disconnect_public_issued_stop");
}

pub(super) fn exercise_disconnected_router(
    host: &Host<'_>,
    source: &str,
    count: &Path,
    mut scoped: ScopedLiveTaskRepl,
    mode: &str,
) {
    let late = mode.starts_with("disconnect_late_");
    let revoke = matches!(mode, "disconnect_revoke" | "disconnect_late_revoke");
    let command = || repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix);
    let ledger = host.prefix.join("obligation-ledger").join(&host.session);
    let begin = Instant::now();
    let previous = host.turn(source, "SOURCE_AGAIN", "SEPARATE_SOURCE");
    eprintln!("C34 passive_us={}", begin.elapsed().as_micros());
    let existing = host.inbox();
    let earlier = &existing["notices"][0];
    assert_eq!(
        earlier["acceptance_record_id"],
        previous["acceptance_record_id"]
    );
    let second = if mode == "disconnect_pair" {
        let prompt = format!("remember MEMENTO{}", uuid::Uuid::new_v4().simple());
        let worker = host.call(
            "spawn_world_worker",
            json!({"target_backend_id":"cli:codex-world","payload":{"prompt":prompt}}),
        );
        let other = worker["participant_id"].as_str().unwrap();
        assert_ne!(other, source);
        host.turn(other, "PROPOSE_ONCE", "PROPOSALS_SUBMITTED");
        Some(other.to_owned())
    } else {
        None
    };
    let expanded = second.as_ref().map(|_| host.inbox());
    let before = expanded.as_ref().unwrap_or(&existing);
    let original = before["notices"].as_array().unwrap();
    assert_eq!(original.len(), if second.is_some() { 4 } else { 1 });
    assert!(original.contains(earlier));
    // Only the final delivery waits until the original Host has parked.
    fs::write(host.project.join("await-park"), b"").unwrap();
    let receipt = host.call(
        "continue_world_worker",
        json!({
            "participant_id":source,"payload":{"prompt":"PROPOSE_ONCE"}
        }),
    );
    assert_eq!(receipt["target_participant_id"], source);
    let until = Instant::now() + Duration::from_secs(35);
    while !host.project.join("held").exists() {
        assert!(Instant::now() < until, "Worker did not reach provider");
        std::thread::sleep(Duration::from_millis(40));
    }
    let current = || {
        read_repl_authority_root(host.prefix)["session_namespace_map"][&host.session]["value"]
            .clone()
    };
    let initial = current();
    assert_eq!(initial["lifecycle_posture"]["kind"], "ActiveAttached");
    let mut owner = scoped.0.take().unwrap();
    let early = mode == "disconnect_early";
    if early {
        fs::write(host.project.join("release"), b"ready").unwrap();
        wait_for_worker_delivery(host, &receipt, false);
        assert_eq!(host.inbox()["notices"].as_array().unwrap().len(), 4);
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(current()["lifecycle_posture"]["kind"], "ActiveAttached");
        eprintln!("C35 Worker delivery and four notices preceded park");
    }
    owner.send_line("exit");
    let parked = if early {
        initial.clone()
    } else {
        let until = Instant::now() + Duration::from_secs(15);
        while current()["lifecycle_posture"]["kind"] == "ActiveAttached" {
            assert!(Instant::now() < until, "Host did not park");
            std::thread::sleep(Duration::from_millis(40));
        }
        let parked = current();
        assert_eq!(parked["lifecycle_posture"]["kind"], "ParkedResumable");
        assert_eq!(parked["world_binding"], initial["world_binding"]);
        parked
    };
    let policy_path = host.prefix.join("policy.yaml");
    let policy = fs::read(&policy_path).unwrap();
    if revoke {
        update_fixture_policy(host.prefix, |p| {
            p["workflow"]["router"]["enabled"] = false.into()
        });
    }
    let launches = fs::read(host.project.join("launch.jsonl")).unwrap();
    let forks = host.registry("ordinary_forks_v1");
    let stops = host.registry("ordinary_stops_v1");
    if late {
        // Give the REPL a chance to exit first. A REPL that keeps custody
        // until delivery must also be able to finish this test.
        let until = Instant::now() + Duration::from_secs(3);
        while !owner.try_wait().unwrap() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(25));
        }
        let dir = host.prefix.join("host-continuations");
        let pending = dir.exists()
            && fs::read_dir(dir).unwrap().any(|e| {
                e.unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "pending")
            });
        eprintln!(
            "C34 before release exited={} pending={pending}",
            owner.try_wait().unwrap()
        );
    }
    let start = Instant::now();
    if !early {
        fs::write(host.project.join("release"), b"ready").unwrap();
    }
    let (status, output) = owner.shutdown_graceful(Duration::from_secs(60));
    if early {
        eprintln!(
            "C35 post-exit posture={} intents={} deferred={}",
            current()["lifecycle_posture"]["kind"],
            read_repl_authority_root(host.prefix)["successor_transition_intent_map"]
                .as_object()
                .map_or(0, serde_json::Map::len),
            output.contains("parked router check deferred")
        );
    }
    assert_eq!(status, 0);
    let elapsed = start.elapsed().as_micros();
    let auto = matches!(
        mode,
        "disconnect_early" | "disconnect_auto" | "disconnect_pair" | "disconnect_late_auto"
    ) || mode.starts_with("disconnect_public_");
    let record = wait_for_worker_delivery(host, &receipt, auto);
    let after = current();
    assert_eq!(after["world_binding"], initial["world_binding"]);
    eprintln!(
        "C34 {mode} close_us={elapsed} posture={}",
        after["lifecycle_posture"]["kind"]
    );
    let intent_count = || {
        read_repl_authority_root(host.prefix)["successor_transition_intent_map"]
            .as_object()
            .map_or(0, serde_json::Map::len)
    };
    if !auto {
        assert_eq!(after["lifecycle_posture"]["kind"], "ParkedResumable");
        assert_eq!(
            after["active_authoritative_participant_id"],
            parked["active_authoritative_participant_id"]
        );
        assert_eq!(intent_count(), 0);
        if revoke {
            fs::write(policy_path, policy).unwrap();
        }
    }
    let start = Instant::now();
    let inbox = host.inbox();
    eprintln!(
        "C34 inbox_us={} notices={}",
        start.elapsed().as_micros(),
        inbox["notices"].as_array().unwrap().len()
    );
    let notices = inbox["notices"].as_array().unwrap();
    assert_eq!(notices.len(), original.len() + 3);
    for notice in original {
        assert!(notices.contains(notice));
    }
    let selected = notices
        .iter()
        .filter(|n| n["acceptance_record_id"] == receipt["acceptance_record_id"])
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 3);
    let dir = ledger
        .join("acceptances")
        .join(receipt["acceptance_record_id"].as_str().unwrap())
        .join("obligations");
    verify_disconnected_inbox(&selected, &dir, &record, source);
    let requests = notices
        .iter()
        .filter(|n| n["kind"] == "fork_request")
        .collect::<Vec<_>>();
    assert_eq!(requests.len(), 1 + usize::from(second.is_some()));
    let request = if second.is_some() {
        *requests.iter().find(|r| original.contains(r)).unwrap()
    } else {
        requests[0]
    };
    let file = format!("{}.json", request["obligation_id"].as_str().unwrap());
    let settlement = ledger.join("auto-attach-settlements").join(&file);
    let row = || {
        read_c3_terminal_retained_json(
            &ledger
                .join("acceptances")
                .join(request["acceptance_record_id"].as_str().unwrap())
                .join("obligations")
                .join(&file),
        )
    };
    if !auto {
        assert!(!settlement.exists());
        assert_eq!(row()["attach_state"], "eligible");
        let manual_start = Instant::now();
        let manual = command()
            .args(["reattach", "--session", &host.session, "--json"])
            .output()
            .unwrap();
        eprintln!("C34 manual_us={}", manual_start.elapsed().as_micros());
        assert!(
            manual.status.success(),
            "{}",
            String::from_utf8_lossy(&manual.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&manual.stdout).unwrap()["state"],
            "active"
        );
    }
    let attached = current();
    assert_eq!(attached["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(attached["world_binding"], parked["world_binding"]);
    assert_eq!(
        attached["retained_worker_refs"],
        parked["retained_worker_refs"]
    );
    assert_ne!(
        attached["active_authoritative_participant_id"],
        parked["active_authoritative_participant_id"]
    );
    assert_eq!(intent_count(), 1);
    let root = read_repl_authority_root(host.prefix);
    let intent = root["successor_transition_intent_map"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    assert_eq!(
        intent["caller"]["kind"]["kind"],
        if auto {
            "RouterAutoAttach"
        } else {
            "PublicCli"
        }
    );
    assert_eq!(
        intent["target_authoritative_participant_id"],
        attached["active_authoritative_participant_id"]
    );
    assert_eq!(
        intent["source_authoritative_participant_id"],
        parked["active_authoritative_participant_id"]
    );
    assert_eq!(
        intent["state"]["value"]["startup_ownership"]["kind"],
        "Accepted"
    );
    assert_eq!(intent["state"]["kind"], "Applied");
    assert_eq!(intent["mode"]["kind"], "Attach");
    assert_eq!(intent["input_handoff"]["kind"], "NotApplicable");
    assert!(intent["transition_input_ref"].is_null());
    assert!(intent["resume_handle_ref"].is_null());
    assert!(intent["post_turn_disposition"].is_null());
    assert_no_public_attach_inputs(&root);
    let final_row = row();
    assert_eq!(
        final_row["attach_state"],
        if auto { "satisfied" } else { "superseded" }
    );
    assert_eq!(final_row["attach_attempt_count"], u64::from(auto));
    assert_eq!(settlement.is_file(), auto);
    if auto {
        let settled = read_c3_terminal_retained_json(&settlement);
        assert_eq!(settled["obligation_id"], request["obligation_id"]);
        assert_eq!(settled["orchestration_session_id"], host.session);
    }
    if second.is_some() {
        let sibling = selected
            .iter()
            .find(|n| n["kind"] == "fork_request")
            .unwrap();
        let other = read_c3_terminal_retained_json(&dir.join(format!(
            "{}.json",
            sibling["obligation_id"].as_str().unwrap()
        )));
        assert_eq!(other["attach_state"], "superseded");
        assert_eq!(other["attach_attempt_count"], 0);
        assert_eq!(other["review_state"], "unread");
        assert_eq!(final_row["review_state"], "unread");
        assert_eq!(
            fs::read_dir(ledger.join("auto-attach-settlements"))
                .unwrap()
                .count(),
            1
        );
    }
    for idx in 0..4 {
        let now = Instant::now();
        let repeated = host.inbox();
        eprintln!("C34 repeat {idx} {}", now.elapsed().as_micros());
        assert_eq!(repeated["notices"], inbox["notices"]);
    }
    assert_eq!(current(), attached);
    assert_eq!(intent_count(), 1);
    assert_eq!(row(), final_row);
    assert_eq!(host.registry("ordinary_forks_v1"), forks);
    assert_eq!(host.registry("ordinary_stops_v1"), stops);
    assert_eq!(
        fs::read(host.project.join("launch.jsonl")).unwrap(),
        launches
    );
    assert_eq!(read_invocation_count(count), 1);
    assert_no_public_attach_inputs(&read_repl_authority_root(host.prefix));
    if mode == "disconnect_auto" {
        // A late manual observer loses to the already accepted router owner.
        // Its input-free, unissued request must not strand the next Host turn.
        let before = read_repl_authority_root(host.prefix);
        let late_manual =
            repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
                .args(["reattach", "--session", &host.session, "--json"])
                .output()
                .unwrap();
        assert!(!late_manual.status.success());
        assert_eq!(before, read_repl_authority_root(host.prefix));
        assert_eq!(read_invocation_count(count), 1);
        let coordinator = host
            .prefix
            .join("runtime-control/durable-start/public-successor-requests");
        let mut states = fs::read_dir(&coordinator)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .collect::<Vec<_>>();
        assert!(
            states.is_empty(),
            "a new late observer must preserve absent coordination"
        );
        if states.is_empty() {
            // The corrected late observer refuses before publishing. Recover
            // the separate crash cut using the real coordination constructor.
            let seeded = std::process::Command::new("/bin-fixture/bin/substrate_shell")
                .args([
                    "--exact",
                    "execution::agents_cmd::tests::test_public_unissued_attach_observer_fixture",
                    "--ignored",
                    "--nocapture",
                ])
                .env("C36_COORDINATOR_SESSION", &host.session)
                .stdin(fs::File::open(host.prefix).unwrap())
                .output()
                .unwrap();
            assert!(
                seeded.status.success(),
                "controlled coordination cut failed"
            );
            assert!(String::from_utf8_lossy(&seeded.stdout).contains("test result: ok. 1 passed;"));
            eprintln!("C35 unissued_observer_cut_generated=true late_refusal_preserved=true");
            states = fs::read_dir(&coordinator)
                .unwrap()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension == "json")
                })
                .collect();
        }
        assert_eq!(states.len(), 1);
        let state: Value = serde_json::from_slice(&fs::read(&states[0]).unwrap()).unwrap();
        assert_eq!(state["mode"]["kind"], "Attach");
        assert_eq!(state["acknowledged"], false);
        assert!(before["successor_transition_intent_map"]
            .as_object()
            .unwrap()
            .values()
            .all(|intent| {
                intent["intent_id"] != state["intent_id"]
                    && intent["run_id"] != state["run_id"]
                    && intent["target_authoritative_participant_id"]
                        != state["target_participant_id"]
            }));
        let saved = fs::read(&states[0]).unwrap();
        fs::write(
            count
                .parent()
                .unwrap()
                .join("unissued-observer-template.json"),
            &saved,
        )
        .unwrap();
        let winner = before["successor_transition_intent_map"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap();
        for (field, value) in [
            ("mode", json!({"kind":"ResumeOneTurn"})),
            ("request_commitment", json!("substituted")),
            ("orchestration_session_id", json!("unrelated-session")),
            ("world_turn_target", json!("unrelated-member")),
            ("participant_lease_token", json!("malformed-token")),
            ("intent_id", winner["intent_id"].clone()),
            ("issuer_request_id", winner["issuer_request_id"].clone()),
        ] {
            let mut changed = state.clone();
            changed[field] = value;
            let bytes = serde_json::to_vec(&changed).unwrap();
            fs::write(&states[0], &bytes).unwrap();
            let refused =
                repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
                    .args([
                        "turn",
                        "--session",
                        &host.session,
                        "--backend",
                        "cli:codex-host",
                        "--prompt",
                        "C36_CONTROLLED_POST_ATTACH_RECALL",
                        "--json",
                    ])
                    .output()
                    .unwrap();
            assert!(
                !refused.status.success(),
                "conflicting coordination must remain unresolved"
            );
            assert_eq!(fs::read(&states[0]).unwrap(), bytes);
            assert_eq!(read_repl_authority_root(host.prefix), before);
            assert_eq!(read_invocation_count(count), 1);
            fs::write(&states[0], &saved).unwrap();
        }
        eprintln!("C35 unissued_manual_observer owner_unchanged=true native_launches=1");
    }
    if mode == "disconnect_public_revocation" {
        verify_recovered_public_permission_refusal(host, count, &attached);
    }
    if matches!(mode, "disconnect_manual" | "disconnect_auto") {
        verify_unissued_public_attach_refusal(host, count, &attached);
    }
    if matches!(
        mode,
        "disconnect_manual" | "disconnect_auto" | "disconnect_public_revocation"
    ) {
        // Both Attach callers must restore an owner without consuming input.
        // Only this explicit, user-attributed public turn may resume the Host.
        verify_recovered_public_host_turn(host, count, &initial, &parked, &attached, &root);
    } else if matches!(
        mode,
        "disconnect_public_duplicate" | "disconnect_public_interrupted"
    ) {
        exercise_public_host_response_loss(
            host,
            count,
            &attached,
            mode == "disconnect_public_interrupted",
        );
    } else if mode == "disconnect_public_stop" {
        recovered_host(host).stop(source);
        exercise_stop_during_public_host_turn(host, count, &attached);
        return;
    } else if mode == "disconnect_public_issued_revoke" {
        exercise_public_issued_cut(host, count, &attached, true);
    } else if mode == "disconnect_public_issued_stop" {
        recovered_host(host).stop(source);
        exercise_public_issued_cut(host, count, &attached, false);
        return;
    }
    if matches!(mode, "disconnect_manual" | "disconnect_auto")
        || mode.starts_with("disconnect_public_")
    {
        assert_eq!(intent_count(), 1);
        assert_eq!(row(), final_row);
        assert_eq!(host.inbox()["notices"], inbox["notices"]);
        assert_eq!(host.registry("ordinary_forks_v1"), forks);
        assert_eq!(host.registry("ordinary_stops_v1"), stops);
        assert_eq!(
            fs::read(host.project.join("launch.jsonl")).unwrap(),
            launches
        );
        let supervisor = read_c3_terminal_retained_json(
            &host
                .prefix
                .join("run/agent-hub/world-work-execution-supervisor-v1.json"),
        );
        assert_eq!(
            supervisor["executions_by_acceptance_record_id"]
                [receipt["acceptance_record_id"].as_str().unwrap()],
            record
        );
    }
    stop_recovered_workers(host, source, second.as_deref());
}

fn verify_recovered_public_permission_refusal(host: &Host<'_>, count: &Path, attached: &Value) {
    let path = host.prefix.join("policy.yaml");
    let original_policy = fs::read(&path).unwrap();
    update_fixture_policy(host.prefix, |policy| {
        let backends = policy["agents"]["allowed_backends"]
            .as_sequence_mut()
            .unwrap();
        let old_len = backends.len();
        backends.retain(|backend| backend.as_str() != Some("cli:codex-host"));
        assert_eq!(old_len - backends.len(), 1);
    });
    let refused = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
        .args([
            "turn",
            "--session",
            &host.session,
            "--backend",
            "cli:codex-host",
            "--prompt",
            "C36_REVOKED_PUBLIC_INPUT",
            "--json",
        ])
        .output()
        .unwrap();
    // Restore the exact admitted policy for the following positive recall and
    // checked cleanup. The denied execution is observed before restoration.
    let after_refusal = read_repl_authority_root(host.prefix);
    let native_inputs = read_invocation_count(count);
    fs::write(path, original_policy).unwrap();
    assert!(
        !refused.status.success(),
        "revoked public Host permission was accepted"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("policy")
            || String::from_utf8_lossy(&refused.stdout).contains("policy"),
        "public denial did not identify policy refusal"
    );
    assert_eq!(native_inputs, 1);
    assert_no_public_attach_inputs(&after_refusal);
    assert_eq!(
        &after_refusal["session_namespace_map"][&host.session]["value"],
        attached
    );
    assert!(!count
        .parent()
        .unwrap()
        .join("fake-codex-memory-2.args")
        .exists());
}

// Capture complete public NDJSON lines in a fixture file so that a test can
// observe acceptance before terminal completion, even when it kills the CLI.
struct PublicFixtureCommand {
    child: Child,
    stdout: PathBuf,
    stderr: PathBuf,
}

impl PublicFixtureCommand {
    fn spawn(host: &Host<'_>, fixture: &Path, name: &str, arguments: &[&str]) -> Self {
        let stdout = fixture.join(format!("{name}.jsonl"));
        let stderr = fixture.join(format!("{name}.stderr"));
        let child = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
            .args(arguments)
            .stdout(fs::File::create(&stdout).unwrap())
            .stderr(fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap();
        Self {
            child,
            stdout,
            stderr,
        }
    }

    fn stderr_mentions_policy(&self) -> bool {
        let bytes = fs::read(&self.stderr).unwrap();
        assert!(
            bytes.len() <= 512 * 1024,
            "public diagnostics exceeded the fixture bound"
        );
        bytes.windows(b"policy".len()).any(|text| text == b"policy")
    }

    fn records(&self) -> Vec<Value> {
        let bytes = fs::read(&self.stdout).unwrap();
        assert!(
            bytes.len() <= 512 * 1024,
            "public stream exceeded the fixture bound"
        );
        let complete = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |index| index + 1);
        std::str::from_utf8(&bytes[..complete])
            .expect("public output must be UTF-8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("public output must be NDJSON"))
            .collect()
    }

    fn wait(&mut self) -> std::process::ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "public fixture command did not exit"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for PublicFixtureCommand {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

const HELD_PUBLIC_INPUT: &str = "C36_CONTROLLED_HELD_PUBLIC_INPUT";
const NEXT_PUBLIC_INPUT: &str = "C36_CONTROLLED_DISTINCT_PUBLIC_INPUT";

fn held_turn_arguments<'a>(host: &'a Host<'_>) -> [&'a str; 8] {
    [
        "turn",
        "--session",
        &host.session,
        "--backend",
        "cli:codex-host",
        "--prompt",
        HELD_PUBLIC_INPUT,
        "--json",
    ]
}

fn assert_public_turn_identity(record: &Value, kind: &str, host: &Host<'_>, attached: &Value) {
    assert_eq!(record["kind"], kind);
    assert_eq!(record["version"], 1);
    assert_eq!(record["action"], "turn");
    assert_eq!(record["orchestration_session_id"], host.session);
    assert_eq!(record["backend_id"], "cli:codex-host");
    assert_eq!(
        record["participant_id"],
        attached["active_authoritative_participant_id"]
    );
}

fn assert_native_prompt_recalled(
    records: &[Value],
    host: &Host<'_>,
    attached: &Value,
    native_session: &str,
    remembered: &str,
) {
    assert_eq!(
        records
            .iter()
            .filter(|row| {
                let event = &row["data"]["data"]["uaa_event"];
                let message = &event["completed_agent_message"];
                let recalled = |text: &Value| {
                    text.as_str()
                        .is_some_and(|text| text.trim() == remembered.trim())
                };
                let completed_reply = (event["event_class"] == "reply"
                    && message["kind"] == "completed_agent_message"
                    && message["thread_id"] == native_session
                    && recalled(&message["text"]))
                    || (event["type"] == "item.completed"
                        && event["item_type"] == "agent_message"
                        && event["status"] == "completed"
                        && event["thread_id"] == native_session
                        && recalled(&event["content"]["text"]));
                row["kind"] == "event"
                    && row["event_kind"] == "message"
                    && row["data"]["participant_id"]
                        == attached["active_authoritative_participant_id"]
                    && row["data"]["orchestration_session_id"] == host.session
                    && completed_reply
            })
            .count(),
        1,
        "public recall must expose the original prompt from native memory"
    );
}

fn start_held_public_turn(host: &Host<'_>, count: &Path, attached: &Value) -> PublicFixtureCommand {
    let fixture = count.parent().unwrap();
    fs::write(fixture.join("c36-public-hold"), b"hold").unwrap();
    let mut turn = PublicFixtureCommand::spawn(
        host,
        fixture,
        "first-public-turn",
        &held_turn_arguments(host),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let records = turn.records();
        let accepted = records
            .iter()
            .filter(|row| row["kind"] == "accepted")
            .collect::<Vec<_>>();
        assert!(accepted.len() <= 1);
        assert!(records.iter().all(|row| row["kind"] != "completed"));
        assert!(
            turn.child.try_wait().unwrap().is_none(),
            "public fixture turn exited before its held native attempt"
        );
        if fixture.join("c36-public-entered").exists() && accepted.len() == 1 {
            assert_public_turn_identity(accepted[0], "accepted", host, attached);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "public accepted input did not reach the native hold"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(read_invocation_count(count), 2);
    let input = fs::read_to_string(fixture.join("fake-codex-memory-2.stdin")).unwrap();
    assert_eq!(input.matches(HELD_PUBLIC_INPUT).count(), 1);
    let args = fs::read_to_string(fixture.join("fake-codex-memory-2.args")).unwrap();
    assert!(args
        .lines()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|pair| pair == ["resume", "thread-other"]));
    turn
}

fn public_request_identity(host: &Host<'_>) -> (Value, bool) {
    let dir = host
        .prefix
        .join("runtime-control/durable-start/public-successor-requests");
    let requests = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| read_c3_terminal_retained_json(&path))
        .filter(|request| request["orchestration_session_id"] == host.session)
        .collect::<Vec<_>>();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request["mode"]["kind"], "ResumeOneTurn");
    for key in [
        "request_commitment",
        "intent_id",
        "issuer_request_id",
        "run_id",
    ] {
        assert!(request[key].as_str().is_some_and(|value| !value.is_empty()));
    }
    (
        json!({"request_commitment":request["request_commitment"],"intent_id":request["intent_id"],"issuer_request_id":request["issuer_request_id"],"run_id":request["run_id"]}),
        request["acknowledged"].as_bool().unwrap(),
    )
}

fn assert_no_public_attach_inputs(root: &Value) {
    let journal = &root["attach_public_inputs"];
    assert!(journal.is_null() || journal.as_object().unwrap().is_empty());
}

fn public_attach_commitment(domain: &[u8], value: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(domain);
    digest.update([0]);
    digest.update(value.as_bytes());
    format!("{:x}", digest.finalize())
}

fn assert_public_attach_journal_source<'a>(
    root: &'a Value,
    host: &Host<'_>,
    attached: &Value,
) -> &'a Value {
    let intents = root["successor_transition_intent_map"].as_object().unwrap();
    assert_eq!(intents.len(), 1);
    let (intent_id, intent) = intents.iter().next().unwrap();
    assert_eq!(intent["mode"]["kind"], "Attach");
    assert_eq!(intent["state"]["kind"], "Applied");
    let applied = &intent["state"]["value"];
    let ownership = &applied["startup_ownership"];
    assert_eq!(ownership["kind"], "Accepted");
    let journals = root["attach_public_inputs"].as_object().unwrap();
    assert_eq!(journals.len(), 1);
    let journal = &journals[intent_id];
    let previous = &root["attached_repl_turns"][&host.session];
    let original =
        &root["start_transaction_map"][previous["source"]["transaction_id"].as_str().unwrap()];
    assert_eq!(journal["session_id"], host.session);
    assert_eq!(
        journal["participant_id"],
        attached["active_authoritative_participant_id"]
    );
    assert_eq!(
        journal["participant_id"],
        intent["target_authoritative_participant_id"]
    );
    assert_eq!(
        journal["participant_id"],
        applied["active_authoritative_participant_id"]
    );
    assert_eq!(journal["run_id"], intent["run_id"]);
    assert_eq!(
        journal["application_ref"],
        applied["application_result_ref"]
    );
    assert_eq!(
        journal["startup_result_ref"],
        ownership["value"]["result_ref"]
    );
    assert_eq!(
        journal["original_start_intent_id"],
        original["start_intent_id"]
    );
    assert_eq!(journal["backend_kind"], previous["source"]["backend_kind"]);
    assert_eq!(
        journal["native_session_sha256"],
        previous["source"]["native_session_sha256"]
    );
    assert_eq!(
        journal["selection_sha256"],
        previous["parked_selection_sha256"]
    );
    journal
}

// The optional invocation number is the expected checked provider terminal;
// its absence requires an unresolved durable NoReplay barrier.
fn assert_public_attach_journal<'a>(
    root: &'a Value,
    host: &Host<'_>,
    attached: &Value,
    inputs: &[(&str, &str, Option<usize>)],
) -> &'a Value {
    let journal = assert_public_attach_journal_source(root, host, attached);
    let recorded = journal["inputs"].as_object().unwrap();
    assert_eq!(recorded.len(), inputs.len());
    for &(request_id, prompt, invocation) in inputs {
        let input = &recorded[request_id];
        assert_eq!(
            input["prompt_sha256"],
            public_attach_commitment(b"substrate.public-attach.prompt.v1", prompt)
        );
        let state = &input["state"];
        if let Some(invocation) = invocation {
            assert_eq!(state["kind"], "Completed");
            let terminal = &state["value"];
            assert_eq!(
                terminal["turn_id_sha256"],
                public_attach_commitment(
                    b"substrate.repl-attached.turn-id.v1",
                    &format!("turn-{invocation}")
                )
            );
            assert_eq!(terminal["provider_event_kind"], "turn.completed");
            assert_eq!(terminal["exit_code"], 0);
            let evidence = terminal["raw_event_sha256"].as_str().unwrap();
            assert_eq!(evidence.len(), 64);
            assert!(evidence
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        } else {
            assert_eq!(state["kind"], "NoReplay");
            assert!(state["value"].is_null());
        }
    }
    journal
}

// Bind signals to the exact recovered helper in this disposable fixture.
struct PausedAttachHelper {
    pid: libc::pid_t,
    pidfd: std::os::fd::OwnedFd,
    paused: bool,
}

fn fixture_peer_credentials(peer: &UnixStream) -> libc::ucred {
    use std::os::fd::AsRawFd;
    let mut credentials = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the receive buffer is a correctly sized ucred.
    let rc = unsafe {
        libc::getsockopt(
            peer.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    assert_eq!(rc, 0, "read recovered Toolbox peer credentials");
    assert_eq!(length as usize, std::mem::size_of::<libc::ucred>());
    assert_eq!(credentials.uid, unsafe { libc::geteuid() });
    assert!(credentials.pid > 1 && credentials.pid as u32 != std::process::id());
    credentials
}

impl PausedAttachHelper {
    fn authenticate(host: &Host<'_>, attached: &Value) -> Self {
        use std::os::fd::FromRawFd;
        use std::os::unix::ffi::OsStrExt;

        let recovered = recovered_host(host);
        let peer = UnixStream::connect(&recovered.socket).expect("connect recovered Toolbox");
        let credentials = fixture_peer_credentials(&peer);
        // SAFETY: pidfd_open returns a fresh descriptor to the identified peer.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, credentials.pid, 0u32) };
        assert!(fd >= 0, "open recovered helper pidfd");
        let pidfd = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd as i32) };
        let proc = PathBuf::from(format!("/proc/{}", credentials.pid));
        let executable = fs::metadata(proc.join("exe")).unwrap();
        assert!(host
            .prefix
            .canonicalize()
            .unwrap()
            .starts_with("/h/.runtime"));
        // The controlled actor's CLI entry point is a shell wrapper; its
        // owner helper is exec'd from the fixed fixture product target.
        let product = if std::env::var_os("CARGO_WORKSPACE_DIR").as_deref()
            == Some(std::ffi::OsStr::new("/actor"))
        {
            assert_eq!(
                std::env::var_os("CARGO_TARGET_DIR").as_deref(),
                Some(std::ffi::OsStr::new("/src/target"))
            );
            PathBuf::from("/src/target/debug/substrate")
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/substrate")
        };
        assert!(
            [host.prefix.join("bin/substrate"), product]
                .iter()
                .any(|path| {
                    fs::metadata(path).is_ok_and(|candidate| {
                        (candidate.dev(), candidate.ino()) == (executable.dev(), executable.ino())
                    })
                }),
            "recovered helper executable differs from the fixture product"
        );
        let root = read_repl_authority_root(host.prefix);
        let intents = root["successor_transition_intent_map"].as_object().unwrap();
        assert_eq!(intents.len(), 1);
        let (intent_id, intent) = intents.iter().next().unwrap();
        assert_eq!(intent["mode"]["kind"], "Attach");
        assert_eq!(
            intent["target_authoritative_participant_id"],
            attached["active_authoritative_participant_id"]
        );
        let bytes = fs::read(proc.join("cmdline")).unwrap();
        let arguments = bytes.split(|byte| *byte == 0).collect::<Vec<_>>();
        assert!(arguments
            .windows(2)
            .any(|pair| pair == [b"agent".as_slice(), b"__owner-helper".as_slice()]));
        let plan = arguments
            .windows(2)
            .find(|pair| pair[0] == b"--plan-file")
            .unwrap()[1];
        let plan = Path::new(std::ffi::OsStr::from_bytes(plan));
        assert_eq!(
            plan.parent().unwrap().canonicalize().unwrap(),
            host.prefix
                .join("runtime-control/durable-start/ordinary-successor-plans-v1")
                .canonicalize()
                .unwrap()
        );
        assert!(plan
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(
                |name| name.starts_with(&format!("{intent_id}-")) && name.ends_with(".json")
            ));
        drop(peer);

        Self {
            pid: credentials.pid,
            pidfd,
            paused: false,
        }
    }

    fn pause(host: &Host<'_>, attached: &Value) -> Self {
        let mut guard = Self::authenticate(host, attached);
        let proc = PathBuf::from(format!("/proc/{}", guard.pid));
        guard
            .signal(libc::SIGSTOP)
            .expect("pause exact recovered helper");
        guard.paused = true;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let tasks = fs::read_dir(proc.join("task"))
                .unwrap()
                .collect::<std::io::Result<Vec<_>>>()
                .unwrap();
            if !tasks.is_empty()
                && tasks.iter().all(|task| {
                    fs::read_to_string(task.path().join("status")).is_ok_and(|status| {
                        status.lines().any(|line| {
                            line.starts_with("State:")
                                && line.split_ascii_whitespace().nth(1) == Some("T")
                        })
                    })
                })
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "recovered helper threads did not pause"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        guard
    }

    fn signal(&self, signal: i32) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        // SAFETY: this descriptor is bound to the exact local helper. The
        // optional siginfo is null for a plain process signal.
        let rc = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                self.pidfd.as_raw_fd(),
                signal,
                std::ptr::null::<libc::siginfo_t>(),
                0u32,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    fn resume(&mut self) {
        self.signal(libc::SIGCONT)
            .expect("resume exact recovered helper");
        self.paused = false;
    }
}

impl Drop for PausedAttachHelper {
    fn drop(&mut self) {
        if self.paused {
            let _ = self.signal(libc::SIGCONT);
        }
    }
}

// Resolve only this accepted fixture owner's prompt listener. Before each
// delivery the caller also checks the peer against the verified Toolbox PID.
fn exact_fixture_prompt_path(host: &Host<'_>, attached: &Value, root: &Value) -> PathBuf {
    use sha2::{Digest, Sha256};
    let digest = |domain: &str, parts: &[&[u8]]| {
        let mut hash = Sha256::new();
        hash.update(domain.as_bytes());
        for part in parts {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        format!("{:x}", hash.finalize())
    };
    let store = root["authority_store_id"].as_str().unwrap();
    let participant = attached["active_authoritative_participant_id"]
        .as_str()
        .unwrap();
    let intent = root["successor_transition_intent_map"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    let revision = intent["state"]["value"]["authority_revision_after"]
        .as_u64()
        .unwrap()
        .to_be_bytes();
    let uid = unsafe { libc::geteuid() };
    let uid_bytes = uid.to_be_bytes();
    let home = host.prefix.as_os_str().as_encoded_bytes();
    let namespace = digest(
        "substrate.host-execution-episode.private-store-path.v1",
        &[home, &uid_bytes, store.as_bytes()],
    );
    let seed = format!("durable-private-owner:{participant}");
    let episode = digest(
        "substrate.host-execution-episode.identity.v1",
        &[
            store.as_bytes(),
            host.session.as_bytes(),
            participant.as_bytes(),
            b"synthetic-or-recovered",
            seed.as_bytes(),
        ],
    );
    let episode = format!("hee_{}", &episode[..32]);
    let endpoint = digest(
        "substrate.host-execution-episode.private-endpoint-path.v1",
        &[
            home,
            &uid_bytes,
            store.as_bytes(),
            host.session.as_bytes(),
            participant.as_bytes(),
            episode.as_bytes(),
            &revision,
            b"prompt",
            b"prompt",
        ],
    );
    let filename = format!("{}.prompt.sock", &endpoint[..32]);
    let preferred = host
        .prefix
        .join("run/host-episodes")
        .join(format!("u{uid}"))
        .join(&namespace[..16])
        .join("prompt")
        .join(&filename);
    let endpoint = if preferred.as_os_str().as_encoded_bytes().len() <= 100 {
        preferred
    } else {
        PathBuf::from(format!("/tmp/substrate-host-episodes-u{uid}"))
            .join(&namespace[..16])
            .join("prompt")
            .join(&filename)
    };
    let metadata = fs::symlink_metadata(&endpoint).expect("exact fixture prompt endpoint");
    assert!(metadata.file_type().is_socket());
    assert_eq!(metadata.uid(), uid);
    assert_eq!(metadata.mode() & 0o777, 0o600);
    endpoint
}

fn enqueue_fixture_prompt(
    endpoint: &Path,
    helper: &PausedAttachHelper,
    request_id: Option<&str>,
    prompt: &str,
) -> UnixStream {
    let mut stream = UnixStream::connect(endpoint).unwrap();
    assert_eq!(fixture_peer_credentials(&stream).pid, helper.pid);
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let request = json!({"version":1, "action":"turn", "prompt":prompt, "public_input_request_id":request_id});
    writeln!(stream, "{request}").unwrap();
    stream
}

fn read_fixture_prompt_failure(stream: UnixStream) -> Value {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    assert!(reader.read_line(&mut line).unwrap() > 0);
    assert!(line.len() <= 4096);
    let response: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["kind"], "failed");
    assert_eq!(response["stage"], "runtime");
    assert_eq!(response["error_code"], "submission_outcome_unknown");
    line.clear();
    assert_eq!(reader.read_line(&mut line).unwrap(), 0);
    response
}

fn verify_unissued_public_attach_refusal(host: &Host<'_>, count: &Path, attached: &Value) {
    let helper = PausedAttachHelper::authenticate(host, attached);
    let root = read_repl_authority_root(host.prefix);
    assert_no_public_attach_inputs(&root);
    let endpoint = exact_fixture_prompt_path(host, attached, &root);

    let unissued = format!("request_{}", uuid::Uuid::now_v7());
    for id in [None, Some(unissued.as_str())] {
        // An inert fixture marker never reaches native input. The first
        // request omits public authority, the second has no durable issuance.
        let response = read_fixture_prompt_failure(enqueue_fixture_prompt(
            &endpoint,
            &helper,
            id,
            "C36_UNISSUED_FIXTURE_INPUT",
        ));
        let expected = if id.is_none() {
            "selected ordinary private prompt requires guarded current-run submission"
        } else {
            "public Attach input has no matching public issuance"
        };
        assert_eq!(response["message"], expected);
        assert_eq!(read_repl_authority_root(host.prefix), root);
        assert_eq!(read_invocation_count(count), 1);
        assert!(!count
            .parent()
            .unwrap()
            .join("fake-codex-memory-2.args")
            .exists());
    }
}

fn assert_issued_attach_input<'a>(
    root: &'a Value,
    host: &Host<'_>,
    attached: &Value,
    request_id: &str,
) -> &'a Value {
    let journal = assert_public_attach_journal_source(root, host, attached);
    let inputs = journal["inputs"].as_object().unwrap();
    assert_eq!(inputs.len(), 1);
    let input = &inputs[request_id];
    assert_eq!(
        input["prompt_sha256"],
        public_attach_commitment(b"substrate.public-attach.prompt.v1", HELD_PUBLIC_INPUT)
    );
    assert_eq!(input["state"]["kind"], "Issued");
    assert!(input["state"]["value"].is_null());
    journal
}

fn exercise_public_issued_cut(host: &Host<'_>, count: &Path, attached: &Value, revoke: bool) {
    let fixture = count.parent().unwrap();
    let mut paused = PausedAttachHelper::pause(host, attached);
    let mut turn = PublicFixtureCommand::spawn(
        host,
        fixture,
        "issued-public-turn",
        &held_turn_arguments(host),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let issued = loop {
        let root = read_repl_authority_root(host.prefix);
        if root["attach_public_inputs"]
            .as_object()
            .is_some_and(|inputs| !inputs.is_empty())
        {
            break root;
        }
        assert!(
            turn.child.try_wait().unwrap().is_none(),
            "public Turn exited before durable issuance"
        );
        assert!(
            Instant::now() < deadline,
            "public Turn did not publish Issued"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let (request, acknowledged) = public_request_identity(host);
    assert!(!acknowledged);
    let request_id = request["issuer_request_id"].as_str().unwrap();
    let initial_journal = assert_issued_attach_input(&issued, host, attached, request_id);
    assert!(turn.records().is_empty());
    assert_eq!(read_invocation_count(count), 1);

    if revoke {
        let path = host.prefix.join("policy.yaml");
        let original = fs::read(&path).unwrap();
        let endpoint = exact_fixture_prompt_path(host, attached, &issued);
        update_fixture_policy(host.prefix, |policy| {
            let backends = policy["agents"]["allowed_backends"]
                .as_sequence_mut()
                .unwrap();
            let count = backends.len();
            backends.retain(|backend| backend.as_str() != Some("cli:codex-host"));
            assert_eq!(count - backends.len(), 1);
        });
        // The genuine public CLI committed this exact request and prompt
        // before revocation. Rejoin that already issued identity while the
        // exact owner is paused to prove its own effect-time check separately
        // from the CLI's transport and policy checks.
        let stream =
            enqueue_fixture_prompt(&endpoint, &paused, Some(request_id), HELD_PUBLIC_INPUT);
        paused.resume();
        let response = read_fixture_prompt_failure(stream);
        let status = turn.wait();
        let after = read_repl_authority_root(host.prefix);
        fs::write(path, original).unwrap();
        assert!(
            !status.success(),
            "revocation after Issued did not refuse the public Turn (exit={:?}, stderr_policy={})",
            status.code(),
            turn.stderr_mentions_policy()
        );
        let records = turn.records();
        assert!(records
            .iter()
            .all(|row| row["kind"] != "accepted" && row["kind"] != "completed"));
        assert_eq!(
            assert_issued_attach_input(&after, host, attached, request_id),
            initial_journal
        );
        assert_eq!(
            &after["session_namespace_map"][&host.session]["value"],
            attached
        );
        assert_eq!(read_invocation_count(count), 1);
        // This bounded structured receiver field contains no native result or
        // account material. Preserve it on a surprising refusal in this fixture.
        let reason = response["message"].as_str().unwrap();
        assert!(
            reason.len() <= 512 && !reason.contains('\r') && !reason.contains('\n'),
            "receiver refusal exceeded the fixture diagnostic bound"
        );
        assert!(
            reason.contains("policy")
                || matches!(
                    reason,
                    "current public role permission changed"
                        | "current public role route permission revoked"
                ),
            "receiver did not report current permission refusal: {reason:?}"
        );
    } else {
        let mut stop = PublicFixtureCommand::spawn(
            host,
            fixture,
            "stop-before-public-effect",
            &["stop", "--session", &host.session, "--json"],
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let stop_id = loop {
            let root = read_repl_authority_root(host.prefix);
            if let Some(stops) = root["stop_transaction_map"]
                .as_object()
                .filter(|stops| !stops.is_empty())
            {
                assert_eq!(stops.len(), 1);
                let (id, intent) = stops.iter().next().unwrap();
                assert_eq!(intent["orchestration_session_id"], host.session);
                assert_eq!(
                    intent["authoritative_participant_id"],
                    attached["active_authoritative_participant_id"]
                );
                assert_eq!(intent["state"]["kind"], "Issued");
                assert_eq!(
                    assert_issued_attach_input(&root, host, attached, request_id),
                    initial_journal
                );
                break id.clone();
            }
            assert!(
                stop.child.try_wait().unwrap().is_none(),
                "public Stop exited before issuance"
            );
            assert!(
                Instant::now() < deadline,
                "public Stop did not publish Issued"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        paused.resume();
        assert!(
            stop.wait().success(),
            "idle native Stop did not settle after competing issuance"
        );
        assert!(
            !turn.wait().success(),
            "issued Stop did not prevent public input acceptance"
        );
        assert!(turn
            .records()
            .iter()
            .all(|row| row["kind"] != "accepted" && row["kind"] != "completed"));
        let after = read_repl_authority_root(host.prefix);
        assert_eq!(
            after["session_namespace_map"][&host.session]["value"]["lifecycle_posture"]["kind"],
            "Terminal"
        );
        let stop = &after["stop_transaction_map"][&stop_id];
        assert_eq!(stop["state"]["kind"], "Completed");
        assert_eq!(
            stop["state"]["value"]["delivery_accepted_by_participant_id"],
            attached["active_authoritative_participant_id"]
        );
        assert_eq!(
            assert_issued_attach_input(&after, host, attached, request_id),
            initial_journal
        );
        assert!(!Path::new("/sys/fs/cgroup/substrate")
            .join(&host.world)
            .exists());
    }
    assert_eq!(read_invocation_count(count), 1);
    assert!(!fixture.join("fake-codex-memory-2.args").exists());
}

fn exercise_public_host_response_loss(
    host: &Host<'_>,
    count: &Path,
    attached: &Value,
    interrupt: bool,
) {
    let fixture = count.parent().unwrap();
    let mut original = start_held_public_turn(host, count, attached);
    let (identity, acknowledged) = public_request_identity(host);
    assert!(!acknowledged);
    let request_id = identity["issuer_request_id"].as_str().unwrap();
    let held_root = read_repl_authority_root(host.prefix);
    let held_journal = assert_public_attach_journal(
        &held_root,
        host,
        attached,
        &[(request_id, HELD_PUBLIC_INPUT, None)],
    );
    let first_input = fs::read(fixture.join("fake-codex-memory-1.stdin")).unwrap();
    let accepted_input = fs::read(fixture.join("fake-codex-memory-2.stdin")).unwrap();
    if interrupt {
        // Terminate the public client only, at the observed acceptance cut.
        // The owner/native custody has to resolve its own attempt independently.
        original.child.kill().unwrap();
        assert!(!original.wait().success());
        assert!(!original
            .records()
            .iter()
            .any(|row| row["kind"] == "completed"));
    }
    let mut retry = PublicFixtureCommand::spawn(
        host,
        fixture,
        "retry-public-turn",
        &held_turn_arguments(host),
    );
    let early_retry = if interrupt {
        let status = retry.wait();
        assert!(
            !status.success(),
            "an interrupted request retry must refuse while native input is held"
        );
        assert!(retry
            .records()
            .iter()
            .all(|record| record["kind"] != "accepted" && record["kind"] != "completed"));
        Some(status)
    } else {
        None
    };
    // The contender exists while the first accepted native input is still
    // held. It may refuse immediately or wait for request coordination.
    let overlap = Instant::now() + Duration::from_millis(300);
    while Instant::now() < overlap && retry.child.try_wait().unwrap().is_none() {
        assert_eq!(read_invocation_count(count), 2);
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(
        assert_public_attach_journal(
            &read_repl_authority_root(host.prefix),
            host,
            attached,
            &[(request_id, HELD_PUBLIC_INPUT, None)],
        ),
        held_journal
    );
    fs::write(fixture.join("c36-public-release"), b"release").unwrap();
    if !interrupt {
        assert!(
            original.wait().success(),
            "first accepted public turn failed after native release"
        );
        let records = original.records();
        assert_eq!(
            records
                .iter()
                .filter(|row| row["kind"] == "accepted")
                .count(),
            1
        );
        assert_public_turn_identity(records.last().unwrap(), "completed", host, attached);
        assert_eq!(records.last().unwrap()["turn_outcome"], "success");
    }
    let status = early_retry.unwrap_or_else(|| retry.wait());
    let records = retry.records();
    if status.success() {
        assert_public_turn_identity(records.last().unwrap(), "completed", host, attached);
        assert_eq!(records.last().unwrap()["turn_outcome"], "success");
    } else {
        assert!(!records
            .iter()
            .any(|row| row["kind"] == "completed" && row["turn_outcome"] == "success"));
    }
    for record in records.iter().filter(|row| row["kind"] == "accepted") {
        assert_public_turn_identity(record, "accepted", host, attached);
    }
    assert_eq!(public_request_identity(host).0, identity);
    assert_eq!(
        read_invocation_count(count),
        2,
        "exact concurrent or interrupted retry re-submitted native input"
    );
    assert_eq!(
        fs::read(fixture.join("fake-codex-memory-1.stdin")).unwrap(),
        first_input
    );
    assert_eq!(
        fs::read(fixture.join("fake-codex-memory-2.stdin")).unwrap(),
        accepted_input
    );
    assert!(!fixture.join("fake-codex-memory-3.args").exists());
    // The interrupted CLI may have released its request guard before the
    // native owner publishes terminal evidence. Wait on that owner journal.
    let intent_id = held_root["successor_transition_intent_map"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let settled_root = loop {
        let root = read_repl_authority_root(host.prefix);
        let state = &root["attach_public_inputs"][intent_id]["inputs"][request_id]["state"]["kind"];
        if state == "Completed" {
            break root;
        }
        assert_eq!(state, "NoReplay");
        assert!(
            Instant::now() < deadline,
            "accepted public input did not settle"
        );
        std::thread::sleep(Duration::from_millis(25));
    };
    let settled_journal = assert_public_attach_journal(
        &settled_root,
        host,
        attached,
        &[(request_id, HELD_PUBLIC_INPUT, Some(2))],
    );
    if interrupt {
        // The original client died and its retry was refused before settlement.
        // No exact observation acknowledges this coordination record: the
        // following distinct request must release it from checked HSA history.
        assert_eq!(public_request_identity(host), (identity.clone(), false));
    } else {
        let mut observe = PublicFixtureCommand::spawn(
            host,
            fixture,
            "observe-completed-public-turn",
            &held_turn_arguments(host),
        );
        assert!(
            observe.wait().success(),
            "completed exact Turn observation failed"
        );
        let observed = observe.records();
        assert_eq!(observed.len(), 1, "completed retry is response-only");
        assert_public_turn_identity(&observed[0], "completed", host, attached);
        assert_eq!(observed[0]["turn_outcome"], "success");
        assert_eq!(public_request_identity(host), (identity.clone(), true));
    }
    assert_eq!(read_invocation_count(count), 2);
    assert_eq!(
        assert_public_attach_journal(
            &read_repl_authority_root(host.prefix),
            host,
            attached,
            &[(request_id, HELD_PUBLIC_INPUT, Some(2))],
        ),
        settled_journal
    );

    // Releasing the completed exact request must allow the next distinct
    // public input, still on the same attached owner and native conversation.
    fs::remove_file(fixture.join("c36-public-hold")).unwrap();
    let remembered =
        fs::read_to_string(fixture.join("fake-codex-memory-thread-other.prompt")).unwrap();
    assert!(remembered.contains(HELD_PUBLIC_INPUT));
    let mut next = PublicFixtureCommand::spawn(
        host,
        fixture,
        "distinct-public-turn",
        &[
            "turn",
            "--session",
            &host.session,
            "--backend",
            "cli:codex-host",
            "--prompt",
            NEXT_PUBLIC_INPUT,
            "--json",
        ],
    );
    assert!(
        next.wait().success(),
        "distinct public Turn after checked settlement failed"
    );
    let records = next.records();
    assert_public_turn_identity(records.first().unwrap(), "accepted", host, attached);
    assert_public_turn_identity(records.last().unwrap(), "completed", host, attached);
    assert_eq!(records.last().unwrap()["turn_outcome"], "success");
    assert_eq!(
        records
            .iter()
            .filter(|record| record["kind"] == "accepted")
            .count(),
        1
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| record["kind"] == "completed")
            .count(),
        1
    );
    assert_native_prompt_recalled(&records, host, attached, "thread-other", &remembered);
    assert_eq!(read_invocation_count(count), 3);
    assert!(!fixture.join("fake-codex-memory-4.args").exists());
    let args = fs::read_to_string(fixture.join("fake-codex-memory-3.args")).unwrap();
    assert_eq!(args.lines().filter(|arg| *arg == "resume").count(), 1);
    assert!(args
        .lines()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|pair| pair == ["resume", "thread-other"]));
    let stdin = fs::read_to_string(fixture.join("fake-codex-memory-3.stdin")).unwrap();
    assert_eq!(stdin.matches(NEXT_PUBLIC_INPUT).count(), 1);
    assert!(!stdin.contains(HELD_PUBLIC_INPUT));
    assert_eq!(
        fs::read(fixture.join("fake-codex-memory-1.stdin")).unwrap(),
        first_input
    );
    assert_eq!(
        fs::read(fixture.join("fake-codex-memory-2.stdin")).unwrap(),
        accepted_input
    );
    let (next_identity, acknowledged) = public_request_identity(host);
    assert!(acknowledged);
    let next_request_id = next_identity["issuer_request_id"].as_str().unwrap();
    assert_ne!(next_request_id, request_id);
    let after = read_repl_authority_root(host.prefix);
    let journal = assert_public_attach_journal(
        &after,
        host,
        attached,
        &[
            (request_id, HELD_PUBLIC_INPUT, Some(2)),
            (next_request_id, NEXT_PUBLIC_INPUT, Some(3)),
        ],
    );
    assert_eq!(
        journal["inputs"][request_id],
        settled_journal["inputs"][request_id]
    );
    let current = &after["session_namespace_map"][&host.session]["value"];
    assert_eq!(current["lifecycle_posture"]["kind"], "ActiveAttached");
    for field in [
        "active_authoritative_participant_id",
        "authoritative_participant_lineage",
        "world_binding",
        "retained_worker_refs",
    ] {
        assert_eq!(current[field], attached[field]);
    }
}

fn exercise_stop_during_public_host_turn(host: &Host<'_>, count: &Path, attached: &Value) {
    let fixture = count.parent().unwrap();
    let mut turn = start_held_public_turn(host, count, attached);
    let (identity, acknowledged) = public_request_identity(host);
    assert!(!acknowledged);
    let request_id = identity["issuer_request_id"].as_str().unwrap();
    let held = read_repl_authority_root(host.prefix);
    let held_journal = assert_public_attach_journal(
        &held,
        host,
        attached,
        &[(request_id, HELD_PUBLIC_INPUT, None)],
    );
    let mut stop = PublicFixtureCommand::spawn(
        host,
        fixture,
        "held-public-stop",
        &["stop", "--session", &host.session, "--json"],
    );
    // With the script still held before its normal completed event, only the
    // real Stop owner can terminate the accepted native attempt and retire it.
    assert!(
        stop.wait().success(),
        "checked Host Stop failed during held native activity"
    );
    assert!(
        !turn.wait().success(),
        "interrupted native turn claimed successful completion"
    );
    assert!(!turn
        .records()
        .iter()
        .any(|row| row["kind"] == "completed" && row["turn_outcome"] == "success"));
    assert!(!fixture.join("c36-public-release").exists());
    assert_eq!(read_invocation_count(count), 2);
    assert!(!fixture.join("fake-codex-memory-3.args").exists());
    let after = read_repl_authority_root(host.prefix);
    assert_eq!(
        after["session_namespace_map"][&host.session]["value"]["lifecycle_posture"]["kind"],
        "Terminal"
    );
    assert_eq!(
        assert_public_attach_journal(
            &after,
            host,
            attached,
            &[(request_id, HELD_PUBLIC_INPUT, None)]
        ),
        held_journal,
        "Stop cannot refresh or replay accepted input whose native terminal was interrupted"
    );
    let mut retry = PublicFixtureCommand::spawn(
        host,
        fixture,
        "stopped-public-turn-retry",
        &held_turn_arguments(host),
    );
    assert!(!retry.wait().success(), "terminal Host accepted a retry");
    assert!(retry
        .records()
        .iter()
        .all(|row| row["kind"] != "accepted" && row["kind"] != "completed"));
    assert_eq!(read_invocation_count(count), 2);
    assert!(!fixture.join("fake-codex-memory-3.args").exists());
    let after_retry = read_repl_authority_root(host.prefix);
    assert_eq!(
        assert_public_attach_journal(
            &after_retry,
            host,
            attached,
            &[(request_id, HELD_PUBLIC_INPUT, None)]
        ),
        held_journal,
    );
    assert!(!Path::new("/sys/fs/cgroup/substrate")
        .join(&host.world)
        .exists());
}

fn verify_recovered_public_host_turn(
    host: &Host<'_>,
    count: &Path,
    initial: &Value,
    parked: &Value,
    attached: &Value,
    root: &Value,
) {
    use sha2::{Digest, Sha256};

    const BACKEND: &str = "cli:codex-host";
    const START_MARKER: &str = "start retained host runtime";
    const RECALL: &str = "C36_CONTROLLED_POST_ATTACH_RECALL";
    let participant = &attached["active_authoritative_participant_id"];
    let mut lineage = parked["authoritative_participant_lineage"]
        .as_array()
        .unwrap()
        .clone();
    lineage.push(participant.clone());
    assert_eq!(
        attached["authoritative_participant_lineage"],
        json!(lineage)
    );

    // The original registration and parked Start settlement establish the
    // native selector; an Attach intent carries no resume handle of its own.
    let source = &root["attached_repl_turns"][&host.session]["source"];
    let transactions = root["start_transaction_map"].as_object().unwrap();
    assert_eq!(transactions.len(), 1);
    let transaction = &transactions[source["transaction_id"].as_str().unwrap()];
    assert_eq!(transaction["orchestration_session_id"], host.session);
    assert_eq!(transaction["backend_id"], BACKEND);
    assert_eq!(
        transaction["authoritative_participant_id"],
        initial["active_authoritative_participant_id"]
    );
    let registration = &source["registration_ref"];
    let settlement = &transaction["state"]["value"]["settlement_ref"];
    assert_eq!(
        initial["internal_resume_handle_refs"],
        json!([registration])
    );
    assert_eq!(
        parked["internal_resume_handle_refs"],
        json!([registration, settlement])
    );
    assert_eq!(
        attached["internal_resume_handle_refs"],
        parked["internal_resume_handle_refs"]
    );
    let load_handle = |reference: &Value| {
        assert_eq!(reference["object_kind"]["kind"], "ResumeHandle");
        let version = reference["schema_version"].as_u64().unwrap();
        let ref_id = reference["ref_id"].as_str().unwrap();
        read_c3_terminal_retained_json(&host.prefix.join(format!(
            "authority-v1/objects/resume-handle/v{version}/{ref_id}.obj"
        )))
    };
    let original_registration = load_handle(registration);
    let original_settlement = load_handle(settlement);
    assert_eq!(original_registration["state"]["kind"], "Registered");
    assert_eq!(original_settlement["state"]["kind"], "Settled");
    let native_session = original_settlement["internal_uaa_session_id"]
        .as_str()
        .unwrap();
    assert_eq!(native_session, "thread-other");
    assert_eq!(
        original_registration["internal_uaa_session_id"],
        native_session
    );
    let mut digest = Sha256::new();
    digest.update(b"substrate.repl-attached.native-session.v1\0");
    digest.update(native_session.as_bytes());
    assert_eq!(
        source["native_session_sha256"],
        format!("{:x}", digest.finalize())
    );

    let fixture = count.parent().unwrap();
    let args = |invocation| fixture.join(format!("fake-codex-memory-{invocation}.args"));
    let stdin = |invocation| fixture.join(format!("fake-codex-memory-{invocation}.stdin"));
    let start_args = fs::read_to_string(args(1)).unwrap();
    let start_input = fs::read_to_string(stdin(1)).unwrap();
    assert!(!start_args.lines().any(|arg| arg == "resume"));
    assert!(start_input.contains(START_MARKER));
    let remembered =
        fs::read_to_string(fixture.join(format!("fake-codex-memory-{native_session}.prompt")))
            .unwrap();
    assert!(remembered.contains(START_MARKER));
    assert!(!remembered.contains(RECALL));

    let recall = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
        .args([
            "turn",
            "--session",
            &host.session,
            "--backend",
            BACKEND,
            "--prompt",
            RECALL,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        recall.stdout.len() <= 512 * 1024,
        "public recall output exceeded the fixture bound"
    );
    let records: Vec<Value> = std::str::from_utf8(&recall.stdout)
        .expect("public recall output must be UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("public recall output must be NDJSON"))
        .collect();
    if !recall.status.success() {
        let failure = records.iter().find(|row| row["kind"] == "failed");
        // Preserve only allowlisted structured diagnostics; never dump a
        // submitted prompt or an unchecked provider transcript on failure.
        let stage = failure
            .filter(|row| row["stage"] == "runtime")
            .map_or("other", |_| "runtime");
        let code = failure
            .filter(|row| row["error_code"] == "authority_refused")
            .map_or("other", |_| "authority_refused");
        let message = "selected ordinary private prompt requires guarded current-run submission";
        let diagnostic = failure
            .filter(|row| row["message"] == message)
            .map_or("unclassified public recall failure", |_| message);
        panic!("public recall after verified Attach exit={:?} launches={} stage={stage} code={code} message={diagnostic}", recall.status.code(), read_invocation_count(count));
    }
    assert_eq!(read_invocation_count(count), 2);
    assert_eq!(fs::read_to_string(args(1)).unwrap(), start_args);
    assert_eq!(fs::read_to_string(stdin(1)).unwrap(), start_input);
    let resume_args = fs::read_to_string(args(2)).unwrap();
    let resume_args = resume_args.lines().collect::<Vec<_>>();
    assert_eq!(
        resume_args.iter().filter(|arg| **arg == "resume").count(),
        1
    );
    assert!(resume_args
        .windows(2)
        .any(|pair| pair == ["resume", native_session]));
    let resume_input = fs::read_to_string(stdin(2)).unwrap();
    assert_eq!(resume_input.matches(RECALL).count(), 1);
    assert!(
        !resume_input.contains(START_MARKER),
        "recall must not replay the Start input"
    );

    for kind in ["accepted", "completed"] {
        let envelopes = records
            .iter()
            .filter(|row| row["kind"] == kind)
            .collect::<Vec<_>>();
        assert_eq!(envelopes.len(), 1, "one public {kind} envelope");
        let row = envelopes[0];
        assert_eq!(row["version"], 1);
        assert_eq!(row["action"], "turn");
        assert_eq!(row["orchestration_session_id"], host.session);
        assert_eq!(row["backend_id"], BACKEND);
        assert_eq!(&row["participant_id"], participant);
        if kind == "accepted" {
            assert_eq!(row["scope"], "host");
            assert_eq!(records.first(), Some(row));
        } else {
            assert_eq!(row["turn_outcome"], "success");
            assert_eq!(row["session_posture"], "active");
            assert_eq!(row["state"], "active");
            assert_eq!(records.last(), Some(row));
        }
    }
    assert!(!records.iter().any(|row| row["kind"] == "failed"));
    assert_native_prompt_recalled(&records, host, attached, native_session, &remembered);

    let after = read_repl_authority_root(host.prefix);
    let (identity, acknowledged) = public_request_identity(host);
    assert!(acknowledged);
    assert_public_attach_journal(
        &after,
        host,
        attached,
        &[(
            identity["issuer_request_id"].as_str().unwrap(),
            RECALL,
            Some(2),
        )],
    );
    let current = &after["session_namespace_map"][&host.session]["value"];
    assert_eq!(current["lifecycle_posture"]["kind"], "ActiveAttached");
    assert_eq!(&current["active_authoritative_participant_id"], participant);
    for field in [
        "authoritative_participant_lineage",
        "world_binding",
        "retained_worker_refs",
    ] {
        assert_eq!(current[field], attached[field]);
    }
    assert_eq!(
        after["start_transaction_map"],
        root["start_transaction_map"]
    );
    assert_eq!(
        after["attached_repl_turns"][&host.session]["source"],
        *source
    );
    assert_eq!(load_handle(registration), original_registration);
    assert_eq!(load_handle(settlement), original_settlement);
    let coordination = host
        .prefix
        .join("runtime-control/durable-start/public-successor-requests");
    let path = fs::read_dir(coordination)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .unwrap();
    let saved = fs::read(&path).unwrap();
    let late = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
        .args(["reattach", "--session", &host.session, "--json"])
        .output()
        .unwrap();
    assert!(!late.status.success());
    assert_eq!(
        fs::read(&path).unwrap(),
        saved,
        "failed observer must preserve completed request identity"
    );
    let retry = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
        .args([
            "turn",
            "--session",
            &host.session,
            "--backend",
            BACKEND,
            "--prompt",
            RECALL,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(retry.status.success());
    let retry_records: Vec<Value> = std::str::from_utf8(&retry.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(retry_records.len(), 1);
    assert_eq!(retry_records[0]["kind"], "completed");
    assert_eq!(public_request_identity(host).0, identity);
    assert_eq!(read_invocation_count(count), 2);
    assert_eq!(read_repl_authority_root(host.prefix), after);
    let template = fixture.join("unissued-observer-template.json");
    if template.exists() {
        let original: Value = serde_json::from_slice(&fs::read(template).unwrap()).unwrap();
        let mut rewritten = original.clone();
        rewritten["issuer_request_id"] = identity["issuer_request_id"].clone();
        for retained in [original, rewritten] {
            let bytes = serde_json::to_vec(&retained).unwrap();
            fs::write(&path, &bytes).unwrap();
            let denied =
                repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
                    .args([
                        "turn",
                        "--session",
                        &host.session,
                        "--backend",
                        BACKEND,
                        "--prompt",
                        RECALL,
                        "--json",
                    ])
                    .output()
                    .unwrap();
            assert!(
                !denied.status.success(),
                "uncertain observer history cannot replay completed input"
            );
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert_eq!(read_invocation_count(count), 2);
            assert_eq!(read_repl_authority_root(host.prefix), after);
            fs::write(&path, &saved).unwrap();
        }
    }
    eprintln!("C36 public recall succeeded with one input and original native selector");
}

// The REPL can exit before the Worker has published its result. Observe
// the accepted turn directly without initiating any further work.
fn wait_for_worker_delivery(host: &Host<'_>, receipt: &Value, auto: bool) -> Value {
    let supervisor = host
        .prefix
        .join("run/agent-hub/world-work-execution-supervisor-v1.json");
    let settlements = host
        .prefix
        .join("obligation-ledger")
        .join(&host.session)
        .join("auto-attach-settlements");
    let id = receipt["acceptance_record_id"].as_str().unwrap();
    let start = Instant::now();
    loop {
        let journal = read_c3_terminal_retained_json(&supervisor);
        let record = &journal["executions_by_acceptance_record_id"][id];
        assert!(record.is_object());
        assert!(
            record["interruption"].is_null(),
            "accepted Worker was interrupted"
        );
        if record["terminal"].is_object() {
            assert_eq!(record["terminal"]["exit_code"], 0);
            if !auto
                || (settlements.is_dir() && fs::read_dir(&settlements).unwrap().next().is_some())
            {
                eprintln!(
                    "C34 terminal received after exit_us={}",
                    start.elapsed().as_micros()
                );
                return record.clone();
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "delivery incomplete, terminal={} frames={} auto={auto}",
            record["terminal"].is_object(),
            record["journal"].as_array().map_or(0, Vec::len)
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn verify_disconnected_inbox(selected: &[&Value], dir: &Path, record: &Value, source: &str) {
    for n in selected {
        assert_eq!(n["review_state"], "unread");
        let row = read_c3_terminal_retained_json(
            &dir.join(format!("{}.json", n["obligation_id"].as_str().unwrap())),
        );
        let event = n.get("worker_event").unwrap_or(&n["terminal_event"]);
        assert_eq!(row["source_journal_event"]["event_id"], event["event_id"]);
        assert_eq!(
            row["source_journal_event"]["event_sequence"],
            event["event_sequence"]
        );
        assert_eq!(row["review_state"], n["review_state"]);
        eprintln!(
            "C34 row kind={} state={} attempts={}",
            row["kind"], row["attach_state"], row["attach_attempt_count"]
        );
    }
    assert!(selected.iter().any(|n| n["kind"] == "fork_recommendation"));
    assert!(selected.iter().any(
        |n| n["terminal_event"] == record["terminal"]["event_identity"]
            && n["accepted_work_identity"]["value"]["target_participant_id"] == source
    ));
}

fn recovered_host<'a>(host: &Host<'a>) -> Host<'a> {
    // The new owner has a new toolbox socket, obtained through the ordinary
    // fixture after its verified Attach.
    let sockets = fs::read_dir(host.socket.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "sock"))
        .collect::<Vec<_>>();
    assert_eq!(sockets.len(), 1);
    Host {
        project: host.project,
        prefix: host.prefix,
        session: host.session.clone(),
        world: host.world.clone(),
        generation: host.generation,
        socket: sockets[0].clone(),
    }
}

fn stop_recovered_workers(host: &Host<'_>, source: &str, second: Option<&str>) {
    // Only the test owner requests cleanup, after proving no Worker control
    // accompanied the Attach.
    let recovered = recovered_host(host);
    if let Some(other) = second {
        recovered.stop(other);
    }
    recovered.stop(source);
    let stop = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
        .args(["stop", "--session", &host.session, "--json"])
        .output()
        .unwrap();
    assert!(
        stop.status.success(),
        "{}",
        String::from_utf8_lossy(&stop.stderr)
    );
    assert_eq!(
        read_repl_authority_root(host.prefix)["session_namespace_map"][&host.session]["value"]
            ["lifecycle_posture"]["kind"],
        "Terminal"
    );
    assert!(!Path::new("/sys/fs/cgroup/substrate")
        .join(&host.world)
        .exists());
}
