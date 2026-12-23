# Stage 4.2 — E3 → E4 dependency reconciliation

**2026-12-23 · Dependency reconciliation complete; independently reviewed.**
Canonical worktree `/home/spenser/__Active_code/substrate`, branch
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, baseline
`e95d1f6153d5d5ca520636bf3d870b9efee7f07a` (product source unchanged since
`51bd264b8`). The user authorized dependency reconciliation, preservation of
protected E3-F deferral and targeted independent review. This is documentation
and source inspection only; no implementation, experiment, build, installation,
old-owner resumption or live call is authorized by this record.

## Decision

**Preserve the existing E1 → E2 → E3 → E4 sequencing rule.** Current source and
accepted evidence do not establish a complete ordinary Linux alternative for
E4. No dependency revision is selected. E3-A–E remain valid within their accepted
scopes. Protected E3-F/R11–R13/R18/F1–F14 remain deferred, unaccepted and unclosed;
whole E3 remains incomplete. Formal E4 implementation/acceptance remains blocked
by its unresolved prerequisite and its own missing proof. This is not a request
to resume protected E3-F to unblock the roadmap.

Stage 4.3 may continue separately authorized **design** for ownership, baseline,
environment and synchronization contracts while carrying the unresolved inputs
below. Stages 4.4–4.5 comparison, review and selection remain gates before
implementation. A future ordinary Linux dependency revision would need an exact
supported route, equivalent applicable guarantees, a reviewed contract/dependency
delta and bounded proof; naming a limited demonstration does not establish it.

This disposition distinguishes completing the dependency assessment from completing
E3 or E4. [Stage 4.1][req] fixed product outcomes remain unchanged.

## Controlling contracts and accepted evidence

The [slice sequencing spine][sequence] retains E3 → E4 and the separate
E3 → D1 → D2 → D3 chain. [E4][e4] owns the write/sync matrix and the
RG-SYNC-01, RG-POLICY-02 and RG-UAA-03 exit gates. [Invariants 8–11][invariants]
separate World placement from side-effect mediation, require fail-closed
`external_sandbox` channels, retain current-parent AND immutable-cap AND patch
composition, and require existing world-service filesystem enforcement.

Read the dated applicability/closure overlays in [E3][e3], [projection][projection],
[gateway adoption][gateway] and the [gate ledger][ledger] before historical
unadmitted/never-dispatched/unresolved wording. The [ordinary preview decision][preview]
permits the ordinary product without whole-E3 acceptance; it expressly defers
protected positives and excludes E4. That scheduling exception is not an E4
dependency revision or a relaxation of ordinary safety.

