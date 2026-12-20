# First-Task startup and retained registry costs on ordinary Linux

This investigation follows the [Fork scaling pass](FORK-SCALING-20261220.md).
It compares the release before that optimization (`2ab1a8ea0`) with the
current release (`d82cb6c00`). Product sources, authority rules and runtime
configuration are unchanged. [Worker-owned World Tasks](../../../../docs/BACKLOG.md#deferred--worker-owned-world-tasks)
are a separate deferred proposal. The authenticated Host dispatched all Tasks.

## First Task startup

In the [previous twelve mixed pairs](FORK-SCALING-20261220.md#task-startup-follow-up)
the first Task took a median 12.0 ms longer to reach the fixture's polling
check. Replaying the timing records places a 12.5 ms difference before the
first World home check. From acceptance to polling, the paired median
difference was under 0.1 ms. That first measure included up to a polling
interval of ordinary observation delay.

For the new runs the same private test driver recorded Host submission,
the accepted receipt, entry to the guest wrapper before Codex exec and
the loopback provider handling the Task marker. Arrival ends at the provider
timestamp, excluding the test's 10 ms polling loop. Each installation
started a fresh World and ran one of two scenarios.

- **Light** kept one retained source and sent two Host Tasks.
- **Mixed** kept three independent Workers plus two Host-approved Forks
  requested by separate Workers. After both Tasks arrived, the Host forked
  the third Worker while the Tasks were held.

In both cases the second Task started while the first was waiting at the
provider. The fixture checked separate Task IDs, released both requests,
verified completion and stopped the retained population. Task two measures
overlap, so the difference between Tasks cannot isolate a cold-start penalty.

### Timing by phase

Six side-by-side pairs per scenario used the archived release binaries,
with the two builds exchanging CPU sets (0/2/4 and 6/8/10) for three of
the six pairs. No profiling build ran alongside these pairs. All times
below are milliseconds. The first two columns give independent medians
from submission to arrival. The remaining columns give median changes
within pairs, current minus earlier. Medians do not add.

| Workload | Earlier | Current | To acceptance Δ | Acceptance to provider Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: | ---: |
| Light, first | 482.0 | 508.4 | +3.8 | +16.8 | +23.4 |
| Light, overlapping | 511.6 | 513.1 | −2.3 | +3.9 | −4.6 |
| Mixed, first | 557.4 | 554.5 | +2.8 | −1.2 | +3.4 |
| Mixed, overlapping | 567.3 | 568.9 | +0.5 | +0.2 | +0.1 |

The first mixed Task reached the wrapper 3.8 ms later in the median
pair. The wrapper-to-provider change was +1.7 ms. First arrival moved
between −22.4 and +13.0 ms. In three mixed pairs with **identical**
current binaries, first arrival on the second CPU set differed from
the first by −1.0, −26.7 and −10.0 ms. This illustrates scheduling
variation with a small sample. It does not provide a correction factor.

Four more mixed pairs exchanged CPU sets 12–15 and 16–19 on the efficiency
cores. First arrival moved by −21.9, +53.1, +9.0 and +19.8 ms (median
+14.4 ms, from about 1.07 to 1.09 s). The overlapping Task also moved by
+12.8 ms. First acceptance moved by +7.2 ms and wrapper to provider by
+5.6 ms. These results do not isolate a first-Task-only delay.

The light first Task was slower in five of six pairs. The range was
−114.0 to +29.2 ms. The median difference to wrapper entry was +8.9 ms
and from wrapper to provider was +2.9 ms.

Six more light pairs ran one build at a time on CPUs 0/2/4, with each
build going first three times. First arrival changed by −34.4, +47.8,
+10.4, −4.4, −19.2 and −6.7 ms (median −5.5 ms). Acceptance moved by
+0.8 ms and the overlapping Task reached the provider 1.5 ms later.
The larger side-by-side delay did not repeat. A small workload-dependent
cost remains possible. Keep the current Task path and use these two
scenarios as controls for the next registry change.

### Guarded authority reads

Four additional pairs per scenario used separately instrumented builds.
In the mixed first Task the paired median change was +0.5 ms from Host
Task entry to sending the execute request, then +3.7 ms from send to
acceptance. These probes are for attribution only.
In all 32 Task intervals, from submission to provider arrival, there were
167 calls to `with_current_root_sources`. The Host made 53 before sending
and two more while waiting. The World Service made 112. Receipt delivery
could race the last group of checks. Comparing the same window across
builds avoids counting that shift as extra validation.

Neither build entered the retained decoder, admission key loader, retained
registry validator, ordinary Fork mutation or registration graph builder
during those intervals. The separate dispatch policy path performed ten
decodes and four registry and key checks per Task. On the current mixed
first Task those checks took a median 2.4 ms. Guarded reads including their
callbacks accounted for 180.8 ms of cumulative time, versus 181.8 ms on the
earlier build. These intervals include caller work and can overlap.

A separate caller trace on the current build reproduced the same counts
on both Tasks in both scenarios. Of the 167 calls, 162 came from
[`read_current_selection`](../../../../crates/shell/src/execution/agent_runtime/native_launch_context.rs)
(51 Host, 111 World Service). Each Task encountered 23
[World effect revalidations](../../../../crates/world-service/src/service.rs),
including five home checks. Each interval contained at least four reads.
These are process-wide observation windows and can include concurrent work.

The source explains the recurring groups of four. The service authenticates
the parent policy, observes actual World custody and cgroup identity, then
authenticates the admission against the actual binding. On this Task path
each [execute evaluation](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs)
refreshes the original selection and closes it with an exact check after
policy, account and proposal reads. Keep both sides of these observations.
There is no evidence that dropping an effect check or caching a selection
across effects is safe. If Task startup needs further work, measure object
decoding and file checks inside one selection read first.

## Remaining Fork costs

The [stopped-history scenario](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs)
kept one source alive while creating and stopping 21 direct children. Each
row refers to the next Fork with the stated number of earlier checked Stops.
These are diagnostic intervals from one matched instrumented pair, in ms.
Each interval includes its callees and may overlap another row. Do not add
the rows or use them as a forecast of savings.

| Current release | 0 stopped | 10 stopped | 20 stopped |
| --- | ---: | ---: | ---: |
| Fork from submission through checked return | 711.1 | 1489.3 | 2496.8 |
| Retained decoding, 101 calls | 14.5 | 162.6 | 334.5 |
| Key loading and seal verification, 54 calls | 15.1 | 195.2 | 398.4 |
| Policy registry and key checks, 128 calls | 33.5 | 94.6 | 155.5 |
| Registration graph assembly, seven calls | 30.2 | 240.1 | 589.8 |
| Individual registrations resolved within those assemblies | 8 | 78 | 148 |
| Time resolving those registrations | 10.2 | 158.7 | 435.8 |
| Preserved root reads inside registration resolution | 2.3 | 46.4 | 104.4 |
| Selected history inside target resolution | 1.2 | 29.9 | 117.5 |
| Per-target input checks and object reads | 0.8 | 8.6 | 20.1 |

At depth 20 the earlier release took 470.4 ms in the retained decoder.
The current one took 334.5 ms over the same 101 invocations. The cumulative
input on the current build rose from 0.91 to 23.08 MB with history. These
measurements count the same growing records repeatedly. They do not
measure storage growth.
The count of key loads stayed at 54. The retained registry validation count
fell from 48 to 46 at depth 20. The admission-to-policy population join
took 0.3 ms in total. The graph and seal costs remain after removing
duplicate encoding.

### Why graph assembly grows

[Graph assembly](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs)
shares the session facts it constructs. Before using those facts, each
`resolve_admission_registration_graph` reads the preserved root to locate a
registration. Then `resolve_retained_target` opens a separate guarded current
root and resolves typed history again. The original registration and each
earlier child require individual proof. In this fixture the inner resolution
count was 8, 15, 22, 43, 78 and 148 for 0, 1, 2, 5, 10 and 20 earlier
Stops. Both builds showed the same counts. The seven graph assemblies are
separate observations across claim, transport, completion and registration.

### Recommended implementation boundary

1. In the Linux graph builder only, group targets by orchestration session.
   Use one [guarded root](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/facade.rs)
   per session **within each assembly** for the journal, current authority,
   typed history and object reader. Borrow them while checking every target.
   Keep the standalone resolver for other paths. Avoid reentering a held lock.
2. Preserve exact store and session joins, unique registration and request,
   predecessor and successor commitments, membership, native lineage and
   policy. Preserve physical finalization on success and refusal and the
   subsequent comparison against the locked admission root. Reject drift.
   Never reuse a decision across transactions, native effects or releases.
3. Verify with root replacement, stale revisions, substituted targets, missing
   history, duplicate and cross-session records, pending Stops, concurrent
   writers, exact retries and full retirement. Measure lock hold time and
   contender latency alongside the six depths. Recheck Task startup.
4. Reprofile retained decoding and seals after that bounded change. A key
   verification may guard a different physical source or effect. Sharing one
   requires proving identical bytes, keys and custody under the same lock.
   No history pruning, persistent authorization cache or deferred checks.

## Qualification scope

The Linux fixtures used authenticated private installations with fresh
Worlds, network namespaces limited to loopback, a scripted Host, the pinned
Codex 0.156.1 CLI and helper, and scripted local Responses. The wrapper
and provider timestamps came from the private driver. Only diagnostic copies
had internal probes. Source for the fixture extensions, the run schedule,
logs and checksums are local under `.codex/task-registry-20261220/`.
The release comparisons exclude pilots and diagnostic builds. The test
machine was shared with other work. CPU affinity constrained the fixture
and left host load uncontrolled. Compare paired deltas within each run
group. The absolute latencies across groups are not directly comparable.

All 75 private Worlds passed the installed identity and capability checks,
completed the fixture and retired with distinct World IDs. This includes
five pilot runs, 16 Task profiling runs, two history runs, two caller traces,
44 release comparisons counted by installation and six same-build controls.
The release and pinned binary checksums matched the archived inputs.

No product change or repeat of the full workspace suite was needed for
this investigation. No live turns, shared service changes, UAA cutover,
protected execution, C2 or C3 work occurred.
