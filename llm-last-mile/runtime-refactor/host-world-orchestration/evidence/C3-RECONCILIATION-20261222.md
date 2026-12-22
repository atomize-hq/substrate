# C3.3 — One Host after competition or interruption

**Ordinary Linux · December 22, 2026** · [Product plan](../C3-RECOVERY.md) · [Continuity and permission checks](C3-RESTORATION-20261222.md)

The router can finish an interrupted recovery on its next authorized
check. A successful manual reattachment retires redundant recovery
requests. In both cases the original work stays pending for review.
Automatic attachment remains disabled by default.

## What failed and what changed

The C3.2 source left the router claim open when the sender died after
applying the transition, starting the helper or confirming startup. An
active Host previously caused an immediate return. A manual winner also
left an eligible or claimed request behind. A further test exposed a
missing receipt when only the first settlement write was durable.

- [Active Host](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L392).
  Match the original reservation and the exact applied successor to the
  current participant. Recheck permission and the live claim. Rebuild
  the [original launch plan](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L2382)
  with its saved lease and conversation. The [existing launch guard](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L625)
  decides whether to launch or join. Settlement requires confirmed startup.
- [Manual winner](../../../../crates/shell/src/execution/agents_cmd.rs#L2490).
  After successful ordinary public reattachment, [verify the accepted
  application](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L541)
  and supersede only matching local recovery requests for its predecessor.
  Compare each prior row under the authority lock. A cleanup failure
  leaves the public success intact, emits a warning and allows the next
  router check to reconcile. Manual success creates no router receipt.
- [Partial settlement](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L448).
  Match the satisfied target to the current accepted router successor.
  When its receipt is absent, check the original source, placement and
  creation times before retrying the [settlement transaction](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger.rs#L1856).
  The transaction rechecks the exact snapshot and preserves the target
  timestamp. This path cannot launch a helper.

## Evidence and limits

The [15 additional CLI cases](../../../../crates/shell/tests/agent_public_control_surface_v1.rs#L5505)
use real Start and helper processes with a scripted provider in isolated
Linux fixtures. The [test witness](../../../../crates/shell/src/execution/agent_runtime/auto_attach/tests/ordinary.rs#L526)
seeds local Blocked requests and pauses a separate router process at
specific points. A retry reopens the original selection. Each case checks
one applied owner, the original review state, no additional provider input,
a stale predecessor and an idle repeat check with an unchanged ledger.

| Case | Required observation |
| --- | --- |
| Kill after reservation, issue or transition claim | Resume the original attempt and launch once. |
| Kill after application or immediately before spawn | Preserve the applied owner and start the missing helper. |
| Kill after spawn, acceptance or settlement | No additional launch. The router receipt exists after recovery. A settled claim cannot authorize another helper. |
| Two routers | Pause one after issue. The other completes the same attempt. The stale sender stands down. |
| Manual first, after reservation or during issue | The public CLI wins, review remains pending and the router request is superseded. A sender resumed after issue cannot displace the winner. |
| Router holds the launch permit | Public reattachment fails and the router completes. |
| Permission revoked before spawn | A denied retry leaves the ledger unchanged and launches nothing. Restoring permission allows recovery. |
| Interrupted settlement | Kill after acceptance and model the first durable target write through the ledger transaction. Retry finishes the sibling and receipt with the same timestamp and preserves both reviews. |

The last case models the write boundary. Process termination occurs
outside the ledger transaction. The race cases use DirectHost and seeded
requests. The earlier World and previous Turn cases remain regression
checks. Disconnected Worker delivery, integrated recovery and performance
against C2 belong to C3.4. Independent review and formal acceptance
belong to C3.5.

## Reproduction

Base `7a6a5f1419416f21c38cc250ffc95141a150edb9` in the
[canonical checkout](../CURRENT.md#canonical-checkout). Build the workspace,
shell library tests and public control and REPL test targets locked and
offline. Run each `test_ordinary_router_` CLI parent separately in the
authenticated Linux fixture. The parent drives the ignored witness and
contender. Use the [C3.1 manifest](C3-BASELINE-20261221.csv) for the 55
shell cases and three public controls. Also run the current Host run
tests and ordinary helper envelope rejection test.

The local record is under `.codex/c3-recovery/c33/`. The `red2-*` logs
show six failures before the repairs. The `extra-partial_settlement` log
shows the remaining receipt failure before the settlement fix. The SHA-256
of `candidate.sha256`, produced with `sha256sum` over the four changed
Rust paths in Git order, is
`7db71a8058ca0b84283b87cbca0ee4a47c09fff590a83fa8fc5fc3c25eb1a103`.

**119 distinct tests passed** on the final source in the `verified-*`
logs. The 58 baseline cases include three public reattachment controls.
The 42 current Host run and envelope cases add 38 distinct checks.
All 23 router cases passed, including the 15 new cases. All 26 isolated
CLI runs used matching binaries and verified both pinned Codex 0.156.1
checksums. Workspace build and formatting passed. Shell library and test
Clippy passed with warnings denied. No full workspace test, live provider
run, installation, vendor change or UAA change was performed.

Five repeat runs on the same binaries also passed. The `repeat-*` logs
cover interruption immediately after spawn, competing routers, manual
reattachment during issue, a router holding the launch permit and partial
settlement. These repeats are excluded from the distinct count.
