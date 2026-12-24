# Stage 4.3 — Multi-World ownership-contract design

**2026-12-24 UTC · Independently reviewed ownership design; H-01–06 remain held.**
Canonical worktree `/home/spenser/__Active_code/substrate`, branch
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, baseline
`cfe4ef747a9a9f343b77adbd0b22b262b69b8dd0`. The user authorized ownership-contract
design and targeted review, with implementation behind the remaining gates.
[Stage 4.1 requirements][requirements] and [Stage 4.2 dependencies][dependencies]
are controlling inputs. This document proposes semantic owner responsibilities
and operation contracts. Labels below are not Rust types, callable APIs, new
wire/schema versions, source dispatch or a selected persistence/backend mechanism.

Existing [authority owners][authority], [B01–B05][b01], [B03][b03], [E1/E2][e2],
retained-runtime and E3 contracts keep their meaning. The deltas below extend
their design; they do not transfer current authority or promote a seam to proven.
Stage 4.5 must bind the exact reviewed owner amendments and supported profiles
before an implementation assignment. A document, reference or capability label
alone never grants permission.
This general-product design does not expand B01–B05's bounded consumer operation
set: its selected ephemeral/no-send and Workspace-declaration proofs still exclude
consumer-driven create/move/replace/promote and a World-override editor.

### Stage 5.1 native metadata amendment · bounded source acceptance

The user authorized Stage 5.1 after the bounded D1 prototype. Targeted independent
owner review permits independently executable durable Lane metadata; at that cut it
found no supported current-source profile for live World reassociation. The separately
approved live-World amendment below supplies the required production custody and
fencing. No synthetic association proof or stopped session can replace actual
custody/admission/state evidence.

The first metadata surface uses the **existing trusted installed native account**,
not human attestation or a new managed-agent role. Same-UID code that can reach this
native surface shares that identity. Explicit `native_lanes` declarations in covered
installed-home policy select exact Workspace reference/incarnation and separate
read/create/update decisions. Absence/denial refuses. Workspace policy, assigned
Agent Profile, environment and request fields cannot widen these native grants;
no Host execution, file/policy-edit permission, task dispatch or enrollment is granted.
This is a partial H-01 resolution for native metadata only; broader management holds stand.

The native adapter holds the authoritative covered-policy revision and parent lock
through local publication/disclosure, before acquiring the existing Workspace owner
control lock. Aliased policy/control directories must use the same physical lock
without a self-deadlocking second acquisition. Existing policy precedence and execution snapshots remain unchanged; new declarations
validate themselves. Supported policy set/reset compares one parsed preimage under
the existing revision writer lock and rollback is limited to its own exact publication.
Workspace-scoped set/reset rejects native grant edits, including physical home/control
aliases; whole-policy force/reset can revoke but does not install grants. Raw
hostile same-UID writes/universal filesystem ABA are not newly claimed safe.

A separately versioned Lane catalog belongs to the existing Workspace association
authority. It binds native/home/Workspace/control identities and its own incarnation;
it neither rewrites frozen V1 owner/association records nor migrates legacy ephemeral
Lanes. Lane identities outlive session/context objects. Explicit create allocates
no World. Name/purpose CAS uses per-Lane metadata revisions; coherent list pages use
a distinct catalog cut. No World generation or association revision is inferred.

Original-key/equal-input results are immutable and read under current authorization
before freshness checks; changed-input reuse conflicts. Covered-source permissions
and expected revisions gate new effects. Publication uses the existing owned descriptor,
pending-file, sync and atomic-rename patterns. An inert draft is sealed by a synced
canonical intent before candidate creation; the logical result is independent of
the candidate inode. A visible candidate's last key stays uncertain until explicit
recovery confirms directory durability and removes its intent. Earlier committed
originals require the validated journal/base relation. Explicit original-operation recovery
may complete a verified pending candidate under current write permission; ordinary
read/list/history never repair or initialize. Incomplete/corrupt/uncertain state is
retained and refuses unsupported recovery. Size/history exhaustion refuses new work
without pruning original results. The public schema/native CLI and bounded source
increment now pass [affected verification and independent review](evidence/STAGE5.1-NATIVE-LANES-20261224.md).
This accepts metadata only; the separately authorized live-association amendment
and acceptance follow below.

### Stage 5.1 native live-World amendment · source acceptance

After `90120cca0`, the user expressly approved the producer/admission fencing needed
for live binding/reassociation. Targeted independent Sol Extra High design review
under the existing Astra-unavailable fallback permits this bounded ordinary Linux
profile. Its [controlled qualification and final independent acceptance](evidence/STAGE5.1-LIVE-BINDING-20261224.md)
now complete Stage 5.1 within that native source profile.

