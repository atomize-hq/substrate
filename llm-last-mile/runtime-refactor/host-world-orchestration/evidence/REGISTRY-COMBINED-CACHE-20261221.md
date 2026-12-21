# Combined commitment validation and Linux root parse cache

The Linux cache now accepts canonical V3 inputs up to and including 384 KiB.
The [commitment optimization](REGISTRY-COMMITMENT-VALIDATION-20261220.md)
remains in place. The cache holds one unexpanded parse per thread. Reuse
requires matching every byte, returns a private clone and conveys no authority.
A change evicts the previous parse even if decoding fails. Above the limit
the existing strict parser still runs. Key, MAC, identity, owner, custody,
lineage, policy and publication checks are unchanged.

## Cumulative comparison

On December 20–21, 2026 we built two clean release workspaces offline with
Rust 1.89.0. The baseline is `a149c547d6c6fcfbd22ee116ca130e2b872fa553`,
the parent of the commitment optimization. The candidate is
`98dd9817c9e787ff4b58a0a509f4fd213878df46` with the 384 KiB change and two
new tests. The source difference is confined to dispatch_policy_commitment.rs,
store_schema.rs and store_tests.rs. Both builds used the same Cargo inputs,
vendor overrides and pinned Codex 0.156.1 binaries. Each installed binary
was verified against its corresponding release output.

Five pairs of authenticated Linux loopback installations each retained a
source, forked it 101 times and checked each child's Stop. The fixtures used
local provider replies. Each pair used matching CPU types and disjoint CPU
sets with alternating allocation order. Pairs 1–3 used performance cores,
4–5 efficiency cores. Both sides waited before each Fork and each Stop,
outside the operation timers. The 95th percentile start gaps were 3.80 ms
for Fork and 3.95 ms for Stop. A cycle sums both timers and excludes
fixture work and barriers. Depth counts prior stopped children. Each pair
is a separate history, with correlated observations along that history.

The table gives medians of within-pair changes. Negative means faster.
Milliseconds saved are the median of paired cycle differences.

| Prior Stops | Comparisons | Direct Fork | Checked Stop | Cycle | Cycle ms saved |
|---|---:|---:|---:|---:|---:|
| 1–100 | 500 | −9.64% | −2.00% | −7.55% | 720 |
| 38–100 | 315 | −10.72% | −1.81% | −8.41% | 1,065 |
| 50 | 5 | −12.45% | −1.96% | −8.17% | 725 |
| 100 | 5 | −9.86% | −1.53% | −4.81% | 778 |

| Pair | Median Fork change, 1–100 | Median Stop change, 1–100 | Fork at 100, ms | Stop at 100, ms |
|---|---:|---:|---:|---:|
| 1 | −10.76% | −2.58% | 12,854 → 11,300 | 3,357 → 4,134 |
| 2 | −10.26% | −1.60% | 12,221 → 11,919 | 3,566 → 3,500 |
| 3 | −9.80% | −1.72% | 12,000 → 10,874 | 3,710 → 4,081 |
| 4 | −9.82% | −2.00% | 16,813 → 15,155 | 5,046 → 4,969 |
| 5 | −8.97% | −2.17% | 14,488 → 12,882 | 4,081 → 3,998 |

Of the 500 nonzero-depth comparisons, 484 Forks, 432 Stops and 478 cycles
were faster. Summing all timers, Fork fell 9.40%, Stop fell 0.30% and the
cycle fell 7.38%. The Stop tail matters. In 13 cases Stop took over 20%
longer, all in pairs 1–3. Pair 2 spent 4.17% longer in Stop overall.
The pooled 95th percentile Stop was 4,548 → 4,558 ms.

## Resident memory and concurrent parses

Samples came from the Host and World Service just before each paired Fork.
For each pair, average the resident memory difference across a depth range,
then take the median across the five pairs. PSS apportions shared pages.
These figures exclude temporary clients, the driver and kernel memory.

| Prior Stops | RSS difference, MiB | Range of pair means | PSS difference, MiB | Anonymous difference, MiB |
|---|---:|---:|---:|---:|
| 1–100 | +0.97 | −0.33 to +2.37 | +1.00 | +0.39 |
| 0–36 | +0.77 | −0.49 to +1.44 | +0.77 | −0.04 |
| 38–100 | +0.81 | −0.39 to +3.15 | +0.85 | +0.21 |
| 76–100 | −0.26 | −2.42 to +2.87 | −0.18 | −0.16 |

At depth 100 alone the paired RSS differences ranged from −8.52 to +6.96 MiB.
Median paired changes in process high-water RSS through that barrier were
+0.41 MiB for Host and −0.06 MiB for World Service. Peaks need not coincide.

In a separate diagnostic pair with single-pass validation on both sides,
eight additional threads per process each parsed a roughly 320,000-byte
observed root three times and held their thread-local state at a barrier.
All eight retained entries at 384 KiB and none at 128 KiB. RSS growth from
the parked-thread baseline was 14.13 → 14.39 MiB for Host and 15.72 → 15.66
MiB for World Service. Clearing the entries did not immediately return pages
to the OS. These are single saturation samples, not a bound on memory.
The earlier allocation trace measured about 0.76 MiB of input plus decoded
payload for one entry of this shape, or about 6.1 MiB for eight. Decoded
size and the number of participating threads determine actual retention.

## Isolating the cache and lock costs

