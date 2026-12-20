# Sharing authority reads during retained registration checks

## Scope

The [previous profile](TASK-REGISTRY-20261220.md#remaining-fork-costs) found
that a Direct Fork after 20 checked Stops resolved 148 registrations across
seven graph assemblies. The earlier code shared the final session facts,
but reopened the journal and resolved current authority and history for
each registration.

On Linux the [registry builder](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs)
now groups Spawn and Fork registrations by orchestration session after
the admission read closes. Each group uses one guarded current root.
The [authority facade](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/facade.rs)
selects history once from that root. The [transaction](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs)
retains the V3 layout, marker and legacy-state checks, plus final physical
verification on success and refusal. No admission lock is nested inside
this read.

Every target still needs an exact journal entry, applied request, membership,
ancestry, descriptor, resume handle, Worker object and policy. Forks still
require native lineage. Callers compare the completed graphs against the
locked admission state before use. No reader, grant or cache survives the
operation. The standalone target resolver still takes its own observation.
Other platforms retain standalone reads. Task dispatch, capacity rules,
history retention, registry encoding and seals are unchanged.

## Matched Linux release runs

The baseline is `b270c02a3`. The baseline CLI and World Service reproduced
the previous release hashes. Both arms used the same Gateway, driver, helper
and pinned Codex 0.156.1 pair. Each private installation used the authenticated
[local scenarios](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs)
and a loopback Responses provider. Each pair ran side by side on CPU sets
0/2/4 and 6/8/10, swapping sides in rounds two and three. Other work on
the machine continued, including builds and tests on separate cores.
Compare within pairs. Each reported delta is the median of the paired
changes, so it can differ from subtracting the two medians.

### History and checked Stop

Each installation kept one source live and created and stopped 21 direct
children. Times in milliseconds measure the next Fork through its Host
receipt and the subsequent checked Stop. Counts refer to earlier Stops.

| Earlier Stops | Fork before | Fork after | Paired Fork change | Paired Stop change |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 770.7 | 746.7 | −20.8 | −2.1 |
| 1 | 854.7 | 822.1 | −33.5 | −0.6 |
| 2 | 919.6 | 905.8 | −12.8 | −1.2 |
| 5 | 1,160.5 | 1,120.7 | −46.2 | −4.5 |
| 10 | 1,577.5 | 1,469.6 | −121.3 | +2.4 |
| 20 | 2,537.7 | 2,289.0 | −255.1 | +4.4 |

The candidate improved 74 of 84 Forks and all four sequence totals.
Median summed Fork time went from 33.87 to 31.69 seconds. At depth 20
the changes were −232, −266, −244 and −439 ms. The last pair was slower
on both builds, with the baseline taking 4.12 seconds. The depth-20 gain
also holds in the first three pairs. Fresh Fork results split two to two.

Checked Stops improved in 52 of 84 comparisons and all four sequence
totals. At depth 20, three of four Stops were slightly slower (median
589 to 593 ms). Stop does not build this graph. Treat the small Stop
and fresh Fork changes as inconclusive. The previous profile used a
different run group, so its absolute times are not a matched baseline.

### Active siblings and Tasks

Four more pairs per scenario exercised the same binaries and CPU rotation.
The sum of five consecutive Forks kept alive together improved in all four
pairs by a median 194 ms. The fifth Fork improved by 79 ms. In the mixed
scenario three independent Workers and two approved Forks remained live
while the Host ran two overlapping Tasks. The two Worker-requested approvals
together improved by 76 ms and the sixth retained place filled 65 ms faster
in the median pair. Both comparisons improved in every pair.

The driver measured Task submission to the loopback provider's receipt of
the Task marker, excluding the polling interval. With five retained Workers,
the first and overlapping Task changed by −15 and −13 ms. With a single
Worker they changed by −13 and +10 ms. The second light Task was slower
in all four side-by-side pairs, by 3 to 25 ms. These controls include
scheduling, native process startup and local provider handling.

Six repeat light pairs ran one installation at a time on CPUs 0/2/4.
Each build ran first three times. The changes reversed to +9 ms for the
first Task and −10 ms for the overlapping Task. With these small samples
there is no consistent Task regression across schedules.

## Diagnostic pair

Separate timing builds recorded operation boundaries, individual target
checks, root acquisition, canonical decoding and key verification. These
runs were under higher machine load. The intervals include callees and can
overlap. Do not add their durations or treat them as release latencies.

| Earlier Stops | Individual targets, both | Current and history guards before → after | Graph ms before → after |
| ---: | ---: | ---: | ---: |
| 0 | 8 | 22 → 7 | 55 → 31 |
| 10 | 78 | 92 → 7 | 428 → 149 |
| 20 | 148 | 162 → 7 | 920 → 289 |

At 20 Stops, 155 guarded current reads plus seven separate history reads
became seven current reads with history selected inside each. These counts
exclude the admission transactions and the earlier standalone journal
lookups. Across those current and history reads the approximate total
time holding the root lock fell from 439 to 51 ms. The median individual
hold rose from 2.74 to 7.25 ms and the longest from 6.22 to 7.84 ms.
The estimate spans acquisition to return after final verification. The
measurement uses a monotonic timer for acquisition wait, with timestamps
to associate it to the enclosing operation.

### Decoding and seals

The counts stayed at 101 decodes and 54 key loads in both arms. In the
new depth-20 profile, 54 key-envelope decodes accounted for only 2 ms.
The other 47 decodes processed 23.06 MB cumulatively in 566 ms, up from
0.89 MB in 23 ms when fresh. This is cumulative input volume.
Key loading, including envelope parsing and verification of the claims,
lifecycle, Fork, Stop and receiver seals, took 682 ms versus 653 ms on the
baseline. All decoding took 568 versus 536 ms. One pair shows the scale
of that remaining work and cannot establish a regression in either path.

The next investigation should attribute large reads and seal verification
to individual transactions. Only share a decoded value where bytes, store,
key custody and revision are identical within the same lock. Keep all
canonical byte and seal checks at their existing trust boundaries. Do not
cache permission across operations or discard stopped registrations.

### Lock contention

A separate diagnostic pair reversed the CPU assignments and ran a competing
process inside each disposable installation. Every 3 ms after releasing the
lock, it requested an exclusive lock on the same root file, released it
immediately and recorded the elapsed wait. It never wrote the file. This
deliberately perturbs scheduling. Compare within this run only.

During the ten Forks with 11–20 earlier Stops, median individual graph
holds grew from 2.37 to 6.20 ms. The longest grew from 6.69 to 12.46 ms.
The contender began 574 of 4,559 attempts during those measured guards
before the change and 59 of 3,867 afterward. These samples are correlated.

| Wait window, ms | Median before → after | p95 before → after | Maximum before → after |
| --- | ---: | ---: | ---: |
| All attempts during those Forks | 0.85 → 0.99 | 22.4 → 24.2 | 132.9 → 129.7 |
| Attempts starting inside those guards | 0.51 → 3.25 | 4.1 → 92.3 | 34.0 → 129.7 |

For the three longest candidate attempts starting inside the measured
guards, 124, 102 and 84 ms elapsed **after** the respective guard ended.
The probe measures time to acquire, which includes scheduling and contention
with subsequent holders. It cannot attribute these tails to a specific
later writer. Fewer acquisitions cut cumulative work, while grouping targets
lengthens each hold. Repeat at higher populations with competing writers
before widening the lock scope. Keep admission and native effects separate.

## Local qualification

The new tests compare one and two targets, check sharing within an
assembly and fresh facts on the next one, verify that a contender cannot
acquire the lock until finalization and replace the authority root with an
identical copy on a new inode. The namespace guard rejected the replacement
with a custody error. The initial test expected the narrower
`AuthorityRootReplaced` label and was corrected to verify the inode change
and custody refusal.

The competing reservation tests also exposed a fixture race before graph
assembly. Each child could create or rewrite policy while its peer was
authenticating the home. Two of 30 stress rounds hit `AuthorityRootReplaced`
at plan preparation. The parent now installs the policy once. Both children
still authenticate independently. The test now fails on unexpected child
errors and only accepts a capacity refusal in the last-slot case. All 40
subsequent rounds passed both the last-slot and identical-retry tests.
No production refusal was softened or retried.

The initial selected suite passed 316 World Service and 322 of 324 Shell
tests. The two failures above were in tests. After the test changes all
115 retained-runtime tests passed, including both previously failing cases.
Workspace formatting and strict all-target Clippy passed. The full
workspace test suite was not run.

All 61 authenticated Linux fixture Worlds retired with distinct IDs. This
includes eight lifecycle cases, 32 release installations across the four
scenarios, 12 sequential light repeats, six diagnostic installations and
three contender installations including a pilot. Cases included competing
siblings, last-slot admission, cancellation and replacement, immediate,
delayed, interrupted and failed Worker requests. Both diagnostic builds
also passed the concurrent Fork and last-place cases.

In an additional isolated installation World doctor, shim doctor and health
returned zero. Passive World and runtime evidence was unavailable in the
private home. No shared service was modified. The private scripts, logs,
timings and checksums are under `.codex/graph-batch-20261220/`. There were
no live subscription calls, UAA upgrade, protected execution, C2 or C3 work.