The existing Workspace association owner remains the sole mutable membership,
association-revision, original-result and possible-launch owner. The backend supplies
immutable physical birth evidence and a per-World kernel exclusion lease. Its Worlds
are disjoint from generic cache/root selection from birth, with an explicitly reserved
ID namespace retained by generic GC and shell purge even after a process dies.
No existing generic/REPL/shared World is adopted or silently migrated.

Native create seals the original key and backend-issued identity before allocating
resources. Bind/move compares exact Workspace/Lane/incarnation, backend physical
World/generation and per-World association revision. The same World/cgroup/backing
survives a move; A → B → A does not restore an old selector. Sibling membership or
Lane name changes do not alone stale another World's selected association.

A production service method mints the opaque single-use producer lease from genuine
peer identity, current explicit native read/execute/retention grants, exact current
membership and physical custody. Initial execution is one fixed trusted read-only
probe/environment through the existing primary bind helper, with tracing and no
stderr-driven retry. It accepts no caller command, project executable, environment,
agent, Worker or PTY producer. The profile refuses unsupported current filesystem,
network or approval requirements rather than weakening them. General B01/B03 Task
admission and dispatch consumer adoption stay in Stage 5.2.

The Workspace owner seals possible launch before fork. The backend's same locked
open-file description survives fork until the child writes itself to the preopened,
identity-checked kernel cgroup descriptor in pre_exec, before its first exec. No
explicit unlock can release that inherited exclusion. Recovery reacquires that exact
lease before checking the original cgroup's whole descendant population. A dead parent
and an empty cgroup alone are insufficient. Missing terminal evidence remains an
unknown original outcome; drain and explicit read-only state/mount disposition do
not fabricate success, replay input or erase history. Current global/Workspace control
locks are released before process/network I/O; the local per-World exclusion remains.

The supported topology uses a dedicated OS process for the traced producer. D1's
same-process concurrent tracing limitation is retained. Native quiescent reassociation
and exercised production fencing pass controlled acceptance, with actual concurrent
siblings, delayed pre-placement child/parent death, remaining descendants, revocation,
lost ACK and cold recovery. General dispatch, writable materialization, deployment
readiness and protected coexistence remain outside this increment. E3 → E4 and
protected E3-F deferral are unchanged.

## 1. Fixed boundaries and proposed owners

Retain Workspace-owned durable Lanes, multiple Worlds per Lane, one current Lane
per associated World, and multiple Workers sharing a World. A Lane is not a
session or checkout. State, permissions, accepted work, terminal truth and physical
custody retain different owners. No new Lane scheduler, inbox, receipt ledger,
physical World registry or hidden session-per-World model is introduced.

