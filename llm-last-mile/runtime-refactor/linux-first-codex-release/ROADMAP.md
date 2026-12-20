# Roadmap — Linux-first ordinary-Codex preview

**Kind:** packet-plan
**Stable ID:** `linux-first-codex-release-roadmap`
**Status:** L1–L4 accepted at the revisions below. [L5.3 passed locally](L5.3-QUALIFICATION.md) on `c43c94bde`. The feature branch was pushed through `542d7cf75`.
**Canonical for:** phase order, bounded task fences, proof ledger and handoff derived from [DECISION](DECISION.md). Product/security semantics remain with existing owners. This plan creates no effects or completed gate.

## Current status and sequence

- **L0 target selected.** The preview targets the x86-64 Manjaro/systemd host. [Canonical source and control documents](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md) now share `/home/spenser/__Active_code/substrate` on `feat/internal-host-orchestrator-world-dispatch-bootstrap`.
- **L1 passed on November 27.** The verified Linux developer gate closed at `540938d9f`. [L1 closeout evidence](../evidence/l1-540938d9f/README.md)
- **L2 passed on November 27.** The fresh release-profile install at `67fb4b351` provisioned the pinned Codex main/helper pair, matched the installed artifacts to source, and ran Codex inside World. The passive diagnostic reports were captured with their unavailable results. [L2 closeout evidence](../evidence/l2-67fb4b351/README.md)
- **L3 accepted on November 30.** All six installed-product tasks closed at `1083a998b` for the [ordinary scope](VERIFICATION-20261215.md#l3-installed-product).
- **[L4 accepted locally on December 16](L4-CLOSEOUT.md).** The [installed subscription route](VERIFICATION-20261215.md#l4-live-account) succeeded on December 1 at `c128952e9`. The [full canonical install](VERIFICATION-20261215.md#installation-and-cleanup) at `5f353d279` ran another 40 real turns across four sessions on December 15.
- **[L5.1 ownership](L5-LOCAL.md#l51-ownership-handoff) and [L5.2 automatic continuation](L5-LOCAL.md#l52-automatic-host-continuation)** passed local verification. The later [Worker-requested Fork checks](../host-world-orchestration/evidence/WORKER-FORK-LOCAL-20261219.md) cover local fixtures only.
- **[L5.2c deferred](CODEX-UPGRADES.md).** Keep 0.156.1 pinned for the ordinary Linux preview. [L5.2d passed local checks](L5-LOCAL.md#l52d-startup-diagnostics). [L5.3](L5.3-QUALIFICATION.md) verified the installed 0.156.1 pair. Keep this pair fixed during the crate migration.
- **Branch delivery.** After local sign-off, 27 commits were pushed to the canonical feature branch. Its remote tip matched `542d7cf75b6e21274789eaef82afbf71c39f5d0b`. The push did not include a PR, hosted qualification, merge, tag or release.
- **Next milestone.** [Worker-requested Fork](../host-world-orchestration/ROADMAP.md#current-priority) and [ordinary capacity qualification](../host-world-orchestration/evidence/CAPACITY-20261220.md#isolated-subscription-qualification) passed isolated live checks with a scripted Host. C2 durable orchestration recovery is next, followed by C3 reattachment and ownership recovery. [UAA publication and registry cutover](CODEX-UPGRADES.md#upstream-handoff) remain on hold.

### Earlier planning and observations

- **Historical L2 installation milestone ahead of L1.** The normal release-profile source/dev install at `3dda500a6` succeeded and ran an ordinary command through World. World doctor was healthy. Shim doctor and health reported unavailable passive evidence and failed closed. That proof used `--skip-gateway-smoke`. Subsequent manual work reported a provisioned Codex responding to `codex -V` inside the Substrate REPL and uncovered a separate World non-PTY tracing and exit path. The corresponding repairs are local commits `427a5139c` and `790a61878`. Accepted installation milestone (`archive/.codex/orchestration/linux-first-codex-release-20261105/evidence/functioning-installation-final-entry.md`)
- **Historical November 11 L1 audit.** The November 11 audit baseline is `790a618781ab67afc6e903e36ed72e6903415eb1`. Its corrected shell integration, independent non-shell and bounded shell-unit runs are separate observations. Some audit results were affected by isolation, and some cases never completed. Seven individual test fixes and Batches 1–5 landed locally through `609f7d508`. The Batch 4 dry-run pair and Batch 5 overlay pair were open at that point. Batch 6 was a reviewed, uncommitted gateway fixture partial with 11 passing and 33 stopped at install identity. That audit did not establish a full green result. Dry-run follow-up (`archive/.codex/orchestration/linux-world-deps-inventory-planning-batch-4-20261111/tasks/wdp3-follow-up.md`) · Overlay follow-up (`archive/.codex/orchestration/linux-agents-validation-batch-5-20261111/tasks/global-overlay-follow-up.md`) · Batch 6 disposition (`archive/.codex/orchestration/linux-world-gateway-batch-6-20261112/evidence/meta-final-partial-disposition.md`)
- **Historical November 12 audit plan.** First compare the landed tests, production paths and actual evidence with the preview scope and the governing product contract for each affected behavior. Include obligations that are deferred from the preview with their eventual contract and status. Record fixture drift, verified product mismatches, weak or missing proof, and contract conflicts separately. After reviewing that result, send the untouched audit groups and open cases to the same task owner for the second pass. Choose repair work from the combined findings. Reuse the existing evidence and keep applicable failures, refusals and unrun obligations visible.

## Phases and exits

Order is practical scheduling. A hard dependency must name the obligation and observable condition; an installer failure does not block independent source diagnosis/repair. Each admitted task freezes live baseline, outcome/claim, allowed files/symbols, actual gap, non-goals, checks, private resources/effects, review and publication endpoint. Narrow actual source fences at admission using required GitNexus impact; these phase reservations are no blanket code fence.

### L0 — bind release and admit work

`LF-L0` binds exact W/branch/HEAD/status, this decision/roadmap and valid M1/support evidence, maps every old obligation below and measures a fitting private resource plan. The selected target is x86-64 Manjaro/Arch-family rolling with systemd. Exit: named fresh top-level task contracts with exact source/check/effect/endpoint fences, actual capacity/free floor, host windows, native owner/worker settings, two-way transport/resumption and exact R access. No runtime effects follow merely from this document.

### L1 — ordinary Linux developer checks and refusal gate

**PASS on `540938d9f` (2026-11-27).** The verified Linux configuration passed all 4,811 ordinary cases across 183 targets and all four required refusal checks. The earlier unseparated exit `101` and three approved protected deferrals are recorded in the [L1 closeout evidence](../evidence/l1-540938d9f/README.md).

`LF-L1` obtains a **current whole-developer-gate baseline** on the exact candidate and freezes the [complete coverage map](#complete-developer-coverage-map). Diagnose/classify every ordinary failure and unreached stage; retain configuration/default/Workspace/catalog, SDK and all intended assertions. Exit: **every ordinary Linux build/lint/test obligation passes**, and the documented standard Linux preflight/release configuration is green after legitimate explicit separation of accepted protected-positive obligations. Individually evidence genuine platform exclusions and exact protected-positive DEFERRED entries. Retain required unsupported-E3 refusal checks and actual unseparated canonical FAIL results. Keeping the expected developer command red and renaming a passing subset “Linux green” cannot close L1. A selected passing subset cannot close L1. No skip, rename, weakening or deletion to manufacture green; a Linux compilation failure is not platform-inapplicable merely because its filename names macOS. Necessary cfg/build/fixture repairs require bounded actual admission, not macOS parity or protected implementation.

### L2 — source/dev-installer and official Codex provisioning

**PASS on `67fb4b351` (2026-11-27).** [L2 closeout evidence](../evidence/l2-67fb4b351/README.md)

`LF-L2` binds accepted source to actual release builds and installed CLI/shim/service/gateway/helper/catalog/runtime metadata. Use the existing source developer installer/release profile, normal world-deps sync and pinned official Codex main/helper provisioning. Exit: normal installation succeeds on the exact target with Rust 1.89+ and actual prerequisites documented; install metadata, units/socket/group/ACL/caps/runtime paths and custody agree; capture `substrate world doctor --json`, `substrate shim doctor --json`, `substrate health --json` and separately usable World execution, plus restoration and host-window release. Historical `eee66706…` HTTP500 proves neither current failure nor success. Return causal source repairs to their admitted owner; rebuild/reinstall/reprove invalidated evidence. Prebuilt packaging is no implied prerequisite.

### L3 — installed ordinary product and advertised controls

**Accepted at `1083a998b` (2026-11-30).** [Combined L3 decision and limits](VERIFICATION-20261215.md#l3-installed-product)

`LF-L3` reuses valid M1 source evidence and fills actual installed gaps. Exit requires the [scoped gate ledger](#scoped-gate-ledger) to cover all ordinary shell/shim/PTY/non-PTY/World/policy/tracing/config/Workspace behavior, immutable caps/current-policy narrowing, exact identity/generation/history/retry/refusals, redaction and permissions. Qualify actual catalog explicit refresh/coherent publication/invalid input/last-valid/offline/freshness with unchanged selection. Prove genuine installed native open/approved absent-only init and PF-OPEN/INIT/AUTH/EXACT/REV/ZERO/LATER across the actual supported populations; distinguish declared init writes from zero-effect reads and refusals.

Build a complete clause matrix for B3.2/B4 advertised messaging/lifecycle/park/retry/admission/restart/exit/control outcomes, through the actual native owner route. Include Start/Resume, Spawn/Fork, inspection, cancellation/Stop, all promised distinct unsupported/invalid/ambiguous/terminal/admission outcomes, owner/receipt/native/service/cgroup joins and cleanup. Reuse exact M1 populations with source/artifact/run correspondence and independently review actual gaps/proof. Old terminal paperwork uncertainty remains historical; it cannot defer current shipping behavior or become an endless predecessor. No whole-slice/C2 promotion from a subset. Label controlled native/gateway fixtures; zero provider traffic is not live Codex success. R18 protected success is no predecessor.

### L4 — separately released real-account qualification

**Live success at `c128952e9` (2026-12-01).** The [exercise-specific assignment and result](VERIFICATION-20261215.md#l4-live-account) document the exception to the original attempt budget below. The [local closeout](L4-CLOSEOUT.md) reconciles the later evidence and records the original limits. Preserve earlier failures and unknowns. No further requests follow from this result.

`LF-L4` covers the ordinary configured route only. Before effects, freeze exact installed source/artifacts/tuple/profile/auth/endpoint/billing/model, **one-request attempt budget**, allowed state/writes, cleanup/restoration and specific authorization. The planned subscription-backed model is `gpt-6.1-terra`. Execute only under actual release; preserve sanitized request/response/exit/model correspondence and cleanup. A local POST gate is not an upstream HTTP/charge cap; observe or explicitly leave unknown native/provider retry counts. Failure stays failed, with no retry series or fallback. Without actual release, provider qualification remains pending. Fixture/no-traffic proof cannot close it.

### L5 — preview documentation, landing and publication

**Passed locally.** The [final qualification](L5.3-QUALIFICATION.md) covers ordinary
Linux on the pinned pair. L5.2c remains deferred. The [subsequent push](#current-status-and-sequence)
carried the qualified source and its local evidence summary.

| Step | Required outcome | Status |
| --- | --- | --- |
| L5.1 | Clear [L5-R1](L5-LOCAL.md#required-repair). Preserve outstanding work, restore one owner without a prompt and prove eventual authorized cleanup. | [Passed local tests and independent review](L5-LOCAL.md#l51-ownership-handoff) |
| L5.2 | Implement [automatic Host continuation](#automatic-host-continuation) and verify the policy, safeguards and batching on the installed path. | [Fresh live Worker settlement and cleanup passed](L5-LOCAL.md#fresh-worker-verification). [Rechecked on the final installation](L5.3-QUALIFICATION.md). |
| L5.2a | Discover Codex subscription and third-party offerings by exact provider and model while preserving manual selections. | [Local catalog checks](L5-LOCAL.md#l52a-provider-aware-discovery). Public catalog discovery only. |
| L5.2b | Inspect the versioned native Codex bundle offline and distinguish public membership, missing metadata and unknown compatibility. | [Local diagnostics](L5-LOCAL.md#l52b-native-codex-catalog-inspection). Runtime upgrade qualification and startup warning handling remain separate. |
| L5.2c | Qualify a newer Codex CLI and matching helper. | [Deferred to the UAA and Substrate follow-up](CODEX-UPGRADES.md). [0.167.1 failed before Worker dispatch](L5-LOCAL.md#l52c-codex-runtime-comparison). |
| L5.2d | Handle startup diagnostics on 0.156.1 while preserving genuine errors and completion guarantees. | [Local pinned CLI and public output checks passed](L5-LOCAL.md#l52d-startup-diagnostics). |
| L5.3 | Revalidate changed behavior on the delivered build, reconcile documentation and obtain final review. | [Passed locally on `c43c94bde`](L5.3-QUALIFICATION.md) with eight authorized turns. |

#### Automatic Host continuation

For a one-shot World Task or an accepted retained World Worker turn, support
global policy, workspace policy and an allowed per-dispatch choice. Apply the
[Host continuation rules](../host-world-orchestration/DECISIONS.md#automatic-host-continuation-for-ordinary-linux).
A worker can finish an assignment and remain idle. Its later Stop must not
generate a second completion.

**Acceptance tests for L5.2**

- Demonstrate the ordinary installed route with a real Host and separately
  authorized model calls. Dispatch, park, receive a checked result, restore
  one owner, and have the Host inspect the exact answer and report or continue
  without another user prompt. Verify both work types. Record receipts, model
  turns, delivery and cleanup. L4's explicit prompts prove a different path.
- Verify inbox-only delivery, attention and failure triggers, per-dispatch
  selection and policy denial. Show the default does not invoke on every
  success. With every-completion selected and batching off, observe one Host
  turn per eligible completion, including checked failures.
- With batching on, prove immediate scheduling for the only or last eligible
  assignment, even with idle workers. Exercise a worker stopping while a batch
  is pending, a burst that produces one turn covering all selected receipts,
  and a slow peer that cannot delay the batch past its bound. Verify urgent
  attention can proceed without waiting for routine results.
- Exercise duplicate events, interrupted scheduling, concurrent manual resume,
  a busy Host, revoked permission, exhausted automation budget and unknown
  submission outcomes. Check for no duplicate submissions, concurrent Host
  turns, unauthorized actions or unbounded chains. Preserve unresolved work.

#### L5.2d startup diagnostics

Handle the known pre-turn metadata warning without inventing a turn ID or
marking a turn failed or complete. Keep a useful fallback notice. Preserve
real errors, malformed events and ambiguous completion as distinct outcomes.
Check Host and World Start and Resume, REPL and headless output, redaction
and terminal settlement. Include adapter changes and regression tests in
the [UAA handoff](CODEX-UPGRADES.md#upstream-handoff).

#### Final qualification

For L5.3, recheck affected developer, install, control and provider evidence
against the final revision with the pinned 0.156.1 pair. Verify the actual
vendored sources used by that build. Keep L5 open until ownership, automatic
continuation and startup diagnostics have the required proof. An issue
affecting the pinned path stays in scope even if discovered during L5.2c.

`LF-L5` joins applicable reviewed→committed→installed→provider axes once. After exact proof exists, update conditional public README/INSTALLATION/CONFIGURATION/USAGE/WORLD claims: exact source revision/dev-installer command, Rust/system prerequisites, one qualified target, supported ordinary command/control matrix and protected-E3 unsupported/deferred limits. Exit: required gates apply to delivered bytes, no unresolved applicable P1/P2, scoped Git/install/provider manifests and actual branch/push/merge/release state; external release/main merge only within later actual authority. Report the selected preview and STOP. Original nine-obligation/full-refactor completion remains incomplete.

## Complete developer coverage map

`LFG-DEV` is **PASS** for the [verified configuration at `540938d9f`](../evidence/l1-540938d9f/README.md). [Makefile](../../../Makefile) lines 54–66 (baseline SHA-256 `ed856bec60ed54072e8cef5ba4990686b3a7cad930e3e93a4fcb10e19d1cd6bc`) supplies the complete command population:

| Canonical entry | Required stages/population |
| --- | --- |
| `make preflight` → `flightcheck` | `cargo fmt --all`; `cargo clippy --workspace --all-targets`; `cargo clean`; `cargo check --workspace --all-targets`; `cargo test --workspace --all-targets` |
| Applicable strict `integ-checks` | `cargo fmt`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo check --workspace --all-targets`; `cargo test --workspace --all-targets` |
| Existing required workspace build | `cargo build --workspace` |
| Additional existing integration/CI obligations | Map each actually applicable requirement explicitly; do not assume a smaller command covers it. Avoid workspace `--all-features`; optional graph features remain explicit. |

Baseline records actual command/cwd/candidate/toolchain/features/cfg/configuration, raw output/exit and fail-fast stages **not reached**. Inventory **all** ordinary Linux workspace packages, targets and discovered test cases, then map every canonical format/lint/check/build/test stage to actual execution/result or an individually evidenced genuine platform-inapplicable/accepted protected-positive DEFERRED disposition. Ignored, filtered, unexamined and unreached cases remain visible; unexamined/unreached ordinary obligations are open. Historical 59 failed targets/suites are neither a current inventory nor blanket exclusion.

Where literal `cargo clean` or another step conflicts with released custody/resources, use an authorized private fresh-build arrangement or equivalent sequence. Prove step-by-step equivalence across **complete** package/target/case population, features/cfg/toolchain, lint strictness, clean/fresh-build condition, assertions, ignored/filtered/unreached cases and raw exits. Additional strict lint/format checks may strengthen proof; a smaller target list or passing fixture subset cannot. Never clean shared/another owner's artifacts. Preserve the literal canonical aggregate independently: a still-failed unseparated aggregate remains FAIL, while the endpoint requires a green documented standard Linux configuration after legitimate separation of protected positives. Deferred positive assertions remain intact and separately named; refusal negatives do not replace their success proof or hide ordinary failures.

## Scoped gate ledger

Every row records: stable clause ID; controlling existing requirement/owner and canonical recipe/stage; complete current package/target/case inventory/coverage reference; individual exclusion/DEFERRED reason; full equivalent-command coverage if used; ordinary/protected/platform scope; retained exact source/artifact/run proof; actual remaining gap; command and discovered/passed/failed/filtered/ignored/unreached counts; canonical aggregate exit separately from ordinary qualification; PASS/FAIL/DEFERRED/UNRUN/UNAVAILABLE; original finding versus assessed disposition/independent confirmation; owner/effects/resources and source/publication/install/provider axis. No row is promoted by planning.

| Stable clause group | Existing requirement / retained proof | Result or remaining work |
| --- | --- | --- |
| `LFG-DEV` | [Complete developer-gate evidence](../evidence/l1-540938d9f/README.md) for `540938d9f` | L1 PASS for the verified Linux configuration. The earlier unseparated aggregate remains FAIL. |
| `LFG-INSTALL` | [Verified release-profile install and Codex provisioning at `67fb4b351`](../evidence/l2-67fb4b351/README.md) | L2 PASS on the selected Manjaro/systemd host. |
| `LFG-PRODUCT` | [Baseline smoke S1–S5](../evidence/baseline-behaviors-and-smoke-scenarios.md), [ledger](../evidence/canonical-issue-ledger.md), policy/auth/security owners; M1 ordinary source | [L3 accepted](VERIFICATION-20261215.md#l3-installed-product) for applicable ordinary behavior. Broader RG-UAA/CONFIG/OBS and D2/D3 remain separate. |
| `LFG-CATALOG` | Implemented bounded importer/cache; selection remains configured | L3 accepted installed refresh, publication and offline use with component checks for invalid input, last-valid retention, freshness and unchanged selection. |
| `LFG-PF` | [P1](../slices/tasks/b01-b03-authenticated-preflight.md); M1 five private populations | L3 accepted combined source and installed native preflight evidence. Approved init writes remain separate. Later send and Collider adoption are outside that proof. |
| `LFG-CONTROLS` | [B3.2](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md), [B4](../slices/b4-receipt-targeted-cancel-inspect-stop.md); M1 current effects/focused tests | L3 accepted the ordinary lifecycle and control ledger. See the [original exit finding](L5-LOCAL.md#exit-and-ownership) and [L5.1 verification](L5-LOCAL.md#l51-ownership-handoff). Historical terminal paperwork remains separate. |
| `LFG-E3-REFUSAL` | [E3](../slices/e3-agent-config-projection-and-gateway-adoption.md), [projection](../contracts/agent-config-projection-v1.md), [gateway](../contracts/managed-gateway-adoption-v1.md) | Four required refusal checks passed again in L5.3. The exact positive R11–R13/R18/F1–F14 DEFERRED, never accepted/deleted |
| `LFG-LIVE` | [Installed subscription-backed `gpt-6.1-terra`](VERIFICATION-20261215.md#l4-live-account) | [L4 accepted](L4-CLOSEOUT.md) for the recorded ordinary route. Upstream retry counts unknown. [L5.3](L5.3-QUALIFICATION.md) records the fresh install, live calls and cleanup. |
| `LFG-CONTINUE` | [L5.2 acceptance tests](#automatic-host-continuation) and [policy](../host-world-orchestration/DECISIONS.md#automatic-host-continuation-for-ordinary-linux) | [Passed locally](L5.3-QUALIFICATION.md) for a Task and a retained Worker. Policy and batching checks used controlled fixtures. |
| `LFG-PUBLISH` | [M1 record/manifest](../milestones/milestone-1-source-completion-2026-11-05.md), [support](../milestones/retained-test-support-review-2026-11-05.md) | [Local qualification](L5.3-QUALIFICATION.md) on the canonical branch. Feature branch pushed through `542d7cf75`. Hosted CI, merge and release remain separate. |

## Nine-obligation and frozen-v3 crosswalk

Original [checkpoint clauses](../slices/tasks/ongoing-work-completion-checkpoint.md#finite-completion-obligations) and frozen v3 rows retain their original status. The v3 plan was accepted under its own final planning acceptance (`archive/.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v3/meta-final-planning-acceptance.md`) and continuation authority (`archive/.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v3/post-planning-continuation-authority.md`); it is historical accepted planning, not rejected/never-authorized work. Private originals remain under `.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v3/`, unchanged. Their names below identify history, not old-owner dispatch instructions.

| Original obligation | v3 rows | Preview treatment |
| --- | --- | --- |
| 1 — readers/production P1 adoption | R02/R08 | Accepted M1 integrated source; reuse exact adoption/correspondence, installed evidence accepted in L3 |
| 2 — HOST settlement/configured helpers | R03/R04/R05 | M1 ordinary source accepted; preserve carried attention/unknowns/no replay and original selected tuple; L1/L3 current qualification |
| 3 — bounded importer/cache | R06/R16 | Source implemented; installed actual refresh and full advertised behavior L3 |
| 4 — installer repair/normal readiness | R07/R16 | Source work retained. [L2 PASS on `67fb4b351`](../evidence/l2-67fb4b351/README.md) |
| 5 — genuine Workspace/PF | R09/R10/R17 | M1 source five-population proof accepted; installed preflight accepted within L3 limits |
| 6 — protected E3 composition | R11/R12/R13/R18 | DEFERRED for preview only; exact assertions/security/refusals preserved, larger obligation owed |
| 7 — B3.2/B4/E2-RM closure | R14 | Reuse completed E2-RM work and B2.2 historical acceptance with their recorded proof/closure limits; do not reopen them. L3 accepted the ordinary B3.2/B4 clause map and proof at its endpoint. The original terminal paperwork remains unresolved and separate. |
| 8 — source/install/P1/protected/provider | R15/R16/R17/R18/R19 | M1 source published/support resolved; L1 ordinary developer gate verified at `540938d9f`. L2 passed at `67fb4b351`. L3 accepted at `1083a998b`. L4 live response verified at `c128952e9`. L5.1 passed locally. L5.2 and L5.3 verified locally on `c43c94bde`. Protected part R18 DEFERRED |
| 9 — ledger/report/STOP | R20 | L5 scoped preview report/STOP; never original all-nine completion |
| Admission / continuation | R01 | Fresh L0 binding replaces old owner/HOLD/dirty-three instructions only for this preview |

## Future handoff and review

A different fresh agent writes the derived handoff **after** the separate fresh changes review. It carries reviewed doc hashes and baseline/diff/check evidence, exact outcome/claim/non-goals, owner load order, M1/SDK/support identities and proof ceilings, open/failed/deferred/unrun rows, resources/effects/publication fences and L0's next observable discriminator. Normative meaning is in these version-controlled owners; private raw proof roots supply attribution, not the only statement of requirements.

Future fresh Meta explicitly invokes `/home/spenser/.codex/skills/orchestrate-meta-v2/SKILL.md` and dispatches separate top-level owners invoking `/home/spenser/.codex/skills/orchestrate-task-v2/SKILL.md`. Read actual family README/topology, causal-review/adjudication rubrics and [repository review contract](../contracts/development-review-and-remediation-contract.md); verify actual native role/model/reasoning/standard-default speed, permissions, two-way transport/resumption and record access. No local-child Task-owner substitute, old-owner wakeup, global skill/AGENTS/review-contract edit or blanket helper substitution. Unknown settings remain unknown.

Use the canonical checkout above for new work. The historical record root remains `/home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration/.codex/orchestration/linux-first-codex-release-20261105`. Concrete resource/host/init/account/publication releases remain required under DECISION. Routine continuation within an admitted task needs no repeat permission. Preserve raw observations separately; causal material repair receives different-fresh focused confirmation. This preparation runs no builds/tests/install/provider requests and grants no such effects.
