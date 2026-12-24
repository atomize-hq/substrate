# Workspace storage and build reuse across Worlds

**Planning proposal · 2026-12-21.** Design storage into the first multi-World
prototype. Qualify sharing separately, once private writes are isolated.
No backend, storage format, policy default or runtime guarantee is selected.

The [Stage 4.1 requirements reconciliation](../../llm-last-mile/runtime-refactor/host-world-orchestration/STAGE4.1-REQUIREMENTS.md)
maps this proposal to product outcomes, current source and missing proof. Its
independent review precedes the later contract, mechanism and selection gates;
it does not select or implement reuse.

The [Stage 4.4 comparison](../../llm-last-mile/runtime-refactor/host-world-orchestration/STAGE4.4-MECHANISMS.md)
is complete after targeted independent review. It specifies private prototype,
physical/peak/fallback accounting, concurrent reservations and actual-versus-surrogate
proof gaps. All six owner holds and E3 → E4 remain; Stage 4.5 retains selection.

The [independently reviewed Stage 4.5 recommendation](../../llm-last-mile/runtime-refactor/host-world-orchestration/STAGE4.5-SELECTION.md)
recommends D1 private-only materialization for the next prototype/reference and
holds production implementation acceptance. It does not adopt shared storage,
CoW or a metadata engine, discharge the six holds or resume old experiments.

## What a user should experience

Two Lanes in one Workspace each start four Worlds from compatible inputs.
Each World sees its own project, install and build directories. A change in
one World can reuse unchanged dependencies. Running `cargo clean`, reinstalling
packages or switching a toolchain affects only that World. Several Workers
using the same World use its existing environment with their own see, read
and write scopes. Their concurrent changes need coordination. Creating a
Worker or Fork should never require copying a World's entire build tree.

Use the Workspace as the **budget and discovery boundary**. Allow reuse across
Lanes only for compatible inputs within an authorized trust scope. A Lane
supplies the environment baseline. A World's overrides determine its actual
inputs. Keep mutable state private to that World and the relevant generation.
Support a private-only mode and tighter isolation for sensitive workloads.
Leave remote and cross-Workspace sharing out of the first prototype.

## Where the space goes

The canonical checkout's `target/` used 5,079,166,976 allocated bytes
(4.73 GiB, `du -s -B1 target`, Linux ext4, 2026-12-21). That is one local
directory with release and musl outputs. Its reusable fraction is unknown.

Illustration with eight Worlds, each using 4 GiB of identical eligible data
and 1 GiB of private data, ignoring metadata and temporary writes.

| Materialization | Physical storage |
| --- | ---: |
| Eight independent trees | 40 GiB |
| Shared 4 GiB cache plus eight full local copies | 44 GiB |
| One immutable 4 GiB base plus eight private 1 GiB changes | 12 GiB |

Avoiding downloads or compilations can still increase disk usage. Compare
private copies against a read-only lower layer with private writes and
filesystem clones with copy-on-write. Measure how quickly a real install,
rebuild or clean forces new allocations. A full-copy fallback needs its own
space check. Never assume a filesystem supports block sharing.

## What can be reused

| Material | Candidate for sharing | Keep private |
| --- | --- | --- |
| Project and toolchain | Immutable captured source blocks with the same permitted manifest, verified toolchain or package layers | Working changes, active install prefixes, overrides, mutable homes and credentials |
| Rust | Verified crate archives, then eligible compiler results or a sealed dependency build snapshot | Writable `target/`, build directory, incremental state, locks, local configuration, build script scratch |
| npm | Verified package tarballs, then eligible immutable installed files | Writable `node_modules`, install layout, logs, lifecycle outputs and package manager state |
| pnpm | Verified package content imported by clone or copy into private storage | Mutable store metadata, project links, patches, generated files and native builds |
| Other tools | Opt in by artifact type once inputs, producer, isolation and invalidation can be established | Unknown, secret-bearing or nondeterministic outputs by default |