| Accepted subject / status | What E4 can consume | What it does not establish |
| --- | --- | --- |
| [E1 terminal closure][e1], implementation `6194788d4`, closure `18f719898` | Strict restricted `world_fs` narrowing, authoritative containment, canonical snapshot, exact-file Landlock/symlink negatives and source-built Linux WorldService proof. Reuse the E1-scoped RG-POLICY-02 clause. | No whole-UAA channel mediation, Host-visible sync matrix or stable captured project baseline. Path material while `host_visible=true` is refused; it is not a positive supported narrowing profile. |
| [E2 terminal closure][e2], implementation `96e102d9f` | Immutable accepted policy/cap joins; future turn = current parent AND immutable worker cap AND turn patch; fork cap stays bounded. Exact snapshot bytes reach per-turn enforcement. Accepted Linux tests prove independent consecutive plans and exact-file/sibling/escape behavior. | E2 explicitly retained an inherited broad full-isolation gap and did not claim E4 or D1–D3 closure. Its accepted source proof is not a present full native-runtime matrix. |
| E3-A · valid landed wire/compatibility scope | Strict additive V2 identity/reference transport and unchanged V1 compatibility boundary. Protected submissions need exact projection/gateway references rather than ambient settings. | Codec reachability is not V2 runtime adoption, permission to send or filesystem enforcement. |
| E3-B · valid landed registry scope | Authenticated projection identity, first-writer/CAS, retained leases, recovery and retirement under existing HSA parent/child custody. | A registry record cannot authorize a file effect, complete an accepted run or retire a World's project state. |
| E3-C · valid landed authoring scope | Authenticated selected config/inventory/artifact inputs and non-secret native projections; source and realization identities remain separate. | Projection hints are not policy enforcement. Original protected roles/renderer retain their historical 0.125 meaning; the separate 0.156.1 component amendment does not migrate the retained producer or prove a protected turn. |
| E3-D · valid landed confinement/exclusion scope | Exact supported artifact/descriptor, process/namespace/cgroup, filesystem-plan and secret/control-boundary primitives; preserve process-wide exclusion and fail-closed unsupported paths. | Primitive/helper proof does not establish the missing protected initial/resumed production custody joins or general per-operation UAA brokerage. |
| [E3-E terminal closure][e3e] · independently landed; installed/synthetic scope retained | Authenticated preparation, one-time gateway handoff/ACK, ReadyClosed, ownership transfer, cancellation/revocation/cleanup and bounded secret-canary evidence. Its installed and recovery receipts remain valid as recorded. | ReadyClosed is not retained Active/Registered; synthetic canary/connected preparation is not real Codex/UAA launch/resume, full secret noninterference, every filesystem channel or E4 proof. Do not reopen E3-E to compensate for missing F. |
| E3-F · deferred, unaccepted/unclosed; whole E3 incomplete | Its **requirements**, not positive completion evidence: connected selected-source/config/auth join, original `take_for_v2` custody, tagged retained ownership, I1/I2, Active/Registered and initial plus at least two sequential resumed integrated turns, with lifecycle/revocation/security/secret negatives and baseline differential. | None of these missing production positives may be replaced with ordinary Start/Resume, component-only 0.156.1 fixtures or a copied credential/config path. No F1–F14 assertion is deleted, waived or marked N/A. |
| [Ordinary L1][l1], [L2][l2], installed [L3/L4][installed], L5 and [C3.6][c36] | Their recorded ordinary Linux configuration, installed-artifact, identity, ownership, continuity, guarded input, exact control/Stop, cleanup and performance evidence. L1 retained unsupported-E3 refusal checks. | They do not promote protected E3/D1–D3 or E4. C3.6 made no claim of a complete Host-visible/narrowed/full-isolation native effect matrix. Its current reassessment supersedes the pre-repair C3.6 HOLD for that ordinary scope, not the ledger-wide gates. |

These are accepted evidence subjects with original pins and limitations, not
new runs against the baseline. Current-source observations follow. Historical
0.125 records stay historical; both qualification/runtime Codex binaries stay
0.156.1 with vendor overrides. Configured harness/provider/connection/model
selection and pinned Resume remain mandatory; development-agent choice changes
none of them. All 90 C3.6 live reservations remain consumed.

## E4 requirement → consumed guarantee → remaining proof

The matrix applies to **explicit supported profiles**. It does not assert every
policy combination is supported or reinterpret an unsupported refusal as a
successful allowed-write test. Full isolation's World-to-Host non-visibility and
MW-05's stronger Host/sibling-to-World stable-baseline requirement are distinct.

