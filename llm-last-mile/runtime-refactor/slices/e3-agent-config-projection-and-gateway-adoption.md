**Kind:** controlling numbered specification and preserved slice row
**Stable ID:** `e3-agent-config-projection-and-gateway-adoption`
**Canonical for:** controlling E3 authority correction, contract/file/symbol fence, dependency and gate disposition, and preserved historical row
**Status:** E3-A–D landed; E3-E closed; E3-F/E3/F14 open; TASK04/05/07 committed; TASK10/13 readers accepted in isolation, not adopted; TASK11 held; TASK20 v2 paired-reviewed planning deliverable accepted for human review only; configuration proposals pending review and product implementation held
**Historical E3-A proof-recovery status:** canonical specification; E3-A has a preserved incomplete and unlanded candidate under bounded Linux proof recovery; E3-B through E3-F are not admitted, dispatched, or implemented
**Historical E3-A proof-recovery authority scope:** documentation-only E3-A proof-recovery authority; no product/test change, proof execution, completion, landing, or successor admission/dispatch
**Source span:** [`../03-phase-slice-map.md`](../03-phase-slice-map.md) line 222
**Correction source baseline:** commit `81cfd33d4c5d16c31c837eeddff769995c566570`, tree `d40f6663a2aa01996ce8b4957f4aae0d30830961`, parent `138864a26dbc4721366c6cc8934d464d1929a189`
**Landed prerequisite fact:** `E2-RM` is landed at `2012bb8b5562a73ed0ee45238c19252c16b25065`; that landing permits this documentation correction but is not an E3 runtime dependency
**Supersedes:** implementation-shaping E3 statements in the extracted row where corrected below; the row remains historical chronology
**Superseded by:** none
**Projection consumers:** [`track-e-dispatch-policy-and-config-projection.md`](track-e-dispatch-policy-and-config-projection.md), [`../03-phase-slice-map.md`](../03-phase-slice-map.md), [`../contracts/agent-config-projection-v1.md`](../contracts/agent-config-projection-v1.md), [`../contracts/managed-gateway-adoption-v1.md`](../contracts/managed-gateway-adoption-v1.md)

# E3 — AgentConfigProjectionService and gateway adoption

<!-- linux-preview-overlay:A04:start -->
## Linux preview applicability (2026-11-05)

[preview decision](../linux-first-codex-release/DECISION.md) now selects an ordinary Linux/systemd source-installable preview; [successor roadmap](../linux-first-codex-release/ROADMAP.md) owns its derived phases. **E3-A–E remain valid; protected E3-F/R11–R13/R18/F1–F14 acceptance is DEFERRED, unaccepted and unclosed.** E3-F was dispatched historically; stale never-dispatched/reader-not-adopted/HOLD/October priority text below is as-of chronology, not current preview scheduling. Preserve its exact custody, selection, gateway, rejection and deferred positive obligations. Unsupported protected paths remain refused; ordinary isolation/policy/auth/custody are still mandatory.

