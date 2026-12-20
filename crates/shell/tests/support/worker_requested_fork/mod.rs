//! Run each ignored test in a fresh authenticated Linux installation fixture.
//! The supervisor provisions /h, a private World Service, cgroup and loopback-only
//! network, plus a verified Codex 0.156.1 CLI and helper under /bin-fixture/pinned.
//! No installed service, account credentials or external provider are needed.
use super::*;
use serde_json::json;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::process::{Child, Command, Stdio};
use transport_api_types::{
    OrdinaryRetainedWorkerStopAcknowledgmentV1, OrdinaryRetainedWorkerStopRequestV1,
    RetainedBootstrapCompletionV1, RetainedForkBootstrapCompletionV1,
};

#[test]
#[ignore = "requires private authenticated Linux installation and pinned Codex 0.156.1"]
#[serial]
fn test_immediate_child() {
    exercise_fork("immediate");
}

#[test]
#[ignore = "requires private authenticated Linux installation and pinned Codex 0.156.1"]
#[serial]
fn test_failed_child() {
    exercise_fork("fail");
}

#[test]
#[ignore = "requires private authenticated Linux installation and pinned Codex 0.156.1"]
#[serial]
fn test_delayed_child() {
    exercise_fork("delay");
}

#[test]
#[ignore = "requires private authenticated Linux installation and pinned Codex 0.156.1"]
#[serial]
fn test_interrupted_child() {
    exercise_fork("interrupt");
}

struct Provider(Child);

impl Drop for Provider {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn prepare(project: &Path, prefix: &Path, mode: &str) -> (Provider, PathBuf) {
    assert!(prefix.canonicalize().unwrap().starts_with("/h/.runtime"));
    assert_eq!(
        fs::read_to_string("/proc/self/cgroup").unwrap().trim(),
        "0::/manager"
    );
    assert!(Path::new("/run/test-install-witness.sock").exists());
    for name in ["codex", "codex-code-mode-host"] {
        assert!(Path::new("/bin-fixture/pinned").join(name).is_file());
    }
    let mut provider = Provider(
        Command::new("python3")
            .args(["-B", "-c", include_str!("responses.py"), mode])
            .current_dir(project)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = provider.0.stdout.take().unwrap();
    let port = BufReader::new(stdout)
        .lines()
        .next()
        .unwrap()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let member = prefix.join("worker.py");
    fs::write(
        &member,
        include_str!("worker.py").replace("__PORT__", &port.to_string()),
    )
    .unwrap();
    let (host, count) =
        write_fake_codex_script_with_prompt_memory_and_clean_park(project.parent().unwrap());
    let script = fs::read_to_string(&host)
        .unwrap()
        .replacen(
            "#!/bin/sh\n",
            r#"#!/bin/sh
printf '%s\n' "$SUBSTRATE_AGENT_TOOLBOX_ENDPOINT" > "${0%/*}/fake-claude-toolbox-endpoint"
"#,
            1,
        )
        .replace("thread-test", "thread-other");
    fs::write(&host, script).unwrap();
    write_codex_host_and_world_member_runtime_world_config(prefix, &host, &member, "auto_restart");
    writeln!(
        fs::OpenOptions::new()
            .append(true)
            .open(prefix.join("config.yaml"))
            .unwrap(),
        "  toolbox:\n    enabled: true\n    bind:\n      transport: uds"
    )
    .unwrap();
    update_fixture_policy(prefix, |p| {
        let dispatch = &mut p["agents"]["world_dispatch"];
        for name in [
            "inspect_world_worker",
            "stop_world_worker",
            "fork_world_worker",
        ] {
            dispatch["allowed_actions"]
                .as_sequence_mut()
                .unwrap()
                .push(name.into());
        }
        dispatch["fork"]["requests_allowed"] = true.into();
        dispatch["fork"]["recommendations_allowed"] = true.into();
        dispatch["max_live_retained_workers"] = 2.into();
    });
    admit_native_host_fixture(prefix, CODEX_HOST_AND_WORLD);
    (provider, count)
}

struct Host<'a> {
    project: &'a Path,
    prefix: &'a Path,
    socket: PathBuf,
    session: String,
    world: String,
    generation: u64,
}

impl Host<'_> {
    fn registry(&self, key: &str) -> Value {
        let registry = read_c3_terminal_retained_json(
            &self
                .prefix
                .join("authority-v1/retained-worker-admission-v1/registry-v1.json"),
        );
        registry[key]["body"]["records_by_session"][&self.session].clone()
    }