| Owner | Proposed responsibility / authoritative facts | Boundary retained |
| --- | --- | --- |
| Workspace association authority alongside HSA | Explicit Lane identity/purpose and references to its baseline/orchestration assignment; World membership, per-World association incarnation/revision, admission holds and immutable historical binding. | No session identity, execution permission, physical World ownership, work acceptance or aggregate terminality. Config content remains with config owners. |
| HSA | Canonical session/caller/lineage, Start selection, Host ownership/posture and exact existing session–World relationship. | No plural session binding, temporary rebind, Lane identity alias or custody adoption merely to satisfy a selector. Attach remains input-free; continuation/submission has separate authorization. |
| WorldDispatchControl | Authenticate/coordinate actual initiating and executing identities, original-key correlation, exact participant joins, effect progress and explicitly activated recovery. | B01/B03's existing proposal/reservation/consume/fence protocol controls task admission. Dispatch cannot mint acceptance, substitute context on retry or become a second Supervisor. |
| B1, B2.1/Supervisor, B2.2 and obligation owners | Original proposal/ACK acceptance, observation/terminal truth, receipts, delivery and review obligations under their existing exact joins. | An association move, filesystem result, Stop ACK, elapsed time, cache hit or UI closure cannot finish work or erase an obligation. |
| Policy/delegation owners and EffectivePolicyResolver; E2 | Current action/read/delegation decisions and parent composition; canonical accepted policy snapshots and immutable cap/commitment history. | Configuration preferences do not widen permission. Current parent AND immutable cap AND turn patch remains the existing retained-turn rule. Active accepted snapshots are not rewritten. |
| Existing World backend, with a project-state custody interface | Exact physical World/generation and resources; captured project baseline/materialization references, private working changes, source-state holds and actual file-effect/cleanup evidence. The interface is added at the backend boundary, not a second physical backend. | It cannot decide human/delegated integration permission, invent accepted work or treat a project snapshot as current authority. Shell coordinates; the actual backend remains sole physical custodian. |
| Destination filesystem owner: existing Workspace sync for Host apply, backend project-state interface for World apply | Destination revision/preimage coordination, authorized selected file effects and original per-entry/result evidence at that destination. | A World backend does not gain Host write authority or own Host file results merely by owning the source. Dispatch coordinates source/destination evidence; neither becomes B1 acceptance. |
| Existing configuration/inventory owners, extended by scope | Lane baseline and World override declarations, supported typed composition, immutable desired provenance, revision-aware mutation results and compatibility observations. | Lane authority stores references, not duplicate config truth. Declarations do not provision, refresh or mutate running state. Credentials remain with their existing auth/gateway owners. |
| Backend/runtime environment owner | Per-World/generation realized installation/configuration state, apply progress and truthful capability/readiness observations. | Applied state is neither desired config nor a cache entry. No runtime system-package mutation, Host OS mutation or implicit backend fallback. |
| RetainedWorkerRuntime with existing policy/HSA/backend owners | Stable logical Worker/task relationship and routing, exact execution-boundary succession where later supported, current lifecycle and Stop/invalidation. | No cap widening in place, relabeled old runs, hidden replacement Worker or fabricated resumability. The successor extension in §5 remains implementation-gated. |
| D1/D2/E3 and existing world-service enforcement | Actual supported envelope, broker-or-disabled side-effect channels, confinement, gateway/secret custody and retained runtime activation as owned. | Placement, projected hints, a pathname or a wrapper convention are not enforcement. Use the existing world-service path; no parallel filesystem sandbox. |
| Handbook/S1 context owners | Semantic resolution, original material/provenance and separate current read/disclosure/use/delivery permission, including authorized context transfer. | No transcript-as-authority, hidden context re-resolution on retry or credential/native-resume-handle copying between boundaries. |
| Lane/UI projections; artifact/cache producers | Authorized, freshness-labeled observations; later trusted immutable artifact publication within the selected storage design. | Neither owns work, permission or readiness. No duplicate durable truth. Cache residency never frees capacity, replays work or determines recovery. |

## 2. References, revisions and operations common to all scopes

Every operation binds the authentic principal and, if distinct, authorized initiator,
executing actor, exact operation/delegation and current owning scope. Client-supplied
paths/names are discovery or selectors, not authority. Owner-issued references retain
store/incarnation, resource kind and exact identity, plus each owner's revision:

- Workspace/Lane identity and Lane membership cut;
- backend-qualified World identity/generation and that World's association revision;
- project baseline/content cut, materialization identity and working-state revision;
- baseline/override/inventory/config revisions, effective desired environment and
  actual realization identity;
- accepted work, immutable cap/snapshot and retained execution-boundary references.

These are distinct meanings. A materialization/environment revision is not a World
generation or a sibling World; a membership-list change is not another World's
association revision. A→B→A, same-bytes config edits and restored directories must
not revive stale authority. Renaming a Lane or adding a sibling does not alone
invalidate an otherwise unchanged selected World.

Semantic mutation inputs are: exact target and expected relevant revision vector,
requested change/selection, original operation key, and current authorization.
The owner fixes normalized inputs and original result under its serialized boundary.
Lookup of an existing key under current read authorization precedes freshness checks
that would falsely reject an ACK-lost success. Equal-input retry joins the original
operation; changed-input reuse conflicts. A different key is not recovery of an
unknown earlier effect. Missing/expired/unavailable history never proves safe replay.

Read/list/reconcile are non-mutating: no enrollment, repair, admission, installation,
new World or recovery writer. Coherent owner-list pages carry an owner cut and explicit
continuation/end; stale cuts require reread. Cross-owner observations identify their
own freshness/completeness and do not promise a global atomic snapshot. Current read
authorization and privacy mappings apply to lists, errors, history and original results;
do not leak hidden World identities or material in a denial.

Use the existing distinction between no-effect refusal/conflict, original committed
result, pending/incomplete accepted material, partial effects, unknown effects,
unavailable/integrity failure and authorized expired history. A generic exception or
“retryable” flag cannot erase these distinctions. Exact serialized carriers/error
codes and their compatibility fences are selected later; frozen V1 records stay strict.

## 3. Lane association and actual admission

**Lane creation/read.** An explicitly authorized, original-key-bound create publishes
one Workspace-owned Lane. It creates no World and reports no runtime readiness.
Open/load/init retains P1's native caller and absent-only approval semantics; no
default Lane/session is fabricated from a directory. Existing narrow selected-Lane
records remain valid historical owner state; they are not silently migrated into
general multi-World authority. Lane views derive work/readiness/attention from owners.
Lane close/archive/deletion semantics are not selected here; no session exit or UI
action implicitly deletes state or stops associated Workers.

