use super::*;

fn rules(yaml: &str) -> Rules {
    serde_yaml::from_str(yaml).unwrap()
}

#[test]
fn test_continuation_policy_ceiling() {
    use Trigger::*;
    let off = Rules::default();
    assert_eq!(off.resolve(None, None).unwrap().trigger, InboxOnly);
    assert!(off
        .resolve(Some(&rules("mode: on_completion")), None)
        .is_err());
    let global =
        rules("mode: host_directed\nallowed: [attention_required, on_failure]\nmax_turns: 3");
    assert_eq!(global.resolve(None, None).unwrap().trigger, InboxOnly);
    assert!(global.resolve(None, Some(OnCompletion)).is_err());
    assert_eq!(
        global.resolve(None, Some(OnFailure)).unwrap().trigger,
        OnFailure
    );
    let local = rules("mode: on_failure\nmax_turns: 1\nbatch_ms: 0");
    assert_eq!(
        global.resolve(Some(&local), None).unwrap(),
        Grant {
            trigger: OnFailure,
            batch_ms: 0,
            max_turns: 1
        }
    );
    assert!(global
        .resolve(Some(&local), Some(AttentionRequired))
        .is_err());
    assert!(global.resolve(Some(&rules("max_turns: 4")), None).is_err());
}

#[test]
fn test_continuation_deadline() {
    let mut ready = vec![Ready::fixture("one", 10, false)];
    assert_eq!(select_batch(&ready, 0, 10, 500).len(), 1);
    assert!(select_batch(&ready, 1, 509, 500).is_empty());
    ready.push(Ready::fixture("two", 400, false));
    assert_eq!(select_batch(&ready, 1, 510, 500).len(), 2);
    assert_eq!(select_batch(&ready, 0, 401, 500).len(), 2);
    assert_eq!(select_batch(&ready, 1, 401, 0).len(), 1);
    ready.push(Ready::fixture("urgent", 403, true));
    assert_eq!(select_batch(&ready, 1, 403, 500)[0].id, "urgent");
}
impl Ready {
    fn fixture(id: &str, at: i64, urgent: bool) -> Self {
        Self {
            id: id.into(),
            receipt: format!("work-{id}"),
            at,
            urgent,
            data: serde_json::Value::Null,
        }
    }
}
#[test]
fn test_continuation_budget() {
    let mut journal = Journal::default();
    let a = Ready::fixture("a", 0, false);
    let b = Ready::fixture("b", 0, false);
    journal.claim(&[&a], 2, false).unwrap();
    let mut restart: Journal =
        serde_json::from_slice(&serde_json::to_vec(&journal).unwrap()).unwrap();
    assert!(restart.claim(&[&a], 2, false).is_err());
    assert!(restart.claim(&[&b], 2, false).is_err());
    restart.turns[0].status = Status::Completed;
    assert!(restart.claim(&[&b], 1, false).is_err());
    restart.claim(&[&b], 2, true).unwrap();
    assert!(restart.claim(&[&b], 2, false).is_err());
}

#[test]
fn test_continuation_trigger_matrix() {
    use Trigger::*;
    for trigger in [
        InboxOnly,
        AttentionRequired,
        OnFailure,
        OnCompletion,
        HostDirected,
    ] {
        assert_eq!(trigger.accepts(Some(0), false), trigger == OnCompletion);
        assert_eq!(
            trigger.accepts(Some(19), false),
            matches!(trigger, OnCompletion | OnFailure)
        );
        assert_eq!(trigger.accepts(None, true), trigger == AttentionRequired);
        assert!(
            !trigger.accepts(None, false),
            "no Stop, idle or uncertain trigger"
        );
    }
}

#[test]
fn test_continuation_durable_claims() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let q = Queue {
        dir: temp.path().join("claims"),
        scope: "a".repeat(64),
        home: temp.path().into(),
        workspace: temp.path().join("work"),
    };
    let a = Ready::fixture("a", 500, false);
    let b = Ready::fixture("b", 520, false);
    q.with_journal(true, |j| {
        j.first_ready.insert(a.id.clone(), a.at);
        Ok(())
    })?;
    let lease = q.turn_lock()?.unwrap();
    assert!(q.manual_host_turn().is_err());
    drop(lease);
    let manual = q.manual_host_turn()?.unwrap();
    assert!(q.turn_lock()?.is_none());
    drop(manual);
    // Restart after scheduling, then lose the reply after the no-replay barrier.
    q.with_journal(false, |j| {
        assert_eq!(j.first_ready[&a.id], 500);
        j.claim(&[&a, &b], 1, false)?;
        Ok(())
    })?;
    q.with_journal(false, |j| {
        assert_eq!(j.turns[0].events.len(), 2);
        assert_eq!(j.consecutive, 1);
        assert!(j.claim(&[&a], 2, false).is_err());
        assert!(j
            .claim(&[&Ready::fixture("c", 530, false)], 2, false)
            .is_err());
        Ok(())
    })?;
    let mut bytes: serde_json::Value = serde_json::from_slice(&fs::read(q.path("json"))?)?;
    bytes[0]["turns"] = serde_json::json!([]);
    fs::write(q.path("json"), serde_json::to_vec(&bytes)?)?;
    assert!(q.with_journal(false, |_| Ok(())).is_err());
    Ok(())
}

