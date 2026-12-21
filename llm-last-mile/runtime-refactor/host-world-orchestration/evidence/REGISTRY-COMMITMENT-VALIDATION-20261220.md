# Dispatch commitment validation and matched Fork timings

**Keep the single validation pass.** Across the 500 matched Forks with nonzero history, median paired latency fell 3.56%. The candidate was faster in 454 comparisons, with a median reduction in each of the five installation pairs. Checked Stop changed little at −0.95%. This is a bounded improvement. The larger retained registry cost remains and the [V1 performance target](REGISTRY-SCALING-20261220.md#proposed-performance-gates) of 10% at both 50 and 100 prior Stops was not met.

## Matched clean release runs

Five pairs of authenticated isolated installations followed the [history fixture](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs). Each retained one source, issued 101 Direct Forks and checked each child's Stop before the next round. The two sides waited for each other before each Fork outside the timer. The median difference in start times was 1.5 ms and the 95th percentile was 3.8 ms. Ten distinct Worlds retired. The first three pairs used disjoint pairs of sibling threads on performance cores, the last two used disjoint pairs of efficiency cores. The lower-numbered set alternated between builds. Workstation load varied substantially. The two sides of each pair used identical fixture binaries.

Times are per-build medians in milliseconds. Changes are medians of within-pair percentage differences, calculated before rounding. The ratio of independently computed medians can differ. Negative values mean less time. There are five comparisons at each depth. Consecutive depths in one installation are correlated.

| Prior Stops | Fork before | Fork after | Paired change | Stop before | Stop after | Paired change |
|---:|---:|---:|---:|---:|---:|---:|
| 0 | 1,292 | 1,306 | +0.56% | 193 | 180 | −4.07% |
| 1 | 1,438 | 1,356 | −4.06% | 238 | 229 | +0.33% |
| 2 | 1,532 | 1,537 | −2.73% | 275 | 270 | −1.85% |
| 5 | 1,845 | 1,802 | −4.40% | 378 | 341 | −7.57% |
| 10 | 2,507 | 2,362 | −5.09% | 536 | 518 | −3.98% |
| 20 | 3,824 | 3,641 | −3.81% | 1,036 | 1,042 | +3.73% |
| 50 | 10,742 | 10,281 | −6.32% | 3,377 | 3,159 | −6.07% |
| 100 | 12,167 | 11,791 | −3.09% | 3,605 | 3,585 | −0.57% |

| Installation pair | Median Fork change, 1–100 | Median Stop change, 1–100 | Fork at 100, before → after (ms) | Stop at 100, before → after (ms) |
|---:|---:|---:|---:|---:|
| 1 | −3.00% | −0.72% | 12,167 → 11,791 | 3,605 → 3,585 |
| 2 | −3.58% | −0.39% | 11,742 → 11,261 | 3,306 → 3,315 |
| 3 | −3.45% | −1.32% | 11,739 → 11,421 | 3,362 → 3,306 |
| 4 | −3.53% | −0.70% | 18,801 → 18,093 | 4,724 → 4,702 |
| 5 | −3.75% | −1.56% | 18,331 → 17,828 | 4,750 → 4,666 |

Fork changes across depths 1–20, 21–50, 51–75 and 76–100 were −4.10%, −4.08%, −3.35% and −3.24%. The fresh point was mixed. Checked Stop was faster in 328 of the 500 nonzero comparisons. At depth 20 the Stop results ranged from a 9.7% reduction to a 7.5% increase. Absolute values from earlier studies used different CPU and load conditions and should not be compared across studies.

## Active population and mixed controls

Five additional concurrent pairs exercised the active sequence from one to five retained Workers and mixed Spawn, Worker-requested Fork, Task and Direct Fork scenarios. An initial incomplete batch ran out of temporary space copying fixture binaries. The entire batch was excluded. All reported clean runs staged their private inputs under `/var/tmp` with the same private mounts, pinned binaries and checks. The concurrent active sequence improved 3.68% across 25 comparisons. Each pair's median improved. The mixed run's Task startup through provider observation increased 5.65%, so a separate repeat ran one installation at a time on CPUs 0, 2 and 4, alternating build order.

A third set of five pairs repeated mixed dispatch concurrently with the CPU assignments reversed. Both repeat sets used the same fixture with an additional timestamp recorded at the loopback provider. The original measurements included up to one fixture polling interval after arrival. Each set observed ten Spawns, ten Worker proposal turns and approvals, ten Task starts and five Direct Forks while the Tasks were active.

| Operation | Initial concurrent | Serial repeat | Concurrent repeat |
|---|---:|---:|---:|
| Worker Spawn | −2.89% | −1.43% | 0.00% |
| Worker proposal turn | −1.63% | −0.93% | −1.33% |
| Host approval of Worker-requested Fork | −3.13% | −5.59% | −4.46% |
| Direct Fork with two Tasks active | −5.20% | −7.45% | −5.80% |
| Task acceptance | +2.05% | −1.03% | −0.10% |
| Task through fixture observation | +5.65% | −0.63% | −1.03% |
| Task through exact provider arrival | Unmeasured | +0.11% | −0.77% |

The original first Task through fixture observation rose 11.67%. For actual first Task arrival the two repeats gave +1.38% and −0.42%. Neither repeat reproduced the slowdown. Workstation load and scheduling varied. The data do not identify the cause of the initial increase. Treat Task startup as unchanged within the resolution of these runs.

## What changed

[The dispatch registry validator](../../../../crates/shell/src/execution/agent_runtime/dispatch_policy_commitment.rs#L6252) still checks the header, key and reservations before authenticating every commitment in map order. The graph validator now owns that complete map pass. Only after the pass succeeds can its local lookup follow the request and retained Worker indexes. The lookup requires an existing target and equality of the entire store ID, commitment ID and linkage hash. The index checks still enforce lookup keys, reservation linkage, cardinality, uniqueness, subject, participant and cap linkage. Unselected and unindexed records still undergo full validation before an index can fail.

The immutable borrow ends with the graph check. A later observation repeats full validation, even on the same bytes. Selected-record authentication outside this graph remains independent. No durable format, permission, reconciliation, lock scope, physical finalizer, retained admission codec, seal, cache limit or native launch path changed.

## Correctness and workload verification

The baseline is Substrate `a149c547d6c6fcfbd22ee116ca130e2b872fa553`. The candidate differs in the dispatch commitment module only. Both use the same Cargo lockfile, vendor overrides, Rust 1.89.0 release configuration and pinned Codex CLI and helper 0.156.1. All provider traffic went to a local loopback fixture in a private Linux installation. No live qualification, product installation, service update or storage migration was performed.

- The regression test observes two full validations per read of a two-record Worker and Fork registry on successive reads. It also exercises wrong store, digest and missing target for both indexes. Its counter is compiled only in tests.
- A disposable comparison invoked the old and new validators on the same valid registry before and after 19 invalid inputs. The valid result was unchanged, with six full validations falling to two. All invalid inputs returned equal errors, including a malformed key, wrong store, missing reservation, damaged record, policy digest mismatch with a recomputed linkage hash, cross-index mistakes and simultaneous damage to a record and an index.
- The targeted authority and retained Worker suite passed 177 tests. Other focused shell, World Service and gateway suites passed 44 tests with two ignored. Eight authenticated scenarios passed, covering immediate, delayed, refused and interrupted bootstrap, Worker and Task capacity, last-slot contention and simultaneous Forks. The isolated World, shim and health checks exited successfully. Shell formatting and workspace Clippy with warnings denied passed.

## Diagnostic counts

Separate timing builds recorded only work inside owned lock intervals. Counts below are full dispatch commitment record validations. The admission registry and the dispatch-policy commitment registry are separate authorities.

| Operation | Before | After | Fewer |
|---|---:|---:|---:|
| Direct Fork, fresh | 1,191 | 578 | 613 |
| Direct Fork, 10 prior Stops | 5,381 | 2,308 | 3,073 |
| Direct Fork, 20 prior Stops | 9,571 | 4,038 | 5,533 |
| Checked Stop, 20 prior Stops | 352 | 262 | 90 |
| Direct Fork, five active Workers | 2,867 | 1,270 | 1,597 |
| Worker-requested Fork, first approval | 2,017 | 887 | 1,130 |
| Worker-requested Fork, second approval | 2,738 | 1,230 | 1,508 |
| Direct Fork with two Tasks active | 3,565 | 1,599 | 1,966 |

At all 21 history depths the removed count matched the baseline graph repeats exactly. Each extra child added 173 full validations instead of 419. Direct Fork retained 520 lock acquisitions, 312 captured observations, 206 standalone preflights and 294 nested preflights. Admission registry decodes and committed-key checks inside those locks stayed at 50 each. The 143 dispatch registry decodes and 123 registry validations also remained. This is a reduction in repeated record work within each validation.

Each Worker proposal turn read one additional commitment in a single World Service effect observation on the candidate. The number of observations was identical. Task acceptance boundaries captured a variable number of in-flight reads. Both builds performed 251 acquisitions through the provider observation for each Task. There was no extra wait or retry introduced in the code.

Across depths 1–20 the median paired change in instrumented dispatch codec and validator time was −32.6% on Direct Fork and −13.8% on Stop. In the one diagnostic pair the 95th percentile of each operation's longest lock hold moved from 105 to 92 ms for Fork and 111 to 112 ms for Stop. The corresponding longest Fork wait fell from 90 to 82 ms while median cumulative wait rose from 63 to 70 ms. These observations include instrumentation and contention. No lock latency improvement is established. The earlier 25% admission registry decode and seal target is a separate measure.

## Evidence and scope

The 64 completed authenticated runs used distinct, checked and retired Worlds. They comprise eight lifecycle cases, six diagnostic installations, ten long-history installations, twenty concurrent controls, ten serial repeats and ten concurrent repeats. The three doctor checks used a separate private installation. The first test build required a borrow annotation in the new test helper. The corrected build passed.

Private run data in `.codex/commitment-validation-20261220/` includes the source and binary checks in `proof-final.log`, installation list in `fixtures.csv`, each paired observation in `longpairs.csv`, `m-controls.csv`, `quiet.csv` and `recheck.csv`, and diagnostic attribution in `diagstats.csv` and `tails.csv`. The clean timings and diagnostic timings must be interpreted separately.

The [V1 offline prototype](REGISTRY-V1-20261220.md) remains experimental. This work leaves the 128 KiB cache threshold for a separate decision. It does not change B4 closure, C2 or C3 eligibility, protected execution, the UAA pin or release status.
