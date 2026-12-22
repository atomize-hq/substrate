# C3.4 — Recovery after a retained Worker finishes

**Ordinary Linux · December 22, 2026** · [Product plan](../C3-RECOVERY.md) · [Interruption tests](C3-RECONCILIATION-20261222.md)

**Original run, before the shutdown repair.** See the
[repeat verification](C3-DELIVERY-20261222.md) for the current results.
In successful runs the router restored one Host
on the original session and World after the Host parked. The Fork still
needed a decision. With automatic attachment disabled, the user
could reattach manually.

When the REPL process exited before the response, the accepted turn
had no recorded completion or interruption after 30 seconds. This
also happened on published C2. A user who closes the terminal can
therefore miss a Worker request even if automatic recovery is enabled.

## What the integration test exercises

The [Linux fixture](../../../../crates/shell/tests/support/worker_requested_fork/disconnected.rs)
runs a real REPL, World service and retained Codex Worker. The Host uses
a scripted native transport. A [loopback provider](../../../../crates/shell/tests/support/worker_requested_fork/responses.py)
holds the final Worker response while the test exits the REPL. The test
waits for the authoritative parked state before releasing that response.
In successful runs the Worker submits a Fork request and a
recommendation, then completes.
The [retained observer](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L12224)
triggers the ordinary router. The test neither seeds obligations nor
invokes the router directly.

The test matches the accepted turn to its terminal journal and each new
notice to its event ID and sequence. It checks the earlier inbox history,
original World binding, retained Worker references and a single accepted
Attach with no input. Four fresh CLI reads leave the inbox, owner, claim
and attempt count unchanged. Host invocation count stays at one. Worker
launch history and Fork and Stop records stay unchanged until the test
explicitly stops the Workers through the recovered toolbox and then
stops the Host.

| Scenario | Successful run |
| --- | --- |
| Router enabled | One router attempt, one receipt and four notices. The original result, request, recommendation and new result remain available. |
| Router disabled | No new owner or attempt on delivery. Public reattachment supersedes the attachment request and records no router success. |
| Permission revoked while parked | The test disables the router before releasing the response. It checks the parked owner and absence of a transition before restoring the original policy for manual recovery. |
| Two Workers | The first request waits while the Host is active. The second arrives after parking. One accepted owner, one settlement receipt and seven notices survive. The older request wins and the newer request uses zero attempts. Both reviews remain unread. |

All four immediate cases passed together on the earlier driver.
The final driver passed three of six tests. Automatic recovery,
revocation and the two-Worker case passed with immediate release.
Both late cases failed, as did one case without an intentional delay.
In the router-disabled case, the Worker journal still held just the start
frame after 30 seconds. The test stopped before manual reattachment.
The two existing inbox reconstruction and immediate child regressions
passed separately. Formatting and shell Clippy with warnings denied
also passed.

### Open issue with a late Worker response

The four cases above release the provider as soon as the Host parks.
Parking changes ownership state before the REPL process necessarily
exits. The two additional tests hold the response until the REPL exits
or three seconds elapse, whichever comes first. They require the same
successful delivery as the immediate cases. The deadline lets a process
that retains its observer finish without waiting forever on the test.

| Build and test | Before response release | Accepted turn after 30 seconds |
| --- | --- | --- |
| C3, `late_delivery` | REPL exited, no continuation pending | Start frame only |
| C3, `late_revocation` | REPL exited, no continuation pending | Start frame only |
| Published C2, same `late_revocation` driver | REPL exited, no continuation pending | Start frame only |

Each REPL exited successfully. Each test failed before the inbox,
attachment or manual recovery assertions. The journal had neither a
terminal nor an interruption. A separate provider-side three-second
delay reproduced all three failures. The private supervisor reaped
the isolated processes. The World still showed active at teardown
in these failures, so they provide no evidence of normal retirement.
The observation window does not establish permanent loss.