#[test]
fn test_continuation_revocation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let work = home.join("workspace");
    fs::create_dir_all(work.join(".substrate"))?;
    let file = home.join(POLICY);
    let local = work.join(".substrate").join(POLICY);
    fs::write(&file, "mode: on_completion\nmax_turns: 2")?;
    let grant = continuation_policy(home, &work, None)?;
    fs::write(&local, "mode: on_failure\nmax_turns: 1")?;
    assert_ne!(
        continuation_policy(home, &work, None)?.trigger,
        grant.trigger
    );
    fs::write(&local, "mode: on_completion\nmax_turns: 12")?;
    assert!(continuation_policy(home, &work, None).is_err());
    fs::remove_file(file)?;
    assert!(continuation_policy(home, &work, None).is_err());
    fs::remove_file(local)?;
    assert_eq!(
        continuation_policy(home, &work, None)?.trigger,
        Trigger::InboxOnly
    );
    Ok(())
}

#[test]
fn test_continuation_scheduling() {
    let mut state = Journal::default();
    let a = Ready::fixture("a", 100, false);
    let b = Ready::fixture("b", 110, false);
    let c = Ready::fixture("c", 120, false);
    for item in [&a, &b, &c] {
        let mut grant = Rules::default().resolve(None, None).unwrap();
        grant.trigger = if item.id == "c" {
            Trigger::OnFailure
        } else {
            Trigger::OnCompletion
        };
        state.assignments.insert(
            item.receipt.clone(),
            Binding {
                request: item.id.clone(),
                caller: "owner".into(),
                choice: None,
                grant,
            },
        );
    }
    let mut view = Snapshot {
        ready: vec![a.clone()],
        pending: BTreeSet::from([b.receipt.clone(), c.receipt.clone()]),
    };
    assert!(state.due_group(&mut view, 101).is_empty());
    // The compatible peer stops. An idle worker or an incompatible
    // assignment cannot keep the last eligible result waiting.
    view.pending.remove(&b.receipt);
    assert_eq!(state.due_group(&mut view, 102)[0].id, a.id);
    // A manual inspection won the race before scheduling.
    state.manual.insert(a.receipt.clone());
    assert!(state.due_group(&mut view, 103).is_empty());
    // Stop does not trigger a review. The next checked receipt is distinct.
    view.pending.clear();
    assert!(state.due_group(&mut view, 104).is_empty());
    view.ready.push(b);
    assert_eq!(state.due_group(&mut view, 111)[0].id, "b");
}

#[test]
fn test_parked_urgent_review() -> Result<()> {
    // Reopen the same durable scope a parked watcher uses. A compatible
    // pending peer for each trigger must delay only the routine group.
    let tmp = tempfile::tempdir()?;
    let q = Queue {
        dir: tmp.path().join("claims"),
        scope: "b".repeat(64),
        home: tmp.path().into(),
        workspace: tmp.path().join("project"),
    };
    let mut view = Snapshot::default();
    q.with_journal(true, |state| {
        for (id, urgent) in [("routine", false), ("attention", true)] {
            let item = Ready::fixture(id, if urgent { 101 } else { 100 }, urgent);
            let binding = Binding {
                request: id.into(),
                caller: "owner".into(),
                choice: None,
                grant: Grant {
                    trigger: if urgent {
                        Trigger::AttentionRequired
                    } else {
                        Trigger::OnCompletion
                    },
                    batch_ms: 5000,
                    max_turns: 2,
                },
            };
            let peer = format!("peer-{id}");
            state.assignments.insert(
                peer.clone(),
                Binding {
                    request: peer.clone(),
                    ..binding.clone()
                },
            );
            view.pending.insert(peer);
            state.assignments.insert(item.receipt.clone(), binding);
            view.ready.push(item);
        }
        Ok(())
    })?;
    q.with_journal(false, |state| {
        let group = state.due_group(&mut view, 101);
        assert_eq!(group.len(), 1);
        assert_eq!(group[0].id, "attention");
        state.claim(&group, 2, false)?;
        assert_eq!(state.first_ready["routine"], 100);
        Ok(())
    })
}
