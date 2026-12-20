# Fork history and mixed dispatch on ordinary Linux

## Who can create a Task?

The Host dispatches a one-shot World Task. The
[ordinary dispatch check](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs)
requires Host placement for the caller, World placement for the target and
the exact current participant, session, backend and World generation.
The Host receives the Task run ID for inspection and cancellation. A Task
cannot own a retained session and cannot be continued or forked.

The [managed Worker tools](../../../../crates/gateway/src/server/worker_fork_intent.rs)
allow a Worker to request or recommend a Fork of itself when policy permits.
The Host approves a specific request by matching its obligation and parent.
Neither tool issues a Task. A Worker can describe proposed work to the Host,
but a Task the Host then starts belongs to the Host's orchestration session.
There is no Worker-owned Task pool or typed self-Task request on this path.

## Reproducing the measurements

Use the [authenticated fixture](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs)
with the same private installation boundary as the [capacity checks](CAPACITY-20261220.md).
Run each ignored test by exact name under
`worker_requested_fork::scaling::` in `repl_world_first_routing_v1` in a fresh
World. The Host is scripted, the native Codex pair is pinned to 0.156.1,
and the Responses server is loopback-only. The policy allows six retained
participants and, in the mixed cases, two concurrent Tasks.

- `test_stopped_history` accepts one source Continue and then creates and
  stops 21 direct children in sequence. The measured count is the number
  of **earlier** checked Stops. Only the source is live before each Fork.
- `test_live_siblings` uses the same source Continue and keeps all five
  children until the pool is full. There are no earlier Stops.
- `test_mixed_control` starts with one Worker, adds two Host Spawns and
  has two distinct Workers propose Forks. The Host approves both, verifies
  settlement and directly forks the third Worker.
- `test_mixed_dispatch` repeats that sequence with two Host Tasks held at
  the provider during the final Fork. It releases and checks both terminals
  before stopping the retained participants.

Each `SCALE` line records the operation, starting population, earlier Stops,
start timestamp and elapsed microseconds. Direct Fork and approval include
native startup through the checked Host reply. The proposal turn includes
the native tool exchange and the fixture's 500 ms terminal polling interval.
Approval excludes the separate inbox lookup and any human deliberation.
Task acceptance and time to the provider start at the same submission.
The latter includes acceptance and up to a polling interval of 10 ms plus
scheduling delay. Neither measures completion of the deliberately held Task.

## Where the time went

A separate instrumented release of the starting code recorded function
entries within each Direct Fork. These are **inclusive** elapsed milliseconds
summed over invocations, including nested work. For example graph assembly
includes decoding and key verification, and decoding includes the duplicate
encoding. Do not add rows or subtract them from the matched release timings.
Build activity overlapped this diagnostic. An initial collector rejected
literal newline separators after clean retirement. The corrected rerun
validated each numeric row and supplied the measurements below.

| Starting code | Calls at depth 20 | 0 stopped | 10 stopped | 20 stopped |
| --- | ---: | ---: | ---: | ---: |
| Fork transactions | 7 | 67.6 | 498.8 | 1059.6 |
| Registration graph assembly | 7 | 33.5 | 251.8 | 580.6 |
| Retained canonical decoding | 101 | 21.4 | 228.9 | 454.6 |
| Second encoding inside that decoder | 101 | 5.8 | 66.1 | 132.1 |
| Retained key loading and seal checks | 54 | 15.8 | 195.2 | 386.2 |
| Retained registry validation | 48 | 3.5 | 44.2 | 97.9 |
| Policy registry and key validation | 128 | 33.8 | 95.6 | 155.5 |

The retained decoder processed 0.91 MB at depth zero and 23.08 MB at depth
20 across the same 101 calls. These are cumulative input bytes over many
reads, not the size of a single file. The admission-to-policy population
join took 0.29 ms in total at depth 20. It did not warrant a new index.

## Scope of the optimization

- [Admission](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs)
  uses the exact typed byte comparison already made by the
  [canonical codec](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/canonical_json.rs).
  A counting serializer reproduced two encodings on the starting code.
  The regression test requires one and rejects an alternative spelling that
  parses to the same typed value. The separate policy decoder still performs
  its own comparison because it uses a different parser.