| E4 case | E3 and adjacent guarantees actually consumed | Accepted input and missing acceptance observation |
| --- | --- | --- |
| EV-01 · `host_visible=true`, allowed write | Exact actor/World/generation and accepted E1/E2 snapshot; supported runtime placement; protected execution additionally consumes E3 projection identity, confinement, gateway custody and F's actual activation. E3 does not choose Host sync policy. | Observe the actual Host preimage/postimage at the defined write boundary, independently of provider/native/command completion. Current routing can select the project directory, but no current accepted full E4 matrix proves this case in composition with the others. Retain this positive requirement. |
| EV-02 · Host-visible denied write | Current effective write denial and fail-closed enforcement before effects; same immutable identity/policy joins as EV-01. For a side-effecting UAA, every exercised write channel must be brokered or disabled under D2/RG-UAA-03. | Prove denied native/shell/tool effects leave the Host unchanged. Refusing an unsupported read-only or narrowed profile is necessary refusal evidence, not proof that a supported allowed profile enforces its denied operations. No widening to obtain a runnable fixture. |
| EV-03 · Full-isolation non-visibility | Existing overlay/full-isolation/Landlock/caged machinery; exact accepted snapshot; protected runtime confinement/custody through the supported E3 lifecycle. Registry/projection existence alone does not isolate project bytes. | A permitted World write changes the intended World view without changing Host or sibling state before authorized reconciliation. Reuse E1/E2 scoped enforcement facts, but supply actual supported runtime/retained effects and isolation evidence; the inherited E2 gap and current ordinary-home posture refusal are not repaired by this assessment. |
| EV-04 · Narrowed write allowlist | E1 containment plus E2 immutable cap/current-parent composition; E3-D's use of the original filesystem plan for protected children; D2 broker-or-disable coverage for shell, edit/apply, direct write, write-capable tools/MCP, process and network as applicable. | The allowed file succeeds while sibling/outside/escape and revoked access fail through actual access paths. Exact policy/hash attribution must join effects. Current E1 forbids path-narrowing material with `host_visible=true`; use an explicitly supported profile, retain that guard and report unsupported combinations. Do not broaden a cap or count a projection hint as enforcement. |
| EV-05 · Retained turns | E2's fresh current-parent intersection with the immutable launch cap, independent per-turn plans and historical acceptance; protected E3-B/C/D/E identity/leases/security plus F's retained adapter/gateway activation, revalidation and release/revoke through initial and at least two sequential resumes. | Observe actual filesystem outcomes on retained turns, including parent narrowing/revocation, unchanged original selection/history and no accepted-input replay. Ordinary C3.6 continuity/Stop is reusable for its scope; it does not supply the missing protected F positives or native filesystem mediation. No turn-local cap expansion shortcut. |
| EV-06 · Explicit reconciliation | Exact source/World/generation, authorized selected changes, original reviewed base/current destination and current action policy; retained source/custody evidence where required. E3 retention protects its own projection/gateway facts, not a second filesystem acceptance/history authority. B01/B03 and filesystem owners retain original-result/unknown-effect responsibilities. | Verify actual selected Host effects, protected-path/type/size denials, conflicts, current policy and interrupted partial/unknown outcomes. Already-applied effects and unselected/pending changes remain accounted for without replay. Legacy best-effort apply and conditional clear, private selected-sync tests and command exit do not close this case or E4. |
| EV-07 · S4 failure truth across the matrix | Existing B1/Supervisor/retained terminal ownership plus accepted policy and applicable E3 lifecycle/cleanup; no replacement terminal ledger. | A permitted write followed by a nonzero UAA turn records durable failed-run truth, retained authority/diagnostics and actual Host/World effect visibility independently. Failure cannot imply rollback, successful cleanup or no effect; command success cannot imply Host visibility either. This retains the existing S4 smoke, not a new verification framework. |

RG-SYNC-01's complete matrix remains open. E1's accepted containment and E2's
immutable-linkage/turn clauses remain accepted; RG-POLICY-02's later D2/E4 clauses
remain open. RG-UAA-03 remains with its actual D2/D3/E3 responsibilities. The
formal spine does not list D3 as a blanket predecessor to every E4 operation;
this assessment adds no such edge. A claimed mediated UAA E4 profile nevertheless
needs the applicable envelope, broker/disabled-channel and joined proof. Missing
channel coverage cannot be hidden by a shell-only result.

The existing [S3/S4 smoke requirements][smokes] remain exact. S3 requires both
shell and provider-native edit to succeed on the allowed file, denied shell,
direct-edit and write-capable-tool attempts outside it, fail-closed behavior with
the broker unavailable, and joins to the receipt's immutable policy hash. The
general broker-or-disable rule does not waive those named positive proof cases.
S4 independently joins nonzero-run truth and actual filesystem visibility.

## Current-source profile assessment

GitNexus was refreshed at the baseline and query/context traced the routing and
ordinary member paths; the named source was then read directly. No symbol changed.

