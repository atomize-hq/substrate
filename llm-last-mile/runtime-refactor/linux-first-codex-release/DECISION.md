# Decision — Linux-first ordinary-Codex source-installable preview

**Kind:** decision
**Stable ID:** `linux-first-codex-release-decision`
**Status:** Human-selected on 2026-11-05. [Qualified locally](L5.3-QUALIFICATION.md) for the pinned ordinary Linux preview. The [feature branch was pushed](ROADMAP.md#current-status-and-sequence). Merge and release remain separate.
**Canonical for:** this preview's goal, scope, preserved decisions, acceptance and effect boundaries. [ROADMAP](ROADMAP.md) derives execution order and gates; existing architecture, seam and contract owners retain product semantics.

## Decision and reason

Deliver a **Linux ordinary-Codex source-installable preview** on the selected x86-64 Manjaro (Arch-family rolling) host with systemd. Use the existing source-based developer installer with its release profile and official Codex provisioning. State Rust 1.89+ and actual source/tool/system prerequisites explicitly. Prebuilt packaging and a Rust-free installation promise are separate conditional outcomes.

The human selected this narrower path on November 5 to make the implemented ordinary runtime usable without waiting for protected E3 acceptance. This decision supersedes older preview scheduling, implementation HOLD, dirty-three-file protection and reuse-old-owner instructions only within this selected outcome. It preserves the [larger nine-obligation checkpoint](../slices/tasks/ongoing-work-completion-checkpoint.md) as **incomplete** and the [August Linux-first decision](../linux-first-runtime-resumption/DECISION.md) as historical platform/closed-selection authority. It does not reopen macOS or Windows lanes or rewrite frozen v2/v3 plans and acceptance records.

The later November 5 installation-priority instruction moved the normal source/dev installation and an ordinary runtime demonstration ahead of exhaustive L1 closure. It ended expansion of custom sandbox, listing, accounting and equivalence infrastructure for that milestone. Full ordinary developer validation still gates preview acceptance. The November audit preceded the [verified L1 result](../evidence/l1-540938d9f/README.md). Installation priority record (`archive/.codex/orchestration/linux-first-codex-release-20261105/evidence/installation-priority-entry.md`) · [Roadmap status and sequence](ROADMAP.md#current-status-and-sequence)

## Preserved product and security scope

Keep implemented INVENTORY V3 configuration, global definitions with Workspace overrides/defaults, complete harness/provider/connection-profile/model selection, Start binding and pinned Resume, native Workspace open/approved absent-only init/exact no-send preflight, and the bounded explicit models.dev importer/cache. Catalog freshness/offline/last-valid behavior never changes configured or running selection or grants auth, entitlement, policy or compatibility authority. No silent model, endpoint, billing or provider fallback. On November 28, 2026, the user selected `gpt-6.1-terra` as the planned subscription-backed model for L4.

Keep ordinary shell/shim/PTY/non-PTY/World execution, policy, tracing/redaction and advertised ordinary Codex Start/Resume, Spawn/Fork, inspection, cancellation/Stop and cleanup. [B3.2](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md) and [B4](../slices/b4-receipt-targeted-cancel-inspect-stop.md) current shipping behavior needs complete clause-to-proof/gap coverage. Reuse valid M1 proof and fill actual gaps; lost original closure paperwork is neither synthetic closure nor an open-ended release predecessor. Reuse completed E2-RM work and B2.2's present historical acceptance as distinct subjects, preserving their recorded proof/closure limits without reopening them.

Underlying isolation, deny-by-default policy, immutable launch caps/current-policy narrowing, authenticated authority, exact identity/generation, original source/selection/auth history, accepted-input no-replay, uncertainty retention and native/process/stdio/gateway/cgroup cleanup remain mandatory. World placement and side-effect mediation are separate claims. Credentials retain authorized gateway/compatibility custody; no secret exposure or unsupported channel silently executing. An advertised ordinary safety property that fails is a preview blocker; it cannot be relabeled protected E3/D2 debt. [Architecture](../architecture/README.md), [authority map](../architecture/authority-map.md), [E3 owner](../slices/e3-agent-config-projection-and-gateway-adoption.md), [projection](../contracts/agent-config-projection-v1.md) and [gateway](../contracts/managed-gateway-adoption-v1.md) contracts keep their security semantics. Do not advertise absent envelope/per-operation brokerage or whole-seam acceptance.

## Ordinary Linux release requirement · December 16, 2026

L1–L4 remain accepted at their recorded revisions. Within L5, first repair
[ownership handoff and cleanup](L5-LOCAL.md#required-repair), then implement and
verify [automatic Host continuation](ROADMAP.md#automatic-host-continuation)
before final qualification. An authorized result must be able to start a new
Host turn without a user prompt, including after the Host parks. Notification
and ownership restoration alone do not meet this requirement.

This adds only the ordinary local work needed for that behavior. The broader
C2/C3 work remains deferred. The [ownership-only router invariant](../architecture/invariants/07-auto-attach-restores-ownership-only.md)
still applies. Triggering on every completion must be an explicit choice.
Batching is a separate runtime decision. No model call, install or publication
is authorized by this planning change.

## Deferred and excluded work

**DEFERRED, unaccepted and unclosed:** protected E3-F/R11–R13/R18/F1–F14 production positives, shared protected selection/I1/I2, paired injection, original `take_for_v2` transfer, retained ownership, Active/Registered composition and full E3 acceptance. Preserve valid E3-A–E closure/primitive evidence and every exact deferred positive assertion. Independently required unsupported-E3 refusal tests must pass; removing rejection cannot create support. Deferral changes no underlying ordinary security obligation.

Exclude other new features, adapter or Claude expansion, macOS/WSL parity, the remainder of C2/C3, D1–D3/E4, later Collider full-send/reservations/history/reconciliation, Handbook/B05 mutation, UI/profile editor/background refresh and unbounded historical recovery. Existing shared Claude descriptor/capability regressions remain applicable when shared ordinary changes affect them. The established Collider target remains; native source acceptance does not claim frontend adoption or later full-send APIs.

## Baseline and evidence ceiling

The preparation began clean at HEAD `23771505e781fe8e2702863267a23719562df9cf`, branch `feat/runtime-refactor-e3-f-retained-codex-implementation`, in:

```text
W=/home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration
R=/home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration/.codex/orchestration/linux-first-codex-release-20261105
```

Since December 15, product work and control documents share the canonical checkout
`/home/spenser/__Active_code/substrate` on `feat/internal-host-orchestrator-world-dispatch-bootstrap`.
The paths above identify the original preparation and private evidence. Record the
checkout and exact revision for each new result. The target remains the named
Manjaro/systemd host. See the [consolidation record](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md).

[M1](../milestones/milestone-1-source-completion-2026-11-05.md) source was accepted and published at `91cd0f53e68e840fe30e7cf6b620b13d0c5233cf` (tree `75705f5ef9488af9d96c5ce84a627f860f87247f`). The [manifest](../milestones/milestone-1-source-manifest-2026-11-05.json) defines the original 2,689-path tested map `46055570113a1d3e4333f6a67991be356b1a8ef836a62845657e45d9caed6e3a` and original publication product map `c9de0ba9a64e7edec4aeff406300cae797f590c32af80f48f25a3b1b89d5eea4`; they are different maps. Parent `62a1e506010bd9935858497a632a60c3eb286a75` delivers the local vendored SDK patch, not an upstream SDK release. [Retained support](../milestones/retained-test-support-review-2026-11-05.md) is now committed/pushed: tests `a0a8decb78e24f870fbd44db3618604bc03ca9f0`, documentation/provenance `23771505e781fe8e2702863267a23719562df9cf`. All three formerly protected edits are resolved; M1's original exclusions remain accurate historical evidence.

M1 records real CLI/service/World paths with controlled native/gateway harnesses and **zero provider requests**: historical `public-world-work43-prepared` at source `ab280ec700888377dcb71c1da3ff79929c9eb47bd0086052298b9cfc6350138c`, current `public-world-work49-current-effects` at the tested map above, five private-source Workspace populations, 23 current custody/source tests, four focused controls, four toolbox publisher regressions and 19 historical SDK custody tests. Historical source correspondence is not a fresh run. Full service passed at source `753005f4…`; the later sole Linux cfg guard has independent correspondence, not a fresh full-service run. Reuse this accepted evidence within the manifest's exact windows; no blanket M1 rerun is required.

The original unseparated R15 full-workspace aggregate remains **FAIL**. Scoped formatting, strict component lint, release build and full-service success do not establish whole-workspace green. HSA's 333 pass / 1 fail / 4 ignored retains its protected-positive gap. The historical `eee66706…` installer failure and the later functioning-installation milestone apply to their own source and host states. The later [installed product and live account evidence](VERIFICATION-20261215.md) applies to its named builds. The [L5 record](L5-LOCAL.md) records the outstanding-worker release blocker. The [roadmap status](ROADMAP.md#current-status-and-sequence) records the evidence for each result. Source, committed/pushed, installed/readiness, catalog/P1/controls, account authorization and provider response remain separate axes.

## Acceptance and stop

The [ROADMAP L0–L5](ROADMAP.md#phases-and-exits) and its [complete developer coverage map](ROADMAP.md#complete-developer-coverage-map) make this decision measurable. Completion requires every ordinary Linux developer obligation and a green documented standard Linux preflight/release configuration after legitimate explicit protected-positive suite separation; complete installed source/dev-installer/Codex provisioning correspondence; installed ordinary product, catalog, Workspace/PF and advertised-control qualification; the separately released bounded actual-account proof, verified L5 handoff and automatic continuation, reviewed documentation and the actually authorized publication endpoint. Every claim binds exact delivered source/artifacts and applicable proof. Retain failed canonical aggregates, deferred positives and unsupported-refusal results separately. No selected passing subset closes L1, and an unreached/unexamined ordinary case remains open.

No unresolved applicable P1/P2 or missing required proof can become success. Apply the existing [development review and remediation contract](../contracts/development-review-and-remediation-contract.md); raw observations stay separate from assessment, with bounded causal repair and different-fresh focused confirmation where required. No global review-policy or skill edits, self-approval or automatic extra final discovery.

Report **Linux ordinary-Codex source-installable preview** only when its gates and actual endpoint hold, then STOP. While a required install/provider/publication release is absent, that axis stays pending. The original all-nine checkpoint/full refactor remains incomplete while protected obligations remain; this preview never reports that larger completion.

## Admission, resources and effects

This documentation operation grants no source/build/test/runtime/install/system/user-home/init/provider/account/publication effects and activates no V2 topology. After reviewed documents and a different-fresh handoff, a fresh MetaV2 invokes its installed skill and admits separate top-level TaskV2 owners with exact file/symbol/check fences and return routes. Old owner IDs are historical references, not wakeup instructions; local child agents cannot substitute for Task owners. Verify actual native model/reasoning/standard-default speed, transport/resumption and access to the exact absolute R; unknown effective speed is not attested. This preparation helper's authorized model substitution is no future-role waiver.

Future admitted source repair, safe checks and routine engineering continuation proceed within existing authority without repeated permission. Before effects, bind actual private custody/capacity/free floor and concrete host windows. Reusing historical allocations retains cumulative TASK09 3-GiB/continuous 6-GiB-free and TASK13 stable 3.5-GiB limits where applicable; recover TASK11/TASK16 fences from named records, never invent or reset them. Fresh work measures a fitting private allocation; no borrowing/deleting another owner's cache or broad cleanup.

Concrete new host/system/real-user initialization, resource/custody expansion, real-account/model/endpoint/billing effects and external publication/main merge/release need their actual scoped release. Name the reviewed candidate, state/writes, request budget, restoration and endpoint. A local POST gate limits admitted local requests, not total upstream HTTP attempts or charges; native/provider retry counts remain unknown unless observed. A failed actual-account attempt stays failed with no retry series, fallback or entitlement inference. Missing release keeps dependent work pending while independent authorized source work continues.