- Each graph assembly shares one immutable authority and typed history per
  session. Every registration still resolves its own target and must match
  the locked current root. Nothing is reused across operations.
- [Fork transactions](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_fork.rs)
  compare the complete working copy with the authenticated original. An
  unchanged existing value needs no new revision, seal or output encoding.
  The physical population, registry and keys are rechecked on that path.
  Changes retain all pre-publication checks and guarded replacement.

## Matched release method

The starting code is `2ab1a8ea0`. Both arms used the identical test binary
(`8be7aebd8c1e`), gateway and Codex pair. The locked, offline Rust 1.89.0
workspace builds ran on Linux 7.2.9 x86-64. SHA-256 prefixes identify the
starting and candidate CLI (`3e2d13d833b3` and `7d65b18ab0f1`) and World
Service (`4389e7676cb8` and `19d3d0de4322`). Private logs, hashes and the
fixture runner live in `.codex/scale-20261220` in the canonical checkout.

Each pair started the two arms concurrently in separate fresh installations
on disjoint CPU sets. The starting build used the first set in rounds 1 and
4 and the second in rounds 2 and 3. The history and same-core sibling
comparisons used CPUs 0,2,4 and 6,8,10. A second set of sibling comparisons
and the mixed scenarios used CPUs 12–15 and 16–19. The latter are a different
core type. Compare absolute times within a CPU group.

Other tests ran on separate cores during parts of the first four rounds.
Several observations rose together during concurrent fixture startup.
Two additional history pairs used the round 1 CPU assignment with no other
fixture scheduled. They provide a contention check with fixed placement.
The six-round results retain every observation. The two extra rounds also
appear separately as a check on contention. Medians of paired differences
can differ from differences of medians. The sample is too small for a
reliable tail percentile or a claim about production throughput.

### Active population

Each row measures the next Direct Fork from one original source. Only the
siblings accumulate. The fourth column is the median within-round change.
All times are milliseconds across four pairs on the same cores as the
history test.

| Retained before → after | Starting median | Candidate median | Paired change |
| --- | ---: | ---: | ---: |
| 1 → 2 | 708.9 | 698.8 | −7.9 |
| 2 → 3 | 777.5 | 769.5 | −3.7 |
| 3 → 4 | 841.6 | 833.7 | −7.9 |
| 4 → 5 | 894.4 | 878.4 | −5.8 |
| 5 → 6 | 944.4 | 926.5 | −18.3 |

The fifth child took about 228 ms longer than the first on the candidate.
This measures admission and native startup while holding other Workers idle.
Related branches still share a single native writer.

### Three original Workers, two approved Forks and two Tasks

The first four pairs include a matching control without Tasks. The first
five retained Workers follow exactly the same sequence in both scenarios.
Only the final Direct Fork runs while Tasks are active. Times below are
median milliseconds from these four pairs on CPUs 12–19.

| Operation | Starting | Candidate | Median paired change |
| --- | ---: | ---: | ---: |
| Spawn Worker 2 | 1151.7 | 1150.8 | −12.7 |
| Spawn Worker 3 | 1259.4 | 1246.0 | −0.6 |
| Worker 1 proposal turn | 1423.3 | 1423.6 | +0.3 |
| Host approves Worker 1's Fork | 1420.2 | 1416.0 | −8.7 |
| Worker 2 proposal turn | 1594.1 | 1599.0 | +11.8 |
| Host approves Worker 2's Fork | 1769.8 | 1772.5 | +0.2 |
| Task 1 accepted | 602.5 | 622.4 | +22.7 |
| Task 1 reaches loopback provider | 917.2 | 944.9 | +27.7 |
| Task 2 accepted | 618.2 | 612.4 | +1.5 |
| Task 2 reaches loopback provider | 912.0 | 913.4 | +1.4 |
| Final Fork with no Tasks | 1568.8 | 1546.4 | −23.6 |
| Final Fork with both Tasks held | 1655.2 | 1637.5 | −17.7 |

On the candidate the two-Task case added 125, 56, 61 and 121 ms to
the final Fork compared with the control in the corresponding round.
The median increase was 91 ms, about 6%. The starting build showed an
85 ms median increase. This comparison includes the work of registering
the Tasks and maintaining their state. The Tasks wait at the provider
and perform no further work during the Fork.