| Route / source | Observed behavior | Dependency disposition |
| --- | --- | --- |
| [Snapshot routing][routing] `resolve_snapshot_routing`; [broker narrowing][broker] `resolve_restricted_world_fs_narrowing` | Canonical snapshot `write.enabled` selects writable/read-only; `!host_visible` selects full isolation. Parent authority cannot broaden. Path material with Host visibility still enabled refuses containment. | Preserve these distinctions; no new `host_visible=true` plus path-narrowing profile is selected. A policy field or placement directory alone is not effect proof. |
| [WorldService][service] `execute_ordinary_member`, `build_member_runtime_turn_env`, `build_member_runtime_launch_env` | Ordinary startup authenticates Start selection/peer as applicable, binds exact effect/backend custody, resolves snapshot inputs, revalidates, chooses overlay root for full isolation or project directory otherwise, and passes the plan to member startup. Retained turn building clears dormant write authority when writes are disabled and requires enforceable paths/Landlock for full isolation. | Existing machinery is reusable; reaching environment/placement construction does not prove later native startup or every native effect is admitted. Do not confuse proposed E3-F adoption with this ordinary V1 route. |
| [Native member control][native] `run_ordinary_native_control` → `issue_ordinary_home_handoff` | With an actual prepared ordinary home, both Start and Resume enter the handoff. It rejects full-isolation, read-only and encoded deny-plan postures. Without that home the function preserves the separate nonordinary/protected path; this observation is not a universal backend verdict. | The currently qualified ordinary native-home route cannot positively cover the complete EV-02–05 matrix. Preserve its guard. A future supported route/repair needs its own reviewed contract, source and proof; do not remove the refusal, use a fallback or relabel it protected debt if an advertised ordinary guarantee fails. This is a source-observed limitation, not a new failed runtime experiment. |
| [Member conversion][service] `convert_member_dispatch_request`; [baseline router][router] refusal test | Conversion accepts `as_v1()` and rejects V2 launch as unimplemented. The baseline router's tests keep E3 preparation endpoints absent before request-body read. E3-E's separately accepted preparation route remains a different subject. | V2 codecs, retained preparation components and official 0.156.1 artifacts do not establish present protected production launch. Required unsupported-E3 refusals remain. |
| Existing shell/non-PTY filesystem and [sync implementation][sync], [filesystem model][fsmodel], [internal history][history] | Existing enforcement, normalized/guarded paths, mtime conflicts, sequential apply and conditional `diff_id` clear are real reusable pieces. Current project overlay lower is live host-backed; history is distinct from isolation. | A future bounded non-UAA filesystem proof could reuse them, but is not complete E4 or a supported retained-native replacement. No current accepted same-base/public-policy/sync matrix establishes the proposed ordinary exception. MW-05 stable capture and selected integration still need design and production proof. |
| Private selected-sync integration retained under [R][locations] | Stage 4.1 preserved original-result/conflict/recovery cases and the open actual public CLI → authorized UDS → real caller apply → same physical backend positive (META-SYNC-GOAL-001). | Reuse as research/test-design input only. No private patch application, installed adoption or E4 credit is granted. |

The source assessment found no evidence-backed **complete** ordinary Linux E4
alternative. It does not prove that every future alternative requires protected
E3-F internally. It identifies what a separately reviewed revision would have to
replace or satisfy. No probe, new credential route or relaxed guard is justified
merely to produce a positive result.

## Missing prerequisites and handoff to the remaining gates

