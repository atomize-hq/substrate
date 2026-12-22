# C2.4 — Recovery after a disconnect

**Ordinary Linux · December 21, 2026.** The combined [inbox](C2-INBOX-20261221.md)
and [claim](C2-CLAIMS-20261221.md) changes preserved the work during the
tested interruptions. A reader caught a Task between completion and ledger
publication. It reported an incomplete inbox and returned no partial list.
The next read showed both items. A parked Host also resumed its original
conversation after ordinary shell commands.

The one consistent cost was reading an empty inbox with pending work.
In optimized builds the median repeated read took **51.87 ms**, up
**1.68 ms** from publication. Keep the completeness check in place
and review this cost in C2.5.

This is verification for the [C2 plan](../C2-RECOVERY.md). Independent
review and the decision on each gate belong to C2.5. Automatic restoration
remains disabled. No product or UAA change was made in C2.4.

## What ran

| Input | Published | Combined |
| --- | --- | --- |
| Commit | `c7dcfd5eb8a553ecbbf9eebb202a6030f32c54e6` | `7136897ffcbd0aadd60bb46e909eac7c0d64cb50` |
| Tree | `f2d089216d14eba74375aea2a0148ec859514101` | `1c88ba10081b8ad0a63d8f5c78e49fa086612aa6` |
| Unoptimized CLI SHA-256 | `34ff0003e880e94b3a5b463725a04c3018187bdbaa03c81745fc793ac4dd16af` | `278d4e257366e4631181520edfcd304fc1c23dfa78c3fb88fc53799d0b5f4a94` |
| Release CLI SHA-256 | `d9825994cdbc50807bd47d0eaebed62dbe7bae70ab421fefecf5127f640f2d5f` | `b29f3372b50bfeb8e0a08894712ab7aac8e58691ca856ade26daad488e1fc76b` |

The baseline matched the recorded B3.2/B4 publication and the local
upstream reference. Both revisions used Rust 1.89.0 and
`cargo build --locked --offline --workspace` with debug information
disabled. The optimized follow-up added `--release` after restoring
the original sources. All 1,749 published and 1,751 combined tracked inputs
checked under the source, crate, vendor, configuration and Cargo paths
matched their respective Git blobs. For the primary comparison we saved the CLI, gateway and World service
before building test probes. Each comparison used the same test driver
with the matching three binaries. Private Linux namespaces isolated the
home, sockets, processes and network. The Worker fixture used a loopback
provider. The Host continuity fixture used a scripted native transport.
Both pinned Codex 0.156.1 binaries passed checksum verification. All
three vendor overrides were preserved. No installed service or external
account participated.

## Recovery and continuity

| Check | Observation on the combined source |
| --- | --- |
| Outstanding work and REPL exit | Both `repl_exit_recovers_active_codex_worker` and `repl_exit_recovers_stop_denied_codex_worker` passed. The existing manual reattach checks exercise competing readers and one successor. |
| Interrupted delivery | `test_parked_continuation_watcher_recovery` interrupted the private lease holder before its claim. The replacement completed the pending turn. A repeat passed. In the separate slow-peer case the fast result was claimed at 8,035 ms for the 8,000 ms window, before its peer finished. These exercise existing continuation behavior independently of C2 eligibility. |
| Concurrent publication | A fresh CLI reader saw one item before release of a pending Task. Two reads overlapped the release-to-terminal interval. One returned `World inbox incomplete: missing ledger obligation` with empty stdout. Three successive reads showed the complete two-item result. Every successful response matched the entire before or after JSON. |
| Missing evidence and retry | The same [reconstruction exercise](../../../../crates/shell/tests/support/worker_requested_fork/recovery.rs) reached five and then eight notices across three Workers. Repeated reads preserved IDs, causal references and seeded review states. Withholding an acknowledged request, a resolved request, a completion or the acceptance directory caused refusal. Returning the evidence restored all eight without a launch or repair write. |
| Ledger, policy and identity | 137 focused tests passed, including current policy, wrong Host or World, competing owners, reopening, review preservation and failed approval or clarification delivery. Nine additional tests passed for journal reopen, cursor replay, observer loss, startup, cancellation and interrupted work. Four cache tests passed for the exact limit, isolation of copies and fresh owner, key, MAC and seal checks. |

### RG-BASE-03 parked Host

