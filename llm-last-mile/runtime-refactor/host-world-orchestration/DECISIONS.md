# Host–World v3.1 · Decisions and open questions

## Canonical landing · 2026-12-15

The [cache-free implementation](evidence/CACHE-FREE-LANDING-20261215.md) landed first,
followed by the [bounded parser cache](evidence/PARSING-CACHE-20261215.md). Keep
[Codex plugin loading and metrics export](evidence/CODEX-DEFAULTS-20261215.md) off
on ordinary managed launches. Preserve unsettled workers on exit. The
[canonical checkout](evidence/CONSOLIDATION-20261215.md) owns future changes.
Earlier decisions below describe their original scope.

## Separate offline comparison · 2026-12-15

The user authorized an isolated parsing experiment after freezing and measuring the [cache-free implementation](CURRENT.md#cache-free-linux-delivery-on-ssd--2026-12-15). That direction supersedes the earlier timing restriction for this experiment alone. A byte match can reuse syntax only. Every effect still requires current authority and physical evidence. Keep the first landing cache-free. Neither candidate has been accepted for integration or live use.

## Cache-free first landing · 2026-12-07

The first implementation and landing must solve the ordinary Linux retained Worker path without adding any cache. The [v3 experiment](CURRENT.md#native-component-comparison--2026-12-07) saved time by remembering successful validation and replaying prior read sets while still reading unrelated history. Preserve it separately. No optional cache, prewarming or equivalent reuse in v3.1. Reconsider only after cache-free success and landing with new user direction.

[One serial engineer](SERIAL.md) replaces broad validation from dispatch through mandatory bootstrap and ongoing Continue. A transaction may pass its own freshly authenticated inputs directly to its checks. Current state must be authoritative at the writer, complete under contention and recoverable after interruption. Every synchronous check must protect a named guarantee that needs fresh proof at that decision. Existing behavior alone is insufficient. The [implementation authority decision](SERIAL.md#fixed-guarantees-and-implementation-authority) permits changing fields, replacing structures, adding bounded authoritative records and updating readers and writers. Incompatible formats are allowed only in fresh isolated experimental state with matching binaries. Migrating or destroying existing state, weakening guarantees and introducing a new authority subsystem require separate approval. No proof by faster timing, preliminary reconstruction or status filtering.

The decisions below retain prior rationale and safety obligations. v3.1 supersedes earlier implementation order, limits on changing writers and advice to only time Continue. No product work is released by these notes.

## Historical v3 serial implementation · 2026-12-07

One session owns the ordinary Linux retained Worker improvement. [SERIAL](SERIAL.md) supersedes the earlier process and approval sequence. Keep the first-cut integrity decision below. Healthy speed and unrelated-damage tolerance are separate claims. The first can progress independently while the second remains unverified. No change to current-claim protections or the platform hold. No new producer binding, World writer or migration is selected. Require a demonstrated decision that cannot be made safely before adding durable state.

## Previous rationale

The first product milestone is a working, fast ordinary Linux workflow. Favor the smallest critical path that protects the exact operation and its ownership. Inventory each check against the failure it prevents, challenge historical reconstruction on routine actions, and add broader hardening where it addresses a demonstrated risk. The first version should be judged by end-to-end workflow latency and successful settlement. This priority leaves implementation and changes to observable integrity behavior for a separate decision. [Originating direction](codex://threads/01a23277-3c98-71f1-80da-76f92fe91ecd?hostId=remote-ssh-codex-managed%3Af1c601ce-d1dd-4102-a148-5fd48d41368a).

[Pro](evidence/ARCHITECTURE-CONSULT-20261204.md) favors first testing reuse inside one guarded operation. [Claude](evidence/CLAUDE-ADVERSARIAL-20261205.md) prioritizes consistency across successive locks and scaling with realistic history. Both identify repeated work and the limits of extrapolating a small fixture. B and C used those findings to inventory the work and test a scoped prototype. The proposed first implementation and its proof are recorded in the [current sequence](RESEARCH.md#after-a-decision).

Keep four questions separate. Which records need preservation? Which consume capacity, including uncertain claims? Which are currently routable? What proves the actual process and World retired? A faster index needs an owner, atomic update or recovery rule and protection against false absence. Today deleting unrelated history can block an operation. Moving detection to audit changes observable behavior and requires an explicit integrity decision. A session-only view cannot by itself establish global uniqueness, capacity or exclusive custody.

## First-cut worker-start integrity · 2026-12-05

The user directed the first ordinary Linux version to keep unrelated session history off worker startup. An unrelated session is outside the selected worker's authenticated dependencies. The current V3 read walks all authority sessions in the same configured store, which can include sessions for the same or different repositories. The intended first-cut result is that missing history used only by an unrelated session does not block a healthy worker. The affected operation still requires exact caller, policy, request, worker lineage and World evidence. Shared current state must still provide complete and trustworthy ownership, uniqueness and applicable reservation or capacity facts. Refuse if any required fact is missing, stale or ambiguous. A store-wide historical audit is optional later hardening. This direction settles the desired behavior for worker startup. Implementation and any experimental run remain separate. [Evidence and proposed comparison](evidence/SYNTHESIS.md#first-cut-worker-start-comparison)

### Same-activation retirement during readiness

A queued `Registered` can arrive after checked retirement for the same activation. The first-cut design already requires the selected release check under the final admission lock because receiver retirement can release capacity without changing the admission row. A checked release must prevent the selected worker from becoming routable. C’s corrected offline fixture reached that guard with E2 authentication intact. It refused late registration, made zero registry replacements and left the slot released. Retain that protection in the first implementation. [Scoped design](evidence/C-scoped-readiness-design.md#evidence-required) · [Reviewed result](evidence/C-RETIREMENT-20261205.md)

## Proposed Linux startup implementation · 2026-12-06

**Historical proposal, superseded by v3.1.** Reuse the existing experimental candidate and C’s scoped validation for one ordinary Linux retained-worker Spawn. Follow the actual entry point from Host dispatch through usable readiness, including earlier transitions that still invoke full validation. Keep exact selected and shared current checks on the action. Move unrelated session reconstruction, unrelated historical graph checks and store-wide history auditing off startup. Reuse existing records and guards wherever they can prove current facts. Originating chat’s advice (`archive/.codex/orchestration/host-world-v2-research-20261205/evidence/originating-linux-first-focus-advice-verdict.md`)

The four-unit matched readiness result and synthetic retirement retest are inputs to the implementation. The expanded 4/32 benchmark is parked, with no scheduled timing result. Use focused offline correctness checks and matched elapsed time from Spawn to usable readiness. Live Worker verification requires a separate decision after review of the offline result. Reviewed 4/32 result (`archive/.codex/orchestration/host-world-v2-research-20261205/evidence/C-readiness-432-resumed-result.md`) · [Proposed sequence](RESEARCH.md#after-a-decision)

## Earlier sequencing rationale

[ChatGPT Pro consultation](https://chatgpt.com/c/6b116b17-5bd8-83ea-9a2f-da9b27d406d5) recommended a private checkpoint, establishing the answer contract, a small same-build task/worker/Fork comparison, then a narrow validation experiment. Q/pro-approach-20261203 contains the redacted Substrate-approach-brief.md, prompt.txt and full guidance.md. This was advisory review of a bounded brief.

Subsequent user guidance brings **observing both modes and all Fork interactions ahead of implementing shared delivery**. First determine what actually survives a Host turn ending. Keep timing throughout. Avoid building a large fixture system, importing multi-world work or relaunching the entire release workflow.

## Contracts and source map

Paths below are relative to A/crates/shell/src/execution unless otherwise stated. Use symbols when lines move.

- [B2.2](../slices/b2-2-foreground-receipt-return.md) returns durable acceptance after handoff, before terminal. Inspect orchestrator_world_dispatch.rs near 8546 and 11962, agent_runtime/ordinary_world_observers.rs and native_launch_context.rs. Trace the ordinary caller before inferring what a helper exit does. Public member-turn output and REPL closeout are separate paths.
- agent_runtime/tool_invocation_contract.rs defines seven Host tools. Inspect binds the status, terminal and authorized result to the exact accepted receipt. In agent_runtime/dispatch_contract.rs, WorldWorkTerminalV1 contains result_class. Checked successful terminal evidence supplies the answer through the existing inspector. Internal journal access is diagnostic only.
- [Durable session design](../../23-host-orchestrator-durable-session-and-parked-resumable-ownership.md#5-world-originated-delivery-must-be-durable-without-an-attached-client) requires completion notices to survive an absent client. [C1](../b3-1-c1/slice-and-task.md) established retained event materialization. In agent_runtime/obligation_ledger.rs, projected_obligation_from_worker_event maps attention, follow-up, approval, blocked and Fork requests to obligations. Fork recommendations now materialize as passive obligations. Terminal materialization joins the exact checked B2 completion separately from typed events. The inbox is the authenticated view of those obligations.
- [Track C](../slices/track-c-obligations-inbox-auto-attach-and-router-attach.md) separates C2 projections and C3 restoration. Both were deferred in the [Linux preview](../linux-first-codex-release/DECISION.md). Earlier auto-attach code remains. Inspect agent_runtime/auto_attach.rs, host_inbox_materialization.rs and spawn_ordinary_router_auto_attach_discovery_trigger. C2/C3 alone do not establish a completion producer.
- A/docs/CONFIGURATION.md around 423–445 distinguishes request, recommendation and Host command. A/crates/world-service/src/member_runtime.rs normalizes typed events. A worker may ask for its own Fork. Only an authorized Host initiates a retained child from an exact source. Test fork.requests_allowed, fork.recommendations_allowed and fork.commands_allowed according to the actual operation. Router enablement and eligible obligations are separate checks. Record effective policy without disclosing private configuration.

## Original delivery requirements

The user selected exact Host result retrieval for ephemeral and retained work before any wake policy change. The experimental inspector returns the last bounded SDK completed assistant message from a checked successful B2 journal. The existing receipt and policy commitment authenticate the operation. An authorized current successor must belong to the same caller lineage and may inspect a predecessor's receipt only at checked termination. The answer carries its durable receipt and event reference. The canonical controller still uses the existing obligation cut for park and resume. The inbox remains a projection and is not an authority for answer bytes.

The [inbox design](../../DESIGN-durable-orchestration-notification-inbox-contract.md) permits review without attention. [Auto-attach defaults](../../DESIGN-auto-attach-trigger-and-work-queue-contract.md#eligibility-rule) exclude ordinary completion and result availability. A Fork request can qualify when permitted. A recommendation cannot itself authorize a child. [Invariant 7](../architecture/invariants/07-auto-attach-restores-ownership-only.md) restricts the router to restoring ownership. It cannot submit prompts or operate workers.

The following L5 decision supersedes the earlier proposal to defer wake policy
until after Fork qualification. The design goal is for a parked Host to
receive a result and, when authorized, continue the work or report back.

## Completion delivery and wake behavior

Use the checked B1 acceptance, E2 commitment and B2 supervisor terminal as the completion source. A World Task and an accepted retained World Worker turn each have their own receipt. A retained turn completion leaves the worker available independently of the notification. The notification belongs to the session obligation ledger and the inbox renders its review state and exact receipt reference. Keep answer content on the authorized result inspector. Derive one notification from the checked terminal and make materialization idempotent. An interrupted observer without a checked terminal provides insufficient completion evidence.

The existing defaults call for an inbox entry without a Host wake for routine success or an available answer. The existing attention policy may request ownership restoration for an unresolved eligible obligation only when the parent is resumable, the exact authority checks succeed and an attached owner is absent. Explicit manual reattachment shares that authority and claim. An inbox read and an ownership restoration grant zero authority to start a model turn.

## Automatic Host continuation for ordinary Linux

**Required in [L5.2](../linux-first-codex-release/ROADMAP.md#automatic-host-continuation),
after L5-R1.** The [local implementation](../linux-first-codex-release/L5-LOCAL.md#l52-automatic-host-continuation)
defaults to passive delivery. [L5.3](../linux-first-codex-release/L5.3-QUALIFICATION.md)
verified opt-in continuation on the installed ordinary Linux path. The broader
inbox and router contracts remain open.

### When to start a turn

Support global defaults, workspace controls and a Host choice per dispatch
when permitted. A workspace or dispatch cannot exceed its authority. Bind
the choice to the accepted assignment and recheck current permissions before
inference. If authority is absent or revoked, retain the notice for review.

| Policy choice | Effect |
| --- | --- |
| Inbox only | Record the result without starting inference. |
| Attention required | Act on an eligible request for input, approval or help with a blocker. Starting a turn does not approve the request. |
| Failure | Act on checked failures. Uncertain outcomes remain unresolved. |
| Every completion | Explicit opt-in for each checked assignment terminal, including failures. Never the default. |
| Host directed | The Host chooses an allowed behavior for this assignment within policy. |

The [configuration reference](../../../docs/CONFIGURATION.md#automatic-host-continuation-on-linux)
defines the five mode names, limits and `host_continuation` dispatch field.
An inbox read, a worker message or a successful reattach cannot itself submit
a prompt. A separate authorized Host action uses the exact receipt and
inspector to review the result. The router only restores ownership. Keep the
existing checks on any subsequent action, including approval, Fork and Stop.

### How to group results

Configure batching independently of the trigger. With batching off, queue
one turn per eligible completion. With batching on, Substrate decides from
the session's durable record of accepted work. No worker message or model
call is needed to decide whether to wait.

- If no other compatible assignment is outstanding, schedule immediately.
  A single worker finishing its only turn qualifies even if it stays alive.
  Idle workers, unrelated sessions and work with incompatible policy do not
  count. Stop alone does not trigger inference.
- If another compatible assignment is outstanding, allow a bounded wait from
  the first ready result. Flush when the last possible peer settles or stops,
  or when the deadline expires, whichever comes first. New results cannot
  keep extending the deadline. Urgent attention bypasses the routine wait.
- Keep each receipt independently reviewable. One combined turn covers the
  selected receipts. Later results remain eligible for the next turn.
  Immediate scheduling removes the batching delay. A busy Host still
  serializes its turns.

### Safeguards for every mode

Bind each trigger to the exact session, World, assignment and checked event.
Persist which receipts a turn covers. Deduplicate redelivery and recovery,
including a race with manual handling. Use one authoritative Host owner and
one inference turn at a time per session. Never replay an accepted prompt
or automatically resubmit an uncertain attempt. Bound consecutive automated
turns across restarts and leave work visible for human review when the limit
is reached. Policy and budgeting apply equally to every-completion mode.

## Native Fork qualification boundary

A retained worker requests its own Fork through a typed event. A recommendation remains a passive review item. The authorized Host validates the exact source and canonical request before it can create the sole causal child claim. The request resolves only after the checked child outcome. The current exact substituted obligation refusal and the absence of any child before Host review are live.

The twenty-minute ordinary Fork ownership observation window is a functional accommodation for the measured native startup and custody delays. Other ownership windows and all native, policy and retirement proofs keep their established requirements. The fresh attempt passed the old ownership observation boundary and failed during the launcher reply. The [joined timing](evidence/FORK-TIMING-20261204.md) now establishes the timeout sequence. The later attempt never reached the corrected callback. No missing joined reply or terminal evidence can be inferred from a closed client, empty cgroup or logical Host terminal. [Typed Fork evidence](evidence/TYPED-FORK-20261204.md).

## Preservation and integration

Private source recovery was chosen over landing a mixed 20-file change. Keep the assistant metadata fix in the installed baseline. Separate later reasoning/function compatibility, typed retry on CurrentHostRunCutAdvancedV1 after atomic publication, and performance edits from diagnostics. Never generalize that retry to arbitrary refusals. Start06's historical cause remains unknown. Evaluate directory monitoring independently and hold the latest read coalescing for demonstrated benefit. No session-only validation or cross-action permission cache.
