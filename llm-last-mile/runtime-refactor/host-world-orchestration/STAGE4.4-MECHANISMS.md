# Stage 4.4 — Multi-World mechanism comparison

**2026-12-24 UTC · Independently reviewed comparison/prototype specification.**
Canonical checkout `/home/spenser/__Active_code/substrate`, branch
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, baseline
`b61ede1d31f83a5dcac1c517eb15d8a95ddd1682`. This step compares mechanisms and
specifies the private prototype, accounting, reservations and failure evidence.
It does not select a backend/store, implement or run a prototype, apply a private
patch, install anything, change services or consume a live turn.

[Requirements][requirements], [ownership contracts][contracts], the [storage proposal][storage], H-01–06 and
[E3 → E4 constraints][dependencies] remain controlling. Stage 4.5 owns the
evidence-backed recommendation or rejection, exact owner amendments, supported
scope, thresholds and bounded implementation/proof plan. Recording a comparison
does not grant that selection or implementation authority.

## 1. Comparison result and evidence limits

Retain the existing three alternatives: D1 captured private directories, D2 protected
Git snapshots/worktrees, and D3 a sealed immutable lower with private writable layers.
Filesystem clones/CoW are conditional materialization optimizations of these designs,
not another Lane topology or new execution authority. Guest-rootfs/environment
layering remains a separate concern; an immutable OS image does not capture a project.

The October research provisionally preferred **D1 ordinary copies as a research
direction**, because its tested content protocol was simplest and did not require
shared Git metadata or an untested mount. Preserve that rationale, not a production
selection. D2 supplied useful actual text-merge evidence. D3's experiment copied
files and demonstrated a delta protocol; it did not execute kernel OverlayFS/CoW.
No candidate has complete production security, coherent-capture, environment,
admission, retained-recovery or E4 proof. Stage 4.5 must not convert that negative
into acceptance by reducing the requirements.

### Retained evidence, not new experiments

Use the [README R mapping][locations]. The reviewed inputs are
`R/research/report.md`, `R/experiments/{README.md,results.md,resource-plan.json}`,
`R/experiments/runs/run-004/` and the November integration/storage handoff already
indexed in Stage 4.1. The historical R/README's execution allowances and commands
do not carry forward. No old driver was invoked or modified.

| Input | Identity / observation | Qualification |
| --- | --- | --- |
| Research report | SHA-256 `e1e8ed1ca62af69822ab57cc370c94bff914ac589a66d05caa66f673220b7965` | R3's provisional D1 direction and explicit rejected claims for every candidate remain. |
| Experiment summary | SHA-256 `98a484b59f26d458ee20093862b4ea0521cf5c1b52a2735a8bc067c1d0023262` | Run-004 recorded 146 assertions and 19 negative observations, not 146 production guarantees. Direct same-user scope/cache bypasses succeeded. Cache reads were simulated in the parent; two isolated consumers remain unproved. |
| D1 capability observation | Both historical reflink probes refused; successful D1 views used copies. | A historical host result, not a current universal filesystem verdict. |
| Current read-only binding | Linux `7.2.9-1-MANJARO`, Git `2.56.0`, GNU cp `9.12`; `findmnt` identifies this checkout's filesystem as ext4. | No clone, mount, scope, physical-space or performance experiment was run. Generic `stat -f` printed `ext2/ext3`, which is not a feature probe. Rebind actual candidate capabilities at later execution. |

Historical representative-fixture timings below are milliseconds, from one retained
run. “Clone two” creates two directory views, not two fully admitted Worlds. Prepare
includes a Git snapshot for D2; refresh is the common content protocol. State includes
fixture Host/baseline/views/metadata; allocated bytes are per-file accounting, not
unique device bytes, package/build storage or a physical write-amplification result.

| Retained design | Prepare | Clone two | Refresh | Prepared logical / allocated bytes |
| --- | ---: | ---: | ---: | ---: |
| D1 copy | 16.29 | 48.95 | 34.35 | 33,554,860 / 33,652,736 |
| D2 Git | 259.76 | 113.65 | 60.82 | 33,929,166 / 36,196,352 |
| D3 copied delta surrogate | 16.23 | 49.00 | 32.37 | 33,554,860 / 33,652,736 |

