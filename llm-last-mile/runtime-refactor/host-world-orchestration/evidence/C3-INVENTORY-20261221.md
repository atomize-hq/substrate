# C3.1 — Where Host recovery stops today

**December 21, 2026 · Ordinary Linux · Source and existing evidence.**
[Product plan](../C3-RECOVERY.md) · [Selected tests](C3-BASELINE-20261221.csv)

A Worker can leave a durable request and a user can explicitly reattach.
The ordinary router cannot yet restore the Host. **The first implementation
question is how to authenticate a router-owned attachment.** The manual
helper verifies a different caller. Using that caller unchanged would
reject the router. Removing its checks would lose the evidence needed to
distinguish the two.

## Baseline and scope

The canonical checkout is `/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`. HEAD, its
upstream and the remote branch agreed at
`1637a4e463487b00e361de1426a109a5e3f010ea`, tree
`b60d807781c8b31fc8c4f4ac67b0b530700d8f6a`. The
[C2 decision](C2-DECISION-20261221.md) covers product commit `86a360be6`.
The intervening commit records evidence only. This is the published
comparison point for C3.

[A1.4](../../slices/tasks/a1-4-auto-attach-producer-adoption.md#terminal-closure)
provides the existing Attach producer and [A2](../../slices/a2-host-execution-episode-demotion.md#terminal-closure)
separates session authority from temporary processes. C2 supplies claim
eligibility. The [C3 slice](../../slices/c3-router-ownership-restoration.md)
limits changes to the router, its bounded entrypoint, helper launch
adapter and tests. The [router responsibility](../../seams/obligations-and-host-re-engagement.md#routerattachtrigger),
[ownership invariant](../../architecture/invariants/07-auto-attach-restores-ownership-only.md)
and [episode rules](../../contracts/host-execution-episode-v1.md) still apply.
HostSessionAuthority (HSA) owns the durable transition. Neither a process
ID nor a successful socket connection proves that it took effect.

## Follow a request

| Stage | What exists at the published revision | What C3 still needs |
| --- | --- | --- |
| Discover work | After a [successful retained stream returns](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L12204), a [qualifying surfaced event](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L12964) can schedule a [single check for the original session](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L11531). The filter also admits attention and recommendation events. | A notification can prompt a check without authorizing launch. Demonstrate discovery from persisted work after a lost notification, restart or later detach. Test attention arriving before the stream ends. Identify which existing process will run each check. No always-on watcher is established here. |
| Enter the ordinary router | The caller carries the authenticated selection and installation context. [Three ordinary functions](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L246) explicitly refuse router execution, session execution and launch planning. The first returns before ledger or successor effects. | Prove a genuine request reaches an exact, authorized session with opt-in. Refuse missing or changed evidence before effects. Simply enabling the policy cannot connect these functions. |
| Select and claim | [C2 selection](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1181) handles detached posture, identity, competing claims and same-owner retry. The [transaction](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger.rs#L1680) verifies the snapshot, retained events and current permission before a new grant. | Reuse this decision with the exact authenticated store and session. Verify permission again before effects, including on retry. Never turn unavailable ordinary authority into a compatibility lookup. |
| Authorize Attach | The [internal producer](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1577) can issue or join a durable intent, claim and apply it. Its [Linux plan](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1831) derives a participant and run from the applied transition and carries no startup prompt. | Demonstrate that the original selection, current authority revision, exact claim and resulting participant remain bound across the transition. A stale observation cannot authorize a new Host. |
| Launch or join | The [launch permit](../../../../crates/shell/src/execution/agent_runtime/control.rs#L2440) checks completion before and after acquiring a guard. The [guard key](../../../../crates/shell/src/execution/agent_runtime/control.rs#L2594) is the intent ID. The [ordinary helper](../../../../crates/shell/src/execution/agent_runtime/control.rs#L2153) authenticates the run and carries a checked envelope. | Demonstrate a router-specific, input-free Attach through both sender and receiver. An intent lock alone cannot prove exclusion between two different intents for one session. |
| Confirm and settle | [Completion verification](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L2466) checks the applied intent, accepted startup and current attached participant. [Settlement](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L2363) binds the winning claim to that result. | Reconcile a missing reply against durable evidence. Complete once, supersede sibling attachment attempts only, leave review untouched and stop. Prove a repeated check cannot relaunch because attention remains. |

The [other discovery path](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L12979)
can materialize pending local inputs, examine multiple sessions and
[emit outcomes](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L13104).
Its [executor](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L376)
uses a [store-derived authority root](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L961)
and a [different launch adapter](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L604).
Its tests demonstrate reusable behavior. They do not establish ordinary
adoption or authorize broad discovery from one authenticated session.

## Three integration constraints

### Caller identity must survive the helper boundary

The [router intent](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1626)
requires `RouterAutoAttach`, the obligation ID and the claim owner.
The manual route has an [ordinary envelope](../../../../crates/shell/src/execution/agent_runtime/control.rs#L1937),
[receiver authentication](../../../../crates/shell/src/execution/agent_runtime/control.rs#L2086)
and [current-run checks](../../../../crates/shell/src/execution/agent_runtime/control.rs#L1839).
The [selected Attach comparison](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/current_host_run.rs#L524)
requires `PublicCli` and **both claim fields absent**. The
[ledger's successful settlement](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger.rs#L1444)
requires the exact router intent. These source requirements explain why
calling manual reattach on behalf of the router would be incorrect.

Keep the public verifier strict. First determine whether a sanctioned
router-specific verifier already covers the same original Start, current
run, installation, workspace, World, backend and launch-guard checks.
If this requires a new HSA contract or edits beyond the allowed adapter,
identify the narrow owner change for approval before crossing that
boundary. Never substitute the public caller, drop claim fields or fall
back to legacy transport.

### Continuity and fresh attachment have different evidence

The [design](../../../DESIGN-router-daemon-attach-trigger-integration.md#attach-mode-selection)
prefers continuity and conditionally allows a fresh client. The Linux
[router lookup](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1760)
requires one settled Start continuation. The [ordinary helper](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/current_host_run.rs#L1043)
checks the exact source participant's native handle. Test a session
that already has a successor as well as the original parked Start.
The [fresh-mode test](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L5115)
is compiled only outside Linux. It is a refusal test.

The inventory found no ordinary Linux path that authorizes a fresh client. Distinguish
proven absence of usable continuity from a failed or ambiguous read.
Require independent, persisted permission and an authorized transition
before considering fresh attachment. Otherwise retain the request and
explain the refusal. A fresh client must never be simulated with a new
orchestration session, an invented thread ID or a bootstrap prompt.

### A manual winner needs its own reconciliation

[Linux manual reattach](../../../../crates/shell/src/execution/agents_cmd.rs#L2368)
recovers the exact selection, rechecks permission after acquiring the
public guard, applies an Attach plan and waits for completion. The
[manual claim](../../../../crates/shell/src/execution/agents_cmd.rs#L2418)
and [settlement](../../../../crates/shell/src/execution/agents_cmd.rs#L2481)
calls there depend on a legacy control target. A public success cannot
serve as a router success receipt. The
[manual settlement regression](../../../../crates/shell/tests/agent_public_control_surface_v1.rs#L6618)
is excluded on Linux. C3.3 needs the actual competing paths, including
when the public owner appears before a claim, during issuance or after
the router's launch permit. Verify the losing route retires its attempt
without a second owner or a changed review.

### Interruption can leave the outcome unknown

The [internal launcher](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L604)
handles a failed permit, launch or completion wait through the same
failure path. A timeout alone cannot establish whether the helper
started. C3 must distinguish an authoritative refusal from lost evidence.
Check accepted startup, current owner and any in-flight launch before
settling or retrying. Exercise a crash after the durable transition
but before process creation as well as a lost reply after acceptance.

## Existing evidence and its limits

Verified all 3,002 tracked inputs against the C2 publication manifest.
Refreshed the local GitNexus index at `1637a4e`, checked callers and
confirmed platform branches directly in Rust. Matched [58 distinct
cases](C3-BASELINE-20261221.csv) to successful results for that revision.

| Published Linux cases | Evidence that can be reused | Remaining gap |
| --- | --- | --- |
| 18 C2 regressions | [Eligibility and review](../../../../crates/shell/src/execution/agent_runtime/auto_attach/tests/eligibility.rs) cover competing claims, missing siblings, identity, denial and revocation. | No ordinary helper launch or ownership race. |
| 18 internal selection and settlement | [Fault injection](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L4152) covers interruption after issue, claim and apply. [Completion](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L4256) and [sibling settlement](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L4579) cover exact joins. | Injected interruptions and seeded ownership do not establish recovery from a process dying during actual launch. |
| 5 discovery and outcome cases | Detached candidate discovery, disabled policy, failed inbox pre-pass and outcome construction. | No successful ordinary trigger through settlement. |
| 8 helper and authority cases | Run identity, stale observations, guard inheritance, transport and startup checks. | The router still needs independent verification on both sides of the ordinary helper boundary. |
| 6 public coordination cases | Concurrent public requests, interrupted launch, exact retries, completion races and claim release. | Two public requests cannot stand in for competing manual and router callers. |
| 3 authenticated public CLI cases | [Manual control-only reattach](../../../../crates/shell/tests/agent_public_control_surface_v1.rs#L5449) without provider submission, current authority bookkeeping and terminal refusal. | No automatic caller or proof of exclusion across the two paths. |

The prior run is recorded locally in `.codex/publish-c2-sPd4EhEQ/` under
`identity`, `source.sha256`, `plan.json`, `ordinary/` and `auth/`.
The inventory check and log mapping are under `.codex/c3-recovery/`.
C3.1 changed documentation only. No new runtime trial, performance
measurement, independent review or acceptance decision took place.

## Minimum proof before acceptance

Use the [regression ledger](../../evidence/canonical-issue-ledger.md)
and [router design](../../../DESIGN-router-daemon-attach-trigger-integration.md)
with the following scenarios. All C3 decisions remain open.

| Gate | Exercise | Require |
| --- | --- | --- |
| RG-ATTACH-01 | Deliver two eligible requests for one detached session. Repeat the trigger, restart the router and race a second router and manual reattach on either side of claim and launch. Resolve the request before launch in a separate run. | One authoritative owner, at most one new launch and one durable outcome per claim. If a manual or competing attachment wins, reconcile the remaining claims. Each original review remains independent. No automatic retry on unchanged completion or permanent refusal. |
| RG-ATTACH-02 | Observe helper invocations, provider submissions and Worker-control calls on success, refusal and retry. Run with separate continuation disabled. Drop a launch reply and repeat discovery with attention still pending. | Only a sanctioned Attach. Zero prompts, model turns, approvals, answers, review writes or Worker actions. Record mode, trigger, outcome and reason. Stop after reconciliation. |
| RG-AUTH-01, router scope | Interrupt the helper before readiness, after authoritative acceptance and before settlement. Return a stale helper after a newer owner wins. Change policy, Host, backend or World generation while an attempt is pending. | Reopen authoritative state. Preserve the session, parked state when applicable, World, Workers, receipts and obligations. Stale observations cannot write. Neither an uncertain outcome nor a missing socket permits a blind relaunch. |

For C3.4 keep the [C2 timings](C2-DECISION-20261221.md#cost-of-checking-the-evidence)
as context. Compare the published build and candidate on identical histories
for passive delivery, disabled discovery, claims, manual reattach, Fork
and Stop. Measure new automatic restoration separately from request to
verified owner and settlement. Count launches and repeated reads cold and
warm. The disabled baseline has no successful automatic latency to compare.

## First C3.2 experiment

Use one genuine parked ordinary session and one permitted blocker in the
private Linux fixture. First capture the existing early refusal, unchanged
ledger and zero launches. Then test a genuine router-bound Attach against
the ordinary helper checks before any launch. Pair it with an authorized
manual control and mismatched caller, claim, session and stale revision
cases. Require exact caller and claim binding in the permitted route.
Keep ordinary execution disabled until that identity can be established.
Only then exercise one verified continuity attachment through settlement.

[Independent review](../../contracts/development-review-and-remediation-contract.md)
in C3.5 should cover the exact tested source, real event path, authority
checks, interruption and race results, absence of router side effects and
performance. Apply the [slice closeout minimum](../../slices/README.md#slice-closeout-minimum)
without promoting unrelated authority or Worker-control work.