**Selected destination.** Read/validate exact Workspace, Lane, backend World/generation,
association revision, operation, relevant config/policy/context and current custody.
Absent, ambiguous, wrong-Workspace, stale or unsupported selection refuses before
new effects. A Lane-only planning request is not executable World work. General
on-behalf-of dispatch requires an actual authenticated selected-World actor/custody
grant and a reviewed composite resolver. Keep the current exact-session route's
equality checks intact; neither a Lane ref nor a fabricated orchestration session
can satisfy missing physical authority.

**B01/B03 join.** Reuse B03 §§4.7–4.9: fixed correlation/actor/request, per-World
association reservation, original B1 proposal and B04 material seal, current E1/E2
inputs and backend custody. Required authenticated joins are durable/read back
before `MaySend`; service consume/close/fence serializes possible effects. Consume
is not B0 Start or B1 acceptance. Acceptance composition waits for all original
required joins; incomplete ACK/publication stays recoverable, never “nothing ran.”
No new send after uncertainty, even if no Start was observed.

Holds protect the selected World, not a Lane-wide completion barrier. Participants
serialize their own facts; retain B03's non-nested participant operations, reverse
correlation and authenticated readback/CAS recovery. Do not hold a global authority
lock across network/process I/O or manufacture cross-owner atomicity from file renames.
Current association moves cannot evade a held reservation or unknown delayed sender.

**Reassociation/replacement.** A separately authorized transition fixes original
World/generation, source/destination associations, project/diff/environment state,
expected revisions and active/in-flight custody. Replacement additionally binds
old and successor realization references and explicit predecessor cleanup/state
disposition; missing cleanup evidence does not make the predecessor disposable.
It validates destination grants
and baseline/override compatibility before committing a new association revision.
The backend alone changes physical generation on actual replacement. A move does
not merge contents, install the destination environment or rewrite accepted history.
Original work remains attributed to its acceptance binding and controllable only
through its exact work owner/current action permission.

The existing first B01/B03 proof keeps association fixed while work is in flight,
nonterminal or state/cleanup-unresolved. Keep that boundary. A later broader active
transition needs an explicit freeze/fence, state-transfer and forward-recovery
protocol; otherwise refuse and retain state. Quiescent-only first implementation
is not proof of the full stateful-transition requirement or a permanent ban on
the confirmed topology. No automatic cancellation, copying or pending-diff disposal.

## 4. Project capture, refresh, selected promotion and Host visibility

The backend's proposed project-state interface owns a permitted captured baseline,
private materialization and working-state/diff history for one exact World. Capture
records source/provenance, permitted path/content/type/mode manifest, exclusions,
current authorization and declared consistency boundary. Dirty/untracked/ignored or
vendored inputs must be classified deliberately; names alone cannot classify derived
build content. `.git/**`, `.substrate/**` and existing protected/type/size/path rails
remain. A baseline reference is not permission to discover/read its contents.
Host destination application remains with the Workspace-sync owner; a World
destination remains with that backend's project-state owner. A source custody
reference alone grants neither destination permission nor physical ownership.

A supported stable profile needs a coherent permitted capture and independent
materialization. Arbitrary concurrent Host writers cannot be frozen by a consumer
mutex, repeated hashes or an approval alone. The selected mechanism must supply a
proven capture/coordination boundary; otherwise report unsupported/conflict/unknown
instead of Ready. No global atomic snapshot or crash guarantee is inferred from
copy, Git commit, mtime or mounted live lower. Mechanism qualification belongs to 4.4.

Refresh and promotion are distinct original-key-bound operations. Prepare fixes
the exact baseline, selected immutable source changes, current destination preimages,
effective read/write policy, actor/delegation, participant holds and applicable gate.
The human or actual delegated authority supplies that gate; no hardcoded approval
role is invented. Source/destination/content drift conflicts or requires explicit
replanning with a new intent; it is not an automatic retry against latest state.

Before each possible effect, revalidate relevant current authority and consume the
owner's effect admission under the validated source/destination boundary. Persist
operation/entry progress before effects and authenticated actual outcomes after them.
The exact serialization and storage are later design inputs; this is not a second
B1 task registry. A crash in the effect/result gap is unknown until original owner
evidence resolves it. Current file bytes, path absence or a second matching checksum
alone cannot attribute the original effect or authorize its replay.