### Stopped history

Direct Fork, in milliseconds. The first three timing columns use all six
pairs. The last two show the additional two pairs alone with fixed CPU
placement. Even these pairs have occasional large outliers.

| Earlier checked Stops | Starting median | Candidate median | Paired change | Extra pairs, starting | Extra pairs, candidate |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 717.0 | 713.8 | −3.2 | 730.1 | 728.7 |
| 1 | 788.6 | 786.5 | +4.4 | 1099.5 | 1113.3 |
| 2 | 863.0 | 850.7 | −14.4 | 1169.3 | 1107.1 |
| 5 | 1126.9 | 1080.2 | −36.7 | 1123.0 | 1070.3 |
| 10 | 1555.1 | 1481.9 | −75.4 | 1560.2 | 1489.9 |
| 20 | 2484.0 | 2320.8 | −160.6 | 2466.5 | 2314.7 |

Across the first four balanced rounds, the median paired change at depth
20 was −165.1 ms. One pair was 165 ms slower and another 968 ms faster.
At depth five the first four candidate times were 1968, 1084, 1856 and
1076 ms. Both additional runs were close to 1070 ms. Contention alone
cannot explain every outlier.

The candidate improved 112 of 126 individual Fork comparisons and all
six 21-Fork totals. Median summed Fork time fell from 34.30 to 32.65 s.
Checked Stop improved in 117 of 126 comparisons and all six totals,
from a median 7.72 to 7.13 s per sequence. At depth 20 the Stop following
the measured Fork took 540 ms versus 584 ms previously.

The next Fork still costs about 1.61 s more at depth 20 than at depth zero,
roughly 80 ms per earlier child averaged over this range. That is local
latency on a new operation. It does not measure an idle cost, live model
latency or a rate beyond depth 20.

### Task startup follow-up

In the initial four paired runs the first Task reached the provider later on
the candidate every time. Four more pairs repeated the same mixed workload
on the same CPU sets with the history and sibling tests finished. In those
repeats first-Task acceptance changed by a median +2.6 ms and first provider
arrival by +14.7 ms. Across the eight pairs run side by side, the first
arrival moved by a median +17.5 ms (seven slower), the second by +3.4 ms.
The final Direct Fork was faster in all eight pairs by a median 25.7 ms.

A final four pairs ran one arm at a time on CPUs 12–15 in alternating
order (starting build first in pairs 9 and 12). This isolates contention
between paired installations. All arms used the same scripted prompts,
loopback provider, checks and timing boundaries.

First provider arrival changed by −5, −233, −188 and +11 ms in the
sequential pairs, versus −13 to +54 ms in the side-by-side pairs.
Across all twelve pairs, median paired changes were +10.8 ms for first
acceptance, +12.0 ms for first arrival and +2.6 ms for second arrival.
The first-Task signal changed direction with scheduling. This leaves
a possible small startup regression unresolved. The next measurement
should split Host acceptance, native startup and provider arrival using
the existing phase timings before changing Task admission. The final
Fork with two Tasks held improved in 11 of 12 pairs (median −25.7 ms).

## Qualification and limits

All 316 selected World Service and 295 selected Shell tests passed,
including the counting serializer, ambiguous encodings, conflicting
registration, exact retries, pending Stops and unresolved claims.
Workspace formatting, strict all-target Clippy and diff checks passed.
The full workspace test suite was not repeated.

The eight authenticated lifecycle cases passed. These cover capacity,
two concurrent siblings, last-place contention, Task cancellation and
replacement, and immediate, delayed, interrupted and failed Worker
requests. All 74 private Worlds across pilots, diagnostics, lifecycle
and timing runs retired, including the initial collector failure. World
doctor, shim doctor and health returned zero in a separate fresh private
installation. Health reported unavailable passive World and runtime
evidence. This was an isolated active test, not a shared-service health
certification.

No live calls, UAA change, protected execution, C2 or C3 work occurred.
For larger histories, profile the per-target resolution, decoding and
seal costs again on the candidate before considering a storage change.
Do not treat retirement as permission to discard unresolved evidence.