    fn inbox(&self) -> Value {
        let output = repl_agent_command(self.project, self.prefix.parent().unwrap(), self.prefix)
            .args(["inbox", "--session", &self.session, "--json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let inbox: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(inbox["orchestration_session_id"], self.session);
        inbox
    }

    // Keep this exact socket across registration. A new Host turn would hide a stale episode.
    fn request(&self, tool: &str, args: Value) -> Value {
        let mut stream = UnixStream::connect(&self.socket).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(135)))
            .unwrap();
        writeln!(
            stream,
            "{}",
            json!({
                "version": 1, "tool_name": tool, "tool_call_id": uuid::Uuid::new_v4().to_string(),
                "arguments": args
            })
        )
        .unwrap();
        for line in BufReader::new(stream).lines() {
            let frame: Value = serde_json::from_str(&line.unwrap()).unwrap();
            if frame["frame_kind"] == "result" {
                return frame;
            }
        }
        panic!("missing {tool} result")
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        let frame = self.request(tool, args);
        assert_eq!(frame["ok"], true, "{tool}: {}", frame["error"]);
        frame["outcome"].clone()
    }

    fn turn(&self, participant: &str, prompt: &str, answer: &str) -> Value {
        let receipt = self.call(
            "continue_world_worker",
            json!({
                "participant_id": participant, "payload": {"prompt": prompt}
            }),
        );
        assert_eq!(receipt["target_participant_id"], participant);
        let exact = json!({
            "target_kind": "accepted_retained_turn", "acceptance_record_id": receipt["acceptance_record_id"],
            "active_run_id": receipt["active_run_id"], "message_id": receipt["message_id"],
            "target_participant_id": participant
        });
        let deadline = Instant::now() + Duration::from_secs(75);
        loop {
            assert!(Instant::now() < deadline, "no terminal for {prompt}");
            std::thread::sleep(Duration::from_millis(500));
            let result = self.call(
                "inspect_world_worker",
                json!({"exact_target":exact,"payload":{}}),
            );
            if result["terminal"].is_object() {
                assert_eq!(result["terminal"]["result_class"], "completed");
                assert_eq!(result["result"]["text"].as_str().unwrap().trim(), answer);
                return receipt;
            }
        }
    }

    fn stop(&self, participant: &str) {
        let result = self.call(
            "stop_world_worker",
            json!({"participant_id":participant,"payload":{}}),
        );
        assert_eq!(result["participant_id"], participant);
        assert_eq!(result["closeout"]["participant_state"], "stopped");
        let record = &self.registry("ordinary_stops_v1")[participant];
        let request: OrdinaryRetainedWorkerStopRequestV1 =
            serde_json::from_value(record["request"].clone()).unwrap();
        let ack: OrdinaryRetainedWorkerStopAcknowledgmentV1 =
            serde_json::from_value(record["acknowledgment"].clone()).unwrap();
        ack.validate(&request).unwrap();
        assert_eq!(request.target_participant_id, participant);
        assert_eq!(request.world_id, self.world);
        assert_eq!(request.world_generation, self.generation);
    }