The [REPL exit handler](../../../../crates/shell/src/repl/authority_stop.rs#L117)
waits for its issued observers only when a
[Host continuation is pending](../../../../crates/shell/src/execution/agent_runtime/host_continuation.rs#L288).
The [observer](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L12199)
belongs to the issuing process and triggers discovery only after it
receives a qualifying outcome. The exit path can therefore leave an
accepted Worker without anyone recording its result. This failure
precedes any demonstrated claim or ownership transition. It is distinct
from [interruption during attachment](C3-RECONCILIATION-20261222.md).

**Minimum follow-up.** Preserve observation of already issued work on
orderly parking independently of permission to run another Host turn.
Keep scheduling policy, ownership checks and Worker controls unchanged.
Check that the terminal can close promptly with a slow Worker and that
a verified result or interruption becomes durable. Repeat all six cases,
the earlier parking and continuation regressions, and the affected
timings before review. The [C3 row](../../slices/c3-router-ownership-restoration.md)
does not include REPL shutdown or Worker supervision. No product change
was made here.

The loopback provider uses a real Worker tool call. No live account,
protected execution, installation or multi-World operation participated.

## Matched comparison

Published C2 was `1637a4e463487b00e361de1426a109a5e3f010ea`.
The C3 product was `1019c253893801da91d7144bded646064829c824`.
C3.4 changes tests and evidence only. Both used separate locked, offline
Rust 1.89.0 workspace builds without debug information. The saved CLI,
gateway and World service came from the corresponding build before any
test instrumentation. Each run used a private Linux process, mount and
network namespace and verified both Codex 0.156.1 checksums. The three
vendor overrides, UAA and [384 KiB cache](REGISTRY-COMBINED-CACHE-20261221.md)
are unchanged.

The [timing samples](C3-TIMINGS-20261222.csv) are in microseconds.
Tables report milliseconds. The paired delivery driver uses the same
earlier completion and held request on both builds. The driver accounts
for C2 refusing automatic attachment and leaving eligible rows after a
manual win. Each scenario ran twice per build in opposite order. This
small sample characterizes local behavior and establishes no new latency
threshold.

| Median operation | C2 | C3 |
| --- | ---: | ---: |
| Passive Worker turn with router disabled | 2,839.98 | 2,847.30 |
| Response release through REPL exit with router disabled | 683.55 | 690.30 |
| Manual reattachment with router disabled | 2,003.86 | 2,009.16 |
| First inbox read with router disabled | 177.17 | 173.37 |
| Subsequent inbox reads after manual recovery | 185.06 | 184.30 |
| Response release through REPL exit with router enabled | 690.10, parked | 4,435.25, attached |
| Subsequent inbox reads after the enabled case | 187.51, manual | 186.47, automatic |

The release interval includes Worker completion and observer shutdown.
On C3 it includes restoration and settlement. On C2 the same session
still needs a separate manual reattachment. C2 has no successful
automatic restoration latency.

### Claim checks

The [C2 claim driver](C2-DECISION-20261221.md#cost-of-checking-the-evidence)
uses one or 96 blockers. Two pairs ran in opposite order with eight
calls per process. Each first call used a new reader. Single-reader
repeats reused the thread. Races used two new readers and included both
joins. Each build recorded 32 uncontested claims and 32 races, with one
winner and one recorded attempt in each race. Single-reader counts
matched at 1,049 and 1,619 read calls respectively.

| Routers and blockers | C2 first | C3 first | C2 repeat | C3 repeat |
| --- | ---: | ---: | ---: | ---: |
| 1 and 1 | 73.23 | 72.45 | 71.99 | 71.19 |
| 1 and 96 | 96.53 | 96.66 | 94.92 | 93.98 |
| 2 and 1 | 149.37 | 138.67 | 130.28 | 130.07 |
| 2 and 96 | 163.66 | 155.74 | 153.51 | 153.15 |

### Cost of discovery and restoration

In a separate DirectHost fixture, start a genuine session and seed one
local blocker as in [C3.2](C3-RESTORATION-20261222.md). A test-only
driver opens a new authenticated selection for each build against the
same saved session. Time each build's original discovery checks, including
the synchronous configured-home check on C2. Exclude thread scheduling
and initial authentication. Each of four pairs alternates which build
goes first for disabled and settled sessions. The first sample per
process uses a new reader and eight subsequent checks reuse that reader.
The operating system file cache stays warm. Read counts are Linux
`/proc/self/io` syscr deltas less the counter read.

| State | C2 first | C3 first | C2 repeat | C3 repeat | C2 / C3 read calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Disabled with pending work | 9.53 | 10.06 | 9.55 | 9.96 | 207 / 212 |
| Already settled with review pending | 10.79 | 47.97 | 10.76 | 47.40 | 247 / 784 |

The enabled probe first verified C2's refusal on the parked session
and then ran C3 once against that same reservation opportunity. Median
time from router entry through verified owner and settlement was
**2,885 ms** across four C3 launches. Each matched the recorded helper
PID. Only C3 could produce this state. Both builds then read that
settled session. The C2 reader again stopped at the existing refusal.
The C3 reader reported no candidate and repeated checks preserved the
authority observation and ledger. No additional helper was needed.

**Cost for review in C3.5.** The median repeated settled check added
36.65 ms and 537 read calls. [Active-owner reconciliation](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L392)
must distinguish a finished settlement from a missing receipt. The
timings include the complete check and do not isolate individual
functions. This cost occurs on discovery, with no permanent polling
loop introduced. Any optimization must preserve recovery from the
first durable settlement write and fresh checks on changed data.

### Worker controls at equal history depth

Run the existing [stopped history test](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs#L68)
with a retained source and 0 through 20 previously stopped children.
Both builds completed all 21 direct Fork and checked Stop cycles and
retired the World. C2 ran first. The last column takes the median of
the changes at each matched depth. The individual medians use all 21
observations per build.

| Operation | C2 median | C3 median | Matched change |
| --- | ---: | ---: | ---: |
| Direct Fork | 6,919.52 | 6,923.26 | −0.20% |
| Checked Stop | 1,746.42 | 1,726.29 | −0.55% |
| Whole cycle | 8,665.93 | 8,649.54 | −0.28% |

This single pair shows similar timings over the tested range. The
earlier release qualification with 100 prior Stops remains separate.
The exact cache size, copy isolation and warm key and seal rechecks
passed their three targeted tests.

## Reproduction and remaining review

Build each workspace with `cargo build --workspace --locked --offline`.
Build the candidate's `repl_world_first_routing_v1` shell test target.
Run the six ignored `worker_requested_fork::disconnected::` cases
individually through the authenticated Linux harness. Each needs its
own private World. The two selectors containing `_late_` currently fail.
Immediate delivery also depends on shutdown timing.
For the paired controls use the same test driver on
both product triples. The public CLI fixture drives the DirectHost
probes separately. Preserve the original refusal on the C2 side.

The local record in `.codex/c3-recovery/c34/` includes `replay.md`,
source and executable manifests, test-only timing probes and per-case
logs. The SHA-256 of `final.sha256` over the Worker fixture's `mod.rs`,
`disconnected.rs` and `responses.py` in that order is
`96eab5297811bb8f9758d76066a97bf98640680112d9409def8371951b9ec3f0`.
The CSV records a first call as sample zero and repeat calls with
positive indexes. Depth counts blockers for claims and prior Stops for
Fork and Stop. Order gives the position within a pair. The enabled
probe always checks the published refusal before the one C3 launch.
Blank cells denote unmeasured quantities.

An early test checked the inbox at REPL exit and saw only the previous
notice. A later probe observed one journal frame with no terminal or
interruption at that point. The final test waits up to 30 seconds for
the exact accepted turn and, when enabled, its session's settlement.
It checks the exact target receipt separately. The earlier runs ended
before the eventual outcome could be observed. They are excluded from
the timing comparison. An early cleanup attempt also confirmed that
Host Stop refuses while a Worker is retained. Three concurrent Rust
builds were killed during preparation and succeeded when serialized.

The [C3 plan](../C3-RECOVERY.md) assigns independent review and formal
acceptance to C3.5. Review the cost of the settled check, the handling
of incomplete publication, and the distinction between an issued observer
and a missed notification. These results do not establish a periodic
recovery service or a new permission to resume inference.
