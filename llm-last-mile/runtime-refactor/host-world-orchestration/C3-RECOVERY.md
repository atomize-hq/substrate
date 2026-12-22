# C3 — Bringing the Host back after a disconnect

**Ordinary Linux · Product plan agreed December 21, 2026.**
[C2](evidence/C2-DECISION-20261221.md) established when a session can
reserve one recovery attempt. C3 should use that reservation to restore
one authorized Host, record the outcome and stop. Automatic attachment
remains off by default. The [C3.2 verification](evidence/C3-RESTORATION-20261222.md)
covers the opt-in continuity path. [C3.3](evidence/C3-RECONCILIATION-20261222.md)
covers competing owners and interrupted recovery.
[C3.4](evidence/C3-INTEGRATED-20261222.md) found a gap when the REPL
exits before a retained Worker delivers its request. The
[repaired REPL](evidence/C3-DELIVERY-20261222.md) waits for those
results after parking. The [initial C3.5 assessment](evidence/C3-REVIEW-20261222.md)
also found missed requests before parking and interrupted settlements.
The user approved the ledger and receipt extension. The
[closure assessment](evidence/C3-CLOSURE-20261222.md) accepts ordinary
Linux source at `717ee8ce8` for both orders of arrival and the
one-session `agent recover-attach` command.

## What you should experience

You delegate a feature, a test investigation and a code review to three
Workers in one World. You close your terminal. The Workers can continue
under their existing permissions. While you are away, the feature finishes,
the investigator hits a blocker and the reviewer needs approval.

| What happens | Expected result |
| --- | --- |
| The feature finishes | Its result goes to the inbox. Routine success alone leaves the Host parked under the default settings. |
| The blocker arrives | If automatic recovery and this request kind are allowed, the router can use one claim for the disconnected session. |
| The approval arrives | The Host can review both requests independently. The approval does not start another Host while recovery is in progress. |
| Recovery succeeds | One Host owns the original orchestration session and World. Its inbox contains the result, blocker and approval with their separate histories. The approval still needs a decision. |
| You reconnect manually | Manual and automatic recovery agree on the current owner. The losing route stands down without launching another Host. |
| Recovery is disabled, denied or uncertain | The work remains available for authorized manual review. A reason explains why the Host could not be restored or why the outcome is still unknown. |

Coming back must preserve Worker identities, receipts, execution history,
World bindings, acknowledged items and earlier decisions. A Host can be
available for review without sending a message to a model.

## Three decisions with different permissions

| Decision | What it authorizes |
| --- | --- |
| [C2 eligibility](C2-RECOVERY.md) | Select one eligible request to reserve recovery for this session. The other requests keep their identities and review states. |
| [C3 restoration](../slices/c3-router-ownership-restoration.md) | Recheck permission and identity, obtain the authorized Host transition, attach the client, verify the owner and record the outcome. |
| [Host continuation](DECISIONS.md#automatic-host-continuation-for-ordinary-linux) | Separate policy decides whether another model turn is allowed. Inbox only stays the default. Attention, failure, every completion, Host-directed behavior and batching keep their existing rules. |

Keep [automatic attachment disabled by default](../../../docs/CONFIGURATION.md#L100).
Both `workflow.router.enabled` and the applicable request permission must
allow it. A blocker, approval, follow-up or Fork request carries no power
to grant itself permission. Recheck effective policy when recovery runs.

The router cannot submit or replay a prompt, start inference, approve,
answer, resolve a review, Spawn, Fork, Continue, Cancel or Stop Worker
work. It cannot treat a Worker message as a Host instruction. Any later
action goes through its existing owner and checks.

## How recovery should work

1. **Find the right session.** Use durable local requests and the exact
   session, Host, World generation and backend. A missed notification or
   a restart must leave the request recoverable. Recovery must work without an
   always-running model client or a new permanent daemon.
2. **Preserve the conversation when possible.** Prefer the original Codex
   thread when the saved selection is valid and permitted. A fresh client
   is possible only when there is no valid continuity route and the saved
   attachment contract independently permits one. Keep the same
   orchestration session. Report which mode was used. An inconclusive
   continuity check cannot justify silently switching to a fresh client.
3. **Establish one owner.** A claim reserves an attempt. Only
   [HostSessionAuthority](../contracts/host-execution-episode-v1.md)
   can authorize the change of owner. A helper process, a ready socket or
   an old Host returning cannot establish ownership by itself.
4. **Finish or reconcile.** Check the authoritative owner before recording
   success. Close redundant recovery attempts without closing the requests.
   If recovery breaks halfway through, find out which steps took effect
   before doing anything again. Preserve uncertainty if the evidence is
   insufficient. Unread requests alone must never cause a launch loop.
5. **Explain the outcome.** Reuse existing records and traces to identify
   the trigger, session, related requests, mode, backend, verified owner
   and reason for success, refusal, cancellation or uncertainty. Preserve
   enough information to tell whether manual recovery won. Keep prompt
   bodies, credentials and private launch material out of diagnostics.

## Sequence and expected proof

| Step | Deliverable |
| --- | --- |
| [C3.1](evidence/C3-INVENTORY-20261221.md) | Map the existing trigger, claim, manual path, authority transition, helper and settlement. Separate reusable evidence from missing behavior and missing proof. |
| [C3.2](evidence/C3-RESTORATION-20261222.md) | Exercise the ordinary Linux path under explicit opt-in. Establish the current session and authorized successor before launch. Prove continuity, permitted fresh attachment and refusal without a prompt or Worker action. |
| [C3.3](evidence/C3-RECONCILIATION-20261222.md) | Race two routers and manual reattachment. Interrupt before and after the ownership change, launch and settlement. Prove retries converge and a stale Host cannot take over. |
| [C3.4](evidence/C3-INTEGRATED-20261222.md) | Exercise disconnected sessions end to end. Verify the original inbox, policy revocation, manual recovery and an idle router after settlement. Compare enabled, disabled and already satisfied cases with the published C2 source on equivalent histories. |
| [C3.5](evidence/C3-CLOSURE-20261222.md) | Independently review the exact tested changes, resolve blocking findings and decide each applicable regression gate. Record the production paths and remaining limits. |

The [C3 row](../slices/c3-router-ownership-restoration.md),
[router design](../../DESIGN-router-daemon-attach-trigger-integration.md)
and [regression ledger](../evidence/canonical-issue-ledger.md) govern
acceptance. Require one outcome per claim and safe manual coexistence
(`RG-ATTACH-01`), ownership restoration only (`RG-ATTACH-02`) and
authoritative ownership despite stale or orphaned helpers (`RG-AUTH-01`,
C3 scope).

Preserve the [384 KiB cache and fresh validation checks](evidence/REGISTRY-COMBINED-CACHE-20261221.md),
cold-cache correctness, existing Worker controls, capacity and admission.
Keep both Codex qualification binaries at 0.156.1, the three vendor
overrides and the current Unified Agent API (UAA). Protected execution,
multi-World implementation, unrelated policy work and other platforms
remain separate.