Retain the full six-row source and its small/warm/compressible fixture limits. These
numbers neither rank production tail latency nor establish CoW savings. No fresh
equivalent timing driver, inferred device-write ratio or numeric acceptance threshold
is added here.

## 2. Mechanisms against the ownership contract

| Alternative | Materialization and likely cost | Owner/correctness integration | Missing evidence / comparison disposition |
| --- | --- | --- | --- |
| D1 · Captured baseline plus independent private copies | Publish a permitted, coherently captured baseline, then independently materialize each World's working state. Data copied grows with included bytes/files; build/install state needs separate classification and accounting. Each additional Worker in the same World reuses that World, not another whole tree. | Backend retains World/project custody; Host/World destination owners apply selected effects. No dependency on user Git history. Protect baseline/operation metadata from actual Workers; ordinary copy does not supply capture coherence, Worker scopes or revocation. | Strongest existing directory/content evidence and mandatory private control for comparison; actual capture, enforcement, environment and public custody gaps remain. Preserve the provisional research preference; no production selection. |
| D2 · Owner-controlled snapshot Git and detached per-World worktrees | Captured content/history may share repository objects, while working views still materialize files. Git's common repository metadata and configuration increase coordination/custody needs; separate HEAD/index do not remove that shared surface. [Git worktree manual][git] | Use a protected private repository, not the user's `.git` or an ambient branch. Trusted owner operations must govern shared metadata/ref/config/GC access, while real Worker Git/tool behavior remains supported or explicitly unsupported. History and merge tools do not decide policy or admission. | Retain actual capture/text-merge cases; no same-UID security proof, whole-repository integration or all-writer safety. More shared metadata to protect than D1; a Git object store is not a project/Worker security boundary. No selection. |
| D3 · Sealed project lower with separate writable state | A stable baseline may be shared with private writable layers; allocation depends on real mutation/copy-up behavior and metadata, including large-file changes. [OverlayFS documentation][overlay] permits lower sharing but requires nonoverlapping upper/work state and forbids changing mounted underlying trees. | Backend owns layers, mounts, actual lower identity and generation-bound holds. Refresh creates a reviewed new materialization; it does not edit the old mounted lower or mix a new lower with an old upper opportunistically. Source/destination rights and active handles still require the reviewed contracts. | Existing implementation expertise is useful; historical D3 was not a kernel experiment. Must qualify real mount/options, metadata/deletion/rename, retained handles, restart and storage growth before claiming the benefits. No selection. |

**CoW as a qualified optimization.** [FICLONE][clone] provides conditional file-data
sharing and private writes on supporting filesystems. File-clone atomicity is not
a coherent multi-file project capture, Worker permission boundary or recovery protocol.
Require an actual source/destination/filesystem capability result, content/metadata
correspondence and measured block relationships; filesystem name or CLI success alone
is insufficient. Keep a pure-copy comparison and explicit unsupported outcomes.

For reproducibility use explicit modes when later measuring: GNU's documented
`--reflink=always` fails when unsupported, `auto` permits standard-copy fallback,
and `never` disables cloning. [GNU cp source manual][cp] An `auto` success cannot
be recorded as a clone. Rolling manual defaults are not a substitute for pinning
the installed tool behavior. No such copy operation ran in this step.

Common to every alternative: preserve the authoritative Workspace identity and
logical policy root separately from private physical materialization. Merely changing
`cwd`, `spec.project_dir`, an HSA binding or a mount pathname cannot supply an owner
grant. Source/destination custody, permitted relative paths and current policy must
join the actual backing. Do not open a second physical backend to adopt the source.
Compare the same explicit permitted file profile: content, types/modes and supported
metadata, dirty/tracked/untracked inputs, binary changes and deletions. Representation
limits must be reported. Do not silently narrow the profile to make a Git tree,
copy or layer appear equivalent; unsupported fidelity remains unqualified at selection.

### Independent dimensions; no mechanism gets them for free

