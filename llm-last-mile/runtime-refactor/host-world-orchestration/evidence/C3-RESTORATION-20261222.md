# C3.2 — Restoring the original Host conversation

**Ordinary Linux · December 22, 2026** · [Product plan](../C3-RECOVERY.md) · [Original refusal](C3-ATTACH-20261221.md)

Automatic attachment stays off by default. With the router and the request
kind enabled, an eligible request can restore the saved conversation for
review. The Host becomes available without sending a prompt. The request
still needs attention. The manual path continues to reject router claims.

## What changed

The approved extension is a [separate router check in HostSessionAuthority](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/current_host_run.rs#L243).
It only accepts an input-free Attach. The [public check](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/current_host_run.rs#L230)
still requires an exact public caller with no claim. Both use the same
current run, original Start, workspace, lease, descriptor, placement,
conversation and exact application checks, including snapshot finalization.

1. A [retained notification](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L11555)
   enters the [ordinary router](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L252).
   A Host may park while the notification waits. Only the recognized
   same-caller park transition permits refresh. The configured home,
   installation, principal, session, policy, backend and World still have
   to match. An attached Host requires no action.
2. Require permission and one settled conversation before reserving
   recovery. The [source lookup](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1990)
   checks the exact predecessor revision and owner, including a conversation
   returned by an earlier Turn. The router may join its own pending claim
   while the original owner is still parked.
3. [Recheck the live claim](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L414)
   before applying the successor and in the [sender](../../../../crates/shell/src/execution/agent_runtime/control.rs#L2198),
   [receiver](../../../../crates/shell/src/execution/agent_runtime/control.rs#L2114)
   and [runtime preparation](../../../../crates/shell/src/repl/async_repl.rs#L7088).
   The ledger transaction can only join the exact reservation at these
   checks. The asserted caller selects which verification to run. It
   cannot supply permission. The inherited launch guard remains mandatory.
4. Require [accepted startup and the exact attached participant](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L2746)
   before [settling the selected claim](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L2669).
   An applied transition alone cannot establish success. An unconfirmed
   launch retains its claim. Interruption and reconciliation belong to C3.3.

## Verification boundary

The [CLI cases](../../../../crates/shell/tests/agent_public_control_surface_v1.rs#L5449)
run a real Start in a disposable Linux installation fixture with a scripted
provider. The [witness](../../../../crates/shell/src/execution/agent_runtime/auto_attach/tests/ordinary.rs)
owns the private authority home. It seeds one Blocked event with the
selected participant, revision and placement. The World cases use a
scripted World endpoint. No live provider or actual Worker message is
involved. This tests the route from the ledger through the real helper.
Delivery from a disconnected Worker remains an integration check.

| Case | Evidence |
| --- | --- |
| Original Start and World-bound Start | The helper PID matches the launch receipt. The current participant matches the receipt and the World binding is unchanged. |
| Park while observed | The witness holds an active selection through parking and calls the notification handler with that original selection. |
| Previous Turn | A retained World registration keeps the session current during an explicit Host Turn. The resulting owner differs from the Start owner and is awaiting attention. The attached Host preserves the conversation and the exact Worker reference. |
| Existing reservation | Recovery joins the router's exact reservation. There is one router intent, one attempt and one satisfied attachment. A repeat check while attached leaves the ledger unchanged. |
| Disabled or revoked | Disabled recovery leaves the authority and ledger untouched. Revoking the request permission after reservation prevents application and preserves the outstanding claim. Disabling the router after application prevents sending the plan. |
| Identity and continuity | A stale selection, substituted session, caller, obligation, claim owner, conversation, backend or World generation fails. A helper carrying a startup prompt fails. Changing the ledger owner invalidates an otherwise exact plan. Manual verification refuses the genuine router plan. |

Each successful case checks that the request is still pending with its
original review state. The scripted provider receives no additional
invocation or input. The witness reaps the specific helper after observing
the result.

**Archive boundary.** An initial trial used a settled DirectHost Turn with
no retained work. The [partition rules](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/layout.rs#L3844)
archive that session. The current selection refused it before a claim.
The retained case exercises a current session without widening archive reads.

**Fresh attachment.** The [design](../../../DESIGN-router-daemon-attach-trigger-integration.md#attach-mode-selection)
requires persisted permission for a new client. The [schema](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/schema.rs#L275)
can express `FreshAllowed`. Both [ordinary Start](../../../../crates/shell/src/execution/agents_cmd.rs#L2789)
and [permission revalidation](../../../../crates/shell/src/execution/agent_runtime/control.rs#L1756)
require continuity. The fixture checks the persisted contract for each case. Missing and ambiguous handle projections fail, and a
helper with its conversation removed is refused. A positive fresh-client
launch remains unproved. No new permission, prompt or session was created
to exercise that branch.

## Startup deadline

The first retained-Worker trial that reached launch exceeded the existing
30-second startup deadline. It timed out again when run separately from
the other checks. The router returned an unconfirmed outcome. The test did
not establish what would have happened after the deadline.

Every comparison around gateway admission was repeating the inventory
and account checks for both roles. The router now runs those checks at
selection, planning, before applying, immediately before spawn and on
guarded receipt. Each helper comparison still checks current authority,
the effective policy and its snapshot, exact claim and original conversation.
The startup deadline, launch guard and snapshot finalizers are unchanged.
The two corrected debug runs took 79.40 and 81.88 seconds, including Start,
registration, Turn, recovery, verification and teardown. Only helper
readiness is subject to the 30-second deadline. This is a functional
result. The performance comparison still requires equivalent histories
and optimized builds.

## Reproduction and remaining gates

Base `ddbcde6dbd23f773ebb83d0ccab1b742bb0fef1c` in the
[canonical checkout](../CURRENT.md#canonical-checkout). Build the workspace
and the shell library and public CLI test targets with Cargo locked and
offline. Run the eight `test_ordinary_router_` parents individually in the
authenticated Linux fixture. Each parent starts the ignored witness over
a pipe. The witness cannot run on its own. Use the
[baseline manifest](C3-BASELINE-20261221.csv) for the 55 exact shell
regressions and three public reattachment controls.

**104 distinct tests passed.** All eight router cases and three public
controls ran against matching binaries. The 55 exact shell regressions
passed. The current Host run suite plus the helper envelope test passed
42 cases, four of which already appear in the baseline. Both Codex
0.156.1 checksums matched. The offline workspace build, workspace
formatting check and shell library and test Clippy with warnings denied
passed. No full workspace test or live provider run was performed.

The local record is under `.codex/c3-recovery/router/`. The
`bounded-*` logs cover the final source. Both `repeat-*` checks passed
with the same binaries for the prior Turn and parked observer. The `final-restores_successor`
and `standalone-restores_successor` logs record the earlier timeouts.
The SHA-256 of `candidate.sha256`, the output of `sha256sum`
over the eight changed Rust paths in Git path order, is
`525b0b6e84032c85822ef0c9529e7e68725c25413c1bbc12c93990b1c50ce217`.

C3.3 still needs competing routers, manual races and process interruption.
C3.4 covers delivery, recovery and performance against C2. C3.5 owns
independent review and formal acceptance. No change to the 384 KiB cache,
authority schema, vendor overrides, qualification binaries or UAA.