| ID / unresolved input | Owner and required disposition | Work kept behind the gate |
| --- | --- | --- |
| DEP-01 · Formal E3 predecessor is incomplete | Preserve deferred F requirements, exact selection/custody, original `take_for_v2`, I1/I2, Active/Registered and all F1–F14. Only separately authorized, independently accepted completion or an explicit reviewed dependency revision can resolve the formal E4 edge. | Formal E4 implementation/acceptance and dependent Stage 5.4 E4 work. No automatic protected resumption. |
| DEP-02 · A complete supported effect route is not established | Stage 4.3 identifies exact runtime/profile, immutable policy/parent-cap joins, actual filesystem enforcement and every applicable broker-or-disabled channel; applicable D1/D2/D3 ownership remains. Record unsupported postures and preserve their refusals. | Claims that ordinary Native/UAA isolation, denied writes, retained policy or gateway setup already close EV-01–05/RG-UAA-03. No compatibility promotion. |
| DEP-03 · Host-visible versus stable project profiles need an explicit contract | Stage 4.3 separates immediate Host-visible writes from captured private project state and refresh/integration, including coherent baseline/current destination, active handles, revocation and source/destination authorization. Stage 4.4 compares mechanisms; 4.5 selects/rejects. | Dependent Stage 5.3/5.4 filesystem promises; neither legacy live lower nor a private snapshot prototype proves them. Do not delete EV-01 to make stable isolation appear complete. |
| DEP-04 · Public selected reconciliation/custody proof remains missing | Filesystem/B01/B03 owners retain exact actor/source/destination, original result, conflicts, partial/unknown effects and no replay. Retention needs applicable owner permission; retaining material does not grant current read/disclosure/use or later delivery. Resolve the actual public/same-physical-backend gap before adoption. | General multi-World sync/promotion and E4 acceptance. Private tests or an operation timeout do not supply acceptance, safe retry or cleanup authority. |
| DEP-05 · Profile-bound proof and costs must be planned before acceptance | Stage 4.5 pins supported inputs, route, artifacts/versions, actual allowed/denied/retained effects, nonzero-turn outcomes, interruption/revocation negatives and meaningful evidence endpoints. Reuse unchanged E1/E2/E3-A–E/C3.6 cases within scope; fill only new/missing clauses. Agree workload/cost criteria before mechanism acceptance. | A new runtime/installed acceptance claim or storage/performance selection. No new test framework, provider budget, numeric threshold or unbounded proof program is introduced here. |

Source/design changes remain behind owner-contract review and Stage 4.4–4.5
comparison/selection. Unresolved dependencies block dependent work, not unrelated
semantic contract design. Safe sharing, same-World Worker rights and stable project
capture remain full Stage 4.1 requirements. No storage choice, private prototype or
ordinary exception may weaken them to accommodate implementation difficulty.

## Review and completion

[Targeted independent Astra High review](evidence/STAGE4.2-REVIEW-20261223.md)
passed the consumed-guarantee map, current-source classifications and decision to
preserve E3 → E4 without reopening F. No ordinary safety promise, matrix row or
existing proof condition is waived, and no blanket D3 predecessor is added.
Stage 4.2 is complete as a dependency assessment; formal E4 and dependent Stage 5.4
implementation/acceptance remain gated. Stage 4.3 ownership-contract design is the
next separate assignment, carrying DEP-01–05. C3.6 remains accepted with its original
limits and open RR-RF-0013; routine Host paths gain no scans/cache changes here.

[req]: STAGE4.1-REQUIREMENTS.md
[sequence]: ../slices/README.md#sequencing-rules
[e4]: ../slices/e4-host-visible-write-sync-contract.md
[invariants]: ../architecture/README.md
[e3]: ../slices/e3-agent-config-projection-and-gateway-adoption.md
[projection]: ../contracts/agent-config-projection-v1.md
[gateway]: ../contracts/managed-gateway-adoption-v1.md
[ledger]: ../evidence/canonical-issue-ledger.md
[smokes]: ../evidence/baseline-behaviors-and-smoke-scenarios.md#s3--world-uaa-mediation-under-narrowed-policy
[preview]: ../linux-first-codex-release/DECISION.md
[e1]: ../slices/e1-restricted-world-fs-narrowing.md#terminal-closure
[e2]: ../slices/e2-policy-commitments-on-work-and-workers.md#terminal-closure
[e3e]: ../slices/e3-agent-config-projection-and-gateway-adoption.md#e3-e-terminal-closure-2026-09-17
[l1]: ../evidence/l1-540938d9f/README.md
[l2]: ../evidence/l2-67fb4b351/README.md
[installed]: ../linux-first-codex-release/VERIFICATION-20261215.md
[c36]: evidence/C3.6-REASSESSMENT-20261222.md
[routing]: ../../../crates/world-service/src/request_routing.rs
[broker]: ../../../crates/broker/src/effective_policy.rs
[service]: ../../../crates/world-service/src/service.rs
[native]: ../../../crates/world-service/src/member_runtime.rs
[router]: ../../../crates/world-service/src/lib.rs
[sync]: ../../../crates/shell/src/execution/workspace_cmd.rs
[fsmodel]: ../../../docs/internals/world/workspace_sync_filesystem_model.md
[history]: ../../../docs/internals/world/workspace_internal_git_model.md
[locations]: README.md#locations