| Contract dimension | Required across D1/D2/D3; evidence still missing |
| --- | --- |
| Capture and stable state | Coherent permitted cut under a proven capture boundary; Host/sibling edits stay out until explicit refresh. Old cooperative copies are content evidence, not arbitrary-writer capture proof. |
| Same-World collaboration | Separate see/read/write scopes, disjoint progress, overlap serialization/refusal and real alias/descriptor/subprocess revocation. Checkout topology and voluntary reservations are insufficient. |
| Environment | Configuration-owned Lane baseline/typed V1 World overrides; backend-owned private actual realization. Two differently pinned real environments and current permissions are required, not file-tool surrogates. No Host OS/runtime system-package mutation. |
| Integration and recovery | Exact reviewed base/current destination, authorized selected effects, original keys/results, conflicts and partial/unknown custody without replay. Copy, Git merge or filesystem clone does not supply the B01/B03/public-same-backend join or E4. |
| Sharing and secrecy | Current authorized read and trusted publication; actually protected shared bytes/expected digests; private homes, credentials, mutable installs/builds. Same-UID chmod/protocol denial or matching hashes is not protected immutability. |
| Admission and control | Per-World association revision/history, authentic actor/backend grants, existing acceptance/Supervisor/retained owners and actual invalidation. No Lane-global barrier, cap widening, input replay, automatic Host continuation or cache-owned terminal truth. |

## 3. Storage and build reuse comparison

Keep Workspace as budget/discovery boundary, with compatibility and authorized trust
scope checked even across Lanes. Keep a private-only mode; remote/cross-Workspace
sharing is outside the first prototype. Layer a reuse decision over a correctly
isolated private World, rather than sharing writable `target/`, install prefixes,
homes, incremental state or package-manager metadata.

| Reuse choice | What to compare | Acceptance boundary |
| --- | --- | --- |
| Private copies only | Cold/warm private preparation, install, build and cleanup; actual per-World cost. | Correctness control and fallback. Do not copy the whole World's build tree for a Worker/Fork. |
| Verified immutable package/source/toolchain objects | Approved bytes plus provenance and complete compatible inputs, protected producer publication and authorized materialization. | Two actual isolated consumers and denied actual writes before sharing qualification. A cache miss grants no network/installation permission. |
| Sealed dependency/build layers or filesystem clones | Private mutation versus shared-base cost, copy-up/unsharing growth, clean/reinstall/toolchain change and full-copy fallback. | No claim of unique physical savings without qualified accounting; a shared mutable link is not a private copy. |
| Compiler-result reuse | Separate experiment only if actual build cost warrants it; trusted recipe/result binding, relevant source/dependency/toolchain/target/ABI/profile/features/flags/paths/native/environment/script inputs. | Unknown/secret-bearing/nondeterministic input means private work. Faster compilation and physical disk sharing are separate results. No whole-tool-home mounting. |

Changing Lane, environment, policy or generation rechecks compatibility/current access.
Bad, partial, substituted or untrusted objects are rejected before use; private rebuild
is allowed only with existing permission and space. Coalesce identical publication
work only within the same compatible trust scope; unrelated builds remain independent.
No new cache daemon, orchestration layer or execution authority is selected.

## 4. Physical accounting, fallback and concurrent reservations

Proposed accounting for the existing Workspace/backend resource boundary is an input
to H-04/Stage 4.5 owner review, not a selected database or current runtime guarantee.
The ledger follows physical-pool identity and exact operation/World/generation; budget
preferences do not grant allocation, execution or cleanup permission.

Record separately:

1. **Logical contents:** manifest-selected source, baseline, private state, environment,
   build/artifact and recovery bytes/files, including deliberately selected vendored
   data and excluding derived state only by a declared classification.
2. **Per-file allocated observations:** include hard-link identity and sparse-file
   effects; summing `st_blocks` or `du` across clones can double-count shared storage.
3. **Unique physical data and metadata:** qualify a filesystem-aware method for the
   exact fixture/capture cut, count overlapping shared extents once, include protected
   bases, indexes/refs, upper/work/staging and metadata, and identify unmeasured parts.
   [FIEMAP][fiemap] describes extent mappings and permits files to change between
   calls; a mapping scan needs a controlled measurement boundary. Filesystem-specific
   counters must match the actual backend. [Btrfs accounting][btrfs] distinguishes
   total/exclusive/set-shared data; it is an option for a future Btrfs fixture, not
   an installed capability here. Compression/encoded/delayed/unknown extents and metadata
   prevent a generic extent-length sum from being an exact unique-device result.