On **both** revisions, use the [authenticated fixture](../../../../crates/shell/tests/support/worker_requested_fork/mod.rs)
and a Host that remembers its prompt by UAA thread. Start with
`agent start --scope world --backend cli:codex-world --prompt C24_FIRST --json`.
Require one accepted input, one successful completion and a parked,
resumable authority record. Start a fresh World REPL with `--caged`
and omit the test helper's default `--uncaged`. Run unprefixed `ls`,
`pwd`, `cd ../` and `pwd`. The witness file appeared, both paths matched
the workspace, and the cage rejected the parent directory. The session
record stayed equal after each command. Host invocation count stayed one.

Then submit `agent turn --session <original> --backend cli:codex-host --prompt C24_SECOND --json`.
Each build reported exactly one accepted turn and one successful completion.
The successor named the first participant as its predecessor. The original
World binding and orchestration session survived. The resumed UAA event
and the native resume argument both carried the original thread ID.
The reply recalled the first prompt. Each input appeared exactly once
in its own invocation and never in the other. The Host parked again,
REPL exit succeeded and explicit Stop succeeded.

The public help text matched byte for byte for Start, Turn, Inbox, Reattach
and Stop. Both builds rejected the unsupported `agent inspect` spelling.
This exercises an explicitly targeted public turn. The [older ignored
REPL test](../../../../crates/shell/tests/repl_world_first_routing_v1.rs#L9108)
remains ignored. Its implicit selection path and live provider behavior
are outside this result. The [A3 record](../../evidence/baseline-behaviors-and-smoke-scenarios.md#a3-scoped-rg-base-03-disposition)
describes an earlier failure. C2.5 should consider the new direct witness
against the unchanged gate.

The four ordinary CLI checks passed for command routing, help, exact
inventory selection and option rejection. Three authenticated Turn cases
rejected a mismatched backend, terminal parent and unknown session before
provider submission. The first ordinary runner lacked its Rust toolchain
mapping. After exposing the existing offline toolchain, the three cases
requiring authenticated Start still failed during setup in that runner.
They passed in the same private authenticated partition used at publication.
The stock immediate-child Fork and Task capacity tests also passed.

## Performance comparison

[Raw timings](C2-TIMINGS-20261221.csv) retain the order of observations
in microseconds. Odd pairs ran published first and even pairs ran combined
first. Each table entry is in milliseconds. First is the median of the
first observations across fixtures. Repeat columns pool subsequent calls
and show the median and nearest-rank p95. Small samples make these tail
observations descriptive. No machine-wide cache was flushed.

### CLI inbox in unoptimized builds

Time one fresh `agent inbox --session <id> --json` subprocess including
startup and JSON parsing. For the populated cases, start one retained
Worker, submit a request and a recommendation on its first turn, then
send a separate message on each additional turn. At turns 1, 6 and 18,
read nine times and compare complete JSON, including one unread request.
Repeat with the builds reversed. In the distinct empty case hold a Task
at the provider, verify nine empty responses, release the Task and require
one completion. Run four pairs for this case. Each process starts with
cold process-local caches. Repeated CLI calls can benefit from warm OS
caches. They cannot reuse a previous process's parsed authority.

| Notices | Published first | Combined first | Published repeat median / p95 | Combined repeat median / p95 |
| ---: | ---: | ---: | ---: | ---: |
| 0, pending Task | 116.13 | 136.24 | 119.62 / 128.51 | 133.44 / 139.65 |
| 3 | 153.56 | 137.65 | 150.91 / 160.90 | 137.09 / 145.20 |
| 8 | 341.96 | 298.70 | 340.15 / 351.71 | 291.49 / 305.70 |
| 20 | 1,457.20 | 1,354.51 | 1,449.99 / 1,470.80 | 1,349.33 / 1,370.29 |

The empty case cost **13.82 ms more** at the pooled repeat median in
these unoptimized builds. All four paired medians increased (8.5–14.2%).
Both pairs at every populated depth improved. The combined reader
[checks accepted receipts even with zero visible rows](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L117).
The correctness check detects missing obligations. The timings alone
cannot assign the entire difference to a function.

For a separate tenth read in each fixture, Linux inotify recorded eight
receipt registry opens, four supervisor opens (the journal is embedded)
and 186 authority root opens on both builds at every depth. Watches
included closes and checked for overflow or lost watches. These count
observed file opens, with possible event coalescing. They do not count
frame validations, bytes decoded or physical disk reads. Unchanged
opens do not imply constant work as history grows.

### Optimized follow-up for the empty inbox

Repeat only the pending-Task scenario with the same driver, fresh private
install prefixes and both release builds. Four alternating pairs supplied
four first reads and 32 repeats per build. Every empty result was followed
by one completion after release. Observed file opens were unchanged.

| Notices | Published first | Combined first | Published repeat median / p95 | Combined repeat median / p95 |
| ---: | ---: | ---: | ---: | ---: |
| 0, pending Task | 66.55 | 70.02 | 50.19 / 60.50 | 51.87 / 61.88 |

The pooled repeat median rose 3.3%. The within-pair median increases
were 3.47, 0.18, 4.99 and 0.26 ms. Both larger differences occurred when
the published build went first. Order and run-to-run variation limit how
precisely this sample can estimate the cost. No new tolerance was assumed.
Populated inbox and claim comparisons use the unoptimized builds only.

### Recovery claims

Use the existing post-HSA fixture with 1 or 96 eligible blockers on a
settled session. Each process runs eight samples. Restore the original
record bytes outside the timer after checking persisted owner, selected ID
and one attempt. Run five pairs per depth and scenario. The single-reader
timer covers current policy, authority resolution and the claim write.
Its first reader uses a new thread and store, then seven calls reuse the
fixture thread. In the race, start two new threads with separate readers
at a barrier and measure through both joins, including thread creation.
Those repeats do not share a thread cache.

| Routers / blockers | Published first | Combined first | Published repeat median / p95 | Combined repeat median / p95 |
| --- | ---: | ---: | ---: | ---: |
| 1 / 1 | 67.48 | 67.17 | 65.73 / 67.44 | 65.58 / 65.85 |
| 1 / 96 | 87.53 | 87.28 | 85.63 / 86.05 | 85.48 / 86.83 |
| 2 / 1 | 149.24 | 133.99 | 124.09 / 146.92 | 125.33 / 144.02 |
| 2 / 96 | 157.52 | 161.75 | 145.22 / 168.27 | 144.60 / 162.79 |

Each build had 80 uncontested writes and 80 races. Every race recorded
one winning claim and one attempt. On the combined build, 73 losers
refused stale state and seven reported another owner. Single-reader
process read-call deltas rose from 977 to 979 and 1,357 to 1,359.
These are process-wide Linux `/proc/self/io` syscr deltas less one
counter read. They cannot identify which file was read. The change stayed
at two calls across both depths. Repeated claim medians differed by at
most 1.24 ms. These measurements stop before router launch or settlement.

## Evidence for C2.5

Use the combined tree above as the review subject. Check the
[projection and claim boundaries](C2-INVENTORY-20261221.md#implementation-and-review-boundary)
against these results. In particular, decide whether the explicit public
turn satisfies the parked-session gate and weigh the empty-inbox cost
against the need to detect missing records. Never restore success for a
partial list. The [existing 384 KiB cache qualification](REGISTRY-COMBINED-CACHE-20261221.md)
remains separate. This experiment did not repeat its release Fork and
Stop workload, change the cache ceiling or grant launch authority.

Local material under `.codex/c2-integrated/` includes `REPLAY.md`, the
source comparison in `inputs.log`, executable manifests, exact test
commands, logs, exit statuses and the CSV generator. The CSV's depth is
the Worker turn count for populated inboxes, zero for the pending Task
and the number of obligations for claims. Empty cells mean unmeasured.
Rows marked `release_inbox` use optimized binaries. The private probes
were compiled only into test executables.

| Private probe or driver | SHA-256 |
| --- | --- |
| Populated inbox probe, `initial-probes.rs` | `85cceaebee256432b9db858150ff4ac1f57f9a5824b1da49020b5e871ea46437` |
| Parked and empty inbox probes, `probes.rs` | `b4ba138e9e149dead638fc6e415d2fac95994d07b35d65f656549ea60839a855` |
| Concurrent publication, `overlap.rs` | `d35eaad85ef3ccae1789b5e3986bab86a4ef935a9032ba4dec8235aba198481f` |
| Single-reader template, `claim.rs` | `4043acb284ae3025ea2a2d58bcfcf17e8ff84ab8e0490170aaa5d7613d53b54f` |
| Contention template, `race.rs` | `dd8ff22c4553e28eb3d54cabe8914f167cfb947b15904fea2a5e7f5242b829de` |
| Populated history driver | `caa65da603312746aa16f870283a7dea8ab2d344e1179897df274d0f91a3d8b8` |
| Parked, overlap and empty history driver | `a1d14e0543215d4a0ae2dff44b004e2a32384779cb96bf15f82f1f85837c58f2` |