[Cargo's build cache](https://doc.rust-lang.org/cargo/reference/build-cache.html)
distinguishes build outputs from compiler reuse. Evaluate a compiler cache
such as [sccache](https://github.com/mozilla/sccache/blob/main/docs/Rust.md)
separately from disk sharing. [Cargo home](https://doc.rust-lang.org/cargo/guide/cargo-home.html)
can include credentials. The [npm cache](https://docs.npmjs.com/cli/v11/commands/npm-cache/)
includes HTTP data, and [npm ci](https://docs.npmjs.com/cli/v11/commands/npm-ci/)
removes existing dependencies. Do not mount a user's entire tool home or
package cache. Evaluate [pnpm's clone-or-copy mode](https://pnpm.io/settings/node-modules#packageimportmethod)
and verify the actual file relationships. Writable hard links into shared
storage let a write change the underlying file for other consumers.

## Rules for the prototype

1. **Separate inputs from results.** Identify stored bytes by digest. Keep a
   trusted manifest linking an eligible recipe to its result and provenance.
   A package archive may match independently of the rest of the lockfile.
   A compiled result needs the relevant source and dependency graph, toolchain,
   target, OS and ABI, profile, features, flags, paths, native libraries,
   environment and script inputs. Unknown inputs mean a private build. Keep
   secrets out of keys, artifacts and diagnostics.
2. **Control both reads and publication.** Check current access before
   materialization. Expose only approved objects. A trusted producer stages,
   checks and atomically publishes complete results. A World cannot change
   shared bytes or their expected digests. Concurrent requests for the same
   result should coalesce within the same trust scope. Unrelated builds
   proceed independently. Reject invalid or partial objects, then rebuild
   privately if policy and space allow. A miss grants no network access.
3. **Separate reuse from project history.** Classify derived content during
   capture so a large local build tree does not enter every baseline, diff,
   checkpoint and promotion. Preserve tracked or deliberately selected inputs,
   including vendored dependencies. Path names alone cannot decide this.
   Promote selected source changes against the reviewed base and current
   destination. A conflict preserves the pending change. Sibling refresh
   remains explicit. Changing Lane or environment rechecks compatibility and
   permissions. Never carry a stale mount into a new generation.
4. **Keep recovery independent.** Retain the exact project baseline,
   effective environment identity and necessary private changes for recovery.
   Protect referenced layers until a recoverable World can be reconstructed
   safely. A cache hit cannot establish readiness, ownership or authorization.
   Eviction cannot drop accepted work, replay an operation or free Worker
   capacity. Avoid filesystem walks and cache validation on routine Host
   Start, Resume and dispatch. Validate material at publication and use.
5. **Bound total storage.** Account for unique shared bytes once, private
   changes per World, temporary copies and peak concurrent reservations.
   Set a Workspace budget and free-space reserve with optional per-World
   limits. Pin active readers, in-flight publications and required recovery
   data. Reconcile abandoned staging after crashes. Evict unused, reproducible
   objects first. Report pinned bytes and refuse preparation before exhausting
   space if reclamation is insufficient. Never silently discard user work.

## Sequence and evidence

The [December 22 sequence](../../llm-last-mile/runtime-refactor/host-world-orchestration/ROADMAP.md#stage-4--multi-world-foundations)
places this work after [C3.6](../../llm-last-mile/runtime-refactor/host-world-orchestration/C3.6-QUALIFICATION.md).
B3.2 through C3 below now have ordinary Linux source decisions. Stage 4
reviews the E3 dependency and plans Host synchronization alongside private
promotion. Stage 5.4 retains the separate E4 proof. Earlier research labels
below describe inputs to this work.

The [architecture decisions](../../SUBSTRATE_CORE_ARCHITECTURE_SESSION_DECISIONS_2026-09-20.md)
and [research brief](world-state-environment-research.md) remain the starting
point. In the [private archive under R](../../llm-last-mile/runtime-refactor/host-world-orchestration/README.md#locations),
see `research/report.md` Q03 and Q07, `experiments/results.md` run-004 and
`checkpoints/task01-task20-integration-20261104/next-slices-and-storage.md`.
The October experiment refused a write through its wrapper, yet a process
with the same user identity changed the object. An independently held digest
detected the damage. Both reads were simulated in the parent. Two isolated
Worlds and protected storage still need proof. The November selected-sync
prototype supplies test cases for conflict handling. Installed backend
behavior and writer isolation remain open.

The archived L1, L2, P1, P2, E1, E2 and K1 names below identify research
recommendations. E1 and E2 here are distinct from Track E runtime slices.
The recommendations grant no implementation authority. The earlier brief
still calls for evidence-backed comparison and recommendation or rejection,
an owner-reviewed contract delta and a bounded implementation and test plan,
followed by explicit review and selection before implementation.

| When | Work and decision |
| --- | --- |
| Before C2 | Resolve [B3.2 and B4 acceptance](../../llm-last-mile/runtime-refactor/evidence/b4-eligibility-20261221.md). Keep this storage plan separate from runtime eligibility. |
| C2 then C3 | [C2](../../llm-last-mile/runtime-refactor/slices/c2-inbox-and-auto-attach-projections.md) rebuilds inbox and attach eligibility projections from obligation state and effective policy without launching a Host or acting on Workers. [C3](../../llm-last-mile/runtime-refactor/slices/c3-router-ownership-restoration.md) consumes eligible claims and restores one sanctioned Host episode through the existing ownership transition. Prove deterministic projection rebuild and race-safe single ownership, including manual reattachment. Keep both independent of cache residency. Durable identity stays independent of paths and any assumption of one World per Workspace. |
| Lane identity and admission | Carry forward L1 and L2 through the [Lane and association owner contract](../contracts/draft/lane-world-binding.md). Establish durable Workspace-owned Lanes and exact World generation and per-World association revision. Prove wrong-Workspace and stale A→B→A rejection, independent sibling association and historical binding. Before general dispatch, join B03 association admission with B01 reservation and accepted-work custody. HSA retains session continuity, the backend retains physical World custody, the acceptance owner retains acceptance, and the Supervisor retains terminal truth. |
| Project state and effects | Carry forward P1 and P2 with private captured baselines and per-World working state, explicit refresh and selected promotion against the reviewed base and current destination. Prove Host and sibling isolation, conflicts, partial or unknown outcomes and preservation of pending work without replay. For Host-visible effects, [E4](../../llm-last-mile/runtime-refactor/slices/e4-host-visible-write-sync-contract.md) follows E3 and requires its own isolation, narrowed-policy and reconciliation matrix. Private selected-promotion prototype tests do not close E4. |
| Environment and private prototype after C3 | Carry forward E1 and E2 through the [environment owner contract](../contracts/draft/collider-b01-b05-handoff.md). Separate Lane declaration and World overrides from actual per-World realization. Declaration causes no automatic install or refresh. Prove exact mutation and reconciliation, then two actual Worlds with different pinned configurations, current access and revocation, Host and sibling negatives, and honest partial-work readiness. Measure private storage and copy costs from the first prototype. |
| Before scaling parallel Worlds | After private writable boundaries, carry forward K1. Prove two real isolated consumers and denied actual Worker writes. Compare immutable base sharing and verified package reuse with private copies. Then test compiled results separately if build cost warrants it. Keep broader protected execution deferred. |

Across these steps, plan and qualify distinct Worker see, read and write
scopes within one World, including current policy narrowing and revocation.
Disjoint writes must survive. Overlapping writes need detection, refusal or
an explicit coordination rule. Prove enforcement and collision handling on
actual access paths, including rename, links, open file descriptors and
subprocesses. Directory separation and cooperative locks alone leave these
obligations open.

Use the existing [World Deps inventory](../reference/world/deps/README.md)
and [workspace sync semantics](../internals/world/workspace_sync_filesystem_model.md)
as integration points. Inventory, applied environment and cache contents
have separate lifetimes.

### Qualification matrix

- Compare 1, 2, 4 and 8 Worlds within one Lane and across two Lanes, plus
  several Workers in one World. Match filesystem, tool versions, resources
  and inputs. Run cold, warm, simultaneous and staggered builds.
- Exercise distinct same-World Worker see, read and write scopes, narrowing
  and revocation. Test disjoint and overlapping writes, bypass attempts,
  rename, links, open file descriptors and subprocess access. Verify the
  selected coordination rule and enforcement on actual paths.
- Exercise Cargo debug/release and target changes, npm clean installs and
  pnpm imports, native add-ons, a changed source file, a changed dependency,
  a different toolchain and a restricted Lane. Compare outputs with clean
  private builds. Check that one World's clean, patch or rebuild leaves the
  others and the Host unchanged.
- Inject producer failure, corruption, policy narrowing, eviction during use,
  restart with parked work, low space and unsupported copy-on-write. Verify
  safe recovery, bounded cleanup and no cross-World modification or disclosure.
- Record preparation, first build, rebuild and cleanup times, bytes fetched,
  actual compiler invocations, contention, cache hits and misses by reason,
  unique physical bytes, peak temporary space and bytes left after retirement.
  Count shared blocks once with filesystem-aware accounting. Compare Host
  Start and Resume with sharing disabled. Agree on acceptable costs before
  adopting a mechanism. Keep the private baseline if isolation fails.