4. **Peak and growth:** simultaneous live allocations, temporary publication/clone/copy-up,
   retained old generations, private changes and in-flight work. Report physical device
   writes separately if measured; allocated growth divided by edited source bytes is
   not automatically write amplification.
5. **Admission charges and reserves:** committed charged bytes plus outstanding worst-case
   reservations and configured free-space safety reserve. Charge shared bytes once
   within the accounted pool, not once per consumer; pins affect reclaimability rather
   than multiplying unique bytes. Unknown sharing gets a conservative private charge,
   never invented savings.

**Reservation protocol to qualify.** Before preparation/publication, the responsible
resource owner serializes or CASes the original operation's worst-case additional
allocation, including metadata, staging, private copy, enforced private-growth bounds and allowed
fallback. Concurrent preparations cannot each spend the same remaining budget.
Coalesced publication reserves the shared production once and accounts separately for
each consumer's private state; releasing a duplicate hold does not release the producer's
reservation. Multi-pool operations need explicit ownership/reservation joins, not a
promise that one Workspace counter reserves arbitrary filesystem space.

Reservation-to-committed-charge conversion is original-key-bound, durable and
idempotent. Lost publication/conversion ACKs reconcile the original allocation fact;
they do not double-charge it or release it on missing acknowledgment. Coalesced
consumer pins bind the exact publication/generation. Publisher failure, final-reader
release and reaping require an owner-serialized positive cut. Stage 4.5 must bind
the concrete conversion/pin/release cuts; process liveness is not their substitute.

A **total live-World budget** additionally needs an actual enforced allocation
boundary covering admitted native/descendant writes, copy-up and unsharing, not
just preparation estimates or cooperative counters. All such growth must remain
within the supported reserved/quota boundary. If that runtime enforcement is absent
or unqualified, report preparation admission only and leave total-budget support
unsupported under H-04; do not record a bounded-storage pass. No quota mechanism
or privileged filesystem configuration is selected here.

Reservations survive crash/ACK loss and remain correlated to actual staging/pins until
positive commit/cleanup evidence permits reconciliation. Do not free capacity on timeout,
missing process or a cache eviction notification. Protect active readers, in-flight
publication and exact recovery data. Evict only eligible unused reproducible objects;
retain unknown/nonreproducible work. Report pinned/reserved/available amounts and refuse
before starting an operation whose conservative bound cannot fit.

This is cooperation among admitted allocations, not a guarantee against arbitrary Host
writers consuming free space. Recheck actual pool headroom at effect boundaries and
handle ENOSPC honestly. A hard quota/preallocation guarantee requires its own supported
filesystem/owner proof; none is presumed by ledger bookkeeping.

**Full-copy fallback.** An original operation may authorize a finite, recorded fallback
policy. If cloning is unsupported, revalidate source identity, rights, budget and the
reserved full-copy cost before creating/publishing a private copy. Insufficient space
refuses preparation; an `auto` copy result never earns CoW credit. Publish Ready only
after the actual copy/clone/result is verified. Failure after possible work/effects
keeps original partial/unknown state; it cannot trigger a new World, input replay or
discard the old generation merely to retry with another mechanism.

## 5. Private prototype specification; not an execution assignment

Use the existing `R/experiments/scripts/run_matrix.py`, `worker.py`, per-run manifests,
commands/results and inspection conventions as the directory/protocol research lead.
Reuse its exact retained cases where applicable. Its fixed archive root, clean environment,
surrogate identities, per-process/cooperative bounds and current file effects must be
reviewed before adaptation. Preserve original run-001–004 bytes; use a separately owned
fresh output root. No new equivalent runner, proof service or orchestration framework
is justified by this comparison. A narrowly necessary backend/accounting adapter is
later source work with an explicit missing criterion, not a new verification generation.

