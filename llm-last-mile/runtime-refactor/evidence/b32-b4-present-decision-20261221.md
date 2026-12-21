# B3.2 and B4 · Present acceptance on ordinary Linux · 2026-12-21

**B3.2 accepted first. B4 accepted second.** Both milestones close on the
ordinary Linux source identified below. This satisfies the B4 prerequisite
for [C2](../slices/c2-inbox-and-auto-attach-projections.md). No C2 work
has started under this decision. The [larger checkpoint](../slices/tasks/ongoing-work-completion-checkpoint.md#finite-completion-obligations)
remains incomplete.

## What was assessed

The subject is the working tree at `/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`. It combines
`98dd9817c9e787ff4b58a0a509f4fd213878df46` with eight modified Rust files.
The [initial assessment and repairs](b32-b4-acceptance-20261221.md) describe
the cache change, completed Spawn correction, typed Continue and early
cancellation changes. This decision supersedes that assessment's open status
only where stated below. It preserves the [original evidence gaps](b4-eligibility-20261221.md#source-and-acceptance)
at the September landings. It does not backdate a review.

| Frozen material | SHA-256 |
| --- | --- |
| `git diff HEAD --binary -- crates` | `a45beac335859a95c8a7c21cf3de07d729c6c7eee38d149f3ec5dd73b93394ad` |
| Uninstrumented shell test executable | `85114b89228568b909299edcd7296a8493881679a764b88c3d2f92bd0641a2a5` |
| Combined review subject, `present/subject.sha256` | `8c5e6c912e6f784e2accca34c1e9aeb97ef31e0736123e420fa3c177be58ac97` |

Paths below are relative to the private `.codex/b32-b4-qualification-20261221/`.
The source inventory, patch, Cargo hashes and vendor tree are in `present/`.
Both pinned Codex 0.156.1 binaries verified. The three vendor overrides,
authority checks and performance settings are unchanged in this assessment.

The [sequencing rules](../slices/README.md#sequencing-rules) and
[owner map](../architecture/authority-map.md) apply. Reuse Track A,
B3.2a, B3.1, C1, E2, November's R14 decision for E2-RM at `2012bb8b5` and
[October's B2.2 decision](../slices/b2-2-foreground-receipt-return.md#terminal-closure--2026-10-27)
at `0e16a88b2`. The [November and installed preview evidence](../linux-first-codex-release/VERIFICATION-20261215.md)
retains its original populations. It supplies baseline and generation, account,
policy and source refusal evidence. No installation or live request was made
for this decision.

## B3.2

**Accepted.** The Host can obtain an active receipt before a turn finishes,
send authorized messages to the intended worker and resume after a clean
turn. Failure stays visible. Interrupted admission can be resolved without
guessing from process liveness.

[Retained receipt and lifecycle gate](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md) ·
[Active turn receipt](../contracts/active-retained-turn-receipt-v1.md) ·
[Admission recovery](../contracts/deferred-retained-spawn-admission-recovery-contract.md)

| Gate | Production behavior and proof |
| --- | --- |
| RG-RECEIPT-02 | [Ordinary Continue](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L11070) joins B1 acceptance, supervisor observation and the immutable E2 cap and turn snapshot before return. The native cases in `logs/b32-park.log` and `repair/logs/green-cancel.log` plus `b2_2_ordinary_retained_turn_returns_before_terminal_with_exact_cap_and_stable_retry` cover the active identity, refusal of a second busy turn, checked release, history and reentry. [Parked readback](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L11005) requires the native release witness. An exit alone cannot establish it. |
| RG-MSG-01 | The [Host translator](../../../crates/shell/src/execution/agent_runtime/tool_invocation_contract.rs#L2335) and [obligation check](../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L156) bind typed actions to the current actor and exact worker. An approval or clarification answer joins its source event and thread before submission and closes only after accepted delivery. Progress acknowledgements and directives retain their own policy gates. Plain text grants no approval. `ordinary_host_typed_continue_checks_source_delivery_and_retry` covers distinct ordered submissions, conflicts and pre-Start disconnect without blind resend. The messages socket case refuses all four when disabled. `logs/b32-messages.log` covers directed Fork notices and separate histories. Journal replay and attention tests distinguish durable obligations from streamed progress. |
| RG-WORKER-EXIT-01 | `repair/logs/green-failure.log` joins controlled rejection, native exit 1, the supervisor terminal, policy and session identity, repeated Failed inspection, unread failure and checked Stop. Failure remains visible and the worker stays addressable for cleanup. |
| RG-BASE-04 | `logs/b32-routes.log`, the Fork histories and [capacity controls](../host-world-orchestration/evidence/CAPACITY-20261220.md) distinguish source and child handles. The child continues after source Stop. This routing fixture reported an active physical World at exit and earns no retirement credit. Separate controls refuse ambiguous backend selection. The retained limit remains independent of Task concurrency. |
| RG-ADMISSION-01 · authority and capacity | [RetainedWorkerRuntime](../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs#L4859) verifies actor, original selection, current policy, account, World, exact request, participant and held record before guarded publication. Exact retry rejoins. Changed inputs fail. The slot, head, applied R0, committed and transport-claim cases preserve registration and charge unresolved work. `b4_ordinary_exact_cancel_releases_registration_head_to_earliest_successor` verifies one release and progression of the eligible successor. |
| RG-ADMISSION-01 · restart | `repair/logs/d1.log` and `reopen.log` cover observer interruption after registration, fresh authority and store, two exact retries and one peer execution. Publication and restart tests on the final binary cover both sides of reservation, registration and transport claim, terminal replay and no overtaking. No PID, socket, timeout or caller loss resolves an admission. These are controlled interruption and reopen tests. They do not assert physical machine failure or eventual delivery of the interrupted stream. |

The [manifest rules](../contracts/retained-worker-manifest-v1.md) preserve
worker identity, immutable cap, resume continuity and generation binding.
This decision does not certify a composed D1 execution envelope or E3
configuration projection. B1 retains immutable identity, the supervisor
retains terminal truth and C1 retains obligation ownership.

## B4

**Accepted after B3.2.** B2.2 and B3.2 now satisfy the prerequisites.
The Host can inspect and cancel the intended work or admission without
stopping a worker or disturbing a later turn. Stop retains its separate
worker lifecycle checks.

[Receipt-targeted control gate](../slices/b4-receipt-targeted-cancel-inspect-stop.md) ·
[Cancellation categories](../contracts/cancel-outcome-categories.md)

| Gate | Production behavior and proof |
| --- | --- |
| RG-CANCEL-01 and RG-CANCEL-02 · active work | `repair/logs/green-{graceful,cancel}.log` trace same-turn Toolbox Continue to Cancel of the accepted run, checked exits 130 and 143, terminal repeat with the original cancellation ID and participant-only no-active control. Delivery alone leaves closeout pending until terminal proof. |
| RG-CANCEL-02 · refusal and ambiguity | [Supervisor acceptance](../../../crates/shell/src/execution/agent_runtime/world_work_execution_supervisor.rs#L1307) and current controls distinguish unavailable owner, uncertain delivery with resend suppression, invalid target, wrong World, ambiguity and policy denial. C28 combines an exercised adapter and refusal fixture with accepted-work policy and multiple-match checks. No simultaneous native active turns were manufactured. C25 excludes two valid pending records for one canonical key. Corrupt duplicates fail closed. |
| RG-ADMISSION-01 · exact Inspect and Cancel | The [Host handler](../../../crates/shell/src/repl/async_repl.rs#L13640) calls [WorldDispatchControl](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L13628). Only the runtime advances the admission. The eight `implementation-closure/logs/cuts-*.log` admission cases distinguish queued and reserved, unapplied and applied registration head, registered, committed, claimed and injected rejection. [Inspect](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L572) reports actual registration. Cancellation before registration and after registration have separate detail. Rejection stays rejection. No natural non-policy rejection producer is claimed. |
| RG-ADMISSION-01 · uncertainty and completion | `repair/logs/green-held.log` observes pending then checked retirement with stable identity. `green-admission.log` shows that targeting completed Spawn leaves later work intact. `present/logs/follow-completed.log` verifies the corrected front door three times, including a fresh call ID. Each returns `already_routable` with the inspected record, unchanged registry and no cancellation ID or World connection. |
| RG-CLOSE-01 and RG-BASE-04 | Exact detached Stop, live child Stop, stale owner, replaced endpoint, late publication and repeat controls cover permitted durable closeout and refusal. `green-tasks.log`, `green-held.log` and the routing histories keep active Cancel, abandoning a pending Spawn and retiring a worker distinct. Pending Stop still counts until checked retirement. |
| RG-OBS-01 · cancellation | `repair/logs/green-drop.log` follows the real Host tool and dispatcher through caller disconnect to the supervisor journal and exact exit 143. Request, run, message, session and World are checked against the accepted identity. The final binary also exercises retained and ephemeral foreground waiter loss. D3 retains the full integration gate. |

### Pending policy experiment

The first additional queued test in `present/logs/bridge-queued.log` failed.
It assumed that policy refusal must take precedence over a wrong issuer
even for a pending Spawn. [Tool translation](../../../crates/shell/src/execution/agent_runtime/tool_invocation_contract.rs#L2087)
checks the issuer before the runtime receives a valid pending target.
November C28 addresses accepted work. C25 asks for distinct invalid and
denied outcomes without effects on pending work.

The follow-up used separate call IDs and the same product. A wrong issuer
returned `invalid_target`. The exact issuer twice received the specific
`action_not_allowed` tool error, without a typed `policy_denied` state.
All three refusals preserved registry bytes and three charged entries. With
permission restored, Cancel reduced the count to two. Retry preserved it.
No World connection occurred. See `present/observation.patch`,
`present/logs/follow-queued.log` and `present/gates/november-c25-c28.md`. This satisfies the pending
gate's distinct denial and no-effect requirements. There is no requirement
that an invalid pending issuer reach the accepted-work lookup.

## Source correspondence and review

The native tests used the actual ordinary Linux World service, Gateway
and pinned worker with a scripted Host and controlled provider. The first
repair corrected completed-Spawn classification and forwarding.
It left the earlier park, Fork and observer transitions intact. The next
delta added policy-gated typed Continue, obligation settlement, pre-claim
resolution and reporting. Plain Continue still uses the existing acceptance
and release protocol. The pre-claim branch falls through for active receipts
and claimed or routable work. The queue and completed-Spawn socket tests
exercise the new entry point. The earlier native results remain attributed
to the binaries that ran them.

The positive typed test uses the actual ordinary translator, policy,
handler, journal and a controlled Unix peer. The [ordinary service intake](../../../crates/world-service/src/member_runtime.rs#L3157)
checks the accepted request and E2 material. The [event producer](../../../crates/world-service/src/member_runtime.rs#L6928)
uses the accepted message as causation. No positive live typed worker
exchange or native release by that peer is claimed.

On the final uninstrumented binary, 187 prior tests and 194 additional
disjoint tests passed, including all 107 `b4_` tests. See
`implementation-closure/logs/final.passed`, `present/logs/join.passed`
and `present/logs/combined.passed`. The nine original private socket cases
and the two follow-up scenarios are separate. The [service fixture](../../../docs/BACKLOG.md#ordinary-world-service-test-fixture)
failed on both earlier subjects before Cancel and contributes no proof.

The [independent review](../review-control/b32-b4-20261221/discovery.md)
returned **CLEAN** on the combined subject, with no P1–P4 findings. The
[review cycle](../review-control/b32-b4-20261221/cycle.json) validated.
The earlier defect-specific reviews remain closed. No regression gate,
owner boundary or enforcement rule changed in this assessment.

To check correspondence from the checkout, verify the [eight source hashes](../review-control/b32-b4-20261221/source.sha256)
with `sha256sum -c`. From the private `present/` directory, verify
`sha256sum -c subject.sha256` and run `bash check`. The latter compares
the source and vendor trees, checks the five prior manifests and validates
the recorded test populations. It checks the earlier delivery manifest
from `present/previous/`, where the two pre-decision documents were
preserved before updating current navigation. All native results retain
their original source and execution scope.