[accepted M1 source record](../milestones/milestone-1-source-completion-2026-11-05.md) and [M1 source/proof manifest](../milestones/milestone-1-source-manifest-2026-11-05.json) record accepted integrated configured selection/defaults, Workspace/PF, catalog and ordinary retained/control source; publication is `91cd0f53`, retained support `a0a8decb7`/`23771505` ([committed retained-support review](../milestones/retained-test-support-review-2026-11-05.md)). Controlled native/gateway harnesses used real CLI/service/World plumbing with zero provider requests. The historical `eee66706…` HTTP500 installation stays failed. The [ordinary roadmap](../linux-first-codex-release/ROADMAP.md#current-status-and-sequence) records subsequent developer, install and live success. L5 remains open. No whole-E3 closure or new runtime/owner activation follows.

<!-- linux-preview-overlay:A04:end -->

> **Authority boundary:** This file is the controlling numbered E3 specification. It consumes the
> landed E2-RM read behavior as serialization context without reopening E2, E2-RM, or B2.2. It
> preserves the exact historical Track E row and the earlier correction chronology below. The
> E3-A proof-recovery header fields describe that historical correction, not current packet status.
> E3-E is terminally complete under its closure record below. Enclosing E3 remains incomplete:
> E3-F was later dispatched and paused as corrected below; this closure grants no continuation authority.

## Configuration direction and planning hold — 2026-10-28

Current human authority is documentation reconciliation only. Implementation, integration,
source-owner resumption, new product TASKs/TASK19, installation and live proof remain on hold
pending review. This supersedes older scheduling and selector-continuation wording only for
current next actions; prior authorization and proof history remain intact.

The runtime-refactor canonical owners remain controlling for intent, slice boundaries, contracts
and gates under the [reading and update rules](../foundations/reading-and-update-rules.md).
Live code plus fresh evidence governs artifact truth. TASK20 is a serial completion proposal
subordinate to these owners, not replacement authority or full A–E completion. Its v2
[roadmap](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/serial-completion-roadmap.md),
[change and decision summary](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/change-and-decisions.md),
[configuration audit](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/configuration-source-audit.md),
[fresh-META preparation](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/fresh-meta-start.md),
[exact reviewed manifest](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/reviewed-plan-manifest.json) and
[META planning acceptance](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task20/v2/meta-final-planning-acceptance.md)
are retained, uncommitted local coordination artifacts under ignored `.codex/orchestration/`,
not published specifications. The main control documents preserve this direction and hold even
without that local evidence. Source identity: reviewed manifest SHA256
`ba29cfb345d5f08d30d0101d91b8620cc474c4be1a5b8829791b5ae399609a9d`;
roadmap SHA256 `0ef2cab4dcb3094e49e334ca3f304cb00935c7692d8255fba03beb83d941cf1e`.
The frozen preparation/review-pending labels are historical candidate state; the separate META
acceptance records the completed planning endpoint, with human review still pending.

The user clarified agent configuration ownership: existing global agents are available in
workspaces, with workspace overrides, intended harness/provider/model and the corresponding
connection/auth profile, plus configurable defaults. Model discovery should use models.dev
rather than a fixed catalog. This is direction; concrete encodings, default semantics,
compatibility and present-checkpoint scope remain proposals.

Proposed C1–C5 reuse the global and workspace stores. A named agent supplies the complete
harness/support-contract, provider, connection-profile and exact model. A proposed global
default names an agent, with a workspace override; whole-agent replacement/masking and explicit
selection precedence/refusal rules await review. Independently inherited fields are not settled.
Provisional schema V4 and settings `agents.defaults.agent_id` are recommendations, not supported
product keys. Keep preference, policy and actual authentication distinct: no silent model,
provider, endpoint or subscription-versus-API fallback, and no credential bytes in configuration.
Commit the original selection at Start, including default-origin selection; pin Resume/recovery
and revalidate current permission/auth without rerouting. Ordinary, legacy and protected
compatibility remains an explicit decision, with no decoder bypass.

The proposed revised TASK11 assignment retains authenticated birth, private native home,
gateway-held credentials and runtime-reuse refusal; reworks propagation and actual ordinary
loader adoption; and supersedes the hardcoded `--model` switch as independent selection
authority. Its old implementation remains held and unintegrated; no work is resumed. All
original product findings and HOST/WORLD proof obligations remain. Ordinary configuration
support does not widen the protected V3/E3 profile or caps, or close I1/I2/F1–F14. The exact
single public `gpt-6-astra` proof remains a later configuration-derived obligation.

models.dev metadata is proposed descriptive discovery, not compatibility, entitlement, policy,
authentication or execution authority. Cache, refresh, offline and custom/private-model behavior
is designed in the proposal now; network importer/cache writer, UI and general integration
deferral is explicitly proposed pending human review. A live-discovery-now alternative requires
an exact bounded scope and proof; no deferral approval is inferred. Optional metadata refresh
cannot select/reselect a model or switch billing.

Five decision groups remain pending:

1. The checkpoint addition and catalog deferral versus precise expansion.
2. Encoding and ordinary/legacy/protected coexistence.
3. Default, explicit, workspace, conflict, alias and recovery semantics.
4. The existing subscription profile versus an authorized alternative.
5. Protected interoperability, fences and proof.

The proposal and hold remain until actual user decisions and continuation authority. The
[P1 configuration/Collider alignment](tasks/b01-b03-authenticated-preflight.md#configuration-proposal-and-collider-alignment--2026-10-28),
[Collider handoff](../../../docs/contracts/draft/collider-b01-b05-handoff.md) and
[Lane/World draft](../../../docs/contracts/draft/lane-world-binding.md) retain the owner boundaries. Workspace production
adoption/load/init/PF, protected E3-F, historical closure recovery, accepted-source integration
and commit, reinstall, and distinct installed P1/E3/public-model proofs remain roadmap proposals
with owner gates and proof ceilings. Installer restoration remains a separate lane; none of
these lanes is resumed. Current Collider implementation correspondence is unverified; draft
interfaces are not claimed callable APIs.

## Bounded return and next task sequence — 2026-10-26

The user authorized META to refresh this control plane, establish bounded tasks, and dispatch the
first TASK, keeping installer restoration separate from main runtime work. This section records
that scheduling decision and supersedes older current-status projections only. It does not
rewrite earlier reviews, relax I1/I2 or F1–F14, or close E3. The source baseline is
`623e01aab3ee8356a6b38a4dddbbe08e94e0cb05` in
`/home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration`.

| Current result | Evidence and limit |
|---|---|
| Native inputs and same-owner namespace components landed | `c4b22d499` and `21ec7613f`; these components do not establish service admission or protected retained execution. |
| Gateway protocol corrections, ordinary resume reentry, official Codex 0.156.1 main/helper and trusted release catalog landed | Commits through `8df1160ec`; current trusted profiles are governed by the amendments at the start of [the projection contract](../contracts/agent-config-projection-v1.md). Historical 0.125 prose is not a request to downgrade. |
| Actual native initial turn and two history-bearing resumes qualified locally | `130566107`; [original report](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task-03-adoption-launch/native0156-qualification/completed-final-report.md) uses a deterministic upstream. It does not prove installed service admission, commercial-provider success, protected E3 or F14. |
| Dev installer repair landed; installation remains incomplete | `623e01aab`; [installation report](../../../.codex/orchestration/e3f-retained-next-20261022/evidence/task-03-adoption-launch/live0156-text/dev-reinstall/final-report.md). Uninstall succeeded; reinstall exposed the debug-profile defect and then absent-unit snapshot/restore handling. Service/socket were absent on the regroup check. No normal-command live reply succeeded. |
| Protected retained route remains unavailable | Current `WorldService::execute_stream` rejects V2; member runtime still has the common NonE3 lease. Paired authority injection, original `take_for_v2` custody, tagged ownership, wrapper validation/release, I2 accounting and authentic Active/Registered production joins remain unfinished. |

META records an **honestly stopped `E3F-RETAINED-PROOF-RETURN`**, using the existing return rule
below. This is a scheduling return with retained blockers, not F14 execution or E3 acceptance.
The public world-scope initial CLI prompt uses the host orchestrator; success on that route cannot
replace the missing retained service proof. No UAA replacement or new supervisor is selected.

| Order / lane | Bounded next outcome | Admission and endpoint |
|---|---|---|
| Main 1: `B01-B03-P1-A` / TASK04 | Strict read-only selected-location inspection, preserving invalid/disabled boundaries and proving zero inspection-side mutation | Accepted by META under [P1's component fence](tasks/b01-b03-authenticated-preflight.md#selected-first-increment--2026-10-26) after paired discovery and fresh focused proof confirmations. Accepted endpoint subsequently committed at `ad98ea44b` under explicit human approval; no push/deployment. Original CLI suite remains failed; separately recorded supported-prefix replay supplies preservation evidence. Full P1 remains open; Main 2 is the separately bounded internal settings load below. |
| Main 2: `B01-B03-P1-B` / TASK05 | Fresh exact-root configuration/policy from their existing owners; explicit unsupported identity/Lanes/destinations/disclosure | Accepted at the reviewed-working-tree endpoint under [the settings-loading fence](tasks/b01-b03-authenticated-preflight.md#selected-owner-backed-settings-increment--2026-10-26). Internal bounded observation only, never `Loaded` or consumer authorization. Accepted endpoint committed at `3eac45580`; TASK07 is the separately approved owner-publication increment. |
| Main 2 successor: TASK07 | Explicit genuine owner identity publication for configured Workspace and read-only reopen | Reviewed working tree accepted under the human-approved [bounded publication contract](tasks/b01-b03-authenticated-preflight.md#selected-owner-publication-and-reopen--2026-10-27); source-set `e32e2b39…`, paired discovery and focused effect-reporting repair confirmed; partial revision coverage, no implicit migration/rebinding, no full Loaded or PF claim. |
| Main 3: P1 absent initialization and exact no-send composition | Separately approved initialization semantics; nonreconciling HSA/custody/read-cut composition and PF-OPEN–PF-LATER proof | Split into dependency-ready assignments before dispatch. Component results do not waive full P1 proof, authorize real initialization, or grant later-send permission. |
| Independent B/C lane: TASK06 | B2.2 retained proof and terminal-closure recovery | TASK06 recovery accepted; [present META B2.2 terminal acceptance](b2-2-foreground-receipt-return.md#terminal-closure--2026-10-27) recorded on 2026-10-27 for the exact historical Linux subject. No current-runtime or B3.2/B4/C2 qualification. |
| Protected E3 continuation | One named wrapper/accounting/adapter/ownership prerequisite with a finite proof boundary | Separate later selection. Wrapper and accounting may proceed independently only after shared custody interfaces are settled; retain one integration owner and keep V2 closed until authentic admission/cleanup is ready. |
| Installer restoration | Authentic absent-unit snapshot/rollback repair and supported reinstall | Existing Task03 completed the three-file installer repair; META accepted its isolated reviewed working tree at `3eac45580`, patch `05f2891a…`, after paired discovery and different focused repair/proof confirmation. Source integration, commit, installation and exact-model normal-command proof remain separate. No live Codex success is claimed. This lane is not a prerequisite to P1-A or independent source/evidence work. |
| D/E successors | D1 envelope, D2 mediation, D3 integration and E4 host-visible writes | Existing E3→D1→D2→D3 and E3→E4 dependencies remain. Concrete source/proof preparation can be selected independently; implementation is not dispatched here. |

### Installer component acceptance — 2026-10-27

TASK03's isolated checkout is
`/home/spenser/__Active_code/.worktrees/substrate-task03-installer-repair-20261027`, based on
`3eac4558034e9bf4c1f09dbdff07c1d639165c46`. Accepted uncommitted patch SHA-256:
`05f2891aab229e9c91f448e5c85a2f8ea00be9db09aa30e185f4584095428fa8`.
Exactly `scripts/linux/world-provision.sh`, `scripts/linux/world-lifecycle.sh` and
`tests/installers/world_provision_smoke.sh` change. Debug provisioning now uses Cargo dev while
retaining target/debug; absent-unit capture/rollback preserves the mixed existing host state,
fixed enablement links and recovery evidence, and propagates observation/account rollback errors.

Both original behavioral P2 findings were repaired. A different focused reviewer confirmed those
repairs and independently confirmed the P2 supplemental-proof disposition. Final recovery48 and
supplemental source-invariant16 checks passed independently twice; Rust rollback1 and applicable
installer fixtures/static checks passed. The original publication Rust selector remains NOTPASS
because of its preexisting SecureBits literal mismatch; supplemental proof checks every original
invariant, including capabilities and unchanged actual two-flag directive. Full legacy shfmt also
remains NOTPASS. This is component proof with modeled systemd/account/publication, not host liveness,
installed readiness or a normal Codex turn. [META acceptance](</home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration/.codex/orchestration/e3f-retained-next-20261022/evidence/task03-installer-meta-acceptance.md>)
retains the original observations, exact source correspondence and limitations. The live-linked
previous deployment is unchanged. No integration, commit, install or model call occurred; exact
`gpt-6-astra` routing remains a separate requirement before the intended normal-command proof.

The one shared coordination root remains
`/home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration/.codex/orchestration/e3f-retained-next-20261022/`.
Preserve the existing BACKLOG and two private diagnostic edits. Owners record actual source,
review, installed proof and publication separately. The first refresh and TASK04 are committed at `ad98ea44b`; TASK05 is committed at `3eac45580`. Current scheduling and B2.2 closure documentation remain working-tree updates.
The actual TASK identity/delivery is recorded in the workflow, not inferred from selection.

### Diagnostic install failure and HOST Resume design recovery — 2026-10-27

TASK16's two-file content-free execution diagnostic is paired-reviewed, accepted and locally
committed at `eee66706e74673b25490168c8d81733c8199a380`, parent `841399513`.
Its targeted synthetic proof does not establish the cause of prior installation failures.
TASK09's one normal reinstall at this exact source failed exit 3 during required world-dependency
synchronization with generic HTTP 500. Built, installed and live service artifacts correspond;
normal builds/publication succeeded, but official runtime provisioning and overall readiness did
not. Configuration was restored and the exclusive host window released. The narrowly filtered
fixed-event query returned zero matches; operation, errno and child-start remain unknown. Fresh
source inspection found that its plain-only grammar rejects the selected logging dependency's
default ANSI format; the service's effective ANSI setting and actual cause remain unproved. META
selected one corrected, strictly content-free query over the same unit/PID/time interval, accepting
only exact plain or colored event forms. That query exited zero but local JSON field admission failed;
no event was extracted and the original payload was discarded. Static comparison with systemd 257.9
then established two validator incompatibilities: automatic sequence metadata fields and byte-array
encoding for nonprintable messages. META selected bounded admission corrections and one identical
query after local validation; the event grammar and retrieval scope remain unchanged. This does not
establish the discarded row's exact difference or the installer cause. No reinstall, new execution
request, source repair or model call is selected. The corrected JSON query subsequently admitted one
fixed event: `spawn`, errno 7 (`E2BIG`), from the installed PID in the retained installer interval.
This is temporal backend association, not exact client-request identity or a root-cause diagnosis.
META selected read-only source recovery of the launch-input construction; no repair or reinstall is
selected. Original failed proof and all three
TASK09 P2 findings remain open. Evidence: coordination root `evidence/task09/eee667-install/`,
including the full report, exact query and 131-entry freeze manifest.

TASK11 remains held and unintegrated after the supported HOST Resume path launched successfully
but failed settlement because no world binding existed. At the user's request, META recovered the
intended pattern from the [placement and completion contract](../a1-2-earlier-histories/contracts-and-gates.md),
[obligation architecture](../b3-1-c1/architecture.md) and
[episode contract](../contracts/host-execution-episode-v1.md).
Host placement with no world binding is valid. HSA owns durable posture; the obligation ledger owns
attention semantics. World-backed execution retains exact world completion evidence. No controlling
no-world Resume completion/evidence branch was recovered. Native clean completion alone cannot
justify parking or erase applicable obligations. The proposed next contract must specify exact
completion and ledger-owned attention applicability, including carried and during-turn obligations,
without fabricating world receipts. The user subsequently approved a separate bounded HSA task to
specify this contract and implement within it, preserving world-backed behavior and no-replay rules.
Any new policy or producer requirement returns for decision before expansion. TASK18 is selected for
contract work first; implementation awaits the coordinated reader baseline. The selector's HOST/WORLD
claim and existing blocker remain intact. Original design recovery and focused attention advice are
retained in coordination evidence.

TASK10 and TASK13 remain accepted reader components. The user approved TASK17 to integrate their
combined six-file patch into the integration working tree, with no commit, production adoption or
installer-source change. TASK18 contract work may run concurrently; TASK17 alone writes the shared
HSA files. Integration acceptance, production adoption and full Workspace preflight qualification
remain distinct pending endpoints.
No installer failure makes independent runtime work an implicit dependency or grants its expansion.

### Installer integration and approved model selection — 2026-10-27

The user authorized the accepted Workspace/control commit, a separate installer integration TASK,
then a fresh clean-reinstall/real-proof TASK while runtime work continues. TASK07 published
`29cf8e8223c9d166263e56de219428d2b3858aa9`. TASK08 integrated exactly the accepted installer
patch and committed `33ebdf0d6a277f45dbc5603063bbcdbe521252ce`, tree
`db0412a8527940872c843a0931c552a74bcfba8f`, with only the three named installer files.
Paired integration observations found no new blocker; integrated recovery48 and invariant16 passed.
Original failed selectors, reused-proof and shell-indexing limits remain recorded separately.

TASK09 owns normal clean development installation from that exact source and the eventual one
text-only public Codex initial turn. The original preflight stopped before mutation for insufficient
capacity and a missing model route. META subsequently authorized removal only of the completed
Workspace build's reconstructible incremental cache; actual recovery freed about 16.7 GB. Normal
uninstall succeeded. The real debug installer then failed in its required Rust 1.89 musl release
build because `libc::renameat2` is unavailable in `workspace_admission_authority.rs`. At that attempt, partial debug
links/shims remained, while exact user configuration was restored. World doctor reported failure;
shim doctor and health exit zero but their readiness summaries remain false. Installed readiness
and live proof remain unproved. The failed `33ebdf0d6` attempt remains a failed result.
The old live-linked Task03 checkout/artifacts are preserved; TASK10's HSA candidate is excluded.

The exact-source public route fixes `codex` to `codex-mini-latest`; generated provider allowlist and
model mapping follow that binding, and public initial startup has no attempt-local selector. The
inaugural world-scope command uses the host orchestrator. This is a separate required-proof gap,
not an installer regression or permission to substitute models. On 2026-10-27 the user explicitly
approved a separate bounded TASK11 for attempt-local public Codex model selection:

- Carry the exact requested upstream model through native input and gateway mapping/allowlist.
- Preserve omitted-selection defaults and gateway-held account credentials; reject incompatible
  runtime reuse before provider traffic rather than rewrite or silently substitute.
- Limit changes to initial-start selection and necessary propagation, configuration/reuse checks,
  scoped tests and documentation. No model catalogs, provider selection, account migration,
  resume/fork model switching or protected E3 redesign.
- Require non-billed public-start preparation proof and paired review. TASK11's current endpoint
  is an isolated reviewed working tree based on `33ebdf0d6`; integration and updated installed
  source correspondence precede the single live attempt. No live success is implied by approval.

META selected TASK12 as a finite compatibility repair under the existing clean-install authority:
replace only the unavailable Workspace rename wrapper using the existing Linux raw-syscall
pattern, retaining atomic `RENAME_NOREPLACE`, descriptor-relative operation, errors/effects,
durability and revalidation. No libc upgrade, installer gate change, overwrite fallback or new
platform is selected. Proof requires the actual Rust 1.89 musl static build plus native Workspace
regressions and paired review. A reviewed integrated source and explicit installation continuation
precede another normal attempt; changed source cannot make the earlier failed attempt successful.

TASK10 separately advances the selected P1 HSA typed-object snapshot-read component. Its source,
proof and reviews remain isolated from the deployment lane. These tasks do not close E3/F14,
complete the current-exact resolver, or establish Loaded/PF/execution permission. Actual owner
identities, original observations, dispositions and pending proof are retained in the shared workflow.

## Current E3-F status correction — 2026-10-21

The accepted [reentry assessment §§1–3](../../../docs/guidance/2026-10-21-substrate-reentry-assessment.md#2-runtime-stopping-point-and-status-axes), source-qualified against the preserved September 18 candidate and the [SCA product-intent record](../../../SUBSTRATE_CORE_ARCHITECTURE_SESSION_DECISIONS_2026-09-20.md), corrects the former “not admitted or dispatched” current projection: **E3-F was dispatched and then paused.** Its eight-file W candidate remains unaccepted and unclosed. The
[dated I1/I2 reconciliation](#i1i2-design-binding-and-runtime-return-sequence--2026-10-21) now binds
ownership/accounting design; implementation/proof remain outstanding. The reviewed producer, classification and six-operation custody-bridge documentation through `c381e9f30d5b09bfb10f2d442c46065810b22928` is incorporated in this documentation line. Linux D/W checkout publication and readback are separate owner operations; the prior read-only D/W correspondence is retained by [B01-B03-P1](tasks/b01-b03-authenticated-preflight.md#source-correspondence-and-current-status); it is not new runtime proof.

E3-E stays closed; enclosing E3 remains incomplete. No source resumption, source-candidate integration, cleanup, successor dispatch or E3-F closure is authorized. Earlier admission/clarification and E3-E closure wording below remains its as-of chronology, including the historical unadmitted/undispatched status; it is superseded for current status only by this correction. Existing contract/Track E/slice-index headers and other inherited projections retain that older wording and route here; they cannot erase the later dispatch or authorize continuation. The dated design binding qualifies those exact authority/custody fences; independent documentation
acceptance and separate source continuation/proof authorization remain required. The independent no-send B01-B03-P1 packet does not reopen E3.

## I1/I2 design binding and runtime return sequence — 2026-10-21

The existing [projection owner contract](../contracts/agent-config-projection-v1.md#e3-f-i1i2-ownership-and-accounting-reconciliation)
and [gateway successor owner](../contracts/managed-gateway-adoption-v1.md#e3-f-retained-successor-and-cleanup-joins)
now bind the concrete I1/R26 and I2/R27 target. Required
`MemberRuntimeOwnershipV1::{NonE3,E3}` replaces the impossible mandatory common non-E3 lease plus
additive optional E3 state. NonE3 has the independent ordinary unprojected-agent/UAA purpose under
counted idle-only admission; the E3 arm owns the original transferred bundle and never falls back.
Gateway-owned sealed Codex accounting retains per-turn custody/history without publishing whole
terminal truth while gateway lives; amended private Live revoke joins the exact complete durable
process/cgroup sets before final cleanup. The linked original callable/source fences are qualified
in place. Service exclusion, E3-D security and E3-E closure remain intact; no new coexistence or
simultaneous-turn requirement is introduced. **Design bound; source implementation and proof remain
outstanding.** This documentation is not W8 acceptance, a runtime fix or E3 closure.

**Named scheduling point: `E3F-RETAINED-PROOF-RETURN`.** Current human priority is:

1. Complete and accept this bounded I1/I2 owner-contract reconciliation.
2. Seek **separate explicit authorization** for the exact E3-F continuation and proof from freshly
   rebound W8 under these amended fences, consuming the reviewed c381 six-operation custody bridge.
   Do not discard or silently adopt W8. Bind source/installed prerequisites and finite remaining
   F1–F14 obligations below. The reviewed bridge documentation is incorporated in this line;
   checkout publication/readback, source work and proof remain distinct explicitly selected
   actions. No continuation is dispatched by this sequence.
3. At the bounded E3-F proof return, either passed or honestly stopped with retained blockers,
   `E3F-RETAINED-PROOF-RETURN` schedules [B01-B03-P1](tasks/b01-b03-authenticated-preflight.md) as the
   next separately authorized consumer implementation/proof admission before selecting broader
   D1/D2/D3/E4 successors. A stopped E3-F does not become success or permit dependent retained work.
   P1 can be selected only for its independent open/init/no-send scope and actual prerequisites.

This is scheduling priority, not a new hard dependency: P1 is not prerequisite to I1/I2 and E3-F
completion is not universally required for read-only Workspace opening. Earlier consumer-first
[reentry §5–6](../../../docs/guidance/2026-10-21-substrate-reentry-assessment.md#6-follow-ons-and-safe-parallel-work)
and SCA handoff recommendations retain their bounded planning chronology; this current instruction
returns to interrupted runtime work. No dossier/receipt is rewritten. P1 remains **ADMISSION
CONTRACT BOUND**, proposed implementation only, not dispatched or runtime-proven; its packet stays
SHA-256 `1d54906d3d0aabb62d66548e45ce44e55fb59d7646564ca80e4cf3fc8cbef23e`.
Configured same-host opening goes through Substrate without Connect/enrollment/pairing/issuer
ceremony; absent-only initialization gets settings approval once; invalid/incomplete state diagnoses
without hidden repair/regrant. Exact internal nonreconciling root/HSA/custody/policy reads remain as
specified. No `.substrate` discovery permission expansion or later-send authority follows.

**Preserved continuation subject and custody.** Prior read-only correspondence binds Linux D and W
at `088f62d81c182b92cac404983b8bf512becc829c`, tree
`b40da914c1e5d73fc79f13c0946f6af9c97455d1`; W8 fingerprint
`cd89226b984def497b8a67f92a329e430f9d2899f16cfd743d4f7db07c55f427`, diff SHA-256
`efcd97c433e33bc8a5182d7fc4a8f7db4a1946625dfeed3ab252291e6785c8c5`.
This is reused evidence, not a new host/runtime run. Fresh source admission must rebind the actual
subject. Reviewed c381 documentation is incorporated in this line; the prior D/W checkout
observations above do not establish later fast-forward publication or source/runtime proof. Consume
prepare/validate/cancel/transport/enter/observe without reopening its bounded review. Observed transfer requires exact Registered plus
Active readback; actual service transfer places cleanup with the provisional/retained service owner
even if the shell misses that reply. Original expiry applies only before transfer. After-entry
ambiguity retains original identity/custody and never redelivers execute or reconstructs authority.
E3-E remains closed; E3-F remains paused, W8 unaccepted/unclosed, enclosing E3 incomplete.

| Remaining E3-F obligation | Exact later source/proof boundary; no present completion claim |
|---|---|
| F1–F4 | Frozen classification/config and direct Spawn/Fork/continue producers; REPL/toolbox custody and production carrier/execute joins, within existing shell/transport catalog and reviewed bridge. |
| F5–F7 | V2 service admission/take transfer; required tagged retained/resume/cleanup ownership; local event/run/cancel semantics and original E2/B0 truth. |
| F8–F10 | Pinned adapter/descriptor execution, service/native cleanup and registry exact lineage/realization/original Held lease guards, under amended callable fence. |
| F11–F12 | Sealed gateway accounting, namespace/security/revocation and wrapper/loader/final gate; all historical process/group membership and exclusion-last. |
| F13–F14 | Registry/native positive/negative/retry/crash/ACK proof and real pinned Codex initial plus at least two resumed integrated turns through actual production joins, with installed artifact provenance and selected namespace/TLS prerequisites. |

Existing launchers and proposed absent test selectors are named in the
[I1/I2 proof contract](../contracts/agent-config-projection-v1.md#e3-f-i1i2-ownership-and-accounting-reconciliation);
the existing deterministic real-Codex proof route remains normative. No build/test/runtime check
ran in this documentation reconciliation. A later packet must bind actual new selectors/commands,
required Linux privileges/artifacts and exact candidate before execution. Reuse unchanged E3-A–E
proof without relabeling synthetic E3-E success as Codex/Active/resume proof. H1–H3/conditional H4,
S1/B02/B05 and unrelated B4/C2/E2-RM closure gaps are not invented E3-F prerequisites. D1/V3/envelope,
D2 side-effect mediation, D3 joined integration and E4 write/sync remain separately owned and require
applicable predecessor/authorization/proof; this sequence grants no blanket successor admission.

## Greenfield handoff and service-first sequence correction — 2026-10-21

Apply the [projection owner's per-mechanism retention/replacement rule](../contracts/agent-config-projection-v1.md#e3-f-greenfield-retention-and-replacement--2026-10-21)
and matching [gateway containment rule](../contracts/managed-gateway-adoption-v1.md#compatibility-and-failure-behavior)
to the next selected packet. These qualify the generic V1/UAA/ordinary preservation wording below
and in the future fence; required non-E3 capability and counted security admission remain, not a
blanket freeze on old execution mechanisms. Each retained mechanism needs its capability, existing
owner and independent architectural/security purpose; otherwise record replacement/removal and
proof under that owner before dependent source work. I1's required NonE3/E3 ownership tag and I2's
original accounting/custody, early denial, historical sets, namespace-before-group and exclusion-last
remain binding. Agent-neutral authority/UAA common semantics and the bounded pinned-Codex security
lane remain distinct. No new coexistence architecture or final permanent serialization is selected.

The [corrected Linux handoff](../../../docs/guidance/2026-10-21-e3f-linux-service-first-handoff.md)
is derived guidance, not a new canonical owner or present implementation dispatch. The preserved
source checkpoint is `eeb17d952edba00a00c336220ccfac7147ce06ae`, tree
`8b9ecfbac594d403e7c8eb38cb9357e4006ac8ce`, parent
`c7e08c3a39e69a6b6ba05853a37378a77a11afa6`; its original eight-file source delta retains
SHA-256 `efcd97c433e33bc8a5182d7fc4a8f7db4a1946625dfeed3ab252291e6785c8c5`.
This commits preserved work, not its acceptance. Old dirty-candidate/pending-c381 observations are
historical; reviewed c381 is integrated, not an unresolved design blocker.

Current source still rejects V2 in `WorldService::execute_stream`; service `launch_v2` and the local
retained Codex adapter are absent. On separate implementation selection, inspect actual native,
adapter, ownership and accounting dependencies, then select **one** bounded service-owned packet
with exact prerequisites/proof. No assumed three-file limit or automatic whole-E3-F scope follows.
Keep V2 unavailable until its real admission/launch/cleanup gates are ready. Removing rejection
alone proves no completion. Positive production bridge proof is later and requires the actual
`take_for_v2 -> retained owner -> Active -> Registered` path. Component tests, production wiring,
installed proof, review, integration, acceptance and closure remain separate claims. All F1–F14
obligations in the dated table above remain visible until their exact proof is supplied.

A3 legacy reads, C2 compatibility ingress/migration and D1 envelope compatibility-posture/V3
reconciliation remain with their [existing owners](../contracts/agent-config-projection-v1.md#e3-f-greenfield-retention-and-replacement--2026-10-21),
not complete and not unrelated E3-F prerequisites. E3-E remains closed; E3-F remains paused,
unaccepted and unclosed; E3 remains incomplete. P1 stays separately sequenced at
`E3F-RETAINED-PROOF-RETURN`, with its bytes unchanged. No runtime implementation, installed proof,
deployment, service change or successor session is performed by this documentation correction.

## Controlling authority correction

**Bounded native prerequisite candidate (2026-10-22):** the separately invoked service-first
continuation selects only projection-service native input preparation, exact live-owner
realization/recovery and terminal native cleanup. Its [task evidence](tasks/e3f-native-runtime-inputs.md)
binds source/component proof, the material review record and limitations. This adds no service V2
admission, retained adapter, I1/I2 runtime/accounting integration, Active/Registered or installed
proof. The source still rejects V2; remaining F1–F14 obligations and E3-E closure are unchanged.
Local review/commit, integration, acceptance and enclosing E3 closure remain separate axes.

**Bounded namespace prerequisite candidate (2026-10-22):** the separately selected
[E3F-CODEX-NAMESPACE-JOINS component](tasks/e3f-codex-namespace-joins.md) adds only original-gateway-
lease Codex namespace setup/release and exact binding validation, with bounded real namespace/cgroup
component proof. Material review and owner acceptance remain pending. It adds no adapter caller,
I1/I2 accounting or early-denial integration, V2 admission, Active/Registered or installed claim.
Native custody and existing gateway/probe/revoke behavior remain unchanged; V2 is still rejected.
All remaining F1–F14 obligations, E3-E closure and incomplete enclosing E3 status are preserved.

E3 owns one accepted-home config-projection registry, deterministic non-secret Codex 0.125
rendering, adoption of the already-landed gateway secret-FD carrier, and the strict additive V2
member-dispatch carrier. Because baseline inventory V2 has no model/MCP/feature source, E3 adds
strict inventory V3 with explicit `model: codex` and explicit MCP/feature lists; V1/V2 remain
compatibility-only for E3. The controlling V1 effective capabilities/model are exact logical values,
MCP/features are exact empty lists, and the eight-key landed config/explain input includes
`llm.enabled`. Its canonical contracts are:

- [`AgentConfigProjectionRecordV1`](../contracts/agent-config-projection-v1.md), including
  `ConfigProjectionIdentityV1`, `ConfigProjectionRefV1`, canonical hashes, exact reference/equality
  rules, trusted persistence, typed failures, Codex ambient-config closure, and the product fence; and
- [`Managed gateway adoption V1`](../contracts/managed-gateway-adoption-v1.md), including preallocated
  gateway identity, dormant access, one-time handoff join, non-secret ACK/ref, kernel access boundary,
  activation, child barrier, and revocation.

The immutable series subject is permanently bound to accepted store/root, workspace, session,
retained participant, bootstrap run, backend/runtime family, exact world generation, descriptor-
pinned Codex/wrapper/gateway artifacts, and the immutable E2 launch/fork cap. Only projection-owned
config, rendering, gateway-session/handoff identity, and adoption evidence may advance monotonically.
Every series begins with a launch-inhibiting zero-live closed fence. The active record is resolved
from the root-installed bootstrap record's accepted-home authority, never a carrier-selected path,
and is revalidated with the
E2 link, intent, fence, ACK, access boundary, gateway, and artifacts immediately before activation
and two-stage wrapper final-exec release.
Immutable accepted-home native source bytes and the separate rebuildable per-fence `/run`
realization have exact copy/ownership/fsync/readback/recovery rules; mutable Codex state never flows
back into authority. Each gateway or Codex child derives one Landlock layer containing the exact
authenticated E2 plan plus only descriptor-bound E3 support roots and then stacks a role-narrowing
layer, drops to the bootstrap-authenticated UID/GID with no
supplementary groups or capabilities, and proves Landlock/no-new-privileges/seccomp posture. The
wrapper and probe must prove `dumpable=0`; world-service is non-dumpable with zero core limits before
accepting E3 secret bytes, and the credential-bearing gateway reasserts and attests that same posture
after exec and before delivery. The primary service remains in its host user namespace while every
gateway, readiness probe, and authorized Codex wrapper creates a fresh trusted-service-owned user
namespace with exact one-identity UID/GID maps; the parent retains and validates its descriptor,
owner, parent, maps, membership, and role isolation before exposure. Only non-secret Codex may remain
`Dumpable=1`, gated by that held boundary, a positive-controlled same-UID memory/FD denial, and
role-appropriate trusted-tracing validation before prompt release. Substrate leaves host-wide Yama
policy unchanged and requires no particular value.

`MemberDispatchRequestV1` strictness and the original E3-A wire proof remain intact; future E3-F
retention/replacement of its codec/construction paths follows the
[greenfield correction](#greenfield-handoff-and-service-first-sequence-correction--2026-10-21). E3 adds strict
`MemberDispatchRequestV2` with the non-optional projection activation carrier under an untagged
version wrapper. Because the baseline execute request has no integrated-auth field, the shell first
publishes only immutable nonsecret authoring inputs and sends the existing transient
`GatewayIntegratedAuthPayloadV1` through the strict E3 preparation route. World-service reserves the
listener and deny-all boundary, publishes the independently valid Dormant/no-ACK predecessor, and
returns its carrier without spawning a child. V2 carries no secret; world-service alone joins the
still-live sealed preparation and advances the predecessor through gateway ACK, ReadyClosed, and
Active in the launch request.
D1 later adds strict V3 with its owned `WorldRuntimeAdapterExecutionEnvelopeV1`.
E3 publishes a valid projection before D1 and neither constructs nor partially owns that envelope.
World-service retains the non-cloneable projection capability, active ref, lease, native descriptors,
gateway handle, and descriptor-pinned adapter in `ActiveMemberRuntime` across sequential resumed
turns. The unchanged retained-turn request relies on that state and the exact current E2 turn carrier;
it cannot reconstruct E3 from `binary_path` or fall back to UAA. One combined lifecycle/turn mutex
linearizes resumed-turn reservation and final release against terminal revocation.

Because baseline non-E3 children can inherit powerful ambient capabilities, a process-wide child-
exclusion lease is mandatory during every credential-bearing E3 epoch. Entry requires zero live
non-E3 or unclassified descendants; all ordinary execute/PTY, V1/UAA, and compatibility-gateway
or GC-helper spawns fail before child side effects until every E3 sibling in the exact world generation is revoked
and reaped. Required ordinary capability and counted admission remain while exclusion is idle; specific V1
mechanism retention follows the greenfield correction. No implicit upgrade or coexistence with E3
secrets is permitted.

The gateway's `X-Substrate-*` request headers are identity/audit metadata, not authorization.
Credential-requiring Linux E3 uses an exact participant-process cgroup plus nftables rule to keep the
loopback listener deny-all while dormant, allow only the bound member tree after final validation,
and revoke before teardown. E3 adopts exactly one inherited listener, disables the auxiliary OAuth
bind, and exposes only nonce-gated `GET /health` plus identity-gated `POST /v1/responses`. Readiness
is probed by the descriptor-pinned, zero-capability wrapper child inside the exact probe cgroup, never
by a world-service thread. The existing
gateway alone receives and consumes the fresh one-time FD after the pinned wrapper proves privilege
descent and that same unprivileged PID descriptor-execs the gateway;
no secret is persisted, inherited through the member environment, placed in argv, or leaked to
Codex/UAA descendants. Copied host auth/config is separately policy-granted, named/logged,
non-promotable compatibility only.

## Projection namespace and HSA serialization

The E3 registry remains exactly
`<accepted-home>/authority-v1/agent-config-projection-v1/`. It is an intentional new member of the
existing closed `authority-v1` namespace, not a new authority hierarchy. The later E3-B storage
owner is `crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/layout.rs`,
specifically `StoreLayout::validate_closed_layout`: it may add only the literal top-level directory
`agent-config-projection-v1`. It must not weaken the closed-layout check, accept arbitrary unknown
entries, or introduce a wildcard. Landed E2-RM commit
`2012bb8b5562a73ed0ee45238c19252c16b25065` repeats the same closed manifest in
`crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs`,
specifically `validate_e2_rm_authority_manifest`, and otherwise returns `UnsafeNamespaceEntry`. A
fresh E3-B admission must bind that second validator for the identical sole literal recognition, as
well as the primary layout owner and every other required product path. Neither product path is
changed or admitted here. The second literal is HSA layout compatibility only; it grants no ownership
of E2-RM authority data, read semantics, history, reconciliation, schema, or namespace.

Every E3 read, publication, CAS, recovery, retirement, and GC transaction must use one
cross-process order:

1. Open and validate the accepted HSA authority root through the existing trusted-root capability.
2. Acquire the existing exclusive `authority-v1/lock/root.lock`.
3. Revalidate the HSA root identity and exact closed layout while holding the parent lock.
4. Only then open and exclusively acquire
   `authority-v1/agent-config-projection-v1/lock`.
5. Perform the complete E3 transaction while retaining both locks and the trusted-root capability.
6. Revalidate the HSA root, closed layout, namespace manifests, and affected E3 objects; release the
   child lock and then the parent lock.

Parent root lock before E3 child lock is mandatory. Reverse acquisition, child-only mutation, lock
upgrading, or releasing the parent during the transaction is forbidden. E2-RM reads and ordinary HSA
operations that acquire the existing parent root lock are thereby serialized against E3 publication
and recovery. E3 does not modify E2, E2-RM, B1, B2.1, retained-worker, or any other namespace
authority, and no reconciliation may mutate another owner's namespace. Process death releases
kernel locks without making incomplete E3 state authoritative; the next E3 transaction must recover
its own namespace or fail closed while holding both locks. Crash-boundary tests and concurrent
HSA/E2-RM/E3 tests, including a successful landed E2-RM read after E3 namespace creation plus
deadlock, unknown-entry, and cross-owner-mutation negatives, are mandatory.

E3-B resolves the cross-crate ownership boundary once on `#[cfg(target_os = "linux")]`. Public,
object-safe `ConfigProjectionHsaAuthorityV1::with_locked_parent` lives in
`crates/config-projection/src/registry.rs`; `ConfigProjectionRegistryV1::open` retains an
`Arc<dyn ConfigProjectionHsaAuthorityV1>`. The only production implementation is the public but
sealed-field `OpenedConfigProjectionHsaAuthorityV1` in
`crates/shell/src/execution/agent_runtime/host_session_authority/facade.rs`, constructed only by
`from_configured_accepted_home(&ConfiguredAcceptedHomeAuthorityV1)`. That constructor takes no
caller path or raw descriptor: it revalidates the sealed installed authority, uses only its exact
`accepted_home` and `intended_uid`, opens through `TrustedAuthorityRoot::open_for_owner`, exact-
matches path/device/inode after checked conversion of the UID, revalidates the configured descriptor,
and retains the trusted root. Other platforms retain their existing unsupported E3 posture.

The shell implementation enters private
`ConfigProjectionHsaParentTransactionV1::{begin,authority_fd,finish}` in
`crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs`
through `store.rs::with_config_projection_hsa_parent`, the sole `pub(super)` forwarder. It acquires
the existing parent `root.lock`, then
revalidates the named root/lock objects, strict versioned root and marker, both literal-only layout
validators, HSA temp absence, legacy absence, and the exact non-E3 child set. It deliberately does
not call the landed E2-RM read-only snapshot wrapper, whose final all-child metadata equality cannot
admit a legitimate E3 mutation, and it performs no HSA or E2-RM recovery. Its callback lends only a
lifetime-bounded `BorrowedFd<'_>` for the already-open `authority-v1` directory, supplied by the sole
new `pub(crate)` `TrustedDirectory::borrow_fd`; it exposes no shell authority type, owned descriptor,
parent lock, or path.

Within that callback, `config-projection/src/registry.rs` opens or creates only the literal E3 child,
opens/validates and locks its child `lock`, and runs the operation through private
`ConfigProjectionChildTransactionV1::{begin,finish}`. On both ordinary success and error, child
validation/readback finishes and the child guard drops before callback return; shell then verifies
that the root and every non-E3 entry are unchanged, that the E3 entry is the same directory or the
sole absent-to-directory addition, and that both closed manifests remain exact before its parent
guard drops. On unwinding, RAII drops the inner child guard before the outer parent guard; destructors
perform no publication or recovery. Recovery after either error form is confined to recognized E3
state in the next dual-locked transaction. The bridge is re-exported directly from
`crates/shell/src/lib.rs` without making HSA modules public. Dependency direction is exactly
`config-projection -> transport-api-types`, `shell -> config-projection`, and, when the later
world-service consumer constructs the bridge, `world-service -> {shell, config-projection}`; no edge
from `config-projection` to shell is permitted.

The later `WorldService::new_linux` consumer must retain the sealed configured authority, construct
the shell bridge from that exact value, and pass both it and the resulting
`Arc<dyn ConfigProjectionHsaAuthorityV1>` to `AgentConfigProjectionServiceV1::new`; request handlers,
registries, gateways, and members receive no construction authority.

## Selected-only inventory provenance

E3 V1 authenticates and persists provenance only for the selected contributing inventory source. A
valid workspace descriptor shadows and replaces the same-ID global descriptor before projection
construction; the global descriptor is then not a contributor. Shadowed bytes enter no projection
record, hash preimage, revision, source identity, or retention set, and E3 V1 promises no durable
shadow-history reconstruction. Discovery must still fail closed on malformed or ambiguous global or
workspace material before selection; nonretention after a valid shadow selection is not permission
to ignore invalid source input. Any future durable shadow-history feature requires separate
versioned authority and cannot be inferred into V1. No shadow-provenance schema or new hash field is
owned here.

## UAA and the local V2 adapter

External `unified-agent-api-codex` 0.3.7 remains unchanged. It is not claimed to provide
descriptor-pinned execution or confined output-path construction. Strict E3 V2 uses the already
specified local `E3Codex0125LaunchAdapterV1`; V1 compatibility continues through its existing UAA
path unchanged. E3 must not create or patch a local `crates/codex` replacement. This is a
source-grounded clarification of existing ownership, not a new product primitive.

## Serial bounded E3 work packets

The following labels decompose E3 internally; they are headings, not new stable IDs, separate slice
documents, implementation admissions, or automatic dispatches. Every packet requires its own later
fresh admission and explicit dispatch. A packet's success makes only its direct successor eligible
to seek admission and does not dispatch that successor. One combined E3-A-through-E3-F candidate is
forbidden.

### E3-A — strict V2 wire carrier and V1 compatibility

- **Bounded behavior:** add the strict additive V2 member-dispatch carrier and version wrapper, thread
  it through the exact shell/client/world-service transport reachability path, and preserve strict,
  byte-identical V1 behavior.
- **Platform and landing scope:** Linux implementation and landing only. Native macOS proof and work
  are deferred until the Linux runtime-refactor program is complete and do not block this packet.
- **Source owner:** `crates/transport-api-types/src/lib.rs` plus only the exact client, shell routing,
  orchestration, Lima V1-wrapper, and world-service decode/validation call sites cataloged by the
  projection contract.
- **Direct predecessor:** pushed and live-verified E3-AC1 authority correction.
- **Consumes:** the existing E2 launch/fork carrier and the corrected E3 ownership/compatibility
  boundary; it consumes no projection implementation.
- **Explicit nonownership:** projection persistence or authoring, inventory V3, local Codex process
  launch, Linux child security, managed-gateway lifecycle, retained-runtime adoption, D1, and E4.
- **Successor eligibility proof:** strict V2 canonical/unknown/newer/malformed negatives, complete
  Spawn/Fork/toolbox/continue-fork reachability, old/new mixed-version behavior, and a byte-identical
  V1 differential with no V2 construction on compatibility paths, all exercised by applicable
  nonzero Linux checks. Only then may E3-B seek admission; deferred macOS coverage grants no macOS
  compatibility or completion claim.

### E3-B — projection codec, registry, CAS, recovery, and retirement

- **Bounded behavior:** implement canonical projection codec/reference validation and the accepted-
  home registry's first-writer publication, CAS, recovery, leases, retirement, and GC under the exact
  parent-before-child lock protocol.
- **Source owner:** the packet-admitted codec/registry surfaces and
  `ConfigProjectionHsaAuthorityV1::with_locked_parent` in `crates/config-projection`, the exact
  `OpenedConfigProjectionHsaAuthorityV1` facade/constructor/trait implementation, its direct
  `crates/shell/src/lib.rs` re-export, the `store.rs` forwarder, the private parent transaction in
  `store/platform/transaction.rs`, and only `TrustedDirectory::borrow_fd` in `trusted_fs.rs`; plus
  only
  `crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/layout.rs`,
  specifically `StoreLayout::validate_closed_layout`, plus only
  `crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs`,
  specifically `validate_e2_rm_authority_manifest`, for the same single literal directory
  recognition.
- **Direct predecessor:** independently landed and proof-clean E3-A.
- **Consumes:** E3-A wire reference types and the existing HSA trusted-root/root-lock capability.
- **Explicit nonownership:** inventory selection, source/artifact authoring, Codex rendering or
  launching, Linux child security, gateway preparation/adoption, retained-runtime launch/resume,
  and every non-E3 namespace's reconciliation.
- **Successor eligibility proof:** canonical codec/hash negatives; two-process first-writer/CAS;
  every fsync/rename/readback/recovery/retirement crash boundary; exact parent/child release order;
  concurrent ordinary HSA/E2-RM/E3 access without deadlock; successful landed E2-RM reads after E3
  namespace creation; closed-layout rejection of every other unknown entry; and proof that recovery
  mutates only the E3 namespace. Only then may E3-C seek admission.

### E3-C — authenticated authoring, V3 inventory, artifacts, and Codex rendering

- **Bounded behavior:** construct descriptor-pinned effective-config and selected-only inventory
  sources, strict inventory V3, the admitted source-store schemas and strict validation/import plus
  publication/recovery helpers, authenticated artifact manifests/native sources, and deterministic
  non-secret Codex 0.125 rendering.
- **Source owner:** the packet-admitted `crates/config-projection` service/Codex/artifact surfaces;
  shell `config_model`, `agent_inventory`, and world-dependency installer surfaces; the one Codex
  placement descriptor; and the exact Linux installer publication helpers cataloged by the contract,
  without their E3-D production call-site wiring.
- **Direct predecessor:** independently landed and proof-clean E3-B.
- **Consumes:** E3-B registry/codec capability and the pre-existing E2 immutable launch/fork link.
- **Explicit nonownership:** implementation or installation of `substrate-world-entry`, static
  Substrate artifact build/install and production publication integration, shadow-history authority,
  policy recomposition, child privilege descent, process-wide exclusion, gateway activation or
  secrets, retained launch/resume, D1, and E4.
- **Successor eligibility proof:** strict V3 parse/discovery negatives before selection; deterministic
  selected-only provenance with no shadowed bytes retained or hashed; descriptor/source substitution
  negatives; artifact/source-manifest and native-source crash proof using valid bounded test inputs;
  and byte-identical Codex 0.125 reconstruction with ambient-layer closure. Those inputs are never
  production artifact authority or installed-runtime readiness evidence, and this proof neither
  executes nor installs the E3-D-owned wrapper. Only then may E3-D seek admission.

### E3-D — Linux child security, capability parking, and process-wide exclusion

- **Bounded behavior:** implement `substrate-world-entry`; add its corresponding static build/install
  wiring; consume E3-C's landed artifact machinery to build, install, descriptor-readback-validate,
  and publish the actual Substrate artifacts with exact provenance; install the synchronous internal-
  exec-first capability parking sequence, descriptor-pinned wrapper security, direct per-child user-
  namespace creation and parent-owned identity-map validation,
  cgroup/nftables/Landlock/seccomp/credential descent, and one process-wide exclusion shared by every
  child/helper path. The bounded installed-CA corrective delta additionally permits only the exact
  logical `/etc/ssl/certs/ca-certificates.crt` path to resolve through the trusted relative symlink
  form specified by the projection contract and to be realized from its validated final descriptor
  at that same logical path inside the existing private mount namespace before Landlock.
- **Source owner:** the packet-admitted world-service `main`, child-security, internal-exec, wrapper,
  service, PTY, observation-handler, GC, and exclusion surfaces plus the exact Linux lifecycle and
  provisioning production-integration surfaces cataloged by the contract. For this correction,
  `crates/config-projection/src/lib.rs` owns only the embedded `E3LinuxIdMapExtentV1`,
  `E3UserNamespaceRequirementV1`, and `E3UserNamespaceAttestationV1` types, the Yama-field
  replacements in `E3WorldFsEnforcementInputV1` and `E3ChildSecurityAttestationV1`, and the child
  user-namespace device/inode fields in `E3GatewaySecretReadyAttestationV1`;
  `crates/world-service/src/e3_child_security.rs` owns only
  `bind_e3_service_user_namespace_v1` and private `HeldE3ServiceUserNamespaceV1`,
  `create_e3_child_user_namespace_channel_v1`,
  `install_and_validate_e3_child_user_namespace_v1`,
  `validate_child_security_attestation_v1`, and private `HeldE3ChildUserNamespaceV1`;
  `crates/world-service/src/bin/substrate-world-entry.rs::parse_launch_descriptors` owns the exact
  `SUBSTRATE_WORLD_ENTRY_USERNS_FD` parameter and `prepare_private_child_namespace` owns direct child
  creation/handshake plus private mount setup. The service daemon may not unshare or enter that user
  namespace, and no generic namespace manager or caller-selected namespace is admitted. For this CA
  delta, the exact later product-change fence additionally contains only:
  `scripts/linux/world-lifecycle.sh::publish_substrate_artifact_source_v1`'s private `file_support`;
  `crates/shell/src/builtins/world_deps/inventory.rs::e3c_tests` for focused publisher cases;
  `crates/config-projection/src/linux_artifacts.rs::LinuxArtifactSourceV1::import_manifest`, private
  `resolve_exact_installed_ca_bundle_v1`, and its colocated tests for the otherwise-frozen E3-C
  support-validation exception; and
  `crates/world-service/src/bin/substrate-world-entry.rs::{validate_runtime_support_manifest,
  prepare_private_child_namespace}` plus private `resolve_exact_e3_ca_bundle_v1` and
  `install_exact_e3_ca_bundle_mount_v1`. That CA delta owns no `crates/world/src/landlock.rs`, schema,
  registry, lifecycle-order, alternate trust-store, or other product surface. The separately
  authorized [fixed-device consumer correction](../contracts/agent-config-projection-v1.md#e3-d-shared-landlock-fixed-device-correction)
  has its complete normative allowance, exact source/test fence and later proof at that single owner.
  Existing E3-D helpers consume the corrected shared implementation within that fence; it grants
  no Codex execution or E3-F ownership. The separately authorized
  [cgroup denial-target identity correction](../contracts/agent-config-projection-v1.md#e3-d-cgroup-denial-target-identity-correction)
  alone adds its exact parent-validator/private-helper/colocated-test allowance to this E3-D source
  boundary for the later E3-E continuation; it grants no broader child-security ownership.
- **Direct predecessor:** independently landed and proof-clean E3-C.
- **Consumes:** E3-C source-store schemas, validators, import and publication/recovery helpers, pinned
  artifact/native-root behavior, and enforcement inputs, plus the landed E2 filesystem plan without
  changing E2.
- **Explicit nonownership:** inventory or any projection schema change other than the exact
  `config-projection/src/lib.rs` security-field exception above, and any E3-C implementation change
  other than the exact `LinuxArtifactSourceV1::import_manifest` CA support-validation exception and
  publisher-test fence above; gateway secret preparation or
  adoption, retained V2 Codex lifecycle, provider policy, V1/UAA semantics while exclusion is idle,
  D1, and E4.
- **Successor eligibility proof:** actual static wrapper and gateway build/install, descriptor
  readback, exact build-provenance validation, and complete valid Substrate source publication before
  dependent E3 runtime operations; sole-thread transition-capability parking/readback; exact child
  user-namespace owner/parent/map/membership, UID/GID/zero-capability, Landlock, seccomp,
  role-appropriate dumpability/tracing, positive-controlled same-UID memory/FD denial, unchanged host
  debugging/Yama policy, expected file access, and control-path denial evidence;
  cgroup/nftables crash recovery; and races proving no ordinary/PTY/UAA/compatibility-gateway/GC
  helper can spawn during E3 exclusivity while idle compatibility behavior is unchanged. Only then
  may E3-E seek admission.

  The corrective implementation's focused acceptance is limited to: direct regular-file CA success;
  success for the observed root-owned relative symlink to
  `../../ca-certificates/extracted/tls-ca-bundle.pem`; fail-closed boundary-escape, magic-link,
  second-link/cycle, different otherwise-safe relative target, ownership/writeability,
  nonregular-endpoint, and substitution cases;
  publisher/importer/wrapper agreement on the final object consumed through the unchanged logical
  path under the existing Landlock boundary; and compatibility of the existing relevant support-
  manifest tests. These are later implementation requirements, not evidence produced by this
  documentation correction.

### E3-E — dormant managed-gateway preparation and adoption

**Current status:** terminally complete; product landed on 2026-09-17. The correction bullets
below preserve their original documentation-only scope and historical noncompletion statements;
current completion is recorded in [E3-E terminal closure](#e3-e-terminal-closure-2026-09-17).

- **Bounded behavior:** accept authenticated local preparation, reserve one listener and deny-all
  boundary, publish independently valid Dormant/no-ACK authority without spawning a child, then
  descriptor-start, attest, deliver the one-time secret, probe readiness, adopt, allow, and revoke
  the exact managed gateway.
- **Gateway activation seam:** the [complete callable/ownership plan](../contracts/managed-gateway-adoption-v1.md#e3-e-activation-publication-and-ownership-seam)
  and [exact interface exceptions](../contracts/agent-config-projection-v1.md#e3-e-activation-callable-boundaries)
  assign Prepared/Held -> parent startup/security/one-time delivery -> Consumed -> immutable ACK ->
  ReadyClosed and retained ownership or cleanup as one E3-E path. ReadyClosed publication accepts
  ACK evidence and the original Held lease; persistence/readback stays registry-private. Same-live-
  attempt publication retry never becomes restart adoption. E3-E may implement/test `take_for_v2`
  as the bounded ownership boundary; E3-F owns wiring its production member-dispatch caller and
  all subsequent Codex execution/Active release. This documentation correction completes neither
  product packet and does not reopen connected-recovery review or predecessor admission.
- **Terminal namespace ownership exception:** E3-E additionally owns only the
  [exact E3-D lease/helper/private-state and caller/test adaptations](../contracts/agent-config-projection-v1.md#e3-e-terminal-child-namespace-owner-boundary)
  needed for [release-before-cgroup-removal and exclusion-last](../contracts/managed-gateway-adoption-v1.md#terminal-namespace-release-and-exclusion-last).
  The existing held exclusion lease releases each exact terminal gateway/probe namespace without
  decrementing the epoch lease; final counted release is explicit and failure-safe. This is the
  sole lifecycle exception to the E3-D helper freeze, including typed setup binding and partial-progress
  retention. The separate [fixed-device consumer correction](../contracts/agent-config-projection-v1.md#e3-d-shared-landlock-fixed-device-correction)
  qualifies only the shared-Landlock freeze within its own fence and leaves this lifecycle unchanged.
  The separate [cgroup denial-target identity correction](../contracts/agent-config-projection-v1.md#e3-d-cgroup-denial-target-identity-correction)
  qualifies only its named validator/private-helper/test freeze and also leaves this lifecycle
  unchanged. All unrelated E3-D security, mappings, privilege descent, Landlock/seccomp, tracing,
  schemas and V1 compatibility remain frozen. E3-F production caller wiring and retained Codex
  lifecycle remain excluded. This documentation correction neither completes E3-E nor reopens
  gateway publication, predecessor admission/proof or recovery discovery.
- **Linux private-home entropy portability exception:** the
  [canonical narrow allowance](../contracts/agent-config-projection-v1.md#e3-e-linux-private-home-entropy-portability)
  permits a later, separately authorized Linux repair of private `random_component` entropy
  acquisition in `trusted_fs.rs`, minimal file-private support/test seams, and focused colocated
  regressions for the observed musl compiler boundary. Its security/platform invariants, exclusions,
  focused later proof and historical evidence bindings govern; this correction establishes no
  product repair, build/runtime success, E3-E completion or E3-F admission and does not resume
  implementation.
- **Installer gateway-smoke deferral exception:** the
  [canonical narrow allowance](../contracts/agent-config-projection-v1.md#e3-e-installer-gateway-smoke-deferral-exception)
  permits only a later, separately authorized native-Linux maintainer `--skip-gateway-smoke` path
  through the exact dev-installer/provisioner/test fence. It defers the optional smoke before
  eligibility/auth/gateway activity while retaining mandatory installation checks and failure
  propagation; it rejects unsupported-host and `--no-world` combinations before side effects.
  Deferral does not mean `--no-world` or skipped gateway installation, creates no persistent or
  credential workaround, and never establishes runtime acceptance. This correction implements none
  of that path, leaves E3-E open, and does not admit E3-F.
- **Runtime-directory DAC correction:** the projection contract's
  [canonical native-Linux allowance](../contracts/agent-config-projection-v1.md#e3-e-native-linux-runtime-directory-dac-correction)
  alone owns the later mandatory runtime-directory ACL hooks in both existing unit generators,
  existing ACL snapshot/rollback handling, exact source/test fence, preserved security boundaries,
  and minimum verification. It narrowly qualifies the installer/lifecycle freezes without reopening
  E3. The retained revision-4 installation succeeded but activation failed before delivery/readiness;
  preserve the raw historical P1 review while treating the demonstrated fail-closed functional
  blockage as P2 for this correction absent additional severe security/authority evidence.
  This packet lands documentation authority only. Product implementation, installation, and
  connected acceptance require separate authorization; E3-E remains open and E3-F is not admitted.
- **Cgroup denial-target validator correction:** the projection contract's
  [single normative allowance](../contracts/agent-config-projection-v1.md#e3-d-cgroup-denial-target-identity-correction)
  owns the later separately authorized correction, exact source/test fence, preserved invariants
  and focused proof obligations. It preserves the full retained target set and actual child
  membership validation. Documentation landing implements no correction or installed activation;
  prior valid proof remains retained, E3-E remains open and E3-F is not admitted.
- **Source owner:** the packet-admitted shell integrated-auth extraction, world-service preparation,
  authenticated local transport and gateway-runtime surfaces, and existing gateway launch/server
  adoption points cataloged by the projection and managed-gateway contracts, plus only the linked
  cgroup denial-target validator exception for its separately authorized continuation.
- **Direct predecessor:** independently landed and proof-clean E3-D.
- **Consumes:** E3-B durable authority, E3-C artifact machinery/rendered inputs, E3-D's valid
  production-published pinned gateway artifact plus child security and exclusion, and the already-
  landed secure-FD consumer.
- **Explicit nonownership:** a new secret carrier, UAA changes, provider/upstream policy, retained V2
  Codex launch/resume, D1 envelopes, compatibility-gateway promotion, and E4.
- **Successor eligibility proof:** authenticated-UDS/peer negatives before body read; Dormant/no-ACK
  publication and retry/restart/crash proof; exact listener/boundary/readiness cgroup proof; secret
  canary absence; gateway privilege and zero-core attestation; one-time FD consumption; and complete
  revocation with V1 compatibility unchanged. Only then may E3-F seek admission.

#### E3-E terminal closure (2026-09-17)

E3-E is terminally complete after verified product landing. Controlling authority is baseline
`92e87a0092b091f2cef5cf8ccfdc1431e7895b8f`, tree
`45ed61535207d33c9b0f22df0eef03400d717f8e`; this record changes status, not its acceptance rules.

- **Product landing:** commit `15e94d53b20cefc24f05ea1548ea3aa8ddabcca9`, tree
  `c51934b58ae322cc514fe21a82bc3783cce10d52`, parent
  `caee81a1e9ec90c80cb373fa38c9ae553e08e8d8`, was pushed non-force to
  `origin refs/heads/feat/runtime-refactor-b2-2-foreground-receipt-return`
  (`git@github.com:atomize-hq/substrate.git`) and read back at that exact commit.
- **Review and required proof:** the [original whole-E3-E source review](</home/spenser/__Active_code/review-evidence/e3-e-standalone-4c5cac9e/namespace-final-receipt.json>)
  closed CLEAN at fingerprint `9489c6f46b673e283e110354e80241602b738cb359bbad0d90f937d86b6cb2f3`;
  its source-only scope is preserved. The [requirement reconciliation](</home/spenser/__Active_code/review-evidence/e3e-landing-reconciliation-20260917.md>)
  and linked bounded correction reviews cover the subsequent portability, Landlock/device, DAC,
  cgroup identity, descriptor/final-exec/proc, readiness deadline/base-path, and test-harness deltas.
  Existing authenticated preparation/peer/input negatives, Dormant/no-ACK and retry proof,
  cancellation/expiry/revocation, immutable publication and ownership, and compatibility evidence
  remain applicable. Ignored tests are not credited as executed proof. The reconciliation's sole
  remaining secret-canary gap is resolved by the final canary evidence below; no accepted blocking
  finding remains. Historical failed attempts and their original limitations remain retained.
- **Installed production and activation:** publication revision **12**, record
  `iar_01a0ad98-9c6f-7266-88c7-bd8cc6d953c0`, remains sourced from
  `755f15b8a579b370099630bb71072a3cae7fec69`, tree
  `b8e143e6324a456666ca90bba647c3db1902e4ff`, with protocol hash
  `8c08bff816a670ac59a9c6ddf4ea96fbbf426cea9ac35407a680b8a47ee9c2c4`.
  The [installation and activation receipt](</home/spenser/__Active_code/review-evidence/e3e-readiness-base-path-20260917/receipt.md>)
  records mandatory artifact/provenance, ELF/support, running-daemon, socket, ACL and unit-security
  readback, and one uninstrumented connected test: **1 passed, 0 failed, 0 ignored**. It reached
  real Consumed, immutable ACK, ReadyClosed, single ownership transfer and cleanup. Later product
  commits `caee81a1` and `15e94d53` are test-only, not a replacement installed provenance record.
  Optional gateway smoke remains DEFERRED; no real credential/provider request was used.
- **Recovery:** the [corrected recovery harness and CLEAN review](</home/spenser/__Active_code/review-evidence/e3e-recovery-harness-20260917/receipt.md>)
  preserve the earlier failed series. Fresh acceptance reached the intended writer crash point
  (expected exit **80**); recovered child and enclosing series each passed **1 test, 0 failed,
  0 ignored**. History recovery required fresh authorization; current and historical terminal/
  Revoked bytes stayed immutable across exact retries without extra publications. Exit 80 is
  recovery evidence, not a core-generating crash test.
- **Synthetic secret-canary acceptance:** the [final lifecycle receipt](</home/spenser/__Active_code/review-evidence/e3e-secret-canary-lifecycle-20260917/receipt.md>)
  and terminal CLEAN closure fingerprint
  `dfa8f770b8290f71f64cd4584c302999d9801b66f4568587e2dd96660f4477e2` resolve accepted
  P2-001 and the E3-E portion of P2-002. Fresh gateway acceptance passed **1 test, 0 failed,
  0 ignored**, including identity/direction-bound probe and secret-channel observations at the
  setup-ready barrier, real consumption/ACK/ReadyClosed, and identity-safe gateway SIGABRT
  (signal 6, CLD_KILLED, no core). Gateway secret-ready attestation bound zero dumpability and
  both core limits; live core-limit readbacks were zero. Attributable collector readback after
  synchronization found no gateway dump. Applicable live service/gateway/probe argv/environment and bounded retained-output
  scans found zero canary matches; intentional private synthetic input storage was excluded, not
  product outputs. Reused proof supplies an effective SIGABRT/readable-core collection control
  under unchanged relevant policy and real service hardening/authenticated acceptance with zero
  dumpability/core limits, SIGABRT/no core and recovery. The service crash exercised the production
  service component in an attempt-owned harness, **not the persistent systemd daemon**. These are
  bounded E3-E observations, not universal noninterference or Codex/UAA execution proof.
- **Cleanup and exclusions:** retained acceptance evidence confirms exact owned children, cgroups,
  nftables, sockets and runtime realizations absent/quiescent, durable effects
  `RevertedAndQuiescent`, leases `Released` and boundaries `Revoked`. Historical/synthetic
  authority and required series parents remain preserved. Frozen `AGENTS.md`/`CLAUDE.md` changes
  and the machine-local revision-12 manager test-record path remain unchanged, unstaged and
  excluded from landed product provenance. [Landing reconciliation and readback](</home/spenser/__Active_code/review-evidence/e3e-landing-closure-20260917/reconciliation.md>)
  bind this closure to the verified product history and preserved installation.

E3-F's independently landed, proof-clean E3-E prerequisite is satisfied. **E3-F remains not
admitted and not dispatched**; retained V2 Codex execution/Active release and integrated successor
proof still belong to E3-F. Enclosing E3 is not complete. This record grants no E3-F admission,
worker dispatch, D1/E4 work or successor planning.

### E3-F — retained V2 Codex launch/resume adoption and integrated proof

**Current producer-boundary status:** E3-F was already admitted and dispatched; it is paused,
unaccepted and unclosed. The [connected producer clarification](../contracts/agent-config-projection-v1.md#e3-f-connected-producer-selection-and-custody-clarification)
controls the source-selection, single-config/auth and preparation-custody boundary and its finite
future fence. This documentation does not repeat admission, resume implementation, provide installed
proof or integrate the preserved candidate. E3-E remains closed; enclosing E3 remains incomplete.
The admission statements in the following prior seam/proof checkpoint are historical.

**Current admission disposition:** dispatched then paused; W8 unaccepted/unclosed, no continuation authorized. The [dated correction](#current-e3-f-status-correction--2026-10-21) controls current status.

**Historical admission status:** unadmitted and undispatched. The documentation-only
[E3-F seam/proof clarification](../contracts/agent-config-projection-v1.md#e3-f-callable-ownership-and-deterministic-proof-clarification)
settles shell visibility/authoring, callable local control, retained-owner/lease/cleanup joins,
the narrow Codex loader/setup fence and one source-grounded deterministic proof route against
integrated baseline `f2cba8179af91df218158069cf1f47f144a8a43e`. Its
[future symbol/test fence](../contracts/agent-config-projection-v1.md#e3-f-future-symbol-fence-and-proof-accounting)
qualifies the catalog below; the
[gateway successor join](../contracts/managed-gateway-adoption-v1.md#e3-f-retained-successor-and-cleanup-joins)
consumes the closed E3-E transfer unchanged. Ordinary missing E3-F implementation is future work,
not a reopening of E3-E. The selected proof mechanism and its explicit acceptance-only support-file
exception are documented, not executed. Installed artifact/provenance prerequisites remain later
proof prerequisites. The [I1/I2 binding and return sequence](#i1i2-design-binding-and-runtime-return-sequence--2026-10-21)
qualifies the private ownership/accounting fences; continuation still requires explicit resumption
and fresh source/proof binding. Enclosing E3 remains incomplete.

- **Bounded behavior:** join the sealed preparation to the V2 carrier, advance the exact projection
  lineage from E3-E's ReadyClosed through Active, retain the non-cloneable local Codex adapter and gateway
  capability, and revalidate/release/revoke them across initial and resumed turns.
- **Source owner:** the packet-admitted world-service member-runtime and prompt-fulfillment surfaces,
  the exact shell retained-runtime startup call sites that consume E3-A's carrier and E3-C's
  authoring outputs without changing the carrier codec, and the two bounded E3 integration test
  surfaces cataloged by the contract.
- **Design/source-fence amendment:** required tagged member ownership and exact sealed adapter-to-gateway
  accounting, private Live revoke full-history join and narrow branch-local construction migration
  are named in the projection contract; all new callable names remain proposed/absent until source work.
- **Direct predecessor:** independently landed and proof-clean E3-E.
- **Consumes:** the complete proof-clean outputs of E3-A through E3-E and the current E2 turn carrier.
- **Explicit nonownership:** D1/D2/D3 envelopes or brokerage/integration ownership, E4 workspace
  synchronization, receipts, retained manifests, compatibility promotion, non-Linux E3, and any
  mutation of E2, E2-RM, B1, B2.1, or retained-worker authority.
- **Completion proof:** initial plus at least two sequential resumed turns; deterministic confined
  output paths and descriptor execution; lifecycle/turn linearization; crash/retry/revocation and
  sibling isolation; complete security/secret/inventory/registry/gateway integrated negatives; and an
  exact baseline differential. This completes only E3's bounded implementation proof and does not
  admit any successor.

## E2 and E2-RM linkage

E3 consumes the exact immutable E2 launch or fork cap ref, created/application revisions, and E1
snapshot identity already carried before member launch. It validates those values through E2's
existing authenticated capability and equality-joins every shared binding. E3 never reconstructs a
cap from current parent policy, changes an E2 record/index/hash, calls the historic receipt-material
projection to invent launch authority, or makes B2.2 receipt work part of E3.

`E2-RM` is already landed at `2012bb8b5562a73ed0ee45238c19252c16b25065`. That landing satisfies
the prerequisite for landing this E3-AC1 documentation correction because the corrected namespace
and parent-lock protocol must serialize with landed E2-RM reads; it does not make E2-RM an E3
runtime dependency. E3 owns no E2-RM write, history, reconciliation, schema, or behavior change.

## Corrected product/file/symbol fence

The extracted `crates/codex` path is absent at the exact baseline. `codex::CodexHomeLayout` resolves
to external package `unified-agent-api-codex = 0.3.7`; the executable is the separately provisioned,
SHA-256-pinned official OpenAI Codex `0.125.0` Linux archive. A later E3-B or E3-C packet-specific
admission may add its bounded portion of a new shared `crates/config-projection` rather than
fabricating `crates/codex`.

Only packet-applicable portions of the ownership catalog in
[`agent-config-projection-v1.md#admission-fence-and-required-proof`](../contracts/agent-config-projection-v1.md#admission-fence-and-required-proof)
may be eligible for a later packet-specific admission: the single literal E3-B closed-layout addition
in `crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/layout.rs`,
specifically `StoreLayout::validate_closed_layout`; the new shared crate; strict inventory V3
projection adapter; the identical single literal recognition in
`crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs`,
specifically `validate_e2_rm_authority_manifest`, without any E2-RM authority-data or semantic
ownership;
the exact E3-B cross-crate bridge, visibility, and acyclic dependency edges fixed in
[`agent-config-projection-v1.md#hsa-projection-namespace-and-cross-process-lock-protocol`](../contracts/agent-config-projection-v1.md#hsa-projection-namespace-and-cross-process-lock-protocol),
strict V2/version-wrapper transport plumbing through every currently V1-typed world-service helper;
exact Spawn/Fork/toolbox/continue-fork carrier paths; the V2-only local Codex adapter and E3-D-owned
installed `substrate-world-entry` two-stage descriptor helper, with any retained V1/UAA realization
subject to the greenfield correction; descriptor-pinned gateway
start/readiness/access-boundary/ACK symbols; the existing gateway one-time consumer/identity metadata
points; content-addressed root-owned bootstrap/artifact-source installer surfaces; and the exact Codex placement/version
assertion. File-wide changes, a new local Codex helper crate, D1 envelope code, receipts, retained
manifests, E2/E2-RM/B2.2, broker policy, D2, E4 sync, unrelated providers, and non-Linux product work
are outside E3. The catalog does not authorize one combined E3-A-through-E3-F implementation
candidate; every additional product path required by a packet must be bound by that packet's fresh
admission or the work stops.

## Required later acceptance wall

No current-host property is presumed to satisfy an E3 packet. Each packet's fresh admission must bind
its exact outcome and nonownership, source and toolchain identities, actual proof commands, host
facilities required by those commands, and realistic resource needs. The retained evidence must make
the bounded proof reproducible without treating unfinished successor-owned behavior as a pre-edit
prerequisite. E3-A therefore requires Linux `x86_64`, the repository-required Rust toolchain (at this
baseline, channel `1.89.0` and MSRV `1.89`), and the other environment needed for its strict wire-
transport and V1-compatibility tests; musl tooling, privileged facilities, gateway or Codex execution,
and full E3 security attestation are not prerequisites solely because later packets need them. When
an actual retained test requires one of those facilities, it must be available before the dependent
operation, and a false green, silent skip, or invalid invocation never counts as product proof.
Missing or drifting required facilities are environmental stops for the dependent work.

E3-C completion does not require executing or installing an E3-D implementation. It exercises its
source-store schemas, strict validators/import, publication/recovery helpers, and native-source and
rendering behavior with valid bounded test inputs; those inputs can never stand for production
artifact authority or installed-runtime readiness. Before E3-D produces the real artifacts, a
missing installed artifact or valid Substrate source head is explicitly unavailable. Ordinary non-E3
provisioning may remain available but cannot claim E3 artifact publication or E3 readiness, and an
invocation requiring E3 artifact publication fails closed.

E3-D must consume the landed E3-C machinery, implement and statically build/install
`substrate-world-entry` and the E3-eligible gateway, descriptor-readback-validate both real artifacts
and their exact build provenance, and establish a complete valid Substrate source publication before
dependent E3 runtime operations. No record/head may be published or promoted using V1 artifacts, a
placeholder ELF, invented provenance, a partial manifest, or silent success with a required artifact
missing. Later gateway replacement bytes require matching new valid provenance; a stale record cannot
authorize them.

Candidate-implemented security behavior is established by its owning packet's proof, not presumed
before its code exists. The required existing `CAP_SYS_ADMIN`, `CAP_NET_ADMIN`, `CAP_DAC_OVERRIDE`,
and `CAP_SYS_PTRACE` service-authority posture and all capability-parking and readback, privilege-
descent, trusted-service-owned per-child user-namespace owner/parent/map/membership, required tracing,
namespace/cgroup/nftables/Landlock/seccomp confinement, credential,
activation/revocation, and control-path denial predicates remain mandatory before the operations they
protect and before the owning packet may be claimed complete. Adding `CAP_SETUID`, `CAP_SETGID`, or
`CAP_SETPCAP` to an otherwise unmodified service cannot substitute for implementing and proving
E3-D's synchronous transition-capability parking and bounded parent mapping scope, and no security
fallback or substitute privilege model is authorized. The service remains in its host user namespace;
Substrate never writes or toggles Yama, and no exact host value is required. A host policy that blocks
required tracing must produce the actual compatibility failure rather than silently disable tracing.

E3-D acceptance must use a successful same-host-namespace `Dumpable=1` same-UID/zero-capability
positive control before attributing post-exec ptrace/process-vm/proc-mem/pidfd-getfd denial to the
protected namespace, preserve the probe's `EPERM` versus `EACCES|EPERM` distinctions, prove trusted
exec/exit tracing plus applicable PTY readback/drain behavior, and show unrelated host debugging and
global policy bytes unchanged before/during/after. It must also prove ordinary target-user ownership
and access for a mode-`0600` file and fail closed on invalid namespace identity or unavailable
required tracing. The forked-child feasibility probe did not test actual world-service/static-wrapper
integration or a precreated shared namespace plus later `setns`; those remain E3-D implementation
proof, and the selected production lifecycle requires neither shared precreation nor later user-
namespace entry.

The process boundary does not block same-UID signals or changes to intentionally shared user files,
does not trust every same-UID process, and makes no claim against a hostile host administrator or
kernel compromise. Existing executable/configuration/control-input integrity requirements remain in
force, as do distinct namespaces for sibling/other-role processes because a shared namespace alone
does not isolate its members.

Admission requires reproducible commands and sufficient persistent evidence, not a bespoke wrapper
or six fresh directories for every packet. Existing valid build targets, roots, and evidence may be
reused when causal inputs are unchanged. Filesystem use must not collide with repository or accepted
authority state; must use short paths for Unix sockets; must preserve proof-required device
relationships; and must place neither heavy builds nor durable state on tmpfs. Separation and
isolation are required where the proof needs them, including matched baseline/candidate invocations
that could otherwise share causal state, but incidental harness structure is not a universal gate.
Applicable differential proof begins with the minimum valid matched commands that can reach the
changed behavior, compares canonical semantic outcomes rather than scheduling or emission order,
permits unchanged valid evidence to be reused, and still rejects every candidate-only semantic
failure. The required comparison baseline remains
`2b2fc6c50b40046dbeaeb5b316562fbd96480a2a`.

### E3-A Linux-first proof-recovery correction

The controlling user decision is Linux first, completely. `E3A-P2-003` native macOS conversion
coverage is deferred and nonblocking for Linux E3-A completion. Remove the macOS-only Lima exact
test from the Linux acceptance wall and preserve its historical baseline/candidate zero-test results
as unavailable, not passed. A macOS-gated crate's empty Linux run proves no compatibility. Required
Linux commands must exercise their intended Linux code/tests; no new rerun is required solely to
remove a non-discriminating macOS package from an already-retained invocation. No macOS runner, Lima
VM, installer, service, implementation, provisioning, or parity work is authorized. The preserved
candidate's existing mechanical Lima V1-wrapper conversion remains frozen and creates no macOS
claim or Linux prerequisite.

The recovery remains bound to product base
`5e972add652224b97323f6abd496e94440d72242`, tree
`ddbceef5f723a190cea70c310b462b3276fee82d`, product fingerprint
`4c4e1b4ef940621553e3a9d6472d69748117857080849cf4e246aca69d64f81a`, and full-index binary
product-delta SHA-256 `139b28a1eeb8d5e498b20723d17a37ad170be26e01585d0e6136c7a33aefbe94`, with comparison
baseline `2b2fc6c50b40046dbeaeb5b316562fbd96480a2a` and semantic-differential authority
`5b703b26431f9dee5e9e0686e280536a6fb030c8`. Reuse earlier valid proof when its causal inputs are
unchanged; do not restart admission or the full proof wall.

The later Linux proof-recovery dispatch has only these additional code/test permissions:

1. Preserve the failed
   `repl::async_repl::tests::build_member_dispatch_transport_request_uses_shared_contract_parity_subset`
   result and add only a direct colocated prepared-runtime builder fixture under existing test
   authority, proving frozen `backend_id`, `protocol`, `binary_path`, and `backend_kind` after
   descriptor drift plus `config_projection == None`; do not relabel the old fixture, repair
   unrelated HSA semantics, or change production behavior to forge the witness.
2. In `crates/shell/tests/repl_world_first_routing_v1.rs`, change only the `PtyRepl::spawn`
   argument lists in
   `c3_first_targeted_world_turn_uses_initial_prompt_in_member_dispatch` and
   `c3_internal_toolbox_fork_command_reuses_retained_fork_bootstrap_with_explicit_lineage`, adding
   the supported global `--install-prefix PATH` selector for each test's existing UTF-8
   `substrate_home`.
3. In `crates/shell/tests/common.rs::ensure_substrate_built`—not `tests/support/common.rs`—change
   only the nested program/argv to
   `rustup run 1.89.0 cargo build -p substrate --bin substrate --locked`.

Those two matched integrations permit the same three-hunk, two-file harness-only overlay on each
side. The exact baseline commit stays immutable and must be reported as
`2b2fc6c50b40046dbeaeb5b316562fbd96480a2a` plus its separately fingerprinted overlay; the
candidate is the preserved product fingerprint plus its separately fingerprinted overlay. Record
each overlay's full-index binary patch digest and pre/post file SHA-256 values. Each side must bind
its actual source, Rust 1.89.0 toolchain, built executable path/hash, and isolated mutable HOME,
`SUBSTRATE_HOME`, target, socket, runtime, and temporary state. No forged witness, validation bypass,
unrelated installed binary, broader fixture rewrite, timeout increase, assertion change, baseline
product repair, alternate comparison commit, full source copy, or bespoke proof framework is
authorized.

`E3A-P2-006` has exactly one E3-A inherited-product allowance: in
`crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs`, symbol
`reject_before_registration_in_registry`, permit `clippy::too_many_arguments` as an `error` under
`-D warnings` with exact message `this function has too many arguments (9/7)`, only while the file
remains identical to product base `5e972add652224b97323f6abd496e94440d72242`, blob
`ea701ea539a1dc85c72a1a2c4b3c843696c3570b`, SHA-256
`91e2bddab7a6c0f3d13d412c8ca86396973deed16dec118eeea878114a55482c`. The retained five-package
`transport-api-types`/`transport-api-client`/`world-mac-lima`/`shell`/`world-service`
`--lib --tests --locked -- -D warnings` logs contain zero exact diagnostics on baseline and one on
candidate; their directly resulting terminal counts are 12→13 errors for `shell` lib and 11→12 for
`shell` lib test. Retain and report the raw diagnostic. This is an allowance over red logs, not an
absolutely green Clippy result. No suppression or unrelated repair is permitted, and every other
diagnostic identity, severity, multiplicity, terminal result, and semantic difference remains under
the existing differential rules.

Preserve the prior E3-A record at
`/home/spenser/__Active_code/review-evidence/e3-a-strict-v2-wire-5e972add/review/review-cycle-record.json`
as `bounded_stop`: `E3A-P2-001/002` are fixed, `E3A-P2-003` is explicitly deferred for Linux,
`E3A-P2-004/005` require the bounded Linux recovery above, `E3A-P2-006` requires the exact allowance,
and `E3A-P2-007` is mechanically corrected in evidence. Do not duplicate those IDs, rewrite raw
reviews, or claim they were caused by the last remediation.

After recovery and proof, one new process-evidence record may begin a separate sequence using the
existing schema and validator. Link its prompt/report to the preserved stopped record and bind one
subject fingerprint over the bounded recovery delta, both overlay fingerprints, dispositions of
`E3A-P2-003` through `E3A-P2-006`, relevant retained proof, and final aggregate candidate identity.
Its required first schema kind is `discovery`, used for one fresh focused assessment of that recovery
subject rather than whole-candidate rediscovery; do not invent a kind, alter the validator, or append
a fictitious `supplemental_causal` cycle to the stopped record. `CLEAN` is terminal. New valid P1/P2
findings receive new IDs and only the canonical consolidated remediation plus different-fresh delta
closure. The Linux completion decision must account for every carried `E3A-P2-001` through
`E3A-P2-007` disposition, the macOS deferral, exact lint allowance, retained/recovered evidence, and
final candidate identity.

This correction changes platform scheduling and proof applicability only. Strict Linux V1/V2
compatibility, fail-closed behavior, and all other applicable Linux safety requirements remain
mandatory. It does not complete or land E3-A and does not admit or dispatch E3-B.

Once a packet's applicable prerequisites are available, its fresh admission must require its bounded
tests using candidate Substrate binaries built from source on Linux. Across the serial sequence,
proof must
cover canonical codecs and every typed failure;
first-writer/CAS and all authority/native-realization crash/recovery/fsync boundaries; zero-live
fencing and exact retry; privilege/capability/Landlock/seccomp/control-path denial; retained
capability revalidation and revocation across resumed turns; sibling
home/gateway isolation; secret canaries across disk, proc, FDs, logs, traces, receipts, and manifests;
descriptor substitution/TOCTOU; deterministic Codex 0.125 reconstruction and all ambient config
layers; strict V3 inventory sources; confined deterministic output paths; install-manifest provenance;
strict V1/V2 mixed versions; exact E2 cap linkage; managed gateway readiness/access/revocation;
and an exact-baseline differential against
`2b2fc6c50b40046dbeaeb5b316562fbd96480a2a` with no unallowed candidate-only failure.

Documentation validation is not implementation evidence. No `RG-CONFIG-*`, `RG-UAA-*`,
`RG-OBS-01`, promotion, or other E3 gate becomes green here. This correction grants no admission,
dispatch, implementation, security exception, or successor eligibility by implication.

## Explicit nonownership

E3 does not own D1 envelopes; B1/B2.1 observations; B2.2/B3.2 receipts or retained manifests; E1/E2
policy or E2-RM history; gateway provider/upstream policy; D2 command brokerage; E4 workspace
synchronization/reconciliation; host credential authority; or legacy migration. `E2-RM` is already
landed at `2012bb8b5562a73ed0ee45238c19252c16b25065` but is not an E3 runtime dependency and is not
modified here. The preserved E3-A candidate remains incomplete and unlanded. No D1, D2, D3, E4,
compatibility-promotion, non-Linux, B2.2, or successor work is admitted or dispatched; B4 remains
separate and is neither modified nor adjudicated. No E3 gate becomes green. E3-A Linux proof
recovery requires the next explicit dispatch after this correction is pushed and its live origin
identity is verified.

## Preserved pre-correction row (chronology only)

| Slice | Goal | Must-read docs | Sibling context | Allowed code areas | Explicit non-goals | Exit gate | Regression gates |
|---|---|---|---|---|---|---|---|
| **E3 — AgentConfigProjectionService and gateway adoption** | Make logical/effective/native config projection first-class per retained worker and point world Codex at the existing in-world gateway secure-FD credential/session boundary. | `02` config projection + envelope + realization rows; `04` envelope projection, existing-carrier adoption note, and `LaunchTimeSecretHandoffV1`; existing gateway auth-handoff internals/verification docs; config projection, Codex mapping, and workspace overlay designs | Envelope; retained manifest; EffectivePolicyResolver; in-world gateway; RuntimeFamilyRealizationAdapter | `execution/agent_inventory.rs`; `crates/codex`; `world-service/member_runtime.rs`; existing in-world gateway endpoint/session integration points; bounded projection module; projection tests | No reimplementation of the landed FD carrier; no ambient runtime file as authority; no secret payload in projected files, manifests, traces, or UAA child FDs; no workspace-sync policy decision. | Sibling workers get isolated non-secret projections; `CODEX_HOME`, `config.toml`, and provider wiring can be rebuilt from Substrate truth plus accepted policy; Codex uses the exact managed gateway whose credentials arrived through the existing one-time FD carrier; copied auth/config runs only as named/logged/non-promotable compatibility; narrowed hints never substitute for enforcement. | `RG-CONFIG-01`, `RG-CONFIG-02`, `RG-CONFIG-03`, `RG-CONFIG-04`, `RG-UAA-02`; E3 credential-handoff clause of `RG-OBS-01` |


### E3-F configuration classification correction status

The [canonical classification/extraction correction](../contracts/agent-config-projection-v1.md#e3-f-configuration-classification-and-strict-extraction-correction)
controls absent-workspace classification and its bounded future source/test fence. E3-F remains
admitted/dispatched but paused, unaccepted and unclosed; E3-E remains closed and enclosing E3
incomplete. The classification documentation is incorporated in this line; no implementation,
installed proof, deployment, source-candidate integration or new E2-RM/B2.2/B3.2/B4 closure is claimed.

### E3-F sealed custody bridge correction status

The [canonical sealed custody bridge](../contracts/agent-config-projection-v1.md#e3-f-sealed-custody-bridge-correction)
settles the bounded future owner/caller/test interface and conservative execution-evidence rules.
E3-F remains admitted/dispatched but paused, unaccepted and unclosed; E3-E remains closed and E3
incomplete. The reviewed bridge documentation is incorporated in this line; Linux checkout
publication/readback remains a separate owner operation. No implementation resumes, candidate failure
is resolved, or installed proof, deployment or new E2-RM/B2.2/B3.2/B4 closure is claimed.

### Musl compatibility repair publication — 2026-10-27

TASK12's accepted one-file repair is integrated and committed as
`d9b4d2170f89053f6f864fc5f08fcec051013aea`, parent
`33ebdf0d6a277f45dbc5603063bbcdbe521252ce`, tree
`cb5a5034a14b037814b23f5646a3f1f2bc01d028`. The committed 797-byte patch matches
reviewed SHA256 `0763505ff318d8124c8daf0f40f7572ccb4b378636677054d920536481105386`.
The Linux Workspace publication call uses the existing raw-syscall pattern with the same held
descriptors, names and `RENAME_NOREPLACE`; error, effect and durability handling are preserved.
Exact required Rust 1.89 locked musl release builds of both artifacts pass, native unit tests pass
7/7, Linux integration tests pass 9/9, and formatting passes. Independent strategy confirms the
original portability blocker repaired; implementation review and a different fresh confirmation
support the finite endpoint. Staged GitNexus reports one expected symbol and LOW indexed risk;
the known missing source caller edge remains a coverage limit. Six unrelated dirty files were
preserved and excluded from the commit.

Broader workspace build (33 errors) and clippy (27 diagnostics) remain failed; full workspace and
installed/platform checks remain unrun. Their endpoint-specific disposition does not waive later
applicable obligations. Full original results and actual publication receipts remain in the shared
workflow under `evidence/task12-integration/`.

META selects the same TASK09 owner to resume normal clean development installation/readiness
against exact revised source `d9b4d2170`, subject to immediate custody and capacity checks. The
earlier failed `33ebdf0d6` attempt remains failed. No live model request is authorized by this
continuation: TASK11's selector route still needs implementation, review, integration and matching
installed-source proof before the single exact-model turn. TASK13's runtime source remains isolated.

The first revised-source retry was interrupted by its resource monitor on a transient missing
build file; this was not an installer failure or resource-limit breach. Its evidence is retained.
After a bounded monitor correction and owner inspection, the same normal installer restarted
on 2026-10-27 at 19:04:25 UTC, reusing the completed uninstall. Debug stages passed and the
required musl release build is active at this checkpoint. Service/runtime provisioning and
readiness remain pending; no live model call has occurred.

### Absent-unit status compatibility repair — 2026-10-27

The normal revised-source installer subsequently finished both required musl artifacts, then
exited 1 during lifecycle capture at 19:06:56 UTC, before service installation/publication.
The actual missing world-service unit reports `is-enabled=not-found` with exit 4 and
`is-active=inactive` with exit 4; the strict helper currently requires the latter status 3.
Retained path and systemd metadata checks corroborate absence. Exact user configuration was
restored and the host window released. Doctor/health readiness remains false; Codex provisioning
and the live turn were not reached. This failed attempt remains separate from the earlier
monitor interruption and original musl failure.

META selects TASK14 for a two-file repair in `scripts/linux/world-lifecycle.sh` and
`tests/installers/world_provision_smoke.sh`: accept the observed inactive status 4 alongside
status 3 only under the existing strict managed-unit, path and metadata corroboration.
Capture and restore variants and rejection cases require focused tests and paired review
before a scoped local commit. No host mutation or installer retry belongs to TASK14; TASK09
retains installation/proof ownership. TASK11 continues independently. No readiness, model-route
or full runtime gate is closed by this source repair.

TASK14 passed paired implementation and strategic review with no findings. META accepted the
reviewed working tree and the resulting two-file local commit
`b3a112aff1346bb096f6cd7ead11f27354d30af1`, parent
`3296a3f99efac982ba86b63c38b82dff3f6ac8a4`, tree
`46411363ff2ff7b68b2a73a37f4f6caf579d4294`. Patch SHA256
`97858bfb33faed21568567d6ab20a68f7a86702180cd100b6768f093f27c874c` matches review.
The final 81 recovery cases include the original 48; 16 invariants and scoped shell checks pass.
The original seven failing regressions and prior SecureBits-selector/full-formatting failures
remain recorded. All five unrelated dirty files were preserved. META selects the same TASK09
owner for normal installation/readiness from this exact source under existing custody and
resource limits. This selection authorizes no live model call or readiness claim; TASK11 still
requires review, integration and matching installed-source proof.

### Registry restoration and selector proof — 2026-10-27

The normal TASK09 reinstall from `b3a112aff` passed required builds and publication,
then failed required world-dependency synchronization: the service could not create a
world beneath `/run/user/0/substrate/worlds` (EROFS). Config restoration and host-window
release were recorded. Doctor success did not establish usable-world execution or completed
Codex provisioning; those obligations remain open.

TASK15 repaired the exact registry writable allowance and pre-start creation, with a finite
tmpfiles artifact included in capture, rollback and both uninstall paths. It preserves existing
registry entries and strict daemon protections; it adds no persistence migration or Rust path
change. Paired implementation and strategic observations found no source-endpoint blockers.
META accepted the six-file working tree and committed endpoint
`219438415c842b0488a304073d84a05580a03904`, parent `b3a112aff1346bb096f6cd7ead11f27354d30af1`,
tree `69eeefb30058e8d0188f1469bec18b5a306685aa`, patch SHA256
`6c8163bd2bb80416575b894ecd5a94b343b4224f50eefe40cac9bcd604939da8`.
Recovery86, registry7, DAC and invariant16 pass; unchanged ShellCheck SC2034 and historical
SecureBits/full-formatting failures remain negative. Actual installed namespace and readiness
are unproved. META selects the same TASK09 owner for normal accepted-source reinstall under
the unchanged cumulative resource, custody and restoration controls; no live model call yet.

TASK11 continues independently. The frozen contract explicitly excludes adding native fork
implementation. Fresh independent confirmation permits removing general HSA repair/native-fork
qualification as selector prerequisites, while retaining the original failed ordering proof and
raw P2 history. No observed baseline run or all-default equivalence is claimed. Supported
continuation must preserve authenticated launch inputs; unsupported fork continuation must
refuse before additional native/provider traffic. The additional default reconciliation lookup
is being corrected within the selector fence. Remaining proof and paired review precede
integration; exact combined installed-source qualification precedes the single live proof.

TASK10 and TASK13 remain accepted isolated components, not integrated production adoption.
The proposed bounded six-file reader integration awaits human approval. Production caller
adoption and Workspace preflight proof remain separate subsequent increments; component
acceptance, integration, adoption and end-to-end qualification must not be collapsed.