| Phase / fixture | Concrete question and evidence | Boundary and stop condition |
| --- | --- | --- |
| P-01 · Portable private control | Reuse original small/representative content manifests; compare D1 copy and D2 private Git with the same declared file profile, two independent views and two same-view children. Preserve Host/sibling mutations, selected changes, disjoint/overlap and original interruption cases. Pin exact source/tool versions, cold/warm conditions and endpoints. | Directory/content evidence only. Existing wrapper/same-UID/cache negatives remain failures of desired enforcement. Do not rerun equivalent successful cases without a new affected criterion. |
| P-02 · Real materialization/capture | On an actually supported disposable backend, compare one sealed base with two real per-World writable states; add D3 kernel layers or strict clone only where positively supported. Bind original Workspace policy root separately from physical backing and verify actual owner/generation. Exercise capture drift, Host/sibling negatives and explicit new-cut refresh. | No live-host lower, shared upper/work, fake World identity, private-patch adoption or hidden second backend. Unsupported profile/privilege/capture boundary is NotRun/Unsupported, not a substitute success. |
| P-03 · Actual access and reuse | Real supported Workers/consumers attempt allowed/denied see/read/write, aliases/held handles/subprocess revocation, disjoint/overlap writes and protected artifact mutation. Compare private-only to authorized immutable reuse; one clean/reinstall/change leaves the other unchanged. | No same-user wrapper counted as enforcement, no disabling S3's required positive native/shell edits to pass. Native/home/deny-plan/V2 guards and protected deferral remain; missing supported route blocks the claim. |
| P-04 · Storage/admission/recovery | Compare actual logical/allocated/unique/peak/fallback costs; race two original preparations/publications at the budget boundary; exercise crash, corruption, pins, low-space and unknown results against actual retained state. | A cooperative subprocess counter is not a hard aggregate quota or physical reservation. Failed/unknown cleanup preserves exact state and evidence. No timer-based release or effect/input replay. |

The earlier research envelope was 256 MiB live file state, 5,000 files, 32 MiB
evidence, 16 MiB individual files, 600 s driver wall, 60 s subprocess timeout,
512 MiB per-process address-space bound and at most two children. Preserve its
limitations: it was not a hard aggregate CPU/memory/storage quota. These historical
numbers are a starting estimate for P-01, **not renewed execution authority**, not
performance pass/fail thresholds and not enough to admit mounts, real package builds
or eight Worlds. P-02–04 require their own actual resources/profile/privilege bounds.

Before any later execution, bind a reviewable exact command/fixture manifest to a
fresh root, source hash, installed/runtime artifacts, actual filesystem/kernel options,
authority/profile, permitted writes, capacity/memory/disk/bus/service observations,
timeouts, stop conditions and identity-safe cleanup. Serialize builds, limit jobs and
preserve the developer installation and uncertain old sessions. The historical README's
hardcoded execution command is not a current runnable plan. No VM/volume, mount, service,
network/package download, privilege or account action is implied here.

Full Cargo/npm/pnpm/toolchain rebuilds, cold/warm simultaneous/staggered 1/2/4/8 Worlds
across one/two Lanes and several same-World Workers remain Stage 5.7 qualification.
Use existing instrumentation, matched private controls and C3.6 endpoints where
comparable; separate compiler work, transport/provider time, contention and storage.
No new Start/Resume hot-path scans, lowered cache bounds or reduced verification
are permitted to manufacture a better result. Agree acceptance costs before adopting
a mechanism; additional live calls require a new allowance beyond consumed 90/90.

## 6. Failure cases and why existing evidence is insufficient

Each row names an unresolved contract criterion; only affected/new evidence should
be added later. Required production positives cannot be turned into a successful
refusal or a surrogate case. Preserve failures and unsupported/NotRun statuses.

