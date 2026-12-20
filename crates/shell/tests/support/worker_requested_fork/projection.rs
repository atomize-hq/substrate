//! Offline experiment for one authenticated ordinary session. Only the fixture
//! issues operations. Nothing here authorizes a request, publishes state or
//! replaces a physical check. The observer keeps every original record.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

type Rows = BTreeMap<String, Value>;

#[derive(Clone, Default, PartialEq)]
struct Evidence {
    // Includes the untouched Spawn, lifecycle, issuers, transfers, high water
    // marks, headers and seals. Split only the three growing collections.
    rest: Value,
    forks: Rows,
    stops: Rows,
    receivers: Rows,
}

fn take_rows(value: Option<&mut Value>) -> Rows {
    value.map_or_else(Rows::new, |value| {
        std::mem::take(value.as_object_mut().unwrap())
            .into_iter()
            .collect()
    })
}

impl Evidence {
    fn read(host: &Host<'_>) -> (Self, u64) {
        let file = host
            .prefix
            .join("authority-v1/retained-worker-admission-v1/registry-v1.json");
        let mut rest = read_c3_terminal_retained_json(&file);
        let mut take_session = |name: &str| {
            take_rows(
                rest.get_mut(name)
                    .map(|v| &mut v["body"]["records_by_session"][&host.session]),
            )
        };
        let forks = take_session("ordinary_forks_v1");
        let stops = take_session("ordinary_stops_v1");
        let receivers = take_rows(
            rest.get_mut("ordinary_bootstrap_receivers_v1")
                .map(|v| &mut v["body"]["by_activation"]),
        );
        (
            Self {
                rest,
                forks,
                stops,
                receivers,
            },
            file.metadata().unwrap().len(),
        )
    }

    // Independent full reconstruction from the original rows, including
    // stopped parents. A pending Stop is deliberately absent from 'closed'.
    fn rebuild(&self, session: &str) -> Index {
        let mut index = Index::default();
        for (id, spawn) in self.rest["records_by_session"][session]
            .as_object()
            .unwrap()
        {
            assert_eq!(spawn["retained_participant_id"], *id);
            assert_eq!(spawn["orchestration_session_id"], session);
            assert_eq!(spawn["max_live_retained_workers"], 6);
            if !matches!(
                spawn["state"]["state"].as_str().unwrap(),
                "terminal"
                    | "rejected_before_registration"
                    | "cancelled_before_registration"
                    | "cancelled_before_transport"
            ) {
                index.active.insert(id.clone());
            }
        }
        for (id, record) in &self.forks {
            let a = &record["activation"];
            assert_eq!(a["retained_participant_id"], *id);
            assert_eq!(a["orchestration_session_id"], session);
            assert_eq!(record["max_live_retained_workers"], 6);
            assert_eq!(
                self.receivers[a["activation_id"].as_str().unwrap()]["activation"],
                *a
            );
            let parent = a["source_participant_id"].as_str().unwrap();
            assert!(
                self.forks.contains_key(parent)
                    || self.rest["records_by_session"][session][parent].is_object()
            );
            assert!(index.active.insert(id.clone()));
            assert!(index
                .requests
                .insert(a["request_id"].as_str().unwrap().to_owned(), id.clone())
                .is_none());
            index.parents.insert(id.clone(), parent.to_owned());
        }
        for (id, stop) in &self.stops {
            let request = &stop["request"];
            assert_eq!(request["target_participant_id"], *id);
            if !stop["acknowledgment"].is_null() {
                assert_eq!(stop["acknowledgment"]["request"], *request);
                assert!(stop["completed_at"].is_string());
                index.active.remove(id);
            }
        }
        index
    }
}

#[derive(Clone, Default, PartialEq)]
struct Index {
    active: BTreeSet<String>,
    parents: BTreeMap<String, String>,
    requests: BTreeMap<String, String>,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Shadow {
    evidence: Evidence,
    index: Index,
}

impl Shadow {
    pub(super) fn start(host: &Host<'_>, source: &str) -> Self {
        let (evidence, _) = Evidence::read(host);
        let index = evidence.rebuild(&host.session);
        assert_eq!(index.active, BTreeSet::from([source.to_owned()]));
        Self { evidence, index }
    }