Preflight failures produce no destination-content effect; preparation/hold/staging
effects retain their own reported custody. Later failures retain already-committed effects
and pending/conflicting/unknown entries. No multi-file rollback/all-or-nothing promise
is selected. Publish completion only from exact selected-entry outcomes; clear/retire
only that verified source revision, preserving concurrent/unselected work. Arbitrary
Host writers are not silently claimed transaction participants: a route lacking the
required real destination preimage/effect coordination must refuse that guarantee,
not overwrite on a cooperative-only assumption. Readiness remains honest after partial work.

Explicit refresh installs a reviewed new project cut into the chosen World only,
with active-handle/work coordination; it does not silently alter sibling baselines.
Selected promotion to Host or another authorized World does not move the source
association. Optional sibling propagation is a separate authorized operation with
its own preconditions/conflicts. Availability of updates does not invalidate a sibling.

Keep two explicit profile obligations: stable private state with explicit integration,
and E4's immediate Host-visible case. Do not enable legacy auto-sync in the stable
profile or delete `host_visible=true` to make isolation pass. [Stage 4.2][dependencies]
retains EV-01–07, S3/S4 positives/negatives, E3 → E4 and applicable D1/D2/D3 ownership.
Formal E4/dependent Stage 5.4 implementation and acceptance stay gated; no ordinary
exception is created by this contract. Private selected-sync remains research input.

## 5. Same-World rights, conflicts and Worker continuity

Policy/delegation owners grant distinct discover/see, read and write scope per Worker
under the current Workspace/equivalent parent ceiling. Enforce on actual shell,
native edit/apply, direct-write/tool/MCP, subprocess and other applicable channels
through the existing world-service path. Include rename, links, open descriptors
and processes that survive a turn. Discovery permission is not read or write permission.
Directory separation, shared UID, an immutable project image or voluntary locks
cannot establish those guarantees. Supported capability must report the actual
enforcement coverage; missing coverage keeps that profile unsupported.

**Coordination choice.** Permit independently authorized disjoint work; before
overlapping effects, the responsible project/enforcement owners serialize an exact
write intent or refuse with conflict. A conflict retains both pending proposals;
there is no implicit last-writer-wins/merge policy. The coordination boundary must
cover actual aliases, file/ancestor identity changes and all admitted writers,
including bypass via held descriptors/processes. If the selected mechanism cannot
enforce that boundary, cooperative reservations do not qualify it. Stage 4.4 tests
the boundary and Stage 4.5 fixes exact supported operations/collision semantics.

**Narrowing/revocation.** Preserve the applicable B03 invalidator protocol: deny new
permits, close/fence the old service gate and obtain positive evidence before the
authoritative effect-facing change where required. Already-effective revocation
cannot be postponed by a delayed response. Unsupported invalidator/handle coverage
is unsupported, not a grace period. Work admitted before close keeps its immutable
evidence; emergency cancel/revoke and cleanup remain with their existing owners.
Neither a stable baseline nor cached content pins permission forever.

**Authorized expansion design.** Preserve the same logical Worker, task relationship
and relevant authorized context, without changing any accepted cap/snapshot or old
run attribution. RetainedWorkerRuntime remains the continuity/routing owner; policy
owners authorize a successor execution boundary within the current parent ceiling,
and backend/HSA owners validate actual custody. Fence/quiesce the old boundary,
retain old accepted work/results, prepare exact successor authority and authorized
context transfer, and fix the successor's own immutable cap to the specifically
authorized scope/change within the current parent ceiling. That is a separately
reviewed successor admission, not Continue or Fork and not a rewritten old cap.
Publish the original-to-successor routing join only from
positive participant evidence. Uncertain old work holds the transition; no duplicate
prompt, hidden replacement Worker, copied credentials or automatic replay.

This requires a **versioned retained-owner extension**, not reinterpretation of
E2, `RetainedWorkerManifestV1`, current participant/World-generation checks or a
turn-local patch. Current Continue remains current parent AND immutable launch
cap AND turn patch; parent broadening still cannot expand that cap. The logical
identity-to-execution/participant representation, exact successor publication cut
and recovery carrier are blocking details for 4.5 owner review (H-02 below).
No current scope-expansion API or proof is claimed; the full product requirement
is retained rather than worked around by assigning a different logical Worker.

## 6. Lane baselines, World overrides and actual environments

Configuration owners retain canonical declarations. A Lane references an immutable
baseline revision; each World has an explicit scoped override revision. Resolve
the supported recipe from exact global/Workspace inputs, Lane baseline, World
overrides, inventory/tool definitions, platform capabilities and current permission.
Record that provenance separately from the effective desired environment and the
backend's actually applied realization. Cached bytes or an inventory row are not Ready.