| Criterion / case | Required observation | Existing gap |
| --- | --- | --- |
| F-01 · Capture changed by concurrent Host writer | A coherent permitted original cut, or conflict/refusal before a published usable baseline; no torn Ready state. | Old directory fixtures did not prove arbitrary-writer capture coherence. |
| F-02 · Untrusted Worker or shared metadata/object mutation | Actual denied access/publication and unchanged sibling/protected content through direct paths, aliases and subprocesses. | Direct same-user scope/cache bypass succeeded; D2 shared metadata and D3 real custody remain unqualified. |
| F-03 · Narrowing/revocation with open descriptor/process | Existing invalidator/fence boundary prevents newly unauthorized effects and retains admitted history. | No real shared-World handle/process revocation proof; a permission snapshot alone is insufficient. |
| F-04 · Disjoint/overlap/rename collision | Disjoint authorized changes survive; overlapping actual effects serialize/refuse with pending work preserved. | Historical flock/CAS was cooperative; real bypass/alias coverage is missing. |
| F-05 · Unsupported clone or filesystem mismatch | Explicit unsupported result, or authorized recorded private fallback only after full-copy reservation and verification. | Historical clone refusal supplied no current clone/private-unsharing or fallback-admission proof. |
| F-06 · Low-space/concurrent allocation | One coherent resource admission decision per operation; no overspent cooperating reservations, false Ready, lost original data or automatic relaunch after ENOSPC. A claimed total budget also enforces native/descendant/copy-up/unsharing growth at runtime. | No real concurrent Workspace resource/pool/fallback accounting or qualified total live-World allocation boundary. |
| F-07 · Producer crash/partial object/corruption | No incomplete object becomes usable; exact original publication/recovery and private rebuild only if authorized/affordable. | Hash rejection existed, but protected producer/custody and real two-consumer use did not. |
| F-08 · Eviction during use/restart/parked work | Actual live/recovery pins protect needed state; eligible reclamation and abandoned staging reconcile through original owner evidence. | Parent-simulated reads and absent real backend/mount lifecycle cannot prove pin safety. |
| F-09 · Refresh/promotion interrupted or destination changed | Exact base/current destination and original per-entry committed/partial/unknown outcome; no replay/rollback fiction or stale clear. | Private selected-sync/public-same-backend gap remains; old content setters were not arbitrary external-effect recovery. |
| F-10 · Environment mismatch/partial installation | Two differently pinned actual Worlds, private mutable state, truthful desired/applied/drift/unsupported results and current authority. | File-tool surrogate, declarations and cache hits are not actual realization. |
| F-11 · CoW growth and physical accounting | Measured unsharing/copy-up/metadata/temporary costs and unique-space accounting; originals/siblings remain correct. | Historical D3 copied files and old allocated-byte sums excluded metadata/device attribution. |
| F-12 · E4/S3/S4/retained native composition | All EV-01–07 and named positive/negative channel and nonzero-turn effects under the actual supported route/immutable policy. | Formal E3 predecessor, protected F and applicable D1/D2/D3/public effects proof remain open. This comparison cannot dispatch or close them. |

## 7. Six holds and Stage 4.5 decision packet

| Hold | Comparison consequence / what remains held |
| --- | --- |
| H-01 · Management grant source | No storage mechanism chooses Workspace/settings/Agent-Profile grant ownership or self-escalation rules. Resolve the concrete owner/schema/invalidators before dependent source admission. |
| H-02 · Worker successor carrier | Copy/clone/remount cannot change logical identity or widen an immutable cap. Versioned retained-owner succession/context/custody publication still needs owner review. |
| H-03 · Environment composition | Artifact keys require exact supported declarations/pins/capabilities; sharing cannot define override schema or claim that a cache hit is applied state. Resolve typed scope and all-writer results separately. |
| H-04 · Capture/access/conflict/effect mechanics | The alternatives and P/F cases narrow the actual discriminators. Complete kernel/enforced/physical proofs remain unrun; the hold is not discharged by comparison or old cooperative results. |
| H-05 · General dispatch/active transitions/E4 | Preserve DEP-01–05 and the B01/B03 participant join. A storage/private-filesystem experiment is not a selected-World authority grant, protected F resumption or E3 → E4 revision. |
| H-06 · Lane-orchestrator first delivery | Materialization choice does not decide V1 hierarchy timing or grant an always-running Lane agent. Stage 4.5 retains the explicit scope/delivery disposition. |