    fn agrees(&self, original: &Evidence, session: &str) -> bool {
        self.evidence == *original && self.index == original.rebuild(session)
    }

    // Exact replay includes the original descriptor, policy and ownership.
    // A missing index entry is never evidence that the request is new.
    fn retry(&self, original: &Value) -> Option<&Value> {
        let request = original["activation"]["request_id"].as_str()?;
        let id = self.index.requests.get(request)?;
        self.evidence.forks.get(id).filter(|row| *row == original)
    }

    pub(super) fn fork(&mut self, host: &Host<'_>, parent: &str, child: &str) {
        self.observe(host, child, Some(parent));
    }

    pub(super) fn stop(&mut self, host: &Host<'_>, id: &str) {
        self.observe(host, id, None);
    }

    fn observe(&mut self, host: &Host<'_>, id: &str, parent: Option<&str>) {
        let start = Instant::now();
        let (next, bytes) = Evidence::read(host);
        let read_us = start.elapsed().as_micros();
        let depth = self.evidence.stops.len();
        let start = Instant::now();
        let mut changes = vec![&next.rest];
        self.evidence.rest = next.rest.clone();
        if let Some(parent) = parent {
            assert!(self.index.active.contains(parent));
            assert!(self.index.active.len() < 6);
            let record = &next.forks[id];
            let a = &record["activation"];
            let receiver = a["activation_id"].as_str().unwrap();
            let request = a["request_id"].as_str().unwrap();
            assert_eq!(a["source_participant_id"], parent);
            assert!(self.index.active.insert(id.to_owned()));
            assert!(self
                .index
                .parents
                .insert(id.to_owned(), parent.to_owned())
                .is_none());
            assert!(self
                .index
                .requests
                .insert(request.to_owned(), id.to_owned())
                .is_none());
            assert!(self
                .evidence
                .forks
                .insert(id.to_owned(), record.clone())
                .is_none());
            assert!(self
                .evidence
                .receivers
                .insert(receiver.to_owned(), next.receivers[receiver].clone())
                .is_none());
            changes.extend([record, &next.receivers[receiver]]);
        } else {
            // host.stop already checked the typed acknowledgment, target and
            // physical World generation. Never credit a second release.
            assert!(self.index.active.remove(id));
            assert!(self
                .evidence
                .stops
                .insert(id.to_owned(), next.stops[id].clone())
                .is_none());
            changes.push(&next.stops[id]);
        }
        let update_us = start.elapsed().as_micros();
        let start = Instant::now();
        let fresh = next.rebuild(&host.session);
        let rebuild_us = start.elapsed().as_micros();
        let start = Instant::now();
        assert!(self.index == fresh && self.evidence == next);
        let compare_us = start.elapsed().as_micros();
        let delta = serde_json::to_vec(&changes).unwrap().len();
        let op = if parent.is_some() { "fork" } else { "stop" };
        eprintln!("PROJECTION {op} depth={depth} bytes={bytes} changed_json={delta} read_us={read_us} update_us={update_us} rebuild_us={rebuild_us} compare_us={compare_us}");
    }
}

pub(super) fn lineage(host: &Host<'_>, source: &str) {
    let mut shadow = Shadow::start(host, source);
    let fork = |s: &mut Shadow, parent: &str| {
        let reply = host.call(
            "fork_world_worker",
            json!({"participant_id":parent,"payload":{"prompt":"CHILD_FIRST"}}),
        );
        let child = reply["participant_id"].as_str().unwrap().to_owned();
        s.fork(host, parent, &child);
        child
    };
    let first = fork(&mut shadow, source);
    let other = fork(&mut shadow, source);
    let nested = fork(&mut shadow, &first);
    host.stop(&first);
    shadow.stop(host, &first);
    let leaf = fork(&mut shadow, &nested);
    let (original, _) = Evidence::read(host);
    let row = &original.forks[&first];
    check_replay(row, &original.forks[&other]);
    let request = row["activation"]["request_id"].as_str().unwrap();
    assert!(shadow.retry(row).is_some());
    let mut broken = shadow.clone();
    broken.index.requests.remove(request);
    assert!(!broken.agrees(&original, &host.session));
    assert!(broken.retry(row).is_none());
    let mut substituted = row.clone();
    substituted["descriptor"]["binary_path"] = "/different/codex".into();
    assert!(substituted != *row);
    assert!(shadow.retry(&substituted).is_none());
    broken = shadow.clone();
    broken.evidence.forks.remove(&other);
    assert!(!broken.agrees(&original, &host.session));
    assert!(shadow.agrees(&original, &host.session));
    for id in [source, &other, &nested, &leaf] {
        host.stop(id);
        shadow.stop(host, id);
    }
    assert!(shadow.index.active.is_empty());
}

// Synthetic cuts inside one operation. The observer above sees settled
// snapshots only. This model takes the bindings from that fixture and
// exercises the intermediate cuts without disturbing the real installation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Reserved,
    Transferred,
    NativeUnknown,
    Registered,
    PendingStop,
    Retired,
}

