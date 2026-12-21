# B3.2 and B4 acceptance assessment · 2026-12-21

**Both targeted corrections passed focused verification and independent review.**
Ordinary Host Continue now supports four policy-gated typed messages.
The Host can cancel an exact queued or registered Spawn before transport
and see the correct registration and terminal state. Whole-slice B3.2 and
B4 acceptance remains open. C2 remains ineligible.

This is the assessment for [checkpoint obligation 7](../slices/tasks/ongoing-work-completion-checkpoint.md#finite-completion-obligations).
Apply the [closeout rule](closeout-and-review-calibration.md#closeout-rule),
[issue ledger](canonical-issue-ledger.md) and [baselines](baseline-behaviors-and-smoke-scenarios.md).
“Supported” below credits the indicated path and population only.

## B3.2 then B4 corrections · 2026-12-21

The following results supersede the two implementation blockers in the earlier assessment. The tables below preserve the pre-correction observations. The earlier D1 and D2 review remains closed.

### B3.2 · RG-MSG-01

On ordinary Linux Host Toolbox calls, use `continue_world_worker` with the exact retained `participant_id`. The existing payload with `prompt` continues as plain text. The four explicit alternatives use a `payload_kind` inside `payload`. They remain denied until enabled in the effective `agents.world_dispatch` policy. Mixing a prompt into a typed message is invalid.

| `payload_kind` | Other payload fields | Policy switch |
| --- | --- | --- |
| `worker_continue_approval_response` | `approval_obligation_id`, `decision` of `approve` or `deny` | `obligations.approval_response_allowed` |
| `worker_continue_clarification_response` | `follow_up_obligation_id`, `clarification_text` | `obligations.clarification_response_allowed` |
| `worker_continue_progress_ack` | No additional required field | `control.progress_acks_allowed` |
| `worker_continue_control_directive` | `directive_kind`, optional `directive_text` | `control.control_directives_allowed` |

All four accept `thread_id`. An answer inherits the checked obligation's thread when omitted. A conflicting thread, worker or obligation kind cannot authorize a reply. The worker's accepted Start binds the reply to the durable receipt. A disconnect before Start leaves the obligation open and prevents blind replay. A conflicting answer is refused. Reading back a clean historical turn still needs the native release witness. The private test deliberately lacks that witness and verifies refusal without a second delivery. Ordinary prompt text grants no approval. Fork and terminal control keep their existing entry points.

### B4 · RG-ADMISSION-01

Exact Cancel now uses the runtime's durable admission transition until transport is claimed. A held registration head can have an applied registration even before the admission advances. Inspect checks the registration graph and preserves that ID. The terminal result carries the same cancellation ID across retry. No receiver is created for pre-claim cancellation.

| State at Cancel | Inspect before Cancel | Result on Cancel and retry | Charged before → after |
| --- | --- | --- | --- |
| Queued ordinary Spawn | Slot reserved | Cancelled before registration | 3 → 2 |
| Reserved slot or unapplied registration head | Slot reserved or registration pending | Cancelled before registration | 2 → 1 |
| Applied registration at head, advanced or policy commitment published | Registered before transport | Cancelled before transport, registration preserved | 2 → 1 |
| Transport claimed, receiver absent | Transport ambiguous or cancellation pending | Pending closeout | 2 → 2 |
| Test-supplied non-policy rejection | Rejected before registration | Already terminal, no cancellation ID | 1 → 1 |

The counts include an unrelated worker. All eight cases refused a wrong issuer, preserved that worker, left registry bytes unchanged on retry and made no World connection. A separate registration interruption showed that the earliest queued successor advanced using its original participant ID. The rejection case establishes the mapping for a supplied record only.

### Proof and independent review

The corrective packet uses the same checkout and HEAD as the earlier assessment. It includes the inherited local changes. Under `.codex/b32-b4-qualification-20261221/`, verify each manifest in its own directory. Verify `product.sha256` from the checkout.

| Material | SHA-256 |
| --- | --- |
| `implementation/subject.sha256` | `b1a2cbd78dbc6ef81bc87a4a0728ec62612bca8a8f04634b335c8306b9a45ee9` |
| `implementation-closure/subject.sha256` | `22bd9fc62d147dc7e1b279dfd138cb31fa9dd71f61d14bbe3959135a200f0431` |
| `implementation-closure/delta.patch` relative to `repair/case/src` | `dd56eeab70da8e50f0be093d2510ba1147a1de22cf21bf8c3904cb2e28a0d2d4` |

In `implementation-closure/`, `logs/final.passed` lists 187 distinct passing shell tests, including 107 matching `b4_`. The two new regressions in `logs/product.log` are included in that count. The private socket build ran nine additional cases in `logs/cuts-*.log`. The four default denials went through the Host socket. Enabled delivery used the ordinary translator, handler, durable authority and a scripted peer over a private Unix socket. The comparison in `compare-source.log` covers 1,161 crate files and identifies the three test-only additions. The tests used Rust 1.89 on Linux, locked dependencies and isolated homes. No installed, live provider or performance requalification is claimed.

The fresh discovery in `implementation/discovery.md` identified B4-REPORT-01. Inspect could contradict its own registration category or describe a terminal admission as unresolved. The correction in `implementation-closure/closure.patch` renders both summaries from the checked facts. The revised socket tests check both returned summaries, including whether registration survived cancellation.

A different reviewer returned **CLEAN for B4-REPORT-01** in
`implementation-closure/closure-review.md`. The validated
`implementation/cycle.json` completes this correction and review packet only.
For the next acceptance assessment, reconcile the earlier evidence below
with these four changed files in B3.2 then B4 order. The service fixture
remains separate.

## Earlier assessment before the typed message and admission corrections

The following sections describe the earlier subject, its blockers and the
recommendations that led to the corrections above.

### Earlier subject and review

The canonical checkout is `/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, HEAD
`98dd9817c9e787ff4b58a0a509f4fd213878df46`. HEAD alone omits both local
changes. The following SHA-256 values bind the private evidence under
`.codex/b32-b4-qualification-20261221/` in that checkout.

| Material | SHA-256 |
| --- | --- |
| Existing cache change, `inputs/product.patch` | `048160777335c9a8d10eb9f9b43433d02a060984132c38e9acc42682b0cacad1` |
| Discovery manifest, `subject.sha256` | `5dd56489207ecd8296be492be99bb77cef4c81ba964cba61ab645c20e17b22ce` |
| B4 correction and regression, `repair/repair.patch` | `c8991294e5c2b84d2312b38be9b5b2b7ef6c57c4a7a74fc235590c9d9d572979` |
| Repaired manifest, `repair/subject.sha256` | `2b6eedfcc9644fb3c3a24894fa41f25b03086dd9fdce66c97dc2b17100228f19` |

The [earlier audit](b4-eligibility-20261221.md) supplies the source lineage,
307 checks and separate policy/issuer control. Retain E2-RM and B2.2
acceptance. November L3-05 and L3 accepted ordinary preview behavior only.
Use their final C25/C28 dispositions. The original B3.2 and B4 terminal
records remain unverified. Subsequent changes to shared Spawn/Fork capacity,
registration checks and guarded publication limit reuse of the older runs.

Discovery (`discovery.md`, `report.md`) found D1 and D2. A different reviewer
returned **CLEAN for D1 and D2** in `repair/closure-review.md`. The validated
`repair/cycle.json` ends that [review cycle](../contracts/development-review-and-remediation-contract.md).
The findings are local review IDs. The verdict covers the repair and affected
proof. It grants no historical or whole-slice acceptance.

On the repaired subject, 207 distinct shell tests passed, including all 106
`b4_` cases. Seven private Linux integration cases passed with a scripted
Host and provider, native worker, rebuilt Substrate, Gateway and World
Service. All seven Worlds retired. See `repair/results.txt`,
`repair/inputs/controls.cases` and `repair/logs/green-*.log`. Populations
overlap earlier runs. Both Codex binaries stayed at 0.156.1 with the existing
vendor overrides. No new live, installed, performance or protected claim.

### Targeted verification after assessment

The new evidence is in `targeted/` under the private directory above.
The SHA-256 of `targeted/subject.sha256` is
`7f115815821b5ebdd185ba14e7805689b99697ada8ae1ec0e205c090f6a97f1d`.
The locked offline build reproduced the repaired shell test binary byte
for byte. The private tests added four test-only includes. Removing them
and their test files reproduced the repaired crates and vendor trees.
The 14 message and 17 admission controls are reruns. The new probes
describe observed behavior, including failures. They have no independent
verdict and do not reopen the completed review.

See `targeted/methodology.md`, `results.txt`, `verify.py`, `logs/messages.log`
and `logs/socket2-*.log`. The authenticated Linux Toolbox used a real Unix
socket, a synthetic completed worker and private authority stores. No
external provider or shared service was used. Four initial driver runs
timed out after setup advanced the authority revision. The final driver
performs the same [episode refresh](../../../crates/shell/src/repl/async_repl.rs#L13242)
as production after setup, validates the episode, and handles early replies.
Only the final runs supply the results below.

## 1. B3.2 assessment before correction

[B3.2 exit gate](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md)
and [retained receipt](../contracts/active-retained-turn-receipt-v1.md)

| Clause | Assessment and evidence |
| --- | --- |
| RG-RECEIPT-02 · acceptance and continuity | **Supported.** Held work returned an active receipt before exit. The accepted run, message, worker, session and World matched the supervisor claim. The exact-cap and retry tests, `logs/b32-park.log` and November C07 cover busy refusal, release, Parked history and reentry. A later turn passed after the B4 correction. |
| RG-MSG-01 · instruction and Fork | **Supported for the exercised messages.** The ordinary Continue path binds the accepted message to its target. `logs/b32-messages.log` checks two directed Fork notices, answer events and separate histories. Journal and replay controls preserve attention before completion. These observations bound ordering and duplicate checks to those histories. |
| RG-MSG-01 · other typed messages | **Blocked on ordinary Host delivery.** The four internal cases below have no demonstrated delivery route through the ordinary Host. |
| RG-WORKER-EXIT-01 · failed turn | **Supported for the slice.** A controlled provider rejection produced native exit 1, durable Failed on repeated Inspect, matching terminal and unread failure notice, receipt policy references and checked Stop. See `green-failure.log`. File visibility after a permitted write and broader S4 integration remain outside this observation. |
| RG-BASE-04 · retained routing | **Supported.** `logs/b32-routes.log`, the Fork histories and prior [capacity evidence](../host-world-orchestration/evidence/CAPACITY-20261220.md) cover exact source and child selection, continued child work after source Stop, ambiguity refusal and shared limits. Pending Stop stays charged. Tasks have a separate limit. |
| RG-ADMISSION-01 · durable resolution | **Supported at the runtime owner.** Exact retries rejoin. Changed inputs and substituted targets fail. Slot and head tests cover the earliest eligible request, partial or applied registration, pre-transport cancellation and ambiguous claims. The runtime retains capacity through uncertainty. Terminal replay releases it once. The B4 tool path is assessed separately. |
| RG-ADMISSION-01 · interruption and restart, D1 | **Closed.** In `repair/logs/d1.log` and `reopen.log`, three private checks plus ten controls cover the registered prefix at frame 2, interruption at frame 3, fresh authority and store, two retries and one peer execution. Separate guarded-publication cases verify terminal replay and one successor. These used the pre-repair product. The B4 diff leaves the observer and publication paths unchanged. No machine crash or later delivery on the interrupted stream is inferred. |

### Typed message verification

| Host intent | What the existing dispatch controls verify | Ordinary Host result |
| --- | --- | --- |
| Answer an approval request | Default denial, close after delivery, keep open on failure | Rejected before delivery |
| Answer a clarification | Default denial, close exactly once, keep open on failure | Rejected before delivery |
| Acknowledge progress | Policy, exact worker delivery and no new obligation | Rejected before delivery |
| Send a control directive | Policy, rendered instruction, delivery failure and acknowledgement | Rejected before delivery |

All four returned `invalid_tool_arguments` through the authenticated Toolbox
socket. The existing worker remained inspectable, durable state was unchanged
and the private World socket received no connection. A second check exercised
the [translator](../../../crates/shell/src/execution/agent_runtime/tool_invocation_contract.rs#L2388)
with fields alone, a typed discriminator and a discriminator plus prompt.
All twelve inputs failed. A normal prompt translated for the same worker.
Each internal typed request passed representation validation and was
refused by the [ordinary Continue handler](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L11066)
before delivery. The test obligation IDs were illustrative. No real approval
was issued and no downstream obligation result is inferred.

The [seven-tool contract](../../SPEC-52-internal-runtime-owned-host-orchestrator-tool-adapter-contract-freeze.md#1-canonical-tool-vocabulary)
has no alternate verb for these four messages. Two older [Toolbox tests](../../../crates/shell/tests/repl_world_first_routing_v1.rs#L6745)
also [assert refusal](../../../crates/shell/tests/repl_world_first_routing_v1.rs#L6929).
The 14 passing internal controls cover a different entry point. The
[messaging design](../../DESIGN-retained-world-worker-messaging-and-steering-contract.md#host-to-worker-message-classes)
therefore needs a product decision about ordinary Host support.

**Recommendation.** Preserve existing prompt behavior. Define explicit typed
inputs on Continue with the existing default-deny policies. Verify delivery
to the exact worker and thread, message identity, order and reply causation.
Require the matching open obligation for approval and clarification and
close it only after confirmed delivery. Keep progress and directives free
of new obligations. Do not interpret prompt text as approval.

## 2. B4 assessment before correction

[B4 exit gate](../slices/b4-receipt-targeted-cancel-inspect-stop.md),
[cancel outcomes](../contracts/cancel-outcome-categories.md) and
[admission recovery](../contracts/deferred-retained-spawn-admission-recovery-contract.md)

| Clause | Assessment and evidence |
| --- | --- |
| RG-CANCEL-01 and RG-CANCEL-02 · active work | **Supported.** Same-turn Continue and exact Cancel reached exits 130 and 143. Repeat returned terminal with the original cancellation ID. Participant-only Cancel found no active work. See `green-graceful.log` and `green-cancel.log`. |
| RG-CANCEL-02 · refusal and uncertainty | **Supported by combined evidence.** Owner unavailability and uncertain delivery suppress immediate resend. Controls separate invalid identity, World mismatch, ambiguous active matches and policy denial. C25 excludes duplicate valid pending keys and malformed duplicates fail closed. C28 uses policy-before-lookup and ambiguity-before-delivery with controlled cases. No simultaneous native active turns are claimed. |
| Tool RG-ADMISSION-01 · before transport | **Blocked.** The Host returned a pending handle for a queued Spawn. Exact Cancel failed twice. The same failure occurred at a reserved slot and on both sides of registration. |
| Tool RG-ADMISSION-01 · reporting | **Blocked.** A reserved slot and an unapplied registration head were labeled registered. A separately injected rejection was labeled cancelled. See the reachability limits below. |
| Tool RG-ADMISSION-01 · transport and completed Spawn, D2 | **Closed for these cases.** Held startup returned pending, then terminal after checked retirement with one cancellation ID. On completed startup the original regression returned `owner_unreachable`. The [repair](../../../crates/shell/src/execution/agent_runtime/world_work_execution_supervisor.rs#L1401) returns `already_routable` with the inspected admission. Wrong issuer failed. Repetition left later work and Stop intact without another send or intent. See `pre.log`, `green-repro.log`, `green-held.log` and `green-admission.log`. |
| RG-CLOSE-01 and RG-BASE-04 | **Supported at the named cuts.** Detached recovery, stale or refused transport, caller loss, exact source and surviving child controls supplement native Stop acknowledgements. Stop targets the worker. Cancel targets the selected work or admission. No retirement is inferred for the failed November C07 wrapper. |
| RG-OBS-01 · cancellation | **Supported.** `green-drop.log` disconnects a real toolbox caller after submission. Inspect and retry join the request, accepted run, supervisor claim, session, World, terminal event, exit 143 and cancellation ID. Foreground waiter and guard tests supplement this route. D3-wide integration remains separate. |

### Early Spawn verification

The strongest reproduction used one existing worker and a registration
head held by an injected interruption. A further [ordinary Spawn](../../../crates/shell/src/repl/async_repl.rs#L14284)
through the Toolbox returned a queued reservation and its exact issuer and
participant. Inspect showed `slot_reserved`, no registration ID and the
category `registered_before_transport`. Cancel and its identical retry
both returned `initial receiver absent`. The registry bytes stayed identical
and all three slots remained charged. See `logs/socket2-queued.log`.

| State at the request | Inspect | Exact Cancel and retry | Charged before → after |
| --- | --- | --- | --- |
| Queued Host Spawn | Reserved, labeled registered | Receiver absent | 3 → 3 |
| Reserved slot or head before registration | No registration ID, labeled registered | Receiver absent | 2 → 2 |
| Registration applied, admission still at head | Registration ID present | Receiver absent | 2 → 2 |
| Admission advanced, before policy commitment publication | Registered before transport | Receiver absent | 2 → 2 |
| Commitment published, before transport claim | Registered before transport | Receiver consumed or source conflict error | 2 → 2 |
| Transport claimed, before receiver | Transport ambiguous or cancellation pending | Pending closeout with one stable ID | 2 → 2 |
| Non-policy rejection supplied by the test | Rejected in detail, labeled cancelled | Receiver absent | 1 → 1 |

All eight cases refused the wrong issuer as `invalid_target`. Retry never
changed registry bytes. Only the claimed case wrote an initial cancellation
intent. The original worker remained inspectable and the World listener saw
no connections. The counts include the existing worker. For the last row
the test used [runtime reconciliation](../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs#L1945).
No ordinary producer of that rejection input was found. This demonstrates
the mapping error for the supplied record only.

The [ordinary Cancel route](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L13537)
tries initial bootstrap control. Before a receiver exists, that path needs
an [activation and sender claim](../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_bootstrap_receiver.rs#L923).
The [receiver path](../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_bootstrap_receiver.rs#L1319)
cannot resolve a reservation by itself. The [runtime already distinguishes the early states](../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs#L4919).
The [category mapper](../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L541)
also groups both early cancellation states. These runs never reached
successful early cancellation through the ordinary Host.

**Recommendation.** Route authorized exact pre-claim cancellations to the
existing runtime owner. Check the actual registration graph even at the
head. Preserve committed registration, distinguish rejection from cancellation
and report reservation, registration and cancellation accurately. Verify
that only durable terminal publication releases a slot, exactly once, and
that the earliest eligible successor can advance. A racing transport claim
must keep capacity charged until checked closeout. Retain the successful
pending, completed-Spawn and later-work controls.

Keep the completed review closed. Submit only newly established evidence
or a separately authorized correction for independent assessment on the
bound source. Record B3.2 first, then B4, with the applicable review and
source correspondence for each. Reassess [C2 eligibility](../slices/README.md#sequencing-rules)
only after both decisions. No successor work is authorized by this record.

## Separate service fixture

The [service fixture follow-up](../../../docs/BACKLOG.md#ordinary-world-service-test-fixture)
is open. The ignored case failed before Cancel on both subjects and earns
no coverage. Independent active Cancel, policy refusal, held startup and
checked Stop controls cover the claims above. The failed case did not
exercise either corrected path. Revisit it before relying on its
combined revocation and returned-control assertions.
