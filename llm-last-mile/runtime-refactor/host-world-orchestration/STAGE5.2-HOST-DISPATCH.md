# Stage 5.2 — Dispatch existing Host work into selected Lanes

**Product direction approved December 24, 2026. Implementation paused.**
The first delivery is direct Workspace Host dispatch. A user can ask the existing
Host to assign a Task or Worker to a Lane without preparing a request file.
The acceptance test is an ordinary Host doing that work and retaining control
after disconnect. Stage 5.1 established a smaller capability. Its
[metadata](evidence/STAGE5.1-NATIVE-LANES-20261224.md) and
[live binding](evidence/STAGE5.1-LIVE-BINDING-20261224.md) decisions stand.

This corrects the scope of the paused native-account experiment against
[MW-01–04](STAGE4.1-REQUIREMENTS.md), [Stage 4.3 §3](STAGE4.3-OWNERSHIP-CONTRACTS.md)
and [SCA-02–05, 07–10](../../../SUBSTRATE_CORE_ARCHITECTURE_SESSION_DECISIONS_2026-09-20.md).
It supersedes any local proposal to close 5.2 with a fixed action or defer agent
adoption. It does not ratify a wire schema or authorize source changes.

## What the user should experience

The Host can discover, create and select durable Workspace Lanes, manage their
Worlds within its grants, and choose a destination when launching work.
Workspace discussion, inspection and reconnect need no allocation. Use an
authorized existing selection when supplied. If initial Lane creation is
needed, the Host initiates an explicit, authorized creation operation by
default. Give that operation a durable identity and reconcile its original
result on retry. Concurrent attempts at the same logical creation must converge.
A stale, ambiguous or forbidden choice must never trigger silent replacement.

A Lane identifies an objective. A World supplies its execution environment.
Many Worlds may belong to a Lane. An associated World has one current Lane.
Authorized Workers can share a World. Creating a Lane neither creates a World
nor establishes readiness. For the first dispatch resolve a specific existing
World, offering explicit creation or binding first where needed. Ask for a
choice if several destinations remain plausible. A Lane-scoped view can supply
a default. The Workspace retains its Lanes when the session parks or ends.

Dedicated Host-side Lane coordinators may later receive delegated scope through
the same operations. Keep room for selective escalation and Workspace-level
redirection. No scheduler, permanent Lane agent or hidden Host session per
World is required. Workers still cannot independently dispatch Tasks.

## Where the current implementation diverges

