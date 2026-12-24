**Kind:** projection
**Status:** non-authoritative current-state projection
**Canonical for:** no authority; current navigation only

# Current runtime-refactor state

<!-- linux-preview-overlay:A16:start -->
## Linux preview applicability (2026-11-05)

[L5.3 local qualification](../linux-first-codex-release/L5.3-QUALIFICATION.md)
passed on `c43c94bde` for ordinary Linux with Codex 0.156.1. The
earlier uncertain session remains preserved. The [subsequent feature branch push](../linux-first-codex-release/ROADMAP.md#current-status-and-sequence)
reached `542d7cf75`. Hosted CI, merge and release remain separate.

**Refresh 2026-12-17.** Use the [canonical checkout](../host-world-orchestration/README.md#locations) and [ordinary Linux roadmap](../linux-first-codex-release/ROADMAP.md#current-status-and-sequence). Older refreshes below retain their historical scope.

| Current axis | Status / canonical pointer |
| --- | --- |
| M1 integrated source / publication | Accepted/published `91cd0f53`, tested original-map `46055570…`; [accepted M1 source record](../milestones/milestone-1-source-completion-2026-11-05.md) and [M1 source/proof manifest](../milestones/milestone-1-source-manifest-2026-11-05.json) |
| Retained support / former dirty-three | Committed/pushed tests `a0a8decb7`, provenance `23771505`; [committed retained-support review](../milestones/retained-test-support-review-2026-11-05.md); historical M1 exclusions remain exact |
| Ordinary Linux developer gate | PASS at `540938d9f` on 2026-11-27. The [L1 closeout evidence](../evidence/l1-540938d9f/README.md) records the complete verified run and the earlier unseparated failure. |
| Source installer and installed product | [L2 passed](../evidence/l2-67fb4b351/README.md) at `67fb4b351`. [L3 accepted](../linux-first-codex-release/VERIFICATION-20261215.md#l3-installed-product) at `1083a998b`. |
| Live provider/model | [L4 accepted locally](../linux-first-codex-release/L4-CLOSEOUT.md) using the December 1 and 15 evidence. The [canonical install](../linux-first-codex-release/VERIFICATION-20261215.md#installation-and-cleanup) at `5f353d279` completed four live sessions. |
| Local preview | [L5.3 passed locally](../linux-first-codex-release/L5.3-QUALIFICATION.md) at `c43c94bde`, including automatic continuation and the fresh default installation. Worker-requested child creation has separate local fixture coverage. Live qualification remains open. The [installed retry check](../linux-first-codex-release/L5.3-QUALIFICATION.md#retained-worker-exact-retry) used simulated providers. |
| Protected E3 | A–E preserved; E3-F/R11–R13/R18/F1–F14 DEFERRED, unaccepted/unclosed; [E3 owner](../slices/e3-agent-config-projection-and-gateway-adoption.md) |
| B-track / larger goal | [B2.2 present historical acceptance](../slices/b2-2-foreground-receipt-return.md#terminal-closure--2026-10-27) and completed E2-RM work reused; [B3.2 shipping qualification](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md#linux-preview-applicability-2026-11-05)/[B4 shipping qualification](../slices/b4-receipt-targeted-cancel-inspect-stop.md#linux-preview-applicability-2026-11-05) covered within L3 limits, with later ordinary checks recorded in L5.3. Historical terminal gaps remain distinct; original nine-obligation checkpoint incomplete |

### What follows ordinary Linux qualification

[Worker-requested Fork and capacity](../host-world-orchestration/evidence/CAPACITY-20261220.md#isolated-subscription-qualification)
passed isolated subscription qualification with a scripted Host. The
[December 21 decision](../evidence/b32-b4-present-decision-20261221.md)
closes B3.2 and B4 on the reviewed ordinary Linux working tree.
The [C2 product plan](../host-world-orchestration/C2-RECOVERY.md) links the
inventory, projection changes and [integrated verification](../host-world-orchestration/evidence/C2-INTEGRATED-20261221.md).
[C2.5](../host-world-orchestration/evidence/C2-DECISION-20261221.md) records independent review
and acceptance of the ordinary Linux projections. The
[C3 plan](../host-world-orchestration/C3-RECOVERY.md) and
[source inventory](../host-world-orchestration/evidence/C3-INVENTORY-20261221.md)
identify the remaining ownership and recovery checks.
[C3.2](../host-world-orchestration/evidence/C3-RESTORATION-20261222.md)
covers opt-in router restoration and the separate manual boundary.
[C3.3](../host-world-orchestration/evidence/C3-RECONCILIATION-20261222.md)
covers competition and interrupted recovery.
[C3.4](../host-world-orchestration/evidence/C3-INTEGRATED-20261222.md)
found missing late Worker results on both builds. The
[repair and repeat verification](../host-world-orchestration/evidence/C3-DELIVERY-20261222.md)
cover observation through graceful exit. The [first review](../host-world-orchestration/evidence/C3-REVIEW-20261222.md)
found a gap for requests delivered before parking. The
[C3.5 decision](../host-world-orchestration/evidence/C3-CLOSURE-20261222.md)
accepts ordinary Linux source at `717ee8ce8`. The cost of checking
settled work remains open.
The October status table below predates these decisions.
Hold [UAA publication and registry cutover](../linux-first-codex-release/CODEX-UPGRADES.md#upstream-handoff)
separately. Keep both Codex binaries pinned at 0.156.1 and retain the vendor overrides.
The [slice dependencies](../slices/README.md#sequencing-rules)
and individual acceptance gates still apply.

| Area | Current scope and remaining work |
| --- | --- |
| Foundations | Track A, C1, E1 and E2 are complete. Reuse their evidence. |
| [Worker-requested Fork](../host-world-orchestration/evidence/WORKER-FORK-LOCAL-20261219.md) | Local fixtures cover registration, settlement, inheritance, independent control and cleanup. Spawn history, first Host terminal publication and [World publication](../host-world-orchestration/evidence/WORKER-FORK-LOCAL-20261219.md#world-publication-during-spawn) passed local overlap tests. The [capacity work](../host-world-orchestration/evidence/CAPACITY-20261220.md) replaces the ordinary one-child limit with session-wide retained capacity and independent Task concurrency. |
| [C2](../slices/c2-inbox-and-auto-attach-projections.md) and [C3](../slices/c3-router-ownership-restoration.md) | C2 and C3 accepted for ordinary Linux source, including convergence on one owner. L5.2 separately governs inference. |
| [C3.6](../host-world-orchestration/C3.6-QUALIFICATION.md) | [Ordinary Linux installed PASS](../host-world-orchestration/evidence/C3.6-REASSESSMENT-20261222.md), independently reviewed. Repair `51bd264b8`, retained 27+9 controls, all five planned live journeys and completed local comparisons. Final corrected-fixture race passed original recall, review and retirement checks; 90/90 reservations used. Original build/failure/coverage limits remain. Separately authorized [Stages 4 and 5](../host-world-orchestration/ROADMAP.md#stage-4--multi-world-foundations) are recorded below; C3.6 acceptance alone released no implementation. |
| [E3-F](../slices/e3-agent-config-projection-and-gateway-adoption.md) and [Track D](../slices/track-d-uaa-execution-envelope-and-side-effect-mediation.md) | Protected execution remains deferred. D1 execution envelopes, D2 side-effect mediation and D3 integrated enforcement proof remain outstanding. |
| [Stage 4.1 requirements](../host-world-orchestration/STAGE4.1-REQUIREMENTS.md) | **Complete, independently reviewed.** Multi-World/same-World outcomes, source/research classifications and missing proof; [review record](../host-world-orchestration/evidence/STAGE4.1-REVIEW-20261223.md). Later Stage 4 assessments are recorded below; no product implementation or new live allowance follows from requirements acceptance. |
| [E4](../slices/e4-host-visible-write-sync-contract.md) | [Stage 4.2 reconciliation](../host-world-orchestration/STAGE4.2-E3-E4.md) **complete after targeted independent Astra review**. E3 → E4 is preserved; no complete ordinary alternative is established. E3-A–E stand, protected E3-F stays deferred and whole E3 open. Stage 5.4 retains distinct E4 proof; dependent implementation/acceptance remains gated. |
| [Stage 4.3 ownership design](../host-world-orchestration/STAGE4.3-OWNERSHIP-CONTRACTS.md) | **Complete as independently reviewed design.** [Review](../host-world-orchestration/evidence/STAGE4.3-REVIEW-20261224.md) covers owner boundaries, stateful operations, environments, Worker rights/continuity, control/first-delivery and recovery. H-01–06 and Stage 4.2 constraints remain; implementation remains behind the remaining gates. |
| [Stage 4.4 comparison](../host-world-orchestration/STAGE4.4-MECHANISMS.md) | **Complete as independently reviewed comparison/specification.** [Sol Extra High review](../host-world-orchestration/evidence/STAGE4.4-REVIEW-20261224.md) passed under authorized Astra-unavailable fallback. Retained experiments, primary sources, physical/fallback/reservation criteria and unrun proof gaps remain explicit. Six holds and E3 → E4 stand; no implementation or new live allowance. |
| [Stage 4.5 selection](../host-world-orchestration/STAGE4.5-SELECTION.md) | **Independently reviewed limited recommendation; complete production implementation HOLD.** The separately approved [first D1 private prototype](../host-world-orchestration/evidence/D1-PRIVATE-PROTOTYPE-20261224.md) passed 12 samples, actual two-World overlap and killed-copy recovery after targeted review. Same-process tracing remains unqualified; that prototype alone admitted no production repair or Stage 5 product step. H-01–06, E3 → E4 and protected F deferral stand. |
| [Stage 5.1 durable Lanes](../host-world-orchestration/evidence/STAGE5.1-LIVE-BINDING-20261224.md) | **Accepted for the bounded ordinary Linux native source profile.** Reuses accepted metadata; adds physical World birth, live binding, producer fencing, association revisions and explicit interrupted recovery. Actual CLI/service concurrency, kernel cases, affected checks and independent owner/backend acceptance pass. Fixed read-only producer only; general dispatch and installed readiness remain separate. E3 → E4 and protected E3-F deferral stand. |
| [Stage 5.2 Host dispatch](../host-world-orchestration/STAGE5.2-HOST-DISPATCH.md) | Open and paused. Direct Workspace Host dispatch is the first delivery. The native experiment leaves integrated Task and Worker acceptance outstanding. |
| Later work | Broader platform parity, packaging and [long-session performance](../../../docs/BACKLOG.md#deferred--profile-longer-host-and-worker-sessions). Track overlapping Task admission and parked watcher loss in the [review inventory](../06-review-finding-inventory.md). |

No old owner is resumed and no runtime/install/provider/publication effect follows from this projection.

<!-- linux-preview-overlay:A16:end -->

> **NON-AUTHORITATIVE PROJECTION:** This file repeats only current identifiers, statuses, dates, one-line scope labels, and canonical links. It does not authorize work, close a gate, change a packet, supersede a decision, or replace any linked canonical owner.

**Refresh: 2026-10-28, documentation-only hold; retained HEAD `eee66706`, no new source proof.** The [current configuration direction and planning hold](../slices/e3-agent-config-projection-and-gateway-adoption.md#configuration-direction-and-planning-hold--2026-10-28) and [P1/Collider alignment](../slices/tasks/b01-b03-authenticated-preflight.md#configuration-proposal-and-collider-alignment--2026-10-28) govern current next-action state. Configuration proposals await human review; implementation and installer continuation remain held. Older scheduling and selector approvals remain historical.

| Projection item | Exact current status or identifier | Canonical owner | One-line scope |
|---|---|---|---|
| Selected first main task | B01-B03-P1-A / TASK04 — committed ad98ea44b | [P1-A component fence](../slices/tasks/b01-b03-authenticated-preflight.md#selected-first-increment--2026-10-26) | Strict internal inspection accepted after paired discovery and focused proof confirmations. Original CLI suite remains failed; supported-prefix behavioral replay supplies alternative preservation evidence. Full owner-backed load/init/exact no-send proof remains open; bounded successors are recorded below. |
| Accepted settings component | B01-B03-P1-B / TASK05 — committed 3eac45580 | [Settings-loading fence](../slices/tasks/b01-b03-authenticated-preflight.md#selected-owner-backed-settings-increment--2026-10-26) | Genuine config/policy resolution with explicit unsupported owner identity/disclosure; no Loaded claim. TASK06 recovery is accepted; TASK07 owner publication is committed in `29cf8e822`. |
| Accepted evidence recovery | TASK06 — recovery complete and accepted | [B2.2 owner](../slices/b2-2-foreground-receipt-return.md) | Historical evidence recovered; present B2.2 acceptance is separately recorded by META. No current-runtime qualification. |
| Accepted owner publication | TASK07 — committed `29cf8e822`: genuine identity and read-only reopen | [Owner-publication fence](../slices/tasks/b01-b03-authenticated-preflight.md#selected-owner-publication-and-reopen--2026-10-27) | Eight-file source `e32e2b39…` accepted after paired discovery and focused effect-reporting repair confirmation. Partial revisions; no rebinding or full P1 qualification. |
| Parallel installer recovery | TASK03 — isolated reviewed working-tree repair accepted | [Separate installer lane](../slices/e3-agent-config-projection-and-gateway-adoption.md#bounded-return-and-next-task-sequence--2026-10-26) | Patch `05f2891a…` resolves absent-unit rollback/debug-profile defects with focused confirmation. Integrated by TASK08 at `33ebdf0d6`; installed readiness and exact-model/live Codex proof remain pending. |
| Accepted runtime component; integration pending | TASK10 — HSA nonreconciling typed-object snapshot reads | [Selected component](../slices/tasks/b01-b03-authenticated-preflight.md#selected-hsa-typed-object-snapshot-reads--2026-10-27) | Reviewed working tree accepted; patch `3cb6d32b…` on `29cf8e822`. No facade migration or full P1 claim. |
| Accepted runtime reader; integration pending | TASK13 — HSA current-exact nonreconciling reader | [Selected reader](../slices/tasks/b01-b03-authenticated-preflight.md#selected-hsa-current-exact-reader--2026-10-27) | Paired-reviewed working tree accepted; useful V2/V3 Start states proved. Existing production callers unchanged; broader support and read cut pending. |
| Held installer continuation | TASK16 diagnostic accepted and committed `eee66706`; exact-source normal reinstall failed; corrected query yielded temporally associated `spawn / E2BIG`; host window released | [Latest bounded status](../slices/e3-agent-config-projection-and-gateway-adoption.md#diagnostic-install-failure-and-host-resume-design-recovery--2026-10-27) | Historical launch-input source recovery selection; current implementation held; exact request identity and root cause unproved. No reinstall or live proof selected. |
| Held model-route work | TASK11 — held, unintegrated | [Configuration direction](../slices/e3-agent-config-projection-and-gateway-adoption.md#configuration-direction-and-planning-hold--2026-10-28) | Configuration-driven rework is proposed, pending review. Prior switch approval is historical, not a current prerequisite or continuation. |
| Reviewed planning deliverable | TASK20 v2 — planning endpoint accepted; human review pending | [E3 proposal/hold owner](../slices/e3-agent-config-projection-and-gateway-adoption.md#configuration-direction-and-planning-hold--2026-10-28) | [Retained local roadmap](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/serial-completion-roadmap.md) is a proposal; no implementation or full A–E completion. |
| Collider alignment | Documentation reconciled; current frontend unverified; full P1 pending | [P1 alignment owner](../slices/tasks/b01-b03-authenticated-preflight.md#configuration-proposal-and-collider-alignment--2026-10-28) | [Handoff](../../../docs/contracts/draft/collider-b01-b05-handoff.md) and [B03 draft](../../../docs/contracts/draft/lane-world-binding.md) remain draft review candidates, with no callable-API claim. |
| Controlling global decision | `accepted for active scheduling; documentation-only decision` (2026-08-20) | [`linux-first-runtime-resumption/DECISION.md`](../linux-first-runtime-resumption/DECISION.md) | Linux-first global runtime-refactor scheduling; the macOS lane is separate and non-blocking. |
| Prior recorded terminally complete global slice | `E2 — Policy commitments on work and workers` — `terminally complete` | [`e2-policy-commitments-on-work-and-workers.md`](../slices/e2-policy-commitments-on-work-and-workers.md) | Completed at implementation commit `96e102d9f5690e0d63957f6e9db56d632b7cdd17`, tree `ca3f351037c1067402d4c2b6f652381c406f0748`, and reviewed fingerprint `sha256:21325d34970e83273196b3969b09a15f80a06a1488ffb5e1a1463bc2d90329a9` with final independent `CLEAN`; later E2-RM/B2.2 product landings and E3-E packet closure do not reopen E2 or imply enclosing E3 completion. |
| Landed post-E2 packet | `E2-RM` — implemented/review-clean/landed; separate canonical terminal closure not located | [`E2-RM`](../contracts/dispatch-policy-commitment-v1.md#e2-rm--authenticated-accepted-work-receipt-material-projection-prerequisite) | Non-reconciling E2+B1 root-lock snapshot, opaque durable B1 witness, and equality-only historic projection within the bounded six-file implementation/proof fence; no B2.2 receipt ownership. Landed `2012bb8b5562a73ed0ee45238c19252c16b25065`; audit matched landed patch to retained CLEAN review; push receipt excludes canonical closure. |
| Landed E3 predecessor packets | E3-A through E3-D — landed | [Serial E3 packets](../slices/e3-agent-config-projection-and-gateway-adoption.md#serial-bounded-e3-work-packets) | Strict V2, projection registry, authenticated authoring/artifacts, and Linux child security. |
| Completed E3 implementation packet | E3-E — terminally complete and product landed | [E3-E closure](../slices/e3-agent-config-projection-and-gateway-adoption.md#e3-e-terminal-closure-2026-09-17) | Retained closure remains valid for its subject. Historical installed revision 12 is not current installation state; service/socket were absent at the October 26 regroup. |
| Landed E3-E gateway activation seam documentation | Documentation landed at `d3e82fa2d486be95ab5a2326c7c8ccd304e520f6` | [Publication/ownership seam](../contracts/managed-gateway-adoption-v1.md#e3-e-activation-publication-and-ownership-seam), [callable boundaries](../contracts/agent-config-projection-v1.md#e3-e-activation-callable-boundaries), [handoff clarification](../contracts/launch-time-secret-handoff-v1.md#e3-adoption-clarification-2026-09-02-outside-preserved-body) | Prepared/Held startup/readiness; Consumed → ACK → ReadyClosed with ACK evidence and original Held lease; cancellation/cleanup, same-live-attempt retry and fresh authorization after service restart. Documentation CLEAN grants no product completion. |
| E3 successor packet | E3-F/E3/F14 open at honest bounded return | [October 26 return](../slices/e3-agent-config-projection-and-gateway-adoption.md#bounded-return-and-next-task-sequence--2026-10-26) | Components through 623e01aab landed; ordinary native initial+two-resume qualification is bounded proof. Protected V2, I1/I2 production ownership/accounting and integrated proof remain unfinished. |
| E3-F greenfield/service-first guidance | Preserved design; future bounded core continuation | [Current sequence](../slices/e3-agent-config-projection-and-gateway-adoption.md#bounded-return-and-next-task-sequence--2026-10-26) | Existing wrapper/accounting/adapter/ownership prerequisites remain; this refresh does not dispatch another core packet or reopen E3-E. |
| E3-F seam/proof clarification | Contract retained; integrated proof outstanding | [Canonical clarification](../contracts/agent-config-projection-v1.md#e3-f-callable-ownership-and-deterministic-proof-clarification) | Later source work must use original custody and authentic Active/Registered joins; completed ordinary component evidence does not replace this proof. |
| E3-F connected producer clarification | Producer contract retained; full production adoption outstanding | [Canonical producer boundary](../contracts/agent-config-projection-v1.md#e3-f-connected-producer-selection-and-custody-clarification) | Held selection and E2/config/auth custody stay binding; neither historical pause wording nor later native tests establishes completed producer/service integration. |
| Prior completed global implementation slice | `E1 — Restricted world_fs narrowing` — `terminally complete` | [`e1-restricted-world-fs-narrowing.md`](../slices/e1-restricted-world-fs-narrowing.md) | Exact closure commit `18f719898ce2a48f65e95b3b23f3b2cfd685c4af`, tree `60e94c7b5c985463d3311b8f556520dea8244287`, sole parent/implementation commit `6194788d45267d91b4428a42e24c02dfcaae3c1e`. |
| Prior completed global implementation slice | `A3 — Persistence and compatibility split` — `terminally complete` | [`a3-persistence-and-compatibility-split.md`](../slices/a3-persistence-and-compatibility-split.md) | Completed at implementation commit `627e0febf9e0a5143a8b92ba54f1c9377d3ffae5` and tree `2fe1acc6d0abe2a50c2f44dc47f636f51223d390` under its exact reviewed closure identities; Track A is terminally complete. |
| Prior completed global implementation slice | `A2 — HostExecutionEpisode demotion` — `terminally complete` | [`a2-host-execution-episode-demotion.md`](../slices/a2-host-execution-episode-demotion.md) | Completed at commit `1d7176a25b7662368e6e1fb3f65b3521e6cab78b` and tree `e71f731c279a8d65e1111245fc3d31940edd3afd` under its exact reviewed closure identities; the fork-successor prerequisite is consumed. |
| Last completed global implementation checkpoint | `A1.4` — `terminally complete` | [`a1-4-auto-attach-producer-adoption.md`](../slices/tasks/a1-4-auto-attach-producer-adoption.md) | Completed at commit `9cb9fc78b8f2efdc7a8e90a456f6abaf13dbf851` and tree `947e00f1cc3df101f37c1b663351f7db453dc331` under its exact reviewed closure identities; enclosing A1 is terminally complete. |
| Prior completed global implementation packet | `A1.3-P1` — `terminally complete` | [`A1.3-P1-LINUX-FIRST-ATOMIC-PUBLIC-ADOPTION-PACKET.md`](../linux-first-runtime-resumption/A1.3-P1-LINUX-FIRST-ATOMIC-PUBLIC-ADOPTION-PACKET.md) | Completed at commit `ee3b9f0dbcaf60f4a97aae9bdabe51570d400d09` and tree `6d256d9e59cb2f4f74d07ccc60a4a0c3b57285e8` under the packet's exact reviewed closure identities. |
| Held packet | `A1.3-P0` — `held/non-implementable historical preparatory packet` | [`A1.3-P0-LINUX-FIRST-PREPARATORY-PACKET.md`](../linux-first-runtime-resumption/A1.3-P0-LINUX-FIRST-PREPARATORY-PACKET.md) | Preserved scope-expansion evidence and exclusions; non-executable historical fence. |
| Held packet | `A1.3` — `preserved held historical Linux-first packet` | [`A1.3-LINUX-FIRST-PACKET.md`](../linux-first-runtime-resumption/A1.3-LINUX-FIRST-PACKET.md) | Preserved older non-atomic public/successor fence; non-executable historical record. |
| Separate macOS lane decision | `accepted macOS-lane decision; global blocking status superseded on 2026-08-20` | [`macos-dev-parity/DECISION.md`](../macos-dev-parity/DECISION.md) | User-owned developer corridor only; the protected architecture remains archived and excluded. |
| macOS lane gate | `AUTHORITY_REQUIRED:MACOS_DEV_PARITY` | [`gates/authority-required-macos-dev-parity.md`](../gates/authority-required-macos-dev-parity.md) | Lane-local gate; Phase 1 grants no Phase 2 implementation or native-operation authority. |
| Closed global selection gate | `AUTHORITY_REQUIRED:RUNTIME_REFACTOR_REENTRY` — closed by selection | [`gates/authority-required-runtime-refactor-reentry.md`](../gates/authority-required-runtime-refactor-reentry.md) | Historical documentation/control-plane selection record; it does not dispatch A1.3-P1. |
| Current bounded stop | Attempt 4 remains quarantined | [`macos-dev-parity/DECISION.md#attempt-4-quarantine`](../macos-dev-parity/DECISION.md#attempt-4-quarantine) | Exact read-only, non-Keychain overlap proof precedes separately authorized macOS effects; a collision is a separate-disposition stop. |
| Deferred platform work | Windows remains deferred | [`linux-first-runtime-resumption/DECISION.md#windows-disposition`](../linux-first-runtime-resumption/DECISION.md#windows-disposition) | No current Windows implementation, native work, completion, or prerequisite claim. |
| Completed slice | `A1 — HostSessionAuthority facade` — `terminally complete` | [`a1-host-session-authority.md`](../slices/a1-host-session-authority.md) | A1.1/A1.2, A1.3-P1, A1.4, the Linux final wall, and applicable A1 RG clauses are complete; the separate macOS lane is non-blocking. |
| Completed track | `Track A — Authority and surface neutrality` — `terminally complete` | [`track-a-authority-and-surface-neutrality.md`](../slices/track-a-authority-and-surface-neutrality.md) | The Track A table contains A0–A3; A0's committed inventory exit is present and A1/A2/A3 are terminally complete. |
| Completed foreground-return slice | `B2.2` — terminally complete by present acceptance, 2026-10-27 | [B2.2 closure](../slices/b2-2-foreground-receipt-return.md#terminal-closure--2026-10-27) | Exact historical Linux subject `0e16a88b2c833c8176ac0e40c6eef33388a5b7df`; qualified proof accepted without inventing historical approval or qualifying current runtime. E2-RM/B3.2/B4 and E3 remain separate. |
| Landed retained-runtime source | `B3.2` — terminal proof/final CLEAN/closure not located | [B3.2](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md#landed-source-status-2026-09-17) | Landed `1026f495fdaf18b26a163b4eac569ff9a9d257bf`; no whole-slice readiness promotion. |
| Landed targeted-control source | `B4` — terminal proof/final CLEAN/closure not located | [B4](../slices/b4-receipt-targeted-cancel-inspect-stop.md#landed-source-status-2026-09-17) | Landed `5e972add652224b97323f6abd496e94440d72242`; closure unverified for C2 eligibility; C3 follows C2. Neither is an E3-F prerequisite. |
| Separate installer restoration | Implementation held; exact-source normal install failed; no installed qualification | [Current hold](../slices/e3-agent-config-projection-and-gateway-adoption.md#configuration-direction-and-planning-hold--2026-10-28) | Source repair and later reinstall/proof remain proposed, not dispatched; installer is a separate lane. |
| Other undispatched successors | E03, protected-lifecycle revival, and other successors remain undispatched | [`macos-dev-parity/DECISION.md#cross-lane-continuation`](../macos-dev-parity/DECISION.md#cross-lane-continuation) | Each remains subject to its own later exact authority; neither current lane dispatches the other's successor. |


Decision and owner navigation: [`README.md`](README.md).


### Historical E3-F configuration classification correction status

The [canonical classification/extraction correction](../contracts/agent-config-projection-v1.md#e3-f-configuration-classification-and-strict-extraction-correction)
controls absent-workspace classification and its bounded future source/test fence. E3-F remains
admitted/dispatched but paused, unaccepted and unclosed; E3-E remains closed and enclosing E3
incomplete. The classification documentation is incorporated in this line; no implementation,
installed proof, deployment, source-candidate integration or new E2-RM/B2.2/B3.2/B4 closure is claimed.

### Historical E3-F sealed custody bridge correction status

The [canonical sealed custody bridge](../contracts/agent-config-projection-v1.md#e3-f-sealed-custody-bridge-correction)
settles the bounded future owner/caller/test interface and conservative execution-evidence rules.
E3-F remains admitted/dispatched but paused, unaccepted and unclosed; E3-E remains closed and E3
incomplete. The reviewed bridge documentation is incorporated in this line; Linux checkout
publication/readback remains a separate owner operation. No implementation resumes, candidate failure
is resolved, or installed proof, deployment or new E2-RM/B2.2/B3.2/B4 closure is claimed.