**Composition choice.** Preserve existing global/Workspace config semantics. At the
new scopes use owner-typed, explicit operations: inherit by default, explicitly
set/replace an overrideable value or dependency selection, and reset the local
override to inherit again. Unknown/uneditable dimensions refuse. Dependency identity,
pin/version and supported replacement compatibility belong to the inventory/config
owner, not a free-form installer or shell command. No unreviewed config syntax,
implicit list union or fieldwise mixing of harness/provider/connection/model is
selected. Policy composes restrictively, independently of preference composition.

Removing a Workspace-local B05 boolean declaration keeps its existing meaning:
inherited enablement may remain; it neither suppresses the parent nor uninstalls.
A future explicit World override that masks/replaces an inherited dependency needs
its own supported typed owner operation and permission; it is not retrofitted into
that boolean. Per-World dependency/configuration overrides remain required in V1;
unsupported realizations must be reported rather than dropping this requirement.
Exact override dimensions and typed replacement/reset rules are part of H-03's
blocking supported-schema review, not an excuse for a fake applied-state result.

Mutation compares the relevant inventory/parent/baseline/override revisions and
persists the declaration plus recoverable original result under the owning protocol.
All supported config/deps writers participate; preserve unrelated YAML updates.
Do not silently exclude CLI set/reset/append/remove/list replacement to make a UI
CAS work. Existing revisioned settings publication is reusable, not proof of full
B05 all-writer/original-result semantics. Unsupported external Host edits are not
transaction participants; detect changed preimages where possible and report the
limit without claiming arbitrary-writer atomicity.

Declaration commit causes no install, project refresh or active-environment mutation.
An explicit authorized apply binds exact desired inputs, World/generation, current
policy/custody and supported backend. Partial/unknown installation retains state and
honest applied observations; only exact verified outcomes establish readiness.
Changing a Lane baseline makes updated inputs available; existing Worlds do not
silently catch up. Applying updates or reassociating checks the destination baseline,
existing private state/overrides and active work. Security revocation is immediate
under its own authority contract, not delayed until explicit content refresh.

Mutable prefixes, homes, build/incremental state and credentials stay private to
the relevant World/generation. One World's clean/reinstall/toolchain change cannot
modify Host or sibling state. No runtime system-package or Linux Host OS mutation,
implicit remote/container backend or credential copying is authorized. Reuse and
physical storage accounting remain Stage 4.4–4.5 choices, after private boundaries.

## 7. Management, control and recovery

Workspace and Lane orchestrators remain host-bound; Workers/tasks remain World-bound.
Workspace orchestration normally dispatches to Lane orchestration and mediates
cross-Lane work. Lane orchestration allocates/dispatches across its own Lane's
associated Worlds under actual grants, handles local reports and selectively rolls
up final/approval/clarification/escalation items. It cannot manage a sibling Lane
through its Lane role. Authorized Workspace-level direct redirection takes precedence,
preserves actual initiator/action causation in existing control/obligation owners
and updates Lane orchestration's understanding. It cannot silently rewrite accepted
input/history or bypass exact runtime control. Inspection or clarification alone
need not interrupt work. No competing instruction chain or second delivery/inbox
owner is introduced.

**First-delivery disposition.** The existing bounded B01 exact-destination consumer
proof does not require a Lane orchestrator; its scoped operation set remains.
Neither a continuously running Lane orchestrator nor an automatic management grant
is presumed. This does not select Lane-orchestrator inclusion or exclusion from V1.
Before admitting broader delivery source work, Stage 4.5 must explicitly decide
first delivery/timing and supported hierarchy/control surfaces under H-06, retaining
SCA-07's target behavior and independent authority. No full hierarchical-orchestration
acceptance follows from qualifying the existing bounded route.

Management effects require actual current operation/resource grants from existing
policy/delegation owners. Opening configured state grants none. The orchestrator
cannot self-grant broader Host writes/execution, modify its own governing caps or
treat a skill/configuration edit as permission. This fixes the authority boundary,
not the unresolved storage/precedence of Workspace settings versus an assigned
Agent Profile (H-01). An unsupported management grant source refuses the effect;
it does not invent a new approval or enrollment prerequisite for native open/read.
Worker-owned Tasks remain separately deferred; Host retains current Task dispatch/control.

Recovery uses exact original keys, owner identities/revisions, holds and actual
participant readbacks; ordinary read/reconcile does not activate recovery writes.
Recovery is explicitly activated through an authorized owner/startup path and is
forward recovery, never task/unknown-file-effect replay or latest-state substitution.

