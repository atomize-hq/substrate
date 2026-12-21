**Kind:** slice row
**Stable ID:** `b3-2-retained-receipt-messaging-and-lifecycle`
**Canonical for:** extracted B3.2 slice row only
**Status:** canonical slice row record
**Authority scope:** exact extracted source table header and row only; no schedule, dispatch, or implementation authority
**Source span:** [`../03-phase-slice-map.md`](../03-phase-slice-map.md) line 179
**Supersedes:** canonical ownership of the extracted `B3.2 — Remaining retained receipt, messaging, and lifecycle completion` row
**Superseded by:** none
**Projection consumers:** [`track-b-world-dispatch-receipts-supervision-and-cancel.md`](track-b-world-dispatch-receipts-supervision-and-cancel.md), [`../03-phase-slice-map.md`](../03-phase-slice-map.md)

# B3.2 — Remaining retained receipt, messaging, and lifecycle completion

<!-- linux-preview-overlay:A09:start -->
## Linux preview applicability (2026-11-05)

For [preview decision](../linux-first-codex-release/DECISION.md)/[successor roadmap](../linux-first-codex-release/ROADMAP.md) L3, current advertised ordinary messaging/lifecycle behavior remains mandatory despite protected E3 deferral. [accepted M1 source record](../milestones/milestone-1-source-completion-2026-11-05.md)/[M1 source/proof manifest](../milestones/milestone-1-source-manifest-2026-11-05.json) provide historical `public-world-work43-prepared` at `ab280ec7…`, current `public-world-work49-current-effects` at tested source `46055570…` and focused custody/control/publisher proof, with exact run/correspondence limits and zero provider requests.

Map **every relevant promised clause** in the preserved row below—retained receipts/message identity/causation, accepted-turn lifecycle/park continuity, exact retry/admission, durable partial/ambiguous admission resolution, cap release, creation-observer/restart convergence and exit outcomes—to applicable proof or a bounded actual gap, including installed/native owner coverage. Reuse valid M1 evidence and fill actual gaps; protected full-manifest positives stay DEFERRED, while ordinary safety cannot be relabeled protected debt. Landed `1026f495…` and missing original terminal proof/review/closure facts remain historical. Unbounded historical-paperwork recovery is no preview predecessor and this overlay claims no whole-slice closure.

<!-- linux-preview-overlay:A09:end -->

> **Authority boundary:** This file owns only the extracted B3.2 Track B row. It preserves the exact row text below, does not reopen the completed B3.1/C1 family, and does not dispatch B3.2.

## Present acceptance · 2026-12-21

**Terminally complete on the [reviewed ordinary Linux working tree](../evidence/b32-b4-present-decision-20261221.md#b32).** The decision covers retained receipts, messaging, lifecycle and durable admission recovery. The full manifest still requires D1 and E3.
The following September record preserves the original evidence gap.

## Landed-source status (2026-09-17)

B3.2 source landed at `1026f495fdaf18b26a163b4eac569ff9a9d257bf` in the product lineage.
The [2026-09-17 control-plane audit](</home/spenser/__Active_code/review-evidence/runtime-refactor-control-plane-audit-20260917T152119Z.md>) did not locate exact terminal proof, final commit-bound
`CLEAN` review, or canonical closure receipts. This does not establish failure or that receipts
never existed; landed source alone does not establish every slice clause or promote readiness.
The later full retained manifest remains subject to its existing D1/E3 inputs.

| Packet | Goal | Authority owner | Must-read sections | Sibling context | Exact allowed code areas | Explicit non-goals | Exit gate | Regression gates | Prerequisites | Gates deliberately deferred |
|---|---|---|---|---|---|---|---|---|---|---|
| **B3.2 — Remaining retained receipt, messaging, and lifecycle completion** | Complete model-facing retained receipts, host-to-worker envelopes, delivery semantics, accepted-turn lifecycle/park behavior, durable resolution of abandoned `SlotReserved` and `AuthorityRegistrationHead` admissions, reconciliation of post-R0/pre-transport and ambiguous transport-claim states, and full creation-observer restart reconciliation without changing B3.1 event truth or B3.2a's already-landed registration/admission identities. | WorldWorkerMessagingProtocol owns message semantics; RetainedWorkerRuntime owns worker lifecycle and every durable admission-state resolution. | `02` MessagingProtocol + RetainedWorkerRuntime rows; `04` retained receipt/manifest, B3.2a admission state, and deferred admission-recovery contract; full messaging and lifecycle designs; `05` `RG-ADMISSION-01`. | Supervisor; SteeringPolicyEngine; ObligationLedger; B4 cancel. | `orchestrator_world_dispatch.rs`; `agent_runtime/{dispatch_contract,session,state_store}.rs`; `agent_runtime/retained_worker_runtime.rs` only for deferred durable admission resolution and reconciliation; `world-service/member_runtime.rs`; focused retained lifecycle tests. | No auto-attach, no rewrite of B3.2a registration identity or exact terminal truth, no obligation ownership transfer, no liveness-inferred admission resolution, and no dispatch narrowing beyond carrying E2 snapshot/cap refs. | Continue returns the B1 accepted active-run receipt completed by E2 through B2.2; host-to-worker messages preserve exact identity/causation; clean turn parks without losing worker continuity. Exact retry rejoins the same admission. Authorized durable resolution exact-joins issuer request, admission record, session, authority, policy, participant, and state; reconciles partial R0 registration or transport ambiguity instead of deleting or blindly rolling back; terminalizes idempotently; and releases the live cap only after exact terminal durable proof, permitting the next eligible queued request. Crashes before/after resolution converge across restart without PID, timeout, caller, helper, socket, endpoint, observer, or process-liveness inference. Creation-observer interruption/restart also reconciles without liveness inference; failure is durable and exact. | Remaining `RG-RECEIPT-02`, `RG-MSG-01`, `RG-BASE-04`, `RG-WORKER-EXIT-01`, and the durable-state clauses of `RG-ADMISSION-01`. | B3.2a, A1, A2/A3, E2, B2.2, B3.1, and C1. | B4 user/tool-facing admission inspect/cancel and worker cancel/inspect/stop outcomes, C2/C3, and auto-attach. |
