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
    );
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
    assert_eq!(intent["input_handoff"]["kind"], "NotApplicable");
    assert!(intent["transition_input_ref"].is_null());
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
    stop_recovered_workers(host, source, second.as_deref());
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

fn stop_recovered_workers(host: &Host<'_>, source: &str, second: Option<&str>) {
    // Only the test owner requests cleanup, after proving no Worker control
    // accompanied the Attach. The new owner has a new toolbox socket.
    let sockets = fs::read_dir(host.socket.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "sock"))
        .collect::<Vec<_>>();
    assert_eq!(sockets.len(), 1);
    let recovered = Host {
        project: host.project,
        prefix: host.prefix,
        session: host.session.clone(),
        world: host.world.clone(),
        generation: host.generation,
        socket: sockets[0].clone(),
    };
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
    assert!(!Path::new("/sys/fs/cgroup/substrate")
        .join(&host.world)
        .exists());
}