    fn fork(
        &self,
        source: &str,
        proposal: &Value,
        mode: &str,
    ) -> Option<(String, RetainedForkBootstrapCompletionV1)> {
        let inbox = self.inbox();
        check_worker_fork_notices(&inbox, proposal);
        let notices = inbox["notices"].as_array().unwrap();
        let obligation = |kind: &str| {
            let notice = notices.iter().find(|n| n["kind"] == kind).unwrap();
            assert_eq!(notice["review_state"], "unread");
            assert_eq!(
                notice["accepted_work_identity"]["value"]["target_participant_id"],
                source
            );
            notice["obligation_id"].as_str().unwrap()
        };
        let request = obligation("fork_request");
        let recommendation = obligation("fork_recommendation");
        let args = |id: &str| {
            json!({
                "participant_id":source, "payload":{"prompt":"CHILD_FIRST"}, "fork_obligation_id":id
            })
        };
        let ledger = self
            .prefix
            .join("obligation-ledger")
            .join(&self.session)
            .join("acceptances")
            .join(proposal["acceptance_record_id"].as_str().unwrap())
            .join("obligations");
        let row = |id: &str| read_c3_terminal_retained_json(&ledger.join(format!("{id}.json")));
        let initial = row(request);
        assert_eq!(initial["review_state"], "unread");
        assert_eq!(initial["attention_required"], true);
        let passive = row(recommendation);
        assert_eq!(passive["review_state"], "unread");
        let no_child = || {
            assert_eq!(row(request), initial);
            assert_eq!(row(recommendation), passive);
            let forks = self.registry("ordinary_forks_v1");
            assert!(forks.is_null() || forks.as_object().unwrap().is_empty());
            assert_eq!(
                read_c3_live_fork_native_log(&self.project.join("launch.jsonl")).len(),
                2
            );
        };
        no_child();
        let bad = format!("obl_c1_{}", "0".repeat(64));
        for id in [bad.as_str(), recommendation] {
            let refusal = self.request("fork_world_worker", args(id));
            assert_eq!(refusal["ok"], false, "unexpected Fork for {id}");
            if id == bad {
                assert!(refusal["error"]
                    .as_str()
                    .unwrap()
                    .contains("exact worker Fork obligation absent"));
            }
            no_child();
        }

        // The public projection can discover valid content under a different
        // basename. Only the canonical request may authorize a native claim.
        let original = ledger.join(format!("{request}.json"));
        let renamed = ledger.join("misplaced.json");
        // Looking only at the canonical path would miss a second copy of the
        // same obligation. Reject ambiguity before any native child exists.
        fs::copy(&original, &renamed).unwrap();
        let duplicate = self.request("fork_world_worker", args(request));
        fs::remove_file(&renamed).unwrap();
        assert_eq!(duplicate["ok"], false);
        assert!(duplicate["error"]
            .as_str()
            .unwrap()
            .contains("duplicate orchestration obligation identity"));
        no_child();

        fs::rename(&original, &renamed).unwrap();
        let refused = self.request("fork_world_worker", args(request));
        fs::rename(&renamed, &original).unwrap();
        assert_eq!(refused["ok"], false);
        assert!(refused["error"]
            .as_str()
            .unwrap()
            .contains("canonical worker Fork request"));
        no_child();

        if mode == "fail" {
            let failure = self.request("fork_world_worker", args(request));
            assert_eq!(failure["ok"], false);
            assert!(failure["error"]
                .as_str()
                .unwrap()
                .contains("without a ready registered child"));
            let initial_forks = self.registry("ordinary_forks_v1");
            assert_eq!(initial_forks.as_object().unwrap().len(), 1);
            let child = initial_forks.as_object().unwrap().values().next().unwrap();
            assert!(child["completion"].is_null() && child["registration"].is_null());
            assert_eq!(row(request), initial);
            assert_eq!(row(recommendation), passive);
            let retry = self.request("fork_world_worker", args(request));
            assert_eq!(retry["ok"], false);
            assert!(retry["error"]
                .as_str()
                .unwrap()
                .contains("will not be redelivered"));
            assert_eq!(initial_forks, self.registry("ordinary_forks_v1"));
            assert_eq!(row(request), initial);
            assert_eq!(row(recommendation), passive);
            let native = read_c3_live_fork_native_log(&self.project.join("launch.jsonl"));
            assert_eq!(native.iter().filter(|v| v["kind"] == "fork").count(), 1);

            return None;
        }
        let invoke = || self.call("fork_world_worker", args(request));
        let result = if matches!(mode, "delay" | "interrupt") {
            std::thread::scope(|scope| {
                let pending = scope.spawn(|| self.request("fork_world_worker", args(request)));
                let deadline = Instant::now() + Duration::from_secs(75);
                while !self.project.join("held").exists() {
                    assert!(
                        Instant::now() < deadline && !pending.is_finished(),
                        "Fork returned before child hold"
                    );
                    std::thread::sleep(Duration::from_millis(20));
                }
                let forks = self.registry("ordinary_forks_v1");
                let records = forks.as_object().unwrap();
                assert_eq!(records.len(), 1);
                let child = records.values().next().unwrap();
                assert!(child["completion"].is_null() && child["registration"].is_null());
                assert_eq!(row(request), initial);
                assert_eq!(row(recommendation), passive);
                // Simulate losing the review write after admission without disturbing
                // either the receipt, the native child or the authority store.
                let held = self.project.parent().unwrap().join("held-request");
                if mode == "interrupt" {
                    fs::rename(&original, &held).unwrap();
                }
                let early = pending.is_finished();
                fs::write(self.project.join("release"), "").unwrap();
                assert!(!early, "Toolbox success preceded checked child completion");
                let frame = pending.join().unwrap();
                if mode == "interrupt" {
                    fs::rename(&held, &original).unwrap();
                    assert_eq!(frame["ok"], false);
                    let registered = self.registry("ordinary_forks_v1");
                    let record = &registered[records.keys().next().unwrap()];
                    assert!(record["registration"]["registration_id"].is_string());
                    let error = frame["error"].as_str().unwrap();
                    assert!(
                        error.contains("review settlement is unconfirmed"),
                        "{error}"
                    );
                    assert!(error.contains(records.keys().next().unwrap()));
                    assert_eq!(row(request), initial);
                    assert_eq!(row(recommendation), passive);
                    let repaired = invoke();
                    assert_eq!(self.registry("ordinary_forks_v1"), registered);
                    repaired
                } else {
                    assert_eq!(frame["ok"], true, "{}", frame["error"]);
                    frame["outcome"].clone()
                }
            })
        } else {
            invoke()
        };

        // Snapshot immediately, with no retry, wait for registration, or fresh Host call.
        let forks = self.registry("ordinary_forks_v1");
        assert_eq!(forks.as_object().unwrap().len(), 1);
        let id = result["participant_id"].as_str().unwrap();
        assert_ne!(id, source);
        assert_eq!(result["source_participant_id"], source);
        assert_eq!(result["orchestration_session_id"], self.session);
        assert_eq!(result["world_id"], self.world);
        assert_eq!(result["world_generation"], self.generation);
        assert_eq!(
            result["request_id"],
            format!("fork-from-obligation-{request}")
        );
        let child = &forks[id];
        let report: RetainedForkBootstrapCompletionV1 =
            serde_json::from_value(child["completion"]["report"].clone())
                .expect("advertised child must have checked native completion");
        report.validate().unwrap();
        assert!(
            child["registration"]["registration_id"].is_string(),
            "advertised unregistered child"
        );
        let authority = read_repl_authority_root(self.prefix);
        let population = authority["current_v31"]["population"].as_object().unwrap();
        assert_eq!(population.len(), 2);
        let registered = population
            .values()
            .find(|v| v["retained_participant_id"] == id)
            .unwrap();
        assert_eq!(
            registered["registration_id"],
            child["registration"]["registration_id"]
        );
        assert_eq!(
            registered["retained_worker_ref"],
            child["registration"]["retained_worker_ref"]
        );
        assert_eq!(child["activation"]["source_participant_id"], source);
        assert_eq!(child["activation"]["request_id"], result["request_id"]);
        assert_eq!(
            child["activation"]["target_world"],
            json!({"world_id": self.world, "world_generation": self.generation})
        );
        let resolved = row(request);
        assert_eq!(resolved["state"], "resolved");
        assert_eq!(resolved["review_state"], "resolved");
        assert_eq!(resolved["attention_required"], false);
        assert_eq!(resolved["attach_state"], "superseded");
        assert_eq!(row(recommendation), passive);
        // A duplicate Host decision can only read the same committed child.
        let duplicate = invoke();
        assert_eq!(duplicate["participant_id"], id);
        assert_eq!(duplicate["request_id"], result["request_id"]);
        let mut wrong_source = args(request);
        wrong_source["participant_id"] = id.into();
        assert_eq!(self.request("fork_world_worker", wrong_source)["ok"], false);
        assert_eq!(self.registry("ordinary_forks_v1"), forks);
        assert_eq!(row(request), resolved);
        assert_eq!(row(recommendation), passive);
        Some((id.to_owned(), report))
    }
}

