# Stage 4.1 — Multi-World product requirements

**2026-12-23 · Requirements reconciliation complete; independently reviewed.**
Bound to `/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, source/record baseline
`61fc1a32a6f03845725560b44d5773a6cfc7f238` (product repair `51bd264b8`).
The user authorized Stage 4.1 after [C3.6 installed acceptance][c36]. This document
reconciles required outcomes, existing research, current source and missing proof.
It selects no backend, storage format, owner-contract amendment or implementation.

## Authority and evidence

The [architecture dossier][sca] SCA-01–12 supplies confirmed product intent.
The [checkpoint][checkpoint] makes B01–B05/B03 the established build target despite
draft labels; their proposed interfaces are not thereby callable or proven.
[B03][b03] and [B01–B05][b01] retain the detailed identity, admission, policy,
current-use, custody, history and mutation contracts. This reconciliation does not
replace those owners or resolve their open engineering choices by implication.

The [research brief][research] defines required questions; the [storage proposal][storage]
adds the evaluation scope. Research recommendations and private prototypes are
inputs, not accepted mechanisms. Source observations below were read at the pinned
baseline; no new runtime tests or experiments were run for this documentation step.
Existing proof retains its original source, platform and route limits.

Stage 4.1 completes when the walkthrough, requirement map, source reconciliation
and unresolved design gates are independently reviewed and recorded. Stages 4.2–4.5
remain separate work. Stage 5 implementation follows their reviewed design and
selection gates. This document grants no install, privilege, provider or live-call
allowance. The C3.6 ceiling remains fully consumed at 90/90.

## Product model and observable requirements

The IDs below index this reconciliation, not new authorities or public API types.
“Required” means established product/owner-contract behavior. “Evaluation” means
an existing research/planning condition to resolve before selecting a mechanism;
it does not promote a proposal into an approved runtime contract.

| ID / standing | User-visible outcome and refusal boundary | Authority / later gate and proof |
| --- | --- | --- |
| MW-01 · Required | A user explicitly creates Workspace-owned Lanes for separate objectives. A Lane can contain several Worlds; several Workers can share one World. Parking/ending an orchestration session or finishing one Worker does not implicitly delete the Lane, discard state or complete other work. Lane durability alone promises neither an always-running process nor reboot recovery. | SCA-03/04; B03 §§2–3, 6. Stage 4.3 defines lifecycle/ownership; 5.1 proves independent identities and lifetimes. |
| MW-02 · Required | Each associated World has one current Lane in its Workspace. Execution names an exact World realization/generation and owner-validated per-World association revision. Wrong-Workspace, forged, absent, ambiguous and stale selections refuse before new effects. A→B→A does not revive an old selector; an unrelated sibling joining or a display-name change does not by itself stale this World's binding. | B03 §§3.1, 4.2–4.4, 8. Stage 4.3 then 5.1–5.2; historical accepted binding remains separately readable under current access. |
| MW-03 · Required | Selecting a Lane/World or passing no-send preflight is not permission to launch. Authenticated initiator/delegation, execution actor, current policy/configuration/context, association reservation, physical custody and actual B1 acceptance must join. Exact original-key/equal-input retries join the original operation; changed-input key reuse conflicts. A lost ACK reconciles the original work; partial joins cannot report either full acceptance or a false “nothing ran.” Inspection and Stop/cancel address the original exact work and present action authority. Original-material/evidence retention has the separate pre-send permission requirement below. | B01 §§3.1–3.4; B02; B03 §§4.3–4.9. Stage 4.3 reviews the existing joint contract before 5.2 general dispatch. Preserve consume/fence/recovery requirements; no session rebind or weakened equality check. |
| MW-04 · Required target; delivery detail open | Workspace and Lane orchestrators are host-bound; World workers/tasks are World-bound. Workspace orchestration is restricted on the host by default. Lane orchestration is scoped to its Lane, normally handles local Worker reports and selectively rolls up final results, approval/clarification or escalation. Workspace orchestration mediates cross-Lane coordination. Authorized direct redirection retains its initiator/causation and updates Lane orchestration's understanding; inspection/clarification is distinct and need not interrupt work. A UI location, path or Lane name grants no authority. First delivery timing and exact intervention/delegation semantics remain design questions. | SCA-01/07–09. Stage 4.3; do not invent a second scheduler/lifecycle owner. Worker-owned Tasks stay separately deferred; the Host retains current Task dispatch/control. |
| MW-05 · Required | After preparation, a World has predictable project state: Host create/edit/delete and sibling writes do not silently change its view. Its writes/deletes stay private until authorized integration. Capture must account for permitted dirty, tracked, untracked and deliberately selected inputs; unsupported capture/file profiles are explicit. A branch, history entry or rootfs image alone is not this guarantee. | SCA-04/05; research project-state rubric. Stage 4.3 defines capture/refresh contracts, 4.4 compares materialization, 5.3 proves actual Host/sibling isolation and state custody. |
| MW-06 · Required | World worker/task session policy can only narrow Workspace policy or its equivalent parent constraint. Workers sharing a World may have distinct see, read and write rights. Disjoint changes survive; overlaps are detected/refused or follow an explicit coordination rule. Narrowing/revocation affects real access, including rename, links, open descriptors and subprocesses. An authorized expansion stays within the current parent ceiling and preserves logical Worker identity and relevant task/context continuity; immutable accepted history is not rewritten. | SCA-02/04; storage qualification matrix. Stage 4.3 must reconcile successor authority with existing caps/history and applicable policy invalidation; 5.3/5.5/5.7 prove actual enforcement. Direct same-user access or cooperative locks alone are insufficient. |
| MW-07 · Required | Refresh is explicit and conflict-aware. Selected changes may advance to the Host or another authorized destination while siblings continue against their own baselines. Promotion, reassociation and optional sibling propagation are separate effects. Only selected authorized effects apply against the exact reviewed base and current destination; conflicts and pending work survive. An operation reports committed, partial or unknown effects honestly and reconciles without replay. | SCA-05; B03 §5; research; [E4][e4]. Stages 4.2/4.3 then 5.4. Preserve protected paths and current rails; no inferred multi-file atomicity, rollback or automatic sibling catch-up. |
| MW-08 · Required | Replacement, reassociation, process restart and retirement remain distinguishable. Before a stateful transition, account for original baseline/diffs, environment/overrides, active or uncertain submissions, accepted history and destination authorization. A move does not merge contents. Unsupported active transitions refuse or remain unresolved; there is no implicit stop, deletion, replacement launch or lost state. | SCA-03/05; B03 §§4.7–5, 8. Stage 4.3 defines custody/transition rules, then 5.1–5.5 and recovery proof. Backend remains physical owner; generation is not a sibling identity or association revision. |
| MW-09 · Required | Worlds inherit a Lane dependency/configuration/policy baseline with explicit per-World dependency/configuration overrides in V1. Inventory, declarations, effective desired configuration and actual applied environment are distinct. Declaration edits cause no automatic install, refresh or active-state mutation. Revision-aware supported writers preserve unrelated edits and the original mutation result after lost ACK/later edits. Actual realizations stay private, capability-qualified and honest after partial work. | SCA-10; B05 §§7/7.1; World Deps. Stages 4.2/4.3/4.4 then 5.5: two actual Worlds with different pinned configurations and Host/sibling negatives. No host OS package mutation, silent backend fallback or policy widening. |
| MW-10 · Required preservation | Parked messages distinguish acknowledgment-only handling without inference, separately authorized bounded reasoning and human escalation/notification; receipt alone grants no reasoning turn. Parking/restoring Host ownership does not itself submit input, approve, continue, Fork or act on Workers. Explicit submission/authorized continuation retains original identity, configured selection, input attribution, settlement and no-replay guarantees. Cache state and Lane presentation cannot complete receipts, free capacity or manufacture terminality. | SCA-06; accepted C2/C3/C3.6; existing HSA/B1/Supervisor owners. Preserve affected controls through later source changes; do not reopen unchanged acceptance. |
| MW-11 · Evaluation | Keep mutable project/install/build state private to the World and relevant generation. Evaluate reuse only within compatible inputs and authorized trust scope; retain a private-only path. Worker/Fork creation should not copy an entire build tree. One World's clean/reinstall/toolchain change must leave Host and siblings unchanged. Reuse must never grant readiness, access, publication or network authority. | Storage proposal; research Q06/Q07. Stage 4.4 evaluates private copies, immutable layers and CoW; 4.5 selects/rejects. Stage 5.6 needs two actual isolated consumers, denied real writes and integrity/recovery evidence before claiming safe reuse. |
| MW-12 · Evaluation / fixed correctness | Evaluate storage from the first private prototype: unique physical shared bytes, per-World/private and temporary bytes, fallback full copies, peak concurrent reservations, pinned recovery data and reclamation. Refuse insufficient space without discarding accepted work. Compare preparation/build/refresh/cleanup costs, cold/warm concurrency and Host Start/Resume/dispatch against matched private controls/C3.6. No numeric threshold is agreed here. | Storage proposal; research cost rubric. Stages 4.4/4.5 fix workloads, bounds, accounting and acceptable costs before acceptance; 5.7 measures 1/2/4/8 Worlds across one/two Lanes plus same-World controls. Keep recovery independent of cache residency and avoid new routine Host-path scans. |

**Original material and recovery custody (MW-03/08).** B01 §§3.2–3.4 and B03 §4.9
require explicit owner permission before possible send to retain original material
and recovery evidence until positive resolution, with no cutoff expiring while
unresolved. An incompatible finite-only grant refuses that profile before send;
recovery cannot assume renewal, extend permission, delete original custody or
re-execute/re-resolve. Positive resolution requires conclusive original no-send
close with participant hold disposition, or exact original accepted-work terminal
plus state/custody close evidence; acceptance alone is insufficient. A separately
permitted completed-history horizon may apply only then. Retention alone grants no
access, disclosure, delivery or current-use authority; independent access/use checks
and revocation fences remain. Timeout/admin action cannot certify no work.

MW-07 has two distinct proof obligations. The new stable project profile requires
explicit integration; E4 also requires a matrix for `host_visible=true`, full
isolation, narrowed allowlists, retained turns, denied writes and explicit
reconciliation under RG-SYNC-01, RG-POLICY-02 and RG-UAA-03. Stage 4.2 must identify
the supported profiles and consumed E3 guarantees. It cannot silently delete the
immediate-visibility case or enable legacy automatic propagation in the new stable
profile. Neither command success nor private selected promotion closes E4.

Configured selection remains configuration-derived and complete across harness,
provider, connection and model; Resume stays pinned without fallback. Development
agent choice does not change qualification/runtime selection. Both Codex binaries
remain 0.156.1 with vendor overrides and existing cache bounds/performance guards.

## Walkthrough: one Workspace, two Lanes, three Worlds

This is a product scenario, not proposed CLI syntax or an already supported route.
Use an implementation Lane with Worlds A and B, and an integration Lane with World C.
Workers A1 and A2 share A. World B explores an alternative while C validates selected
results. Every read/operation below is subject to current authorization.

1. **Open and prepare.** The human opens existing Workspace state without new
   enrollment; only genuine absence offers approved initialization. Explicit Lane
   and World operations establish distinct identities and exact associations.
   Each preparation reports its permitted project baseline, declared/effective
   environment and observed realization. A Lane label or successful configuration
   read cannot imply a ready World. Invalid/incomplete state refuses without repair
   or a parent/default fallback. (MW-01–03, 09; existing P1 boundary.)
2. **Work independently.** A and B inherit the same Lane baseline but use different
   declared tool/config overrides. A1 and A2 receive separately enforced scopes.
   Disjoint writes survive; overlapping writes follow the reviewed rule. Host edits
   and B's edits stay out of A until explicit integration. A clean/rebuild affects
   only A's mutable state. Denied access remains denied through alternate actual
   access paths. (MW-05/06/09/11.)
3. **Admit exact work.** Orchestration selects A with its exact generation and
   association revision. Policy/delegation/custody and the B03/B01 join guard actual
   submission. An association move racing submission resolves under the reviewed
   serialization/fencing protocol, not a check followed by an unguarded launch.
   Missing or lost acceptance is reconciled under the original request; no automatic
   second task. B can keep progressing when unrelated A membership changes occur.
   (MW-02/03/08.)
4. **Advance selected changes.** A proposes a selected result to C or the Host at
   an explicit authorized gate, against the reviewed base/current destination.
   Destination drift/conflict preserves the proposed change and reports its status.
   If only some effects commit before interruption, recovery retains those effects
   and the pending remainder/uncertainty without replay. B remains unchanged and
   usable; an available update alone is not invalidity. A later explicit refresh of
   B incorporates only the selected authorized update or reports conflicts.
   Actual Host filesystem visibility is checked separately under E4. (MW-07/08.)
5. **Change authority or association.** Revocation stops newly unauthorized effects
   at the applicable authoritative boundary even if the project baseline remains
   stable. An approved scope expansion preserves A1's logical identity through the
   reviewed successor-boundary protocol. Moving A to the integration Lane checks
   destination policy/baseline/overrides and retains diffs and in-flight custody.
   Old work remains attributed to its acceptance in the implementation Lane; old
   A→B→A selectors stay stale. An unsupported active move refuses with state retained.
   (MW-02/03/06/08/09.)
6. **Park, recover and retire.** Host parking preserves Lane relationships, Workers
   and outstanding review obligations. Attach restores original Host continuity;
   inference needs separate authorization. Stop targets exact owned work and does
   not imply other work completed. Recovery retains original project/environment
   identity, private changes and partial/unknown operations through cache misses or
   eviction. Cleanup needs actual custody/terminal evidence and cannot discard
   required recovery data to satisfy a storage budget. (MW-01/08/10–12.)

## Current source and proof reconciliation

These are bounded observations, not a new whole-source audit or runtime acceptance.
The link labels identify current symbols/files; historical line numbers in drafts
are not substituted for these reads.

| Current surface | Reusable fact at the pinned baseline | Missing product proof / consequence |
| --- | --- | --- |
| [Workspace open][open], [association owner][association] `read_current_workspace_components_v1`, `publish_selected_world_association_v1`; [P1][p1] and accepted M1/L3 records | Native open/init/no-send has accepted scoped evidence. Source reads genuine Workspace/selected association records; selected publication retains a Lane ref/incarnation and advances a revision. Collections support is narrow (empty collections or selected/first-association observations; runtime liveness is separately NotObserved). | Do not describe Lane state as wholly absent. Equally, these session-keyed selected associations/implicit initial refs do not prove general explicit durable Lane create/list/move, multiple Worlds in one Lane, history or joint send admission. Stage 4.3 must reconcile/reuse them rather than relabel a session as a Lane. |
| [World dispatch][dispatch] `validate_authoritative_world_binding`; [physical owner types][worldapi] `SharedWorldOwnerSpec`, `SharedWorldBindingSnapshot` | Dispatch rejects a requested World/generation differing from the session's authoritative binding. Physical owner types retain orchestration-session/World/generation qualification. Existing accepted work/retained control remains with its owners. | General selected-World dispatch requires the B03/B01 owner/custody join. A plural field, fabricated session, temporary rebind or removal of these checks does not supply it. C3.6 does not prove multi-World delegation. |
| [Session overlay][session] `ensure_overlay_mounted`; [overlay layering][layering] `mount_linux_kernel_only`; [filesystem model][fsmodel] | Current mount passes `self.project_dir` as the lower; the layering code bind-mounts that supplied directory. The documented profile is live host-backed, with shadowed-path exceptions. | Current profile does not establish MW-05's captured stable baseline. An isolated rootfs or history commit does not change this project mount. A new supported profile and actual Host/sibling negatives are needed. |
| [Workspace sync][sync] `run_workspace_sync_impl`; [sync tests][synctests]; [auto-sync hook][autosync] | Relative-path/type/protected-path guards, bounded preflight, conflict policy and conditional `diff_id` clear exist. Apply reads current bytes and mutates sequentially; “applied but pending diffs were not cleared” is a real distinct outcome. Existing automatic sync is a separate configurable hook. | Retain these rails and tests. Mtime/session-start conflict handling and per-file atomic writes do not establish exact three-way selected promotion, multi-file atomicity or E4 acceptance. Explicit stable-profile refresh/propagation needs a reviewed contract, not a reinterpretation of legacy `from_host`. |
| [World Deps][deps], [declaration writers][depswriters] `run_workspace_add/remove`, [config writers][configwriters] `run_workspace_set/reset`, [config model][config], [settings read/write cut][readcut] | Inventory/enabled/applied are distinct. Multiple supported writer families read-modify-write the declaration YAML. Linux config writes can use `try_write_legacy_settings` revisioned publication; supported fallback retains the ordinary atomic writer, without fallback on transaction/I/O failure. Runtime system-package operations remain probe-only; Linux host-native provisioning must not mutate the host OS. | Preserve that existing revision bridge; it does not supply the full B05 expected-revision/original-result/all-writer protocol. Global/Workspace config fields are not proof of Lane inheritance, World overrides or two distinct actual environments. Stage 4.3 must inventory all supported writers, not just add a UI mutex. |
| [Internal history][history] and [C3.6][c36] | Host history and ordinary Linux exact-session ownership/continuity, guarded input, Stop and no-replay evidence can be reused within their original scope. C3.6 retains workspace/performance limitations including RR-RF-0013. | History is not a security boundary or stable project capture. Accepted single-World/runtime controls do not certify cross-World or same-World filesystem permissions, protected E3 or broader platform parity. No repeat qualification solely for this Markdown change. |

GitNexus was refreshed for this source reading. Query/context located the Workspace
association and sync paths; oversized dispatch source is not fully indexed, so the
dispatch observations above use direct current-source reads. No symbol was edited.

## Existing research: retain, change, reject, leave open

The private archive is located by [README's R mapping][locations]. Read-only inputs
for this reconciliation were `R/research/report.md` (Q01–Q11, historical assumptions,
D1–D3), `R/experiments/results.md` (run-004 and limits), the November 4
`checkpoints/task01-task20-integration-20261104/{integration-checkpoint.md,next-slices-and-storage.md,source-handoff-release-v1.md}`
and `implementations/selected-sync-task20-private-integration-20261104/observations/e2e-route-original-v3.md`.
These artifacts were neither changed nor executed. Their old W denotes the archive,
not the present canonical checkout. The public brief/storage proposal retain the
discovery links; this document is the Stage 4.1 synthesis, not another experiment ledger.

| Prior input/assumption | Stage 4.1 disposition and evidence limit |
| --- | --- |
| October captured directories (D1), protected snapshot Git/worktrees (D2), immutable lower/private delta (D3) | Retain the three alternatives and R3's provisional D1 ordinary-copy research recommendation: simplest tested materialization without shared Git metadata. Successful D1 materialization used copies after reflink refusal. D2's actual text merge is useful evidence; D3 is a surrogate, not a kernel CoW proof. Costs are fixture-bound and every candidate lacks required production guarantees. Stage 4.4 reuses this rationale; no mechanism is selected here. |
| Same-World cooperative scope/conflict wrappers | Retain disjoint/overlap cases. Reject as access enforcement evidence: direct same-user child access bypassed scopes; uncoordinated edits lost an update. MW-06 needs real boundaries and an explicit collision rule. |
| Read-only cache object and checksum | Retain corruption detection cases. Reject as immutability proof: a same-owner child changed mode/content; parent-simulated reads were not two real isolated consumers. Sharing stays behind private isolation and Stage 5.6 proof. |
| November selected-sync private integration | Retain exact selected-effect, conflict, original-result and partial/unknown recovery test cases and owner-custody constraints. Its installed/public CLI → authorized UDS → actual caller apply → same physical backend positive remained open (META-SYNC-GOAL-001). Private reconstruction/component passes are not adoption or E4 closure; do not copy the candidate into current source during Stage 4.1. |
| Session-owned Lane or one Lane/one realization | Superseded by SCA-03/04. Preserve identity/association distinctions and independent Worlds; do not import the old cardinality to fit current exact-session dispatch. |
| Rootfs image plus one writable overlay per Workspace | Immutable base/explicit lifecycle remain useful ideas. Mutable realization keying must accommodate independent Worlds/generations; rootfs and project baselines are separate. The historical guest-rootfs initiative needs its own delivery decision, neither automatic V1 selection nor automatic SCA-11 deferral. |
| Internal Git/checkpoint implies isolation; filesystem copy implies safe concurrent capture | Reject these inferences. Keep history and protected exclusions; coherent capture, dirty/untracked/ignored content, actual policy and concurrent writers need explicit contracts/proof. |
| New database/file-native store recommendation | Keep transaction, original-result, recovery and query needs as evaluation inputs. No database, Handbook storage engine, shared registry or content store is selected. Evaluate existing owner persistence first; store choice cannot become execution authority. |
| Historical timings/storage and current storage illustration | Retain as descriptive inputs only. Small warm fixtures, simulated layers, logical/allocated proxies and an eight-World arithmetic example establish neither physical sharing nor production throughput/latency. Agree actual workloads/thresholds at 4.4/4.5 and measure physical/peak/fallback costs. |

## Decisions reserved for later gates

These are unresolved acceptance inputs, not permission to weaken requirements or
reopen settled cardinality/independent-advancement/V1 override decisions.

| Gate / question to resolve | Required disposition before dependent work |
| --- | --- |
| 4.2 · What E3 guarantees does each E4 profile actually consume? | Map the E4 matrix to concrete owners/evidence and missing prerequisites. E3-A–E stand, protected E3-F stays deferred and whole E3 remains open. Preserve E3 → E4 unless an explicit independently reviewed revision establishes a bounded ordinary Linux path; unresolved prerequisites block dependent 5.4 work. Stage 4.1 chooses neither bypass nor automatic whole-E3 implementation. |
| 4.3 · How do current selected association records evolve into explicit Workspace-owned Lanes and general dispatch? | Reconcile existing records with B03 per-World revisions and B01 reservation/accepted-work joins, actor/delegation and single physical custody. Preserve historical provenance, service invalidation/fencing and uncertain submission. Review the exact contract delta before source changes. |
| 4.3 · Who owns baseline/environment composition, project capture and stateful transitions? | Define precedence, exact authorized source/destination cuts, coherent capture under concurrent edits, revision inputs, readiness and explicit apply gates. Specify active-work/unknown-effect holds and non-lossy recovery. Reassociation, replacement, refresh and promotion remain separate. |
| 4.3 · How are same-World access, authorized expansion and collisions enforced? | Define current see/read/write semantics within the narrowing parent ceiling, applicable policy invalidation/revocation timing through live handles/processes, logical identity continuity with immutable accepted caps, and overlap handling. Identify unsupported profiles honestly; do not substitute separate Worlds for required shared-World topology or accept a cooperative wrapper as enforcement. |
| 4.3 · What authority/presentation contracts remain open? | Resolve Host management/self-escalation boundaries, Lane-orchestrator first delivery and direct intervention causation without duplicate truth. Derive Lane views from actual owners; do not infer lifecycle enums or gate authority from presentation. Preserve B04 authorized original context/current-use checks and B05 all-writer/original-result requirements. |
| 4.4 · Which mechanisms can meet the fixed outcomes at acceptable cost? | Reuse research alternatives/evidence; compare private copies, immutable layers and CoW, private environment boundaries and safe reuse. Specify bounded disposable experiments only for unresolved claims, exact resources/cleanup, fallback accounting and concurrent storage reservations. No experiment/build/installation is authorized by this requirements step. |
| 4.5 · Is the recommendation and implementation plan acceptable? | Independently review owner-contract deltas, evidence-backed recommendation or rejection, capability limits, thresholds, bounded source steps and acceptance cases. Consequential architecture/authority/isolation/recovery conflicts receive targeted independent review under the user's Astra guidance. No implementation before design/selection acceptance. |

New remote/SSH/VM/container Lane backing, protected execution/UAA cutover,
Worker-owned Task dispatch and cross-platform qualification remain excluded.
Existing platform backends remain. No storage optimization can waive current
authority, original-result retention, no-replay, revocation or performance guarantees.

## Stage 4.1 completion record

[Independent review](evidence/STAGE4.1-REVIEW-20261223.md) passed after bounded
corrections to explicit policy ceilings, original-material custody, request retry
identity, orchestration/reporting and parked-message semantics. Existing config
revision publication and the provisional research recommendation are recorded
without claiming B05 completion or mechanism selection. Documentation references
and diff checks passed; product source and existing C3.6 proof were unchanged.
Stage 4.1 is complete as a requirements reconciliation. Stage 4.2 E3 → E4 review is
the next separate design step; Stages 4.3–4.5 and implementation remain gated.

[sca]: ../../../SUBSTRATE_CORE_ARCHITECTURE_SESSION_DECISIONS_2026-09-20.md
[checkpoint]: ../slices/tasks/ongoing-work-completion-checkpoint.md
[b03]: ../../../docs/contracts/draft/lane-world-binding.md
[b01]: ../../../docs/contracts/draft/collider-b01-b05-handoff.md
[research]: ../../../docs/ideas/world-state-environment-research.md
[storage]: ../../../docs/ideas/multi-world-workspace-cache.md
[c36]: evidence/C3.6-REASSESSMENT-20261222.md
[e4]: ../slices/e4-host-visible-write-sync-contract.md
[locations]: README.md#locations
[p1]: ../slices/tasks/b01-b03-authenticated-preflight.md
[open]: ../../../crates/shell/src/execution/workspace_open.rs
[association]: ../../../crates/shell/src/execution/agent_runtime/workspace_admission_authority.rs
[dispatch]: ../../../crates/shell/src/execution/orchestrator_world_dispatch.rs
[worldapi]: ../../../crates/world-api/src/lib.rs
[session]: ../../../crates/world/src/session.rs
[layering]: ../../../crates/world/src/overlayfs/layering.rs
[fsmodel]: ../../../docs/internals/world/workspace_sync_filesystem_model.md
[sync]: ../../../crates/shell/src/execution/workspace_cmd.rs
[synctests]: ../../../crates/shell/tests/workspace_sync_ws2.rs
[autosync]: ../../../crates/shell/src/execution/auto_sync.rs
[deps]: ../../../docs/reference/world/deps/README.md
[depswriters]: ../../../crates/shell/src/builtins/world_deps/surfaces.rs
[configwriters]: ../../../crates/shell/src/execution/config_cmd.rs
[config]: ../../../crates/shell/src/execution/config_model.rs
[readcut]: ../../../crates/shell/src/execution/workspace_read_cut.rs
[history]: ../../../docs/internals/world/workspace_internal_git_model.md
