# C2 — What the Host must remember after a disconnect

**Ordinary Linux · Product plan agreed December 21, 2026.** Start with
[C2.1, the source and evidence inventory](evidence/C2-INVENTORY-20261221.md).
The [C2 slice](../slices/c2-inbox-and-auto-attach-projections.md) owns scope
and acceptance. [B3.2 and B4](../evidence/b32-b4-present-decision-20261221.md)
satisfy the preceding control gates. This plan records expected behavior.
[C2.5](evidence/C2-DECISION-20261221.md) records ordinary Linux acceptance through the claim boundary.

## When you come back

You close a terminal, the connection drops, or the Host exits. While the
Host is away, Worker A finishes a feature, Worker B hits a test blocker
and asks for a Fork, and Worker C requests approval. On return you should
find the result and all three requests, each with its own history. If you
already acknowledged the blocker, it stays acknowledged and still needs
attention. If you resolved the approval, it stays resolved. Nothing gets
approved, replayed or started just because you opened the inbox.

With the Host detached and policy permitting recovery, those requests
can justify **one claim to restore the Host for the session**. A claim
reserves the opportunity to restore ownership. Each request remains
independently reviewable. When durable evidence is incomplete,
Substrate must keep the outcome uncertain.

## Four outcomes

1. **Rebuild the inbox.** The obligation ledger records work and requests
   that warrant review. Derive each row by obligation ID, including its
   origin and review state. A missing view, stale count or cold cache
   cannot create, erase or settle work. Keep pending compatibility inputs
   until their safe migration is proven. They may contain the only copy
   of an incoming request.
2. **Show what still needs attention.** An unread item can be acknowledged,
   resolved or dismissed. An acknowledged item can be resolved or dismissed.
   Rebuilding never reopens closed items. The Host needs attention while
   any unresolved item requires it. A Worker's own attention state is
   separate. Attaching a Host leaves review state alone.
3. **Select at most one claim per session.** Use unresolved obligations,
   current effective policy and verified session, Host and World identity.
   The session must be nonterminal and detached. Repeated or simultaneous
   attempts must agree on the same valid claim. On denial or uncertain
   identity, preserve the work for manual review and grant no new claim.
4. **Preserve continuity.** A parked session still accepts ordinary shell
   commands under the existing workspace restrictions. A later explicitly
   targeted Host turn continues the same session and Codex conversation
   through the Unified Agent API (UAA), without replaying accepted input.

## What should prompt attention

These are [inbox design defaults](../../DESIGN-durable-orchestration-notification-inbox-contract.md#attention-driving-rule)
and [attachment design defaults](../../DESIGN-auto-attach-trigger-and-work-queue-contract.md#eligibility-rule).
The ledger owns actual classification. Eligibility always requires policy
and identity checks. An opt-in category conveys no permission on its own.

| Recorded event | Usually needs attention | Can justify a claim by default if permitted |
| --- | --- | --- |
| Task completed or result available | No | No |
| Follow-up question | Yes | Yes |
| Approval request | Yes | Yes |
| Blocker | Yes | Yes |
| Fork request | Yes | Yes |
| Fork recommendation | No | No |
| Runtime alert | Yes | Requires explicit opt-in |
| Task failure | Usually no | Requires explicit opt-in |
| Escalation recommendation | Follow the recorded attention flag | Requires explicit opt-in |

## Three separate decisions

| Decision | Owner and limits |
| --- | --- |
| What is outstanding and may this session request a Host? | C2 rebuilds the inbox and determines claim eligibility. No Host launch or Worker action. |
| Who restores ownership? | [C3](../slices/c3-router-ownership-restoration.md) handles one sanctioned Host episode, settlement and races with manual reattachment. |
| Should a model run? | [Existing automatic continuation](DECISIONS.md#automatic-host-continuation-for-ordinary-linux) keeps its inbox-only default, attention, failure, every-completion and Host-directed modes, policy limits and separate batching rules. Reading, claiming or attaching alone can never submit input. |

## How we will judge recovery

| Scenario | Observable result |
| --- | --- |
| Delete only derived views and rebuild twice | Same IDs, causation, review states and attention. Ledger records and pending inputs remain intact. |
| Restart mid-delivery or with pending work | Each accepted item survives once. Incomplete evidence stays visibly incomplete. |
| Several Workers need help | One deterministic claim per eligible session, even after reordering or retry. All requests remain distinct. |
| Auto-attach disabled | No new claim. Manual review still works. |
| Wrong Host, mismatched World or missing identity | Refuse the claim without consuming the request or changing another session. |
| Permissions change while disconnected | Recheck current policy, including at claim time. Revocation blocks a new claim. |
| A Host is already attached or the session has ended | No competing claim. Reattachment never resolves a review item. |
| Caches empty or retained history long | Same decisions cold and warm. Compare latency and repeated reads against the published branch on equivalent histories. |
| Return to a parked session | Unprefixed `ls` and `pwd` work, required `cd ../` denial holds, public CLI behavior and the later targeted turn retain continuity. |

## Sequence and boundaries

| Step | Deliverable |
| --- | --- |
| C2.1 | Trace current readers, writers and claims. Separate proven behavior, implementation gaps and missing tests. |
| [C2.2](evidence/C2-INBOX-20261221.md) | Prove inbox reconstruction and review preservation on the production read path. Correct demonstrated projection defects. |
| [C2.3](evidence/C2-CLAIMS-20261221.md) | Prove deterministic session claims and current identity and policy checks. Correct demonstrated eligibility defects. |
| [C2.4](evidence/C2-INTEGRATED-20261221.md) | Exercise restart, deletion, denial, wrong identity, parked-session continuity and performance on the combined source. |
| [C2.5](evidence/C2-DECISION-20261221.md) | Independently review the exact tested changes, resolve blocking findings and record a decision for each applicable gate. |

Keep existing Worker lifecycle, Spawn, Fork, Continue, Cancel, Inspect,
Stop, capacity, admission, registry optimizations and authority boundaries.
Retain both Codex qualification binaries at 0.156.1 and all three vendor
overrides. No UAA change, new database, background daemon, CLI redesign,
protected execution, multi-World work or dependency on cache residency.
A failure owned by another component stays visible for its owner. Never
weaken a guard, silently enable a policy or infer completion from an inbox
count to make a scenario pass.