| Boundary/failure | Required outcome and custody |
| --- | --- |
| Participant prepared, reply lost | Recover that original operation/result via authenticated reverse correlation; changed-input retry conflicts. Missing counterpart is not proof that delayed writes cannot arrive. |
| Possible send/consume or possible file/apply effect, result missing | Keep unknown state and original holds; fence/read actual owner evidence. No new task, repeated unknown entry, fabricated no-effect refusal or timer-based release. |
| Accepted task terminal, project/cleanup unresolved | Supervisor terminal truth remains; backend/state owner independently supplies state/cleanup disposition before hold release. Terminal alone cannot retire project changes, World resources or Lane membership. |
| Revocation, Stop, restart or coordinator replacement | Deny unauthorized new effects, preserve original accepted evidence and apply exact fencing/ownership transitions. Stop targets original work; unknown physical cleanup stays unknown. Process death/missing paths/EOF is not completion. |
| Refresh/apply/association publication interrupted | Retain original pre/post/partial/unknown facts and state custodian; publish only authenticated original joins or report unavailable/integrity failure. No replacement identity or automatic rollback/discard. |
| Cache eviction, low space or cleanup pressure | Preserve pinned original project/environment/private/recovery data and accepted work. Refuse new preparation when necessary; cache residency does not authorize replay or free Worker capacity. |

Before a supported operation may incur unresolved effects, require the applicable
owner's explicit permission to retain original material and recovery evidence until
positive resolution, without an incompatible unresolved expiry. B01/B03's exact
until-resolution custody, conclusive no-send close or original terminal-plus-state/
custody-close conditions remain controlling. Retention alone grants no current read,
disclosure/use or delivery authority. Finite-only incompatible grants refuse before
possible effects; recovery cannot assume renewal or delete/re-resolve/re-execute.
Completed-history horizons remain separately authorized; expiration is not safe replay.

## 8. Current-source integration and held design details

Source under `crates/`, `src/` and Cargo manifests/lockfile is unchanged from the
reviewed Stage 4.1/4.2 source. Their accepted/observed/prototype classifications remain.
GitNexus was refreshed and queried for association custody, retained policy and
config writers; named source reads refine the integration points, not proof claims.

| Existing source | Exact reuse / necessary later delta |
| --- | --- |
| [Workspace association][association] `read_joined`, `publish_selected_world_association_v1`, current component reader | Existing exact actor/custody/association checks and revisioned selected publication remain. Add separately reviewed durable Lane/general association and B01 joint-admission responsibilities; do not reinterpret the session-keyed selected record as full multi-World authority. |
| [E2 policy resolution][policy] `resolve_retained_turn_policy_material_inner`; [retained manifest][manifest] | Actual code authenticates original cap and participant/backend/World/generation, intersects current inputs and cap, and emits exact snapshot bytes/hash. Preserve it. Logical-continuity succession needs a new retained-owner contract, not removal of these checks or fabrication of a complete manifest without D1/E3. |
| [Config command][configcmd] `try_write_legacy_settings` call, [settings publication][readcut], [deps writers][deps] | Reuse current revision/custody bridge and atomic writer semantics; bind every actual supported writer to the proposed declaration/original-result protocol before claiming B05. New Lane/World scope definitions are not currently supplied by a Workspace boolean edit. |
| [Stage 4.2 current routes][dependencies] and [existing filesystem model][fsmodel] | Preserve native-home unsupported full/read-only/deny-plan guards, V2 refusal, E1 path-narrowing refusal with Host visibility, actual live project lower and legacy conditional clear. They establish no complete ordinary E4 alternative or same-World permission proof. |

The following are explicit blocking design inputs, not weakened acceptance criteria.
Reviewing the ownership/semantic design does not mark these concrete contracts ready.