A separate pair used single-pass commitment validation in both arms and
varied only the cache ceiling in one diagnostic binary. Instrumentation
recorded parser time including eviction and cache insertion, plus waits and
holds on owned exclusive locks. This pair was synchronized before Stop.
Exclude depth 100 because of the eight-thread probe. The clean release
timings above contain none of this instrumentation.

At depths 38–99 the number of lock events matched for every operation.
Each Direct Fork still acquired 520 locks and made 538 parser calls.
Median hits rose from 0 to 528 and the paired median reduction in summed
parser time was 1,069 ms. Stop took 13 locks and made 30 parser calls.
The median reduction in its summed parser time was only 26 ms. At 76–99
the larger limit recovered just four median hits and saved 2.4 ms of parse
time. Larger intermediate inputs still exceed the ceiling. Summed durations
may overlap. They cannot be subtracted from wall time to infer a residual.

| Diagnostic metric at 38–99 | 128 KiB | 384 KiB |
|---|---:|---:|
| Fork lock hold p95 / p99 (ms) | 143.63 / 357.77 | 143.57 / 361.94 |
| Stop lock hold p95 / p99 (ms) | 709.02 / 825.67 | 706.97 / 820.91 |
| Fork lock waits over 1 ms / over 100 ms | 360 / 108 | 253 / 110 |
| Stop lock waits over 1 ms | 0 | 0 |

There were 32,240 Fork and 806 Stop lock samples per arm. A single
diagnostic pair cannot establish a tail guarantee. In particular it provides
little evidence of a Stop lock-wait problem. A higher parse ceiling alone
is unlikely to materially improve checked Stop.

## Other workloads

Five fresh pairs exercised active siblings and mixed dispatch in parallel.
Five more mixed pairs ran one installation at a time with alternating build
order. Numbers are median paired latency changes. Task startup ends at
fixture observation of the local provider and includes the 10 ms poll loop.

| Operation | Concurrent installations | Serial repeat |
|---|---:|---:|
| Direct Fork with 1–5 active Workers | −3.23% | — |
| Spawn | −2.47% | −1.76% |
| Worker-requested proposal | −1.52% | −1.38% |
| Host approval | −4.67% | −4.64% |
| Task acceptance | −0.24% | −0.74% |
| Task through provider observation | −0.63% | −2.17% |
| Direct Fork with active Tasks | −4.78% | −5.14% |

## Checked Stop with natural timing

Synchronizing both operations let the faster candidate finish a Fork and
then wait for its peer. At depths 38–100 on the three performance-core
pairs the median gap from the end of Fork to the start of Stop was 92 ms
on the baseline and 975 ms on the candidate. All 13 Stop slowdowns above
20% occurred on those pairs. We repeated them with fresh installations,
the same CPU assignments and release binaries, synchronizing only before
Fork. The normal fixture registration and lineage checks remained between
the timers. The median gaps were then 77 ms in both arms.

| Prior Stops | Comparisons | Fork | Stop | Cycle |
|---|---:|---:|---:|---:|
| 1–100 | 300 | −11.74% | +0.08% | −8.52% |
| 38–100 | 189 | −12.67% | +2.86% | −9.19% |
| 76–100 | 75 | −11.94% | +3.71% | −8.54% |

No Stop in this repeat was over 10% slower. However, 42 exceeded 5%,
all at depths of at least 38. Stop took 55.5 ms longer by median paired
difference at 38–100. The 71–80 band was the most affected of the
ten-depth bands after depth 50, at +5.60%. Aggregate Stop time increased
2.22% across 1–100, with increases in all three pairs. The cycle improved
in 187 of 189 comparisons at 38–100. The large spikes were sensitive to
the test schedule. The smaller slowdown remains a real qualification
concern. This repeat also ran under lighter machine load, so it does not
prove that synchronization alone caused the spikes.

## Decision and limits

Retain the bounded Fork improvement locally. The earlier [V1 target](REGISTRY-SCALING-20261220.md#proposed-performance-gates)
of 10% faster Fork and Stop at both 50 and 100 prior Stops remains unmet.

The final local comparison at 60–90 prior Stops covered 93 matched cycles
with no added wait, 250 ms or two seconds after child checks. All 93 cycles
improved, with a median paired saving of 9.01%. Checked Stop alone was
1.19% slower without an added wait and 1.32% faster across the full set.
With identical candidate binaries, the earlier Stop took longer in 20 of
21 cases where it overlapped the peer Fork by more than half a second.
Keep both optimizations and close this investigation. The schedule matters
and the results do not establish universal Stop parity. Do not introduce
a delay or relax any check. The private record is
`W/.codex/stop-final-20261221/REPORT.md`. The separate [live Host comparison](HOST-LIVE-20261221.md)
tracks subscription timing.

The 183 targeted tests include cache boundaries, unchanged bytes with
missing key material, same-length seal corruption, owner and path changes,
single-pass commitments, lock contention and retained-worker behavior.
Eight authenticated lifecycle fixtures exercised capacity, last-slot
contention, concurrent Forks and immediate, delayed, failed and interrupted
startup. All 56 measured or lifecycle installations retired distinct Worlds.
Private World, shim and health checks passed, as did workspace formatting
and offline workspace Clippy across all targets with warnings denied.
No full workspace test run, live model traffic, shared installation changes,
storage migration, C2 or protected execution were part of this checkpoint.

Local data are in `.codex/combined-cache-20261220/`. See `proof.log`,
`longpairs.csv`, `cycle.csv`, `memory_windows.csv`, `stress.csv`,
`attribution.log`, `repeat-summary`, `natural/longpairs.csv`,
`m-controls.csv` and `quiet.csv`. These include no live provider timings.