Stage 4.5 must receive: this alternatives matrix; exact retained evidence/source
identities; primary-source limits; actual Passed/Failed/Unsupported/NotRun proof
cells; a concrete supported profile and remaining holds; conservative physical and
peak/fallback admission costs; recovery/cleanup boundaries; reviewed owner amendments;
and a bounded implementation/acceptance plan. The outcome may recommend a mechanism
within evidenced limits, hold the unproved scope or reject all. A complete production
selection is unsupported if its mandatory discriminators remain missing. Do not turn
the D1 research preference into an unconditional adoption or silently select D3's
unmeasured savings. No storage database or general metadata engine is selected.

## 8. Primary-source and current-source binding

Primary sources were read on 2026-12-24 UTC. They describe mechanism semantics, not
qualification of this installed host, policy profile or backend. Git documentation
was requested at `2.56.0`; kernel/Coreutils/Btrfs pages are rolling references and
must be rebound to actual versions/options at execution. GNU's normal HTML page
was unavailable to the browsing tool; the project's source manual was used instead.

| Primary source | Bounded fact used |
| --- | --- |
| [Git worktree][git] | Linked views share common repository metadata/configuration despite private per-worktree files. |
| [Kernel OverlayFS][overlay] | Lower sharing, private nonoverlapping upper/work and restrictions on changing underlying layers. |
| [Linux FICLONE manual][clone] | Conditional per-file shared data/private writes and file-clone consistency; not a tree snapshot. |
| [GNU cp source manual][cp] | Explicit clone/fallback/private-copy modes; success with fallback is not clone proof. |
| [Kernel FIEMAP][fiemap], [Btrfs filesystem accounting][btrfs] | Extent mapping/race limits and filesystem-specific shared/exclusive accounting, not a portable exact total from `du`. |

Source/Cargo inputs are unchanged since the reviewed earlier stages. GitNexus was
refreshed and query/context traced [overlay construction][overlaycode] and
[Workspace checkpoint][sync]. Current [session mounting][session] passes the live
`project_dir` into the overlay; [layering][layering] binds that supplied lower.
Internal Git captures Host history. Reusing those components still requires the
new captured-state/authority joins; neither supplies a proven stable multi-World
baseline merely by existing. No source symbol was edited or new runtime probe run.

## 9. Review and completion

[Targeted independent Sol Extra High review](evidence/STAGE4.4-REVIEW-20261224.md)
passed the comparison, evidence classifications, accounting/reservations and prototype/
failure specification, preserving H-01–06 and E3 → E4. Sol was used under the user's
fallback guidance after Astra review could not complete because of its usage limit.
No Astra acceptance is credited. File-profile fidelity, reservation conversion/pin
cuts and the actual enforced live-storage boundary are explicit selection constraints.
Stage 4.4 is complete as a reviewed comparison/prototype specification. Stage 4.5
selection and exact owner/implementation gates remain the next separate assignment;
this document claims no executed prototype, H-04 closure or qualified sharing.
Preserve E3-A–E; protected E3-F/R11–R13/R18/F1–F14 remain deferred,
unaccepted and unclosed, whole E3/E4 open. C3.6 acceptance and RR-RF-0013 remain
within their recorded limits, both Codex binaries remain 0.156.1, and vendor overrides,
configured selection, pinned Resume and existing performance guarantees are unchanged.

[requirements]: STAGE4.1-REQUIREMENTS.md
[contracts]: STAGE4.3-OWNERSHIP-CONTRACTS.md
[dependencies]: STAGE4.2-E3-E4.md
[storage]: ../../../docs/ideas/multi-world-workspace-cache.md
[locations]: README.md#locations
[git]: https://git-scm.com/docs/git-worktree/2.56.0
[overlay]: https://docs.kernel.org/filesystems/overlayfs.html
[clone]: https://man7.org/linux/man-pages/man2/FICLONE.2const.html
[cp]: https://raw.githubusercontent.com/coreutils/coreutils/master/doc/coreutils.texi
[fiemap]: https://docs.kernel.org/filesystems/fiemap.html
[btrfs]: https://btrfs.readthedocs.io/en/latest/btrfs-filesystem.html
[overlaycode]: ../../../crates/world/src/overlayfs/mod.rs
[session]: ../../../crates/world/src/session.rs
[layering]: ../../../crates/world/src/overlayfs/layering.rs
[sync]: ../../../crates/shell/src/execution/workspace_cmd.rs
