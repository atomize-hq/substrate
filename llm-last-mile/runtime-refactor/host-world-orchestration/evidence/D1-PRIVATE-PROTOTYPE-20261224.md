# D1 private materialization prototype — bounded acceptance

**2026-12-24 UTC · PASS for the separately authorized private prototype only.**
Canonical checkout `/home/spenser/__Active_code/substrate`, branch
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, preparation baseline
`244a6dea5a72de362bcebac127dbef95c112d067`. The user approved the
[bounded packet](../STAGE4.5-SELECTION.md#first-d1-implementation-packet), genuine
two-World overlap, aggregate accounting and minimal reusable helpers. This accepts
that packet after execution and targeted independent review; complete production
multi-World acceptance and unrelated Stage 5 implementation remain held.

## Implemented scope and proof

One explicitly invoked Linux [integration target](../../../../crates/world-service/tests/d1_private_materialization.rs)
implements verified ordinary-copy preparation of sealed synthetic inputs, original-key
staging/publication/results and recovery. Existing Cargo, World-service policy,
backend/overlay, process telemetry and test child-process patterns supply execution.
No production symbol, public API, dependency, policy/ownership contract or installed
service changed. There is no new scheduler, proof framework or materialization daemon.

Reusable implementation patterns are the sealed manifest checks, bounded ordinary
copy loop, original-key staging/result recovery and inode-deduplicated observations.
Production adoption must bind those operations to the existing owner/resource seams;
the fixture's ready/start rendezvous and fault cuts remain test controls.

The retained 8 × 1 KiB and 256 × 32 KiB payload fixtures are reused, with `same.txt`,
an executable-mode file and an empty directory added as explicit controls. These
are regular-file/binary/mode fixtures, not package/build workloads or arbitrary live
Workspace capture. Each physical private root is its actual policy/project root;
no Lane or logical-Workspace association is fabricated.

| Required exit | Actual result |
| --- | --- |
| Capture/publication | Sealed manifests/modes match before publication. Insufficient allowance, existing destination/original result, source drift and an escaping symlink refuse. Ordinary buffered read/write copies create independent inodes; no reflink or writable hard-link sharing. |
| Actual World execution | Twelve samples, three per fixture at one/two Worlds; 18 distinct backend-issued World IDs, 36 unique execution spans. Allowed relative and absolute edits succeed through the existing service/policy path. Executed process-event identities match original handles and follow-up uses the same World. All strategies report kernel overlay with no fallback. D1 copies remain the project backing; this is not D3 shared-baseline qualification. |
| Genuine concurrency/isolation | All six two-World samples independently write `same.txt` during **1.008183897–1.008799418 s** of measured overlapping in-World activity. Host edit/create/delete and sibling writes do not enter another captured view. All 72 individual Host/sibling read/write probes are explicitly asserted; their diagnostics show the fixture targets absent inside the cages. Host, baseline and sibling lower manifests remain correct. This is namespace/profile evidence, not same-World Worker scopes or revocation. |
| Interrupted preparation | Real child `SIGKILL` at partial copy preserves its exact staging device/inode and partial manifest, without Ready. After publication/before acknowledgment, repeated recovery returns the original receipt and duplicate publication refuses. No new World or model input is submitted on recovery. This does not qualify arbitrary external apply, active World restart or power-loss durability. |
| Cleanup/accounting | Child-owned backend backing is removed and cgroups are empty before results publish. Parent verifies case birth/current device/inode, marker and absent owned mounts before deletion. Unknown partial/control data and the failed first qualification remain retained and charged. |
| Verification/review | The missing-materializer test failed first; implemented core controls then passed. Corrected full qualification passed in **65.66 s**. Workspace formatting and affected target Clippy with warnings denied passed. Fresh targeted independent **GPT-6.2 Sol Extra High** review required concrete fixes and independently confirmed the final source/artifacts below. No repeated settled Stage 4/C3.6 matrix was required. |

## Measured costs and limits

Medians from three samples per fixture/concurrency group. Preparation endpoints
include ordinary copying, hashing/mode verification, per-file synchronization,
original-result publication and storage observations. Execution includes an intentional
one-second in-World hold used to prove overlap. Cleanup below times case-tree removal;
backend release is positively checked but has no separately recorded duration.

| Fixture / Worlds | Capture ms | Private preparation ms per copy | First execution ms | Case-tree removal ms | Maximum sampled allocated state |
| --- | ---: | ---: | ---: | ---: | ---: |
| Small / 1 | 154.357 | 160.042 | 1,112.874 | 0.355 | 847,872 B |
| Small / 2 | 154.616 | 165.729 | 1,101.435 | 0.451 | 1,007,616 B |
| Representative / 1 | 2,797.950 | 2,726.133 | 1,113.549 | 5.044 | 26,066,944 B |
| Representative / 2 | 2,728.959 | 2,774.270 | 1,107.289 | 6.476 | 34,693,120 B |

Aggregate accounting covers the Host-source fixture, captured baseline, private
copies, staging, receipts, visible backend/session/upper/runtime state and retained
failed data. It also charges the incremental evidence journal; it is a **prototype-owned
total**, not a production-overhead estimate. Separate staging-local observations and
live backend snapshots are retained. Sibling backend snapshots overlap in coverage
and must not be summed. Inodes are counted once; merged/bind aliases are excluded.

For the representative fixture the post-backend-release median logical/allocated
amplification is **3.015×/3.099×** at one World and **4.030×/4.122×** at two, relative
to one input fixture. The input source itself contributes one copy. Runtime sampled
peaks, reported separately, include up to **33,848,380 logical B / 34,693,120 allocated B**
and **1,193 files**. The preserved failed run contributes 466,944 allocated B.
Tiny-fixture ratios are dominated by block rounding, fixed metadata and retained proof.

The pinned 120,095,440-byte debug runtime helper is separately reported as a fixed,
read-only bound artifact shared across Worlds, not a per-World copy. Its allocated
120,102,912 B plus the maximum sampled state is 154,796,032 B; shared system/toolchain
inputs are excluded. These are file/directory `st_blocks` observations, **not exact
unique device allocation, write amplification, a hard growth quota or exact peaks**.
Child-private cage tmpfs and filesystem metadata invisible to the parent remain
unmeasured. No CoW benefit or production performance acceptance is claimed.

The corrected run observed 19.564018 aggregate scope CPU seconds and 58,421,248 B
scope memory peak. CPU is observed/stopped at scope level, including descendants;
memory is constrained by the existing 8 GiB/no-swap scope. Measured settled free disk
never fell below 47,174,696,960 B. The 600-second run, 180 CPU-second, 256 MiB/5,000-file,
16 MiB fixture-file, 32 MiB evidence and two-command-child limits stand. Build jobs
were serialized/offline/locked, with 8 GiB scopes and a private target below 16 GiB;
the largest verification build completed in 68 s, and affected Clippy in 39.56 s.

The ~2.7-second preparation cost for the representative fixture is material and is
reported without adopting a production threshold. Earlier R3 directory timings used
different endpoints; they cannot establish a regression or erase this cost. Existing
Host Start/Resume/dispatch paths and verification/cache guarantees are unchanged.

## Preserved failed run and remaining concurrency finding

`qual-01` stalled in the first two-World case: two library service instances executing
on sibling Rust threads left both native shells in `ptrace_stop`. It was stopped
with status 143; no completed qualification is credited. Its initial operation
deadline did not cover that service-side stall. The corrected fixture has a parent
60-second child-operation watchdog. Approximate active wall time of the failed and
corrected attempts was 128 + 66 seconds, within the overall 600-second allowance.

Independent source review identified the process-wide `waitpid(-1, __WALL |
WUNTRACED)` in `crates/world/src/exec.rs` as the likely cross-thread event-consumption
cause. No tracer repair, telemetry disabling, serialized substitute for overlap or
production topology selection was made. The successful fixture uses one long-lived
ordinary service instance per owned OS child, reusing the existing child pattern.
**Concurrent independent service instances in one process remain unqualified.**
Resolve a supported route before relying on that topology in later scaling work;
this finding is not a predecessor to unrelated Stage 5 tasks.

## Evidence identity and independent confirmation

Private root: `W/.codex/d1-private-materialization/run-20261224-D8GZoSYl/`.
Retain `admission.json`, `inside.sh`, source/build manifests and logs, `red.log`,
`core.log`, `qual-01*`, preserved `qual-01/`, `qual-02.log/status`,
`qual-02/work/{results.json,cases.jsonl}`, binary hashes and `summary.json`.
No archived research run was modified or replayed as new authority.

| Artifact | SHA-256 |
| --- | --- |
| New target source, matching isolated build copy | `a9e2e39a196d8908694da7568d3bb06f717b1286811199e89c3ff6827c13ce19` |
| Executed prototype test binary | `82cfec1905385cac05090efbfa3c69fb30c3f7229382ab5c73b8c1df08c36db6` |
| Pinned runtime helper | `fcbf2ae87762c22e1f5b0cb1735913d2f4677ad852b37a9c61799a1b5a1a1de8` |
| Corrected results | `a38ca45cf5deb0ee83d0413911d681004384b2a60e132433d6f4e1c0f88df55c` |
| Incremental case journal | `999824eb3d1802092e88d7b2b7af1753d47ca61bccad10ec10732da19d8609e2` |

Fresh read-only reviewer `/root/d1_prototype_review` used Sol Extra High at standard
speed under the user's authorized Astra-unavailable fallback. It first required
process-separated service execution, individually failing denial checks and exact
identity/accounting/cleanup evidence. Named final confirmation independently parsed
the final artifacts and returned **PASS**, with the measurement qualifications above.
It did not grant full product or protected acceptance. No further runtime proof was
requested for this bounded criterion.

The shared developer socket/service and user bus identities matched before/after.
No installation, network/package action or live model call occurred. Both Codex
binaries remain 0.156.1; vendor overrides, configured selection, pinned Resume,
C3.6 acceptance/failures and RR-RF-0013 retain their limits. E3-A–E stand, protected
E3-F/R11–R13/R18/F1–F14 stay deferred and unaccepted, and E3 → E4/whole E3/E4 remain
open. The six holds apply to their dependent product claims; this private result
closes none by assertion and dispatches no Stage 5 implementation.