fn check_journals(host: &Host<'_>, turns: [(&Value, &str); 3]) {
    let inbox = host.inbox();
    let notices = inbox["notices"].as_array().unwrap();
    assert_eq!(notices.len(), 5);
    for (kind, state) in [
        ("fork_request", "resolved"),
        ("fork_recommendation", "unread"),
    ] {
        let notice = notices.iter().find(|n| n["kind"] == kind).unwrap();
        assert_eq!(notice["review_state"], state);
        assert_eq!(
            notice["acceptance_record_id"],
            turns[0].0["acceptance_record_id"]
        );
    }
    let supervisor = read_c3_terminal_retained_json(
        &host
            .prefix
            .join("run/agent-hub/world-work-execution-supervisor-v1.json"),
    );
    let records = supervisor["executions_by_acceptance_record_id"]
        .as_object()
        .unwrap();
    assert_eq!(records.len(), turns.len());
    let mut receipts = std::collections::BTreeSet::new();
    for (receipt, answer) in turns {
        let key = receipt["acceptance_record_id"].as_str().unwrap();
        assert!(receipts.insert(key));
        let notice = notices
            .iter()
            .find(|n| n["acceptance_record_id"] == key && n["terminal_event"].is_object())
            .unwrap();
        assert_eq!(
            notice["accepted_work_identity"]["value"]["target_participant_id"],
            receipt["target_participant_id"]
        );
        let record = &records[key];
        assert_eq!(
            record["terminal"]["event_identity"],
            notice["terminal_event"]
        );
        assert_eq!(record["terminal"]["exit_code"], 0);
        let mut matches = record["journal"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event_identity"] == notice["answer_event"]);
        let bytes: Vec<u8> =
            serde_json::from_value(matches.next().unwrap()["canonical_ndjson_bytes"].clone())
                .unwrap();
        assert!(matches.next().is_none());
        let event: Value = serde_json::from_slice(&bytes).unwrap();
        let text = &event["event"]["data"]["uaa_event"]["completed_agent_message"]["text"];
        assert_eq!(text.as_str().unwrap().trim(), answer);
    }
}

fn exercise_fork(mode: &str) {
    let temp = repl_fixture_dir("substrate-repl-continuation-");
    let home = temp.path().join("home");
    let prefix = home.join(".substrate");
    let project = temp.path().join("worker");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&prefix).unwrap();
    fs::write(prefix.join("trace.jsonl"), "").unwrap();
    write_profile(&project);
    let (_provider, count) = prepare(&project, &prefix, mode);
    let mut scoped = ScopedLiveTaskRepl(Some(PtyRepl::spawn(
        &project,
        &home,
        &prefix,
        Path::new("/run/substrate.sock"),
        &[],
        &["--world"],
    )));
    let repl = scoped.0.as_mut().unwrap();
    repl.wait_for_output("Substrate v", Duration::from_secs(20))
        .unwrap();
    repl.wait_for_prompt(Duration::from_secs(5)).unwrap();
    let prompts = repl.output_string().matches("substrate> ").count();
    repl.send_line("printf 'AUTO_WORLD='; /bin/cat /proc/self/cgroup");
    repl.wait_for_output("AUTO_WORLD=0::/substrate/", Duration::from_secs(15))
        .unwrap();
    wait_for_c3_terminal_member_prompt(repl, prompts);
    launch_host_runtime_via_targeted_turn(repl, "cli:codex-host");
    let session = load_single_orchestration_session_id(&prefix);
    let (_, world, generation) = repl_world_bound_host_caller(&prefix, &session, "cli:codex-host");
    let socket = toolbox_transport_path_for_home(&prefix, &session);
    wait_for_socket_path(&socket, Duration::from_secs(5));
    let metadata = fs::symlink_metadata(&socket).unwrap();
    assert!(metadata.file_type().is_socket());
    assert_eq!(metadata.uid(), fs::metadata(&prefix).unwrap().uid());
    assert_eq!(metadata.mode() & 0o777, 0o600);
    let deadline = Instant::now() + Duration::from_secs(20);
    while read_repl_authority_root(&prefix)["attached_repl_turns"]
        .get(&session)
        .is_none()
    {
        assert!(Instant::now() < deadline, "Host turn was not persisted");
        std::thread::sleep(Duration::from_millis(50));
    }
    let marker = format!("MEMENTO{}", uuid::Uuid::new_v4().simple());
    repl.send_line(&format!("::cli:codex-world remember {marker}"));
    repl.wait_for_output(
        "world-scoped member session is ready via retained attached control ownership",
        Duration::from_secs(80),
    )
    .unwrap_or_else(|err| panic!("{err:?}: {}", repl.output_string()));
    let source = read_c3_terminal_retained_member(&prefix, &session);
    let src = source["registration"]["retained_participant_id"]
        .as_str()
        .unwrap();
    let bootstrap: RetainedBootstrapCompletionV1 =
        serde_json::from_value(source["completion"]["completion"].clone()).unwrap();
    bootstrap.validate().unwrap();
    let host = Host {
        project: &project,
        prefix: &prefix,
        socket,
        world,
        session,
        generation,
    };
    let proposal = host.turn(src, "PROPOSE_ONCE", "PROPOSALS_SUBMITTED");
    let Some((child, report)) = host.fork(src, &proposal, mode) else {
        host.stop(src);
        let mut repl = scoped.0.take().unwrap();
        repl.send_line("exit");
        let (status, output) = repl.shutdown_graceful(Duration::from_secs(35));
        assert_eq!(status, 0, "{output}");
        assert!(!Path::new("/sys/fs/cgroup/substrate")
            .join(&host.world)
            .exists());
        return;
    };
    let source_id = &bootstrap.observation().native_session_id;
    let child_id = &report.observation().native_session_id;
    assert_ne!(child_id, source_id);
    assert_eq!(&report.provenance().source_native_session_id, source_id);
    assert_eq!(
        report.provenance().source_runtime,
        bootstrap.observation().runtime
    );
    assert_eq!(
        &report.provenance().transferred_child_native_session_id,
        child_id
    );
    let child_turn = host.turn(&child, "CHILD_AGAIN", &marker);
    host.stop(&child);
    let source_turn = host.turn(src, "SOURCE_AGAIN", "SEPARATE_SOURCE");
    host.stop(src);
    check_journals(
        &host,
        [
            (&proposal, "PROPOSALS_SUBMITTED"),
            (&child_turn, &marker),
            (&source_turn, "SEPARATE_SOURCE"),
        ],
    );
    let launches = read_c3_live_fork_native_log(&project.join("launch.jsonl"));
    assert_eq!(
        launches
            .iter()
            .map(|v| v["kind"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["start", "resume", "fork", "resume", "resume"]
    );
    for launch in &launches {
        assert_eq!(launch["cgroup"], format!("0::/substrate/{}", host.world));
    }
    for (index, id) in [(1, source_id), (3, child_id), (4, source_id)] {
        assert_eq!(launches[index]["selector"], *id);
    }
    assert_eq!(read_invocation_count(&count), 1);
    let mut repl = scoped.0.take().unwrap();
    repl.send_line("exit");
    let (status, output) = repl.shutdown_graceful(Duration::from_secs(35));
    assert_eq!(status, 0, "{output}");
    assert_eq!(
        read_repl_authority_root(&prefix)["session_namespace_map"][&host.session]["value"]
            ["lifecycle_posture"]["kind"],
        "Terminal"
    );
    assert!(!Path::new("/sys/fs/cgroup/substrate")
        .join(&host.world)
        .exists());
}