At `6494628e7` the [Host tool inputs and translations](../../../crates/shell/src/execution/agent_runtime/tool_invocation_contract.rs#L809)
accept backend, payload and narrowing and use an existing authenticated World
binding. [Ordinary dispatch](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs)
also validates that binding. In the stopped working tree, `workspace lane-tasks`
instead takes a native account's V2 request for `project_metadata`. Its independent
Start, records and recovery cannot establish Host authorization, prompted work,
Worker continuity or a single lifecycle. Its final public replacement case also
stopped with EPERM. Keep the original evidence, including failures.

**Preserve the caller and select the destination per operation.** Host Session
Authority (HSA) owns the genuine caller and conversation. Workspace authority
resolves the exact Workspace, Lane identity/incarnation, World ID/generation and
association revision. The backend proves physical custody. Use a versioned
selection and explicit authorization for this caller, action and destination.
Keep the original session binding intact. Current exact-session equality checks
remain valid on their existing paths. Where they cannot represent delegation,
introduce a separately validated operation through those owners. Never swap
the Host's World, impersonate a session with a local UID, or accept a raw ID
as a grant. A path, display name, Lane membership or cached result grants nothing.

## Disposition of the paused source

The table refers to working-tree paths relative to `crates/`. Shell paths below
start in `shell/src/execution/` unless qualified. Preserve the original snapshot
before splitting any changes. These dispositions govern the proposed integration,
not immediate deletion. Keep historical data interpretable in its original format.

| Decision | Components | Action |
| --- | --- | --- |
| Keep | Stage 5.1 Lane catalog, association history and physical birth, leases, cgroup and mount fences | Reuse the authenticated management and backend operations. Expose Host-authorized equivalents. Preserve the 5.1 machine interfaces and their limited claims. |
| Adapt | `agent_runtime/workspace_admission_authority/native_lanes/worlds.rs`, its `tasks.rs` and `task_records.rs`, `broker/src/policy.rs`, `policy_snapshot.rs` | Reuse revision checks, locks, reservations, interrupted-publication validation and provenance. Check genuine delegation, current narrowing, observation and retention rights. Native grants, exclusivity and quotas do not define agent policy. |
| Consolidate | `orchestrator_world_dispatch/native_tasks.rs` and `agent_runtime/{state_store,dispatch_policy_commitment,world_work_execution_supervisor}/native_tasks.rs`, including parent module changes | One original key and attempt, proposal, acceptance, immutable policy, execution claim, terminal record and receipt per work item. Reuse existing Dispatch, B1, E2, Supervisor and receipt operations. Preserve distinct native run/span and agent Start identities, codec versions and uncertainty. Do not dual-write acceptances. |
| Adapt selectively | `workspace_open.rs`, `workspace_open/native_lanes.rs`, its `worlds.rs` and `tasks.rs`, `world-service/src/native_lanes{.rs,/tasks.rs}` | Separate reusable destination validation and custody from native-only sequencing. Keep pure readback separate from explicit recovery. Avoid a second Task engine behind the service. |
| Adapt selectively | `world/src/exec.rs`, `world/src/session/lane_worlds.rs` | Retain useful first-execution, launch failure, descendant and cleanup controls where the actual agent launch needs them. Review shared tracing and legacy behavior independently. Preserve Worker sharing without relaxing active-move fences. |
| Remove from ordinary delivery | Task-only changes in `cli.rs`, `workspace_cmd.rs`, `shell/src/lib.rs`, `transport-api-client/src/{lib.rs,transport/mod.rs}`, `transport-api-types/src/workspace_lanes{.rs,/tasks.rs}` | Do not ship the separate fixed-action Task interface as the product workflow. Keep it in the preserved experiment unless an independent consumer justifies a supported interface. Do not remove existing Lane or World management. |
| Keep and retarget | `workspace_open/native_lanes/tasks/tests.rs`, `world-service/tests/native_lane_worlds.rs`, inline backend tests | Reuse stale, conflict, revocation, capacity, serialization, interruption, no-replay and cleanup cases on actual Host work. A passing probe proves only its own route. |
| Defer | Experiment-specific configuration, amendment and assessment, separate native Task API, sustained retention policy | Preserve the stopped evidence. The native 128-key history bound and 1–16 concurrency cap are distinct. Do not import them into agent work. Address retention, saturation and recovery under 5.7. |

## Implementation order and observable exits

These are increments within 5.2. Start with the first useful end-to-end path.
Reuse existing fixtures. Record an exact dependency when a required operation
cannot run instead of substituting a smaller demonstration.

1. **5.2A — Separate the changes.** Verify the preserved files. Trace the
   existing Host Task and Spawn entry points through runtime and service to
   actual physical selection. Map each native transition to a retained owner or
   isolate it. Preserve legacy compatibility, rollback evidence and negative tests.
2. **5.2B — Host management.** First resolve H-01 with the policy and
   delegation owners. Bind operation and resource grants, source precedence
   across Workspace, settings and assigned Agent Profile, edit rights and
   revocation at use. Test restricted defaults and refusal of self-escalation.
   From a real authorized Host, discover or create
   the default Lane, select another, and create or select associated Worlds.
   Prove reconnect, same-key retry, missing authority, wrong Workspace and
   no allocation on inspection. A management receipt is never work acceptance.
3. **5.2C — First real Task.** First resolve the applicable H-05 dependencies
   with a reviewed, supported non-E4 agent execution profile and actual
   admission, state and cleanup evidence. Stop here if that profile is missing.
   Keep one Host session. Use `run_world_task`
   to dispatch a prompted Task into B while another destination A exists.
   Observe the actual executing World independently of the requested IDs,
   return the original receipt and result through the existing Host tools, and
   verify no effect in A. Exercise lost reply, equal retry, changed-input conflict,
   stale A → B → A revision, policy revocation, competing admission and Task cancellation.
4. **5.2D — Retained work.** Use `spawn_world_worker` in two Worlds of one
   Lane and a second Lane. Verify simultaneous sibling progress, permitted
   sharing, direct Host `fork_world_worker` and Host-approved Worker-requested
   Fork. Verify lineage and destination for both. Use `continue_world_worker`
   on the exact parent and child separately. Inspect, message and Stop the
   selected retained Worker without disturbing siblings. Preserve
   separate Task and retained capacity. A missing enforcement capability stays
   open for the affected case. Broader writable isolation belongs to 5.3.
5. **5.2E — Continuity and review.** Park and restore the Host with outstanding
   reviews and work. Recover the same IDs, context provenance, inbox and
   controls without replay. Check cold readback after an authorized move,
   immutable original association, cleanup and capacity recovery. Independently
   review the affected authority, lifecycle and actual integration evidence.
   Report controlled, installed, provider and consumer coverage separately.

At admission join current policy/config and required context, association
reservation and physical custody with the original authorized proposal. Serialize
consume against closure, reassociation and relevant revocation. Reject stale
permits. A reservation, transmission, ACK or local timeout alone cannot establish
acceptance or non-execution. Recover lost ACKs by the original key. Never relaunch
uncertain work. Preserve evidence and applicable charges until positive closure.
Control and disclosure recheck current authority against the original work.
Honor existing policy, spawn, cancellation and recovery performance guarantees.

## Consumer and research map

[Substrate B01–B05](../../../docs/contracts/draft/collider-b01-b05-handoff.md)
and [B03](../../../docs/contracts/draft/lane-world-binding.md) remain the owner
targets. The pinned sources below support design decisions. No integrated
consumer qualification follows from reading them.

- [Collider foundations §§7.3–7.5](https://github.com/atomize-hq/collider/blob/a491f98724e539a3d7a23aa0661b6b99af79c657/docs/agent-native/canonical/01-collider-v1-foundations.md#L384-L415),
  [B01–B05 mapping](https://github.com/atomize-hq/collider/blob/a491f98724e539a3d7a23aa0661b6b99af79c657/docs/agent-native/controller-ownership-plan/substrate-accepted-work-boundary-plan.md#L255-L271)
  and [lifecycle](https://github.com/atomize-hq/collider/blob/a491f98724e539a3d7a23aa0661b6b99af79c657/docs/agent-native/controller-ownership-plan/controller-owner-lifecycle-contract.md#L265)
  require one work identity across Workspace and Lane views. Reopening observes
  the same work. Preserve cursor gaps, original versus current binding, exact
  cancellation and uncertain outcomes. Verify owner-side behavior in 5.2 and
  separately qualify actual Collider adoption before claiming it.
- [Handbook SDK](https://github.com/atomize-hq/handbook/blob/251db9751f23519300f8792fcd41f52ef5ceeefd/crates/sdk/src/lib.rs#L147)
  and [Flow requests](https://github.com/atomize-hq/handbook/blob/251db9751f23519300f8792fcd41f52ef5ceeefd/crates/sdk/src/flow_api.rs#L26)
  show packet operations. For the [open B04 case](../../../docs/contracts/draft/collider-b01-b05-handoff.md#outstanding-positive-path-binding-for-the-selected-b04-case),
  bind a real supported reference, scope, revision, purpose, operation and
  structured refusal with Handbook. Handbook resolves meaning. Substrate verifies
  access, currentness and actual delivery to the selected execution. Record
  omissions and resolved versus injected material. Fail before dispatch when
  required context is unavailable. An empty selection, text prompt or packet ID
  alone cannot qualify that case. Do not equate partial owner tests with Gate C.

Use [archive locations](README.md#locations) and the [research brief](../../../docs/ideas/world-state-environment-research.md).
The following paths are relative to the historical integration checkout's
`.codex/orchestration/world-lane-state-environment-foundations-20261029/`.
Read historical sources in place. Do not replay archived commands or allowances.

| Stage | Evidence to reuse and remaining proof |
| --- | --- |
| 5.2 | `checkpoints/task01-task20-integration-20261104/{integration-checkpoint,next-slices-and-storage}.md` and sibling archive `../host-world-v2-research-20261205/tasks/07.md` preserve allocation, shared backend and retained Spawn constraints. Reuse [C3.6](evidence/C3.6-REASSESSMENT-20261222.md) recovery and Stop controls on the new route. |
| 5.3 | `research/report.md`, `experiments/results.md` run-004 and [D1](evidence/D1-PRIVATE-PROTOTYPE-20261224.md) supply copy, overlap and conflict cases. Prove private writable state, real per-Worker visibility, read/write restrictions, revocation and collision handling. D1 used separate service processes. Same-process tracing remains unqualified. |
| 5.4 | Inspect `implementations/selected-sync-task20-private-integration-20261104/observations/final-author-original-v9.md` and its sibling tree `evidence/combined-build-v3/final-a63-to-v9.patch` (SHA-256 `9df8aa6c4f52c1f62abe487ed1b448311a76f7d0db58f14bded71382c0c56a99`). Compare the older `selected-revision-sync-20261102` contribution before porting cases. Reuse conflict, partial-effect and original-result tests. G001 lacked the installed same-backend route. Review this before 5.3 state design. Keep E3 → E4 and distinct Host-visible sync proof. |
| 5.5 | Reuse the checkpoint's environment proposals and [World Deps](../../../docs/reference/world/deps/README.md). Lane declarations and V1 World overrides need authorized mutation, applied-state readback, drift and partial readiness tests. Keep B05 local edits distinct from installation. |
| 5.6 | Reuse the same-owner mutation counterexample in run-004 and [storage plan](../../../docs/ideas/multi-world-workspace-cache.md). Prove two real isolated consumers, denied writes and private fallback. Qualify compiled outputs separately. |
| 5.7 | Compare D1 private costs and matched C3.6 intervals at 1/2/4/8 Worlds and one/two Lanes. Include same-World controls, saturation, sustained key lookup and recovery, peak storage, contention and cold/warm latency. Define thresholds before performance claims. |

Carry H-02 and MW-06 across 5.3 enforcement, 5.5 environment changes and
5.7 recovery. Authorized scope expansion must retain the logical Worker, task
and context. Bind a versioned successor to a newly authorized immutable cap.
Keep old caps immutable. Prove quiescence, authorized context transfer, routing
and recovery without duplicate input. Hold uncertain work. No silent replacement.

No 5.3 release, installation, additional account turns, protected E3-F work or
UAA cutover follows. Keep both Codex qualification binaries at 0.156.1 and
the vendor overrides. This document changes no earlier acceptance result.
