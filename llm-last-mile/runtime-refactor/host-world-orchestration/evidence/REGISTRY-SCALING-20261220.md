# Registry scaling and architecture investigation

**Recommendation.** Optimize encoding and decoding in the existing V1
format first, preserving every validation. Profile the other authority
reads in parallel. At 100 prior Stops the standalone Fork took 10.04 s.
The diagnostic run attributed about 45% of its Fork time to decoding
and seal checks. A format migration would need to address more of the
remaining work to justify its cost.

[Measurements](#one-source-up-to-100-checked-stops) · [Authority requirements](#which-reads-need-history) · [Plan](#proposed-implementation-order) · [Targets](#proposed-performance-gates)

## One source, up to 100 checked Stops

Each row measures the next Direct Fork and its checked Stop in seconds.
The standalone columns show one clean installation on its own. The
last two columns are the means of two clean installations run alongside
the diagnostic build. The same release artifacts and fixture were used
in both schedules.

| Earlier Stops | Standalone Fork | Standalone Stop | Concurrent Fork | Concurrent Stop |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 0.71 | 0.10 | 1.12 | 0.17 |
| 10 | 1.37 | 0.31 | 2.18 | 0.51 |
| 20 | 2.10 | 0.54 | 3.50 | 0.92 |
| 25 | 2.45 | 0.65 | 4.23 | 1.21 |
| 50 | 4.95 | 1.27 | 9.44 | 2.64 |
| 75 | 7.25 | 1.92 | 13.93 | 4.03 |
| 100 | 10.04 | 2.75 | 12.48 | 3.66 |

The fall from 75 to 100 in the concurrent runs coincided with a large
drop in background load. The one-minute system load average went from
about 30 near 75 to about 9 at the end. Both installations shared this
change in conditions even though their CPU assignments differed. The standalone
repeat used the first installation's CPU set later. It still had outliers,
including a 13.56 s Fork at 65 between 6.70 and 6.44 s observations. All
samples are retained. Use the standalone series for a less busy reference,
and the instrumented series for attribution within that run. Neither is a
universal latency prediction.


### Where the time goes

The timing build observed exactly **53 full admission decodes, 54 committed-key
checks and six publications** in every Direct Fork. Stops consistently had 17
decodes, 19 checks and two publications. The counts match the [short-history
profile](REGISTRY-SEALS-20261220.md#what-the-counters-mean). More history
increases the work inside these calls. It does not add validation calls to
this path.

| Prior Stops | Fork registry input, MB | Decode, s | Verify, s | Share of timed Fork | Share of timed Stop |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 1.11 | 0.029 | 0.026 | 4.8% | 18.4% |
| 20 | 29.77 | 0.696 | 0.658 | 38.5% | 52.0% |
| 25 | 36.93 | 0.913 | 0.905 | 42.1% | 54.3% |
| 50 | 72.73 | 2.026 | 2.150 | 44.0% | 57.0% |
| 75 | 108.52 | 3.071 | 3.317 | 45.3% | 56.8% |
| 100 | 144.32 | 2.748 | 2.937 | 45.0% | 54.9% |

At 100 Stops, 5.685 of 12.640 seconds in the diagnostic Fork were in
these two components. Input volume counts bytes repeatedly processed in
memory. It is neither the file size nor measured disk traffic. Parsing
took 0.338 s, typed decoding 1.039 s and exact re-encoding and comparison
1.369 s. Within verification, encoding took 2.624 s (89%). Do not add the
nested encoding time again. The checked Stop spent 1.883 of 3.430 seconds
in the two components.

The rest of the Fork also grows. Partitioning elapsed time by the
[owned lock](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/trusted_fs.rs)
intervals shows why a codec change alone is unlikely to solve this.

| Timed Fork, non-overlapping seconds | Fresh | 25 Stops | 50 Stops | 100 Stops |
| --- | ---: | ---: | ---: | ---: |
| Registry decoding and committed-key checks | 0.054 | 1.818 | 4.176 | 5.685 |
| Other time within the 38 lock intervals containing these calls | 0.086 | 0.690 | 1.665 | 2.637 |
| Remaining time within 482 other owned lock intervals | 0.626 | 1.375 | 3.100 | 3.775 |
| Outside these measurements | 0.362 | 0.436 | 0.558 | 0.544 |

The rows take precedence from top to bottom when intervals overlap. Calls
were assigned to guards using process, thread and time containment. Only
complete intervals inside the operation were included. Guards lasted from
acquisition to drop. These figures **do not measure waiting for the lock**.
The two groups had the same counts at all 101 depths. At depth 100 the
other group included 291 captured reads, 190 semantic transactions and
one direct inbox scope. A single admission guard lasted up to 574 ms
during that Fork and 589 ms during Stop. Attribute the work inside those
guards before attempting to merge observations or extend lock lifetimes.

As a sensitivity check, keeping just the two named component costs at
their fresh values while holding everything else fixed would still leave
about **7.01 seconds** of the deep Fork and **1.58 seconds** of Stop.
This arithmetic is not a forecast. Real checks cannot be removed and a
different representation could also affect work in other rows.

### What grew on disk

After 100 checked Stops the first clean registry was 2,715,825 bytes,
compared with 41,268 after one. The average increase was 27,016 bytes
per stopped child. Compact JSON lengths summed over each selected
top-level field explain the increase. At each sample the compact full
JSON length matched the file length. Field lengths are for sizing only.

| Field | Bytes after 100 | Share | Added bytes per child, rounded |
| --- | ---: | ---: | ---: |
| Fork records | 1,313,626 | 48.4% | 13,133 |
| Stop records | 1,024,930 | 37.7% | 10,246 |
| Bootstrap receivers | 367,870 | 13.5% | 3,637 |
| Other contents including indexes, source and lifecycle | 9,399 | 0.3% | 0 |

The Stop record retains bootstrap evidence and the accepted-work cut.
The Fork keeps activation, transport, completion and registration. A
storage prototype should measure how much immutable evidence can be
referenced once while preserving the original exact content. Replacing a
historical value with a reference to a mutable current Worker would break
that property.

### Reproduction and limits

The canonical checkout was `/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap` at `76bfb81bf`.
Production code matched `962d7efe6`. All product binaries were reused
unchanged from the [decoding and seal investigation](REGISTRY-SEALS-20261220.md).
The private [fixture](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs)
copy changed the history loop from 21 to 101 and added size observations
after selected Stops, outside timed calls. The outer test watchdog was
extended. No application timeout or authority behavior changed.

Each Linux installation used a new authenticated home, World Service,
pinned Codex 0.156.1 pair and isolated loopback Responses provider.
The source remained live. Each child had to report the expected source,
validate its bootstrap completion, register and pass checked Stop. The
driver checked the growing child count. It stopped the source and required
the Host to finish and the World cgroup to disappear.

Two clean installations and one timing build ran together on different
physical cores (CPU sets 0/2, 6/8 and 4/10 respectively). Unrelated
work continued on the machine. There is one sample per depth per run,
and adjacent observations share history. The concurrent clean figure is the
arithmetic mean of two measurements. These numbers describe a busy
local system. Do not compare absolute latency to the earlier two-install,
three-core runs as a product regression. There was no product delta.

The diagnostic build records static sites, process and thread IDs,
timestamps, durations and lengths. It does not record registry contents
or keys in its timing data. Combined time is the union of registry decode
and committed-key checks within the Host operation. It includes required
work, scheduling and instrumentation. Nested timings are never added to
their parents. CPU estimates at the longer depths use the isolated
installation's aggregate cgroup usage sampled about every 25 ms. This
includes multiple processes and may overlap waits. At 100 prior Stops
the standalone installation used about 10.05 CPU seconds during the
10.04 s Fork. This is consistent with substantial computation throughout
the call. It cannot establish an individual thread's wait time.

This is a repeated Direct Fork workload in one session. It establishes
neither a limit on live Workers nor a latency prediction for a sequence
of fresh Spawns, a deep ancestry chain, multiple unrelated sessions or
live model calls. The local fixture patch, run schedule, checksums,
measurements and chart are under `.codex/long-history-20261220/`.

## Why checked retirement does not bound this cost

A Stop can free one retained place. It leaves evidence needed for exact retries,
descendants, accepted work and physical retirement. For example, an active
grandchild can outlive its parent and grandparent. All three identities and
their original native relationships must still be provable. The
[capacity tests](CAPACITY-20261220.md#authenticated-local-results) cover
independent siblings and nested Forks. The proposed design must also cover
deeper chains with stopped ancestors.

The [admission registry](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs)
is one canonical file per authority store with maps by session. A source and
its children in one World are the measured case. Other sessions can add to
that file as well. No cross-session latency estimate follows from these runs.

### Which reads need history?

| Operation | Evidence needed for the decision | Work that still protects the whole store |
| --- | --- | --- |
| Reserve or join Spawn or Fork | Exact issuer, request, participant, target session, current World and source, untransferred reservations, live and unresolved claims, checked releases | Verify E2 population in both directions, unique IDs, exact indexes, monotonic slot sequences and no duplicate release. An unknown Fork owner still consumes capacity. |
| Claim, launch, register or retry | Exact durable claim and transport state, original Start, source chain, policy and native provenance, registration head and applied result | Verify every applicable registered graph and the exact set of results. A checked Stop does not by itself exclude a Fork from this set. |
| Inspect, continue or cancel | Current authority and policy, target and ownership, pending controls, original request and any matching durable outcome | Existing source readers validate complete joins. A lookup miss must distinguish proven absence from damage. Never reissue a send permit from a retry. |
| Stop and receiver retirement | Original bootstrap, target, accepted-work cut, intent, acknowledgment, receiver and terminal evidence | Preserve incomplete Stops, interrupted initial claims and closeout before a receiver exists. Subtract a release once. Superseding a physical World alone cannot release a claim. |
| Exit, settlement, recovery and migration | All relevant completed, retired, unresolved and unclassified work, including journal entries without a matching admission | Keep complete enumeration and reconciliation. Unknown or contradictory state must remain visible. Read-only paths must never repair or delete evidence. |
| Publish any mutation | Prior sealed state, proposed change, immutable transfers and resulting state | Check exact predecessor, keys, store, snapshot and source guards, including the reread after staging. Preserve rejection and ambiguous publication behavior. |

The middle column describes what a future representation must answer. It
does not authorize narrowing the checks in the last column.

### Independent sources of cost

1. **Representation.** The [canonical codec](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/canonical_json.rs)
   parses, deserializes, re-encodes and checks the exact bytes. The [Fork](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_fork.rs),
   [Stop](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_stop.rs)
   and [receiver](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_bootstrap_receiver.rs)
   codecs convert collections through intermediate JSON values to preserve
   the transport format inside the authority format. Whole-registry claim
   encoding also clones the registry to clear its own seal. The profile
   measures the enclosing work. The cost of these allocations alone is unknown.
2. **Authority and registration.** The Linux [grouped read](REGISTRY-GRAPHS-20261220.md)
   already shares root and typed history per session per assembly.
   `post_r0_registrations` excludes physically superseded Fork placements.
   It still resolves stopped registrations in the current generation.
   `validate_complete_post_r0_registry_graphs` checks exact coverage.
   Replacing the admission file alone cannot eliminate those checks.
3. **Policy and retirement.** The [dispatch policy registry](../../../../crates/shell/src/execution/agent_runtime/dispatch_policy_commitment.rs)
   validates keys, reservations, commitments, capability chains and indexes
   before deriving the population. The [receipt contract](../../contracts/dispatch-policy-commitment-v1.md#exact-authentication-and-validation-order)
   separately requires complete E2 and B1 authentication on its own paths.
   The held-source joins also classify pending controls and unmatched
   registrations. Neither a count nor a retained-only index can replace these.
4. **Custody.** The [authority layout](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/layout.rs)
   and [admission readers](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs)
   restrict the namespace, check stable single-link files and revalidate
   bytes, metadata and directory contents. The [writer](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store.rs)
   recognizes the installed format before reconciling temporary files.
   Adding an archive beside the registry would violate the current layout.

## Options and recommendation

| Option | Potential benefit | Limitation | Recommendation |
| --- | --- | --- | --- |
| Preserve V1 bytes and reduce intermediate representations | Less work per decode and seal across all callers | Still scales with history | Measure first in a private build |
| Separate active claims from immutable terminal evidence within one versioned file | Smaller operational structures and fewer large typed conversions | Full-file verification and replacement remain. Semantic and physical equivalence still need proof. | Model offline if V1 misses the targets |
| Independently authenticate record groups and publish an updated manifest | Rewrite only changed groups while retaining exact history | Adds membership, omission, mixed-revision, orphan, recovery and custody obligations. Reading every group may cost more. | Conditional later experiment |
| Read only selected records or reuse past permission | Fewer scans | Can silently miss unrelated damage, a missing record, duplicate ownership or an authority replacement | Reject under current guarantees |

A valid index entry can establish the expected content of a record. It
cannot establish that the actual file still exists at the trusted location
with the expected bytes and metadata. A previous observation cannot prove
that either. Even an authenticated manifest with incremental updates does
not provide history-independent reads under today's checks. Distinguish
lower parsing cost and write volume from a change in asymptotic read cost.

### Proposed implementation order

1. **Keep the baseline reproducible.** Add an opt-in long-history variant
   of the existing fixture, retaining the short default. Add separate
   counters for the JSON bridges, claim cloning, canonical encoding,
   physical rechecks, E2 population and individual graph checks. Trace the
   482 other lock intervals back to their operations. Attribute
   nested time once. Measure allocations and lock wait separately.
2. **Optimize V1 first.** Try a borrowed claim representation with exactly
   the existing empty seal field, then one collection codec at a time.
   Compare or emit canonical bytes without building redundant whole trees
   where proven equivalent. Preserve the transport enum bridge, strict
   unknown and duplicate field handling, numeric and string rules, ordering,
   exact canonical comparison, every seal and every guard. Test legacy
   omissions, current records and rejected encodings against the old
   reader and writer. Keep the optimization only if both directions agree.
   Do not cache authorization or broaden lock lifetimes.
3. **If needed, test the split offline.** Derive an active set including
   in-flight, unknown and pending-release claims. Keep durable terminal
   evidence, immutable parent relationships, identity and retry indexes,
   reserved slots and high-water marks. Keep a stopped ancestor addressable
   independently of its live children. Never move a partly settled claim
   out of the active accounting path. Reconstruct the exact V1 view and
   compare decisions and refusals after every transition. No second writer.
4. **Only if the split wins, evaluate incremental publication.** Prefer
   bounded immutable groups over one file per event. Bind store, format,
   key identity, revision, predecessor, complete membership, record
   identities, lineage and index coverage using the existing authority
   owner and approved authentication mechanisms. Authenticate unchanged
   material and all current external joins as required. Publish one
   manifest under the current root lock after durable staging. Benchmark
   with complete final verification enabled. Stop if equivalence depends
   on skipping corruption or physical custody checks.
5. **Qualify before activation.** Compare the same authenticated inputs
   against V1. Exercise immediate and delayed success, nested Forks after
   parent Stop, concurrent siblings, identical and conflicting retries,
   last-place contention, pending Stop, cancellation, unresolved native
   claims, receiver retirement, cross-session ID collisions, mixed Tasks
   and independent replacement. Include stale policy, supersession,
   authority replacement during finalization, malformed unrelated history,
   missing or extra records, foreign keys, wrong revisions, changed
   metadata, interrupted publication and restart at each durable boundary.

### Migration and recovery if a format change earns its cost

Keep V1 authoritative through the private experiments. Before migration,
ship readers and recovery logic for all affected roles together, including
World Service. Verify old writers refuse the new layout without cleanup.
Require a quiescent store with no older writer able to resume. If that
cannot be proved, defer migration.

Under the existing exclusive root lock, fully verify V1, key custody,
root, E2, registrations and all physical sources. Refuse ambiguous input.
Build a new generation in an explicitly supported staging area. Reopen it,
verify all members, reconstruct the old view and compare all indexes,
claims, registrations, outcomes and counts. Recheck the original bytes,
key and physical sources before a single durable activation. File and
directory synchronization, exact temp ownership and crash tests are
required. Do not roll out a format that requires two independent commits
to agree on the active generation.

Before activation the old generation remains authoritative. After
activation only the committed generation may be used. Preserve prior
evidence until safe retirement is independently established. A missing,
mixed or ambiguous active generation requires refusal and explicit
recovery. Never silently fall back, merge two writable histories or
grant capacity from an unreadable archive. After a new write, downgrade
requires a verified reverse conversion that preserves all subsequent
claims. Keep migration separate from C2 and its prerequisite review.

### Proposed performance gates

These are engineering targets for deciding whether to retain an implementation.
They are not existing policy, an SLA or a prediction of the speedup.

- Compare at least five paired clean release runs, rotate CPU assignments and
  order, and report individual pairs and medians. Repeat with one installation
  at a time if the direction changes under contention. Use separate diagnostic
  runs for attribution. Keep the same root, history, policy and lifecycle work.
- For the first V1 experiment, aim for at least **25% less combined registry
  decode and committed-check time** at 50 and 100 Stops and **10% lower
  end-to-end median Direct Fork and checked Stop latency** at both depths.
  A component-only win does not justify higher end-to-end cost. Check the
  fresh case, active siblings, Worker-requested approvals and overlapping
  Task startup. Investigate any repeatable slowdown, especially above 5%,
  and compare lock wait and hold tails separately.
- For a storage redesign, require at least **half the added latency from
  0 to 100 Stops** for both operations to be removed before accepting a
  migration. Compare the added cost against the best qualified V1 build.
  Include separate Spawn-only, mixed, deep ancestry and unrelated-session
  populations. Measure total bytes read and written, per-file overhead and
  crash recovery time. Keep V1 if the gain depends on skipped checks.
- Require zero differences in authority, refusal, capacity, ownership,
  retry and cleanup outcomes at every gate. A timing target never overrides
  those checks.

## Qualification and scope

Four distinct installations each passed 101 complete Fork and checked Stop
cycles. All four source Workers stopped, Hosts reached Terminal, private
services were reaped and Worlds retired. The first standalone setup attempt
used a symlink for the fixture's pinned directory. The copy step failed
before any installation or test. Copying the actual directory fixed the
fixture setup. No failed operation was discarded from a timing series.

This was a local investigation. No product changes, full workspace test
run, live subscription turns, shared service changes, UAA bump or C2/C3
work occurred. The Codex pair stays at 0.156.1. The [recovery sequence](../../index/current.md#what-follows-ordinary-linux-qualification)
and B4 eligibility question are unchanged. The proposed performance work
is a recommendation, not a new C2 prerequisite. Protected execution stays
deferred.