#[derive(Clone, PartialEq)]
struct Change<'a> {
    prior: usize,
    phase: Phase,
    binding: &'a Value,
}

#[derive(Clone, Default, PartialEq)]
struct Checkpoint<'a> {
    receipts: Vec<Change<'a>>,
    occupied: bool,
    releases: usize,
}

impl<'a> Checkpoint<'a> {
    fn apply(&mut self, entry: Change<'a>) -> Result<usize, ()> {
        use Phase::*;
        if let Some(accepted) = self.receipts.get(entry.prior) {
            return (accepted == &entry).then_some(entry.prior + 1).ok_or(());
        }
        if entry.prior != self.receipts.len()
            || self
                .receipts
                .first()
                .is_some_and(|c| c.binding != entry.binding)
        {
            return Err(());
        }
        match (self.receipts.last().map(|c| c.phase), entry.phase) {
            (None, Reserved) => self.occupied = true,
            (Some(Reserved), Transferred)
            | (Some(Transferred), NativeUnknown)
            | (Some(NativeUnknown), Registered)
            | (Some(Registered), PendingStop) => {}
            (Some(PendingStop), Retired) => {
                self.occupied = false;
                self.releases += 1;
            }
            _ => return Err(()),
        }
        self.receipts.push(entry);
        Ok(self.receipts.len())
    }
}

fn check_replay(binding: &Value, other: &Value) {
    use Phase::*;
    let mut checkpoint = Checkpoint::default();
    let mut journal = Vec::new();
    for (prior, phase) in [
        Reserved,
        Transferred,
        NativeUnknown,
        Registered,
        PendingStop,
        Retired,
    ]
    .into_iter()
    .enumerate()
    {
        let change = Change {
            prior,
            phase,
            binding,
        };
        let before = checkpoint.clone();
        journal.push(change.clone());
        let result = checkpoint.apply(change.clone()).unwrap();
        assert_eq!(result, prior + 1);
        // Rebuild occupancy independently by counting reservation and
        // settlement evidence. A transfer cannot take a second slot.
        let issued = journal.iter().filter(|e| e.phase == Reserved).count();
        let released = journal.iter().filter(|e| e.phase == Retired).count();
        assert_eq!(usize::from(checkpoint.occupied), issued - released);
        assert_eq!(checkpoint.releases, released);
        // Crash on either side of checkpoint publication before the old
        // journal is removed. Exact receipts survive without another effect.
        for mut recovered in [before, checkpoint.clone()] {
            for event in &journal {
                assert_eq!(recovered.apply(event.clone()), Ok(event.prior + 1));
            }
            assert!(recovered == checkpoint);
        }
        let mut stale = checkpoint.clone();
        assert!(stale
            .apply(Change {
                binding: other,
                ..change.clone()
            })
            .is_err());
        assert!(stale
            .apply(Change {
                prior: prior + 2,
                ..change.clone()
            })
            .is_err());
        if phase != PendingStop {
            assert!(stale
                .apply(Change {
                    prior: prior + 1,
                    phase: Retired,
                    ..change
                })
                .is_err());
        }
        assert!(stale == checkpoint);
    }
}
