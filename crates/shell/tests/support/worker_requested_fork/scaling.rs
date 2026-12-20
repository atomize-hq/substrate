//! Run each scenario in its own private installation. Record times without
//! imposing hardware-specific deadlines on otherwise valid operations.
use super::*;

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_stopped_history() {
    exercise_fork("history");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_live_siblings() {
    exercise_fork("siblings");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_mixed_dispatch() {
    exercise_fork("mixed");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture"]
#[serial]
fn test_mixed_control() {
    exercise_fork("mixed_control");
}

#[test]
#[ignore = "requires the authenticated Linux loopback fixture, 101 Fork and Stop pairs"]
#[serial]
fn test_long_stopped_history() {
    exercise_fork("long_history");
}

#[test]
#[ignore = "offline projection over 101 authenticated Fork and Stop pairs"]
#[serial]
fn test_projection_history() {
    exercise_fork("projection");
}

#[test]
#[ignore = "offline projection over authenticated retained ancestry"]
#[serial]
fn test_projection_lineage() {
    exercise_fork("lineage");
}

fn measure<T>(action: &str, retained: usize, stopped: usize, operation: impl FnOnce() -> T) -> T {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let start = Instant::now();
    let result = operation();
    eprintln!(
        "SCALE {action} retained={retained} stopped={stopped} at_ns={at} elapsed_us={}",
        start.elapsed().as_micros()
    );
    result
}

pub(super) fn exercise(host: &Host<'_>, source: &str, mode: &str) {
    if matches!(mode, "mixed" | "mixed_control") {
        mixed(host, source, mode == "mixed");
        return;
    }
    host.turn(source, "SOURCE_AGAIN", "SEPARATE_SOURCE");
    if mode == "lineage" {
        projection::lineage(host, source);
        return;
    }
    let mut shadow = (mode == "projection").then(|| projection::Shadow::start(host, source));
    let history = mode != "siblings";
    let count = match mode {
        "long_history" | "projection" => 101,
        "history" => 21,
        "siblings" => 5,
        _ => unreachable!(),
    };
    let mut live = vec![source.to_owned()];
    for n in 0..count {
        let stopped = if history { n } else { 0 };
        let args = json!({"participant_id":source, "payload":{"prompt":"CHILD_FIRST"}});
        let reply = measure("direct", live.len(), stopped, || {
            host.call("fork_world_worker", args)
        });
        let child = checked_child(host, source, &reply);
        assert_eq!(
            host.registry("ordinary_forks_v1")
                .as_object()
                .unwrap()
                .len(),
            n + 1
        );
        if history {
            if let Some(shadow) = &mut shadow {
                shadow.fork(host, source, &child);
            }
            measure("stop", 2, n, || host.stop(&child));
            if let Some(shadow) = &mut shadow {
                shadow.stop(host, &child);
            }
        } else {
            live.push(child);
        }
    }
    for id in live.iter().rev() {
        host.stop(id);
        if let Some(shadow) = &mut shadow {
            shadow.stop(host, id);
        }
    }
}

fn checked_child(host: &Host<'_>, source: &str, reply: &Value) -> String {
    let id = reply["participant_id"].as_str().unwrap();
    assert_ne!(id, source);
    assert_eq!(reply["source_participant_id"], source);
    let record = &host.registry("ordinary_forks_v1")[id];
    let report: RetainedForkBootstrapCompletionV1 =
        serde_json::from_value(record["completion"]["report"].clone()).unwrap();
    report.validate().unwrap();
    assert!(record["registration"]["registration_id"].is_string());
    id.to_owned()
}

fn mixed(host: &Host<'_>, source: &str, with_tasks: bool) {
    let mut live = vec![source.to_owned()];
    let fresh =
        |prompt: &str| json!({"target_backend_id":"cli:codex-world","payload":{"prompt":prompt}});
    for _ in 0..2 {
        let args = fresh(&format!(
            "remember MEMENTO{}",
            uuid::Uuid::new_v4().simple()
        ));
        let reply = measure("spawn", live.len(), 0, || {
            host.call("spawn_world_worker", args)
        });
        let worker = reply["participant_id"].as_str().unwrap().to_owned();
        assert!(!live.contains(&worker));
        live.push(worker);
    }
    for i in 0..2 {
        let parent = &live[i];
        let receipt = measure("proposal_turn", live.len(), 0, || {
            host.turn(parent, "PROPOSE_ONCE", "PROPOSALS_SUBMITTED")
        });
        let inbox = host.inbox();
        let requests: Vec<_> = inbox["notices"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|notice| {
                notice["kind"] == "fork_request"
                    && notice["acceptance_record_id"] == receipt["acceptance_record_id"]
                    && notice["accepted_work_identity"]["value"]["target_participant_id"] == *parent
            })
            .collect();
        assert_eq!(requests.len(), 1);
        let obligation = requests[0]["obligation_id"].as_str().unwrap();
        let args = json!({"participant_id":parent,"payload":{"prompt":"CHILD_FIRST"},"fork_obligation_id":obligation});
        let reply = measure("approve", live.len(), 0, || {
            host.call("fork_world_worker", args)
        });
        assert_eq!(
            reply["request_id"],
            format!("fork-from-obligation-{obligation}")
        );
        let child = checked_child(host, parent, &reply);
        assert!(host.inbox()["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["obligation_id"] == obligation && n["review_state"] == "resolved"));
        live.push(child);
    }
    let tasks = if with_tasks {
        hold_tasks(host, live.len())
    } else {
        Vec::new()
    };
    let label = if with_tasks {
        "direct_with_tasks"
    } else {
        "direct_control"
    };
    let args = json!({"participant_id":live[2],"payload":{"prompt":"CHILD_FIRST"}});
    let reply = measure(label, live.len(), 0, || {
        host.call("fork_world_worker", args)
    });
    live.push(checked_child(host, &live[2], &reply));
    fs::write(host.project.join("release-tasks"), "").unwrap();
    for id in tasks {
        let start = Instant::now();
        loop {
            let reply = host.call(
                "inspect_world_worker",
                json!({"task_run_id":id,"payload":{}}),
            );
            assert_eq!(reply["task_run_id"], id);
            if reply["terminal"].is_object() {
                assert_eq!(reply["terminal"]["result_class"], "completed");
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    for id in live.iter().rev() {
        host.stop(id);
    }
}

fn hold_tasks(host: &Host<'_>, retained: usize) -> Vec<String> {
    let fresh =
        |prompt: &str| json!({"target_backend_id":"cli:codex-world","payload":{"prompt":prompt}});
    let mut tasks = Vec::new();
    for prompt in ["TASK_ONE", "TASK_TWO"] {
        let reply = measure("task_to_provider", retained, 0, || {
            let reply = measure("task_accept", retained, 0, || {
                host.call("run_world_task", fresh(prompt))
            });
            assert_eq!(reply["state"], "accepted");
            let start = Instant::now();
            while !host.project.join(prompt).exists() {
                assert!(start.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(10));
            }
            reply
        });
        tasks.push(reply["task_run_id"].as_str().unwrap().to_owned());
    }
    assert_ne!(tasks[0], tasks[1]);
    tasks
}