| Hold | Fixed design / unresolved concrete decision | Required gate |
| --- | --- | --- |
| H-01 · Host management grant representation | Policy/delegation owners alone authorize effects; restricted default and no self-escalation stand. The governing Workspace/settings/assigned-Agent-Profile source, precedence and supported edit authority must be explicitly bound, not assumed to be Workspace policy alone. | Resolve the exact authoritative owner/schema/invalidators in contract review before 4.5 admits dependent source work. No unsupported management operation is exposed meanwhile. |
| H-02 · Logical Worker successor carrier | Same logical identity/context/task and immutable old caps/history are fixed. Retained-owner participant/execution-boundary mapping, positive successor publication/recovery, actual context transfer and current policy/custody joins need a versioned owner amendment. | Consequential retained/HSA/E2/backend/context-owner review before any expansion source fence. No in-place cap widening or ordinary/protected fallback. |
| H-03 · Environment composition scope | Lane baseline/explicit V1 World override, restrictive policy, typed inherit/replace/reset, exact desired/applied provenance and all-writer results are fixed. Concrete override dimensions, dependency mask/replace semantics, supported schema and backend capability matrix remain to be bound. | Resolve before 4.5's implementation plan; prove two actual differently pinned Worlds in 5.5. A declaration-only proof cannot close it. |
| H-04 · Capture/access/conflict and file-effect mechanics | Coherent private baseline, actual same-World scopes, alias/handle/process revocation, disjoint progress, overlap serialization/refusal, exact selected effects and no replay are fixed. Actual enforcement, capture/destination coordination, state materialization and persistent recovery mechanism are unselected. | Stage 4.4 compares and qualifies; 4.5 selects/rejects with evidence. No cooperative-only or inaccessible-native positive substitute. |
| H-05 · General dispatch, active transitions and E4 | B01/B03 current-actor/custody/effect-admission joins, stateful moves and all E4 profiles remain required. Formal E3 predecessor, deferred F and applicable D1/D2/D3 production proof remain unresolved under DEP-01–05. | No dependent E4/Stage 5.4 implementation/acceptance or active-transition promise until the actual prerequisites and separately reviewed supported route are satisfied. No F resumption or dependency revision here. |
| H-06 · Lane-orchestrator first delivery | Host-bound Workspace/Lane hierarchy, Lane-only local dispatch, selective rollup and authorized Workspace redirection precedence are fixed. The bounded B01 proof has no Lane-orchestrator prerequisite. Broader first-delivery/V1 timing and supported control surfaces are unselected; no continuously running agent or automatic grant is assumed. | Stage 4.5 records an explicit scope/timing disposition before broader implementation. Do not infer V1 inclusion/exclusion or full hierarchy acceptance from the narrow proof. |

## 9. Review and acceptance into later design

[Targeted independent Astra High review](evidence/STAGE4.3-REVIEW-20261224.md)
passed owner nonoverlap, proposed project/destination custody, immutable-cap/logical
continuity, environment composition, actual access/revocation/collision requirements
and original-result recovery. A bounded correction made Lane-only local dispatch,
Workspace redirection precedence and first-delivery disposition explicit. Replacement
and successor-cap custody wording was strengthened. H-01–06 remain concrete admission
holds; this review does not declare their final carriers/mechanisms implemented or
ready. Stage 4.3 is complete as a reviewed ownership design. Stage 4.4 comparison is
the next separate assignment; Stage 4.5 selection/owner amendment gates remain.

Later proof remains mapped to MW-01–12, EV-01–07 and DEP-01–05: explicit Lane/ABA/
wrong-Workspace/history and lost-ACK races; exact participant custody/admission;
Host/sibling stable state and selected/conflicting/partial/unknown integration;
same-World real access/disjoint/overlap/revocation; logical identity through authorized
boundary change; two actual differently configured environments; S3/S4 and full E4.
Use existing evidence/instrumentation within scope and affected-delta checks; no new
framework, numeric threshold or duplicate qualification matrix is introduced.

E3-A–E stay valid; protected E3-F/R11–R13/R18/F1–F14 remain deferred, unaccepted and
unclosed; whole E3 and E4 stay open. C3.6 ordinary acceptance, original failures and
RR-RF-0013 are unchanged; both Codex binaries remain 0.156.1 with vendor overrides,
configured selection, pinned Resume and existing cache/performance guarantees.
All 90 live reservations remain consumed. No source, prototype application, build,
installation, service change or live call is part of this contract design.

[requirements]: STAGE4.1-REQUIREMENTS.md
[dependencies]: STAGE4.2-E3-E4.md
[authority]: ../architecture/authority-map.md
[b01]: ../../../docs/contracts/draft/collider-b01-b05-handoff.md
[b03]: ../../../docs/contracts/draft/lane-world-binding.md
[e2]: ../slices/e2-policy-commitments-on-work-and-workers.md
[association]: ../../../crates/shell/src/execution/agent_runtime/workspace_admission_authority.rs
[policy]: ../../../crates/shell/src/execution/agent_runtime/dispatch_policy_commitment.rs
[manifest]: ../contracts/retained-worker-manifest-v1.md
[configcmd]: ../../../crates/shell/src/execution/config_cmd.rs
[readcut]: ../../../crates/shell/src/execution/workspace_read_cut.rs
[deps]: ../../../crates/shell/src/builtins/world_deps/surfaces.rs
[fsmodel]: ../../../docs/internals/world/workspace_sync_filesystem_model.md
