**Kind:** track index
**Stable ID:** `track-e-dispatch-policy-and-config-projection`
**Canonical for:** Track E navigation only
**Status:** non-authoritative navigation
**Authority scope:** exact extracted Track E table plus current navigation correction; no schedule, dispatch, or implementation authority
**Source span:** [`../03-phase-slice-map.md`](../03-phase-slice-map.md) lines 216–224
**Supersedes:** canonical ownership of the extracted Track E table
**Superseded by:** none
**Projection consumers:** [`README.md`](README.md), [`../03-phase-slice-map.md`](../03-phase-slice-map.md)

# Track E — Dispatch-scoped policy narrowing and config projection

<!-- linux-preview-overlay:A21:start -->
## Linux preview applicability (2026-11-05)

Current preview navigation follows [preview decision](../linux-first-codex-release/DECISION.md)/[successor roadmap](../linux-first-codex-release/ROADMAP.md) and [E3 owner](e3-agent-config-projection-and-gateway-adoption.md): E3-A–E remain valid; protected E3-F/R11–R13/R18/F1–F14 acceptance is DEFERRED/unclosed. Ordinary integrated selection/Workspace/catalog source is accepted in [accepted M1 source record](../milestones/milestone-1-source-completion-2026-11-05.md), with [installed acceptance at L3](../linux-first-codex-release/VERIFICATION-20261215.md#l3-installed-product).

Reuse [B2.2 present historical acceptance](b2-2-foreground-receipt-return.md#terminal-closure--2026-10-27) and completed E2-RM work as separate subjects; old missing-closure/current-October-component/installer-priority wording below retains its dated scope, not a new preview predecessor. No extracted Track E table or historical acceptance is changed.

<!-- linux-preview-overlay:A21:end -->

> **Authority boundary:** This file is a navigation index only. E1 and E2 retain terminal closure.
> [`E2-RM`](../contracts/dispatch-policy-commitment-v1.md#e2-rm--authenticated-accepted-work-receipt-material-projection-prerequisite) and [B2.2](b2-2-foreground-receipt-return.md#current-admission-disposition)
> are implemented/review-clean/landed, with separate canonical terminal closure not located.
> E3-A through E3-D are landed; [E3-E](e3-agent-config-projection-and-gateway-adoption.md#e3-e-terminal-closure-2026-09-17)
> is terminally complete/product landed, with closure on the separate authority branch. Enclosing
> E3 remains incomplete. The
> [2026-10-26 owner sequence](e3-agent-config-projection-and-gateway-adoption.md#bounded-return-and-next-task-sequence--2026-10-26)
> records landed E3-F components, outstanding protected production joins, an honest bounded return,
> P1-A commit, TASK05 internal owner-backed settings acceptance and separate installer restoration. E4 remains undispatched. Schedule
> authority stays with the controlling decision, packet, and gate owners.

The extracted E2 row below is pre-correction navigation. Its current authority is the
[E2 correction and closure](e2-policy-commitments-on-work-and-workers.md#terminal-closure):
E2 owns the independent immutable policy commitment/cap, not receipt or full-manifest construction.

The extracted E3 row is also historical navigation. Its current authority is the
[E3 controlling correction](e3-agent-config-projection-and-gateway-adoption.md#controlling-authority-correction):
one accepted-home projection registry, strict V2 carrier, descriptor-pinned Codex/wrapper/gateway,
deterministic Codex 0.125 rendering, and exact managed-gateway adoption. The row's `crates/codex`
path is absent; later implementation uses a new shared `crates/config-projection`. D1 owns later V3
and its envelope. E3 and E2-RM/B2.2 may coordinate integration windows but are not prerequisites for
one another.

| Slice | Goal | Must-read docs | Sibling context | Allowed code areas | Explicit non-goals | Exit gate | Regression gates |
|---|---|---|---|---|---|---|---|
| [**E1 — Restricted world_fs narrowing**](e1-restricted-world-fs-narrowing.md) | Accept a request-scoped restricted `PolicyPatch.world_fs`, validate path-containment monotonicity, and materialize a canonical narrowed snapshot. | `02` EffectivePolicyResolver + NarrowingPatch rows; `04` narrowing contract/rules; steering policy matrix capability section | WorldCommandExecutionBroker; receipt acceptance; agent inventory overlay logic | `crates/broker`; `execution/{policy_model,policy_snapshot,agent_inventory}.rs`; transport API policy types; resolver tests | No new filesystem policy model; no broadening dimensions; no receipt/manifests yet. | Gate=false rejects; gate=true accepts only narrowing; file-under-directory containment works; escapes/symlinks/broadening fail closed. | `RG-POLICY-01`, `RG-POLICY-02` |
| [**E2 — Policy commitments on work and workers**](e2-policy-commitments-on-work-and-workers.md) | Build immutable active-run snapshots and retained-worker caps linked to B1 acceptance records; recompute future turns as parent ∧ cap ∧ turn patch before B2.2/B3.2 expose final receipts. | `04` acceptance/receipt/manifest and immutable snapshot rules; `02` ReceiptRegistry/RetainedRuntime rows | B1 acceptance records; B3.1 event truth; B2.2/B3.2 consumers; E1 resolver; fork lifecycle | receipt/manifest persistence; `orchestrator_world_dispatch.rs`; retained lifecycle code; policy tests | No mutation of accepted snapshots; no automatic worker broadening; no config rendering. | Final receipts/manifests reference their B1 acceptance record and record immutable hash/ref/revision/reason; parent narrowing affects future turns; parent broadening does not widen worker; fork inherits cap. | `RG-POLICY-03`, `RG-RECEIPT-02`, `RG-CANCEL-01`; E2 policy clause of `RG-OBS-01` |
| [**E3 — AgentConfigProjectionService and gateway adoption**](e3-agent-config-projection-and-gateway-adoption.md) | Make logical/effective/native config projection first-class per retained worker and point world Codex at the existing in-world gateway secure-FD credential/session boundary. | `02` config projection + envelope + realization rows; `04` envelope projection, existing-carrier adoption note, and `LaunchTimeSecretHandoffV1`; existing gateway auth-handoff internals/verification docs; config projection, Codex mapping, and workspace overlay designs | Envelope; retained manifest; EffectivePolicyResolver; in-world gateway; RuntimeFamilyRealizationAdapter | `execution/agent_inventory.rs`; `crates/codex`; `world-service/member_runtime.rs`; existing in-world gateway endpoint/session integration points; bounded projection module; projection tests | No reimplementation of the landed FD carrier; no ambient runtime file as authority; no secret payload in projected files, manifests, traces, or UAA child FDs; no workspace-sync policy decision. | Sibling workers get isolated non-secret projections; `CODEX_HOME`, `config.toml`, and provider wiring can be rebuilt from Substrate truth plus accepted policy; Codex uses the exact managed gateway whose credentials arrived through the existing one-time FD carrier; copied auth/config runs only as named/logged/non-promotable compatibility; narrowed hints never substitute for enforcement. | `RG-CONFIG-01`, `RG-CONFIG-02`, `RG-CONFIG-03`, `RG-CONFIG-04`, `RG-UAA-02`; E3 credential-handoff clause of `RG-OBS-01` |
| [**E4 — Host-visible write/sync contract**](e4-host-visible-write-sync-contract.md) | Freeze and prove when world writes are immediately host-visible, isolated, or explicitly reconciled under narrowed policy. | `05` host-visible sync row; `04` monotonicity and snapshot rules; workspace overlay model sync boundary | E1–E3; world-service fs enforcement; broker | `world-service` fs/overlay execution; relevant `crates/world*`; workspace-sync code/tests/docs | No silent best-effort copying; no treating command success as host-visible proof; no policy broadening to make sync pass. | Matrix proof covers `host_visible=true`, full isolation, narrowed write allowlists, retained turns, denied writes, and explicit reconciliation semantics. | `RG-SYNC-01`, `RG-POLICY-02`, `RG-UAA-03` |
