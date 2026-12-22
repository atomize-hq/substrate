//! Fresh CLI processes read a private, authenticated World without a display cache.
use super::*;
use std::collections::BTreeMap;

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_inbox_reconstruction() {
    exercise_fork("recovery");
}

pub(super) fn exercise_inbox_reconstruction(host: &Host<'_>, source: &str) {
    let acceptances = host
        .prefix
        .join("obligation-ledger")
        .join(&host.session)
        .join("acceptances");
    let display = host
        .prefix
        .join("run/agent-hub/sessions")
        .join(&host.session)
        .join("inbox");
    let rows = || {
        let mut rows = BTreeMap::new();
        for acceptance in fs::read_dir(&acceptances).unwrap() {
            let dir = acceptance.unwrap().path().join("obligations");
            for file in fs::read_dir(dir).unwrap() {
                let path = file.unwrap().path();
                let bytes = fs::read(&path).unwrap();
                let row: Value = serde_json::from_slice(&bytes).unwrap();
                let id = row["obligation_id"].as_str().unwrap().to_owned();
                assert_eq!(
                    path.file_name().unwrap().to_str().unwrap(),
                    format!("{id}.json")
                );
                assert!(rows.insert(id, (path, bytes, row)).is_none());
            }
        }
        rows
    };
    let check = |count| {
        let before = rows();
        assert_eq!(before.len(), count);
        assert!(!display.exists());
        let first = host.inbox();
        assert_eq!(first, host.inbox());
        let notices = first["notices"].as_array().unwrap();
        assert_eq!(notices.len(), count);
        for (id, (_, _, row)) in &before {
            let notice = notices.iter().find(|n| n["obligation_id"] == *id).unwrap();
            for key in ["kind", "review_state", "summary"] {
                assert_eq!(notice[key], row[key]);
            }
            let event = &row["source_journal_event"];
            assert_eq!(
                notice["acceptance_record_id"],
                event["acceptance_record_id"]
            );
            let identity = notice
                .get("worker_event")
                .unwrap_or(&notice["terminal_event"]);
            assert_eq!(identity["event_id"], event["event_id"]);
            assert_eq!(identity["event_sequence"], event["event_sequence"]);
        }
        assert_eq!(before, rows());
        assert!(!display.exists());
    };

    // A real accepted Task without a terminal is a legitimate empty inbox.
    // A Worker can publish while that Task is still outstanding.
    let task = host.call(
        "run_world_task",
        json!({"target_backend_id":"cli:codex-world","payload":{"prompt":"TASK_ONE"}}),
    );
    assert_eq!(task["state"], "accepted");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !host.project.join("TASK_ONE").exists() {
        assert!(
            Instant::now() < deadline,
            "Task did not reach the loopback provider"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(host.inbox()["notices"], json!([]));
    host.turn(source, "SOURCE_AGAIN", "SEPARATE_SOURCE");
    assert_eq!(host.inbox()["notices"].as_array().unwrap().len(), 1);
    fs::write(host.project.join("release-tasks"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let inspected = host.call(
            "inspect_world_worker",
            json!({"task_run_id":task["task_run_id"],"payload":{}}),
        );
        if inspected["terminal"].is_object() {
            assert_eq!(inspected["terminal"]["result_class"], "completed");
            break;
        }
        assert!(Instant::now() < deadline, "Task never completed");
        std::thread::sleep(Duration::from_millis(100));
    }
    check(2);
    let spawn = || {
        let prompt = format!("remember MEMENTO{}", uuid::Uuid::new_v4().simple());
        let result = host.call(
            "spawn_world_worker",
            json!({"target_backend_id":"cli:codex-world","payload":{"prompt":prompt}}),
        );
        result["participant_id"].as_str().unwrap().to_owned()
    };
    let second = spawn();
    host.turn(&second, "PROPOSE_ONCE", "PROPOSALS_SUBMITTED");
    check(5);
    host.stop(source);
    let third = spawn();
    host.turn(&third, "PROPOSE_ONCE", "PROPOSALS_SUBMITTED");
    check(8);

    let original = rows();
    let launches = fs::read(host.project.join("launch.jsonl")).unwrap();

    // Supply settled and acknowledged snapshots independently of the
    // CLI. Only the projection is under test, never an approval or Fork.
    let mut requests = original
        .values()
        .filter(|(_, _, row)| row["kind"] == "fork_request");
    let acknowledged = requests.next().unwrap();
    let resolved = requests.next().unwrap();
    let dismissed = original
        .values()
        .find(|(_, _, row)| row["kind"] == "fork_recommendation")
        .unwrap();
    for ((path, _, record), review) in [
        (acknowledged, "acknowledged"),
        (resolved, "resolved"),
        (dismissed, "dismissed"),
    ] {
        let mut updated = record.clone();
        updated["review_state"] = json!(review);
        if review != "acknowledged" {
            updated["state"] = json!("resolved");
            updated["resolved_at"] = record["updated_at"].clone();
            updated["attention_required"] = json!(false);
        }
        fs::write(path, serde_json::to_vec_pretty(&updated).unwrap()).unwrap();
    }
    check(8);
    let reviewed = rows();
    assert_eq!(
        reviewed
            .values()
            .filter(|(_, _, r)| r["attention_required"] == true)
            .count(),
        1
    );
    assert_eq!(
        reviewed[acknowledged.2["obligation_id"].as_str().unwrap()].2["attention_required"],
        true
    );

    // Simulate missing evidence only inside this disposable fixture. The
    // reader may neither recreate the record nor return a successful subset.
    let completion = original
        .values()
        .find(|(_, _, row)| row["kind"] == "result_available")
        .unwrap();
    for path in [&acknowledged.0, &resolved.0, &completion.0, &acceptances] {
        let held = host.project.join("held-obligation");
        fs::rename(path, &held).unwrap();
        let result = repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
            .args(["inbox", "--session", &host.session, "--json"])
            .output();
        let repaired = path.exists();
        fs::rename(&held, path).unwrap();
        assert!(!repaired);
        let result = result.unwrap();
        assert!(
            !result.status.success(),
            "partial inbox reported as complete"
        );
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("World inbox incomplete"),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(rows(), reviewed);
    }
    // A stale copy must not supply the review decision of a missing C1 row.
    let query = || {
        repl_agent_command(host.project, host.prefix.parent().unwrap(), host.prefix)
            .args(["inbox", "--session", &host.session, "--json"])
            .output()
            .unwrap()
    };
    let mut accepted = Vec::new();
    let canonical = &resolved.0;
    let restored = fs::read(canonical).unwrap();
    let legacy = display.parent().unwrap().join("obligations");
    let mut created = Vec::new();
    for dir in legacy.ancestors().take_while(|p| !p.exists()) {
        created.push(dir.to_owned());
    }
    fs::create_dir_all(&legacy).unwrap();
    for (case, copy) in [
        ("legacy", legacy.join(canonical.file_name().unwrap())),
        ("misnamed", canonical.with_file_name("other.json")),
    ] {
        assert!(!copy.exists());
        fs::remove_file(canonical).unwrap();
        fs::write(&copy, &resolved.1).unwrap();
        let result = query();
        assert!(!canonical.exists());
        assert_eq!(fs::read(&copy).unwrap(), resolved.1);
        fs::remove_file(copy).unwrap();
        for dir in created.drain(..) {
            fs::remove_dir(dir).unwrap();
        }
        fs::write(canonical, &restored).unwrap();
        if result.status.success() || !result.stdout.is_empty() {
            accepted.push(case);
        } else {
            let diagnostic = String::from_utf8_lossy(&result.stderr);
            assert!(
                diagnostic.contains("World inbox incomplete")
                    || (case == "legacy" && diagnostic.contains("legacy state is incompatible")),
                "{case}: {diagnostic}"
            );
        }
    }
    for (case, replacement) in [("absent", None), ("reopened", Some(json!("unread")))] {
        let mut row: Value = serde_json::from_slice(&restored).unwrap();
        row.as_object_mut().unwrap().remove("review_state");
        if let Some(value) = replacement {
            row["review_state"] = value;
        }
        let bytes = serde_json::to_vec_pretty(&row).unwrap();
        fs::write(canonical, &bytes).unwrap();
        let result = query();
        assert_eq!(fs::read(canonical).unwrap(), bytes);
        fs::write(canonical, &restored).unwrap();
        if result.status.success() || !result.stdout.is_empty() {
            accepted.push(case);
        } else {
            let diagnostic = String::from_utf8_lossy(&result.stderr);
            assert!(
                diagnostic.contains("World inbox incomplete")
                    || (case == "legacy" && diagnostic.contains("legacy state is incompatible")),
                "{case}: {diagnostic}"
            );
        }
    }
    assert!(
        accepted.is_empty(),
        "unverified reviews returned for {accepted:?}"
    );
    assert_eq!(rows(), reviewed);
    check(8);
    for (path, bytes, _) in [acknowledged, resolved, dismissed] {
        fs::write(path, bytes).unwrap();
    }
    assert_eq!(rows(), original);
    check(8);
    assert_eq!(
        fs::read(host.project.join("launch.jsonl")).unwrap(),
        launches
    );
    host.stop(&second);
    host.stop(&third);
}
