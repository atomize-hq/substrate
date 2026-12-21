# C2.1 — Ordinary Linux recovery inventory

**December 21, 2026 · Source and existing proof only.** The
[product plan](../C2-RECOVERY.md) describes the experience to preserve.
Start C2.2 with a cold read of the existing public World inbox. It already
checks individual notices against receipts. The main unanswered question
is whether the *entire expected set* survives an interruption and rebuild.

## Scope and evidence

- Canonical checkout `/home/spenser/__Active_code/substrate`, branch
  `feat/internal-host-orchestrator-world-dispatch-bootstrap`, commit
  `c7dcfd5eb8a553ecbbf9eebb202a6030f32c54e6`, tree
  `f2d089216d14eba74375aea2a0148ec859514101`. This includes the
  [accepted B3.2/B4 source](../../evidence/b32-b4-present-decision-20261221.md)
  at `3635306fd` and the subsequent equivalent Continue guard simplification.
- The [C2 row](../../slices/c2-inbox-and-auto-attach-projections.md),
  [projection responsibilities](../../seams/obligations-and-host-re-engagement.md),
  [C1 invariant](../../b3-1-c1/architecture.md#6-obligations-are-event-derived-canonical-truth)
  and [regression ledger](../../evidence/canonical-issue-ledger.md) control.
  Reuse A1, A2, A3, C1 and the B4 dependency chain. Preserve the difference
  between an empty, complete result and an incomplete observation.
- Cross-checked GitNexus callers against the Rust source. Verified the
  published commit, tree and crate checksums against the local publication
  record. Matched [18 selected tests](#reused-test-evidence) to passing log
  entries. No new runtime exercise, independent review or gate decision
  occurred in this inventory.

## What feeds the inbox

| Path | What the source establishes | What still needs proof |
| --- | --- | --- |
| [Ledger reconciliation](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger.rs#L2192) | C1 joins acceptance and supervisor evidence. [Worker classification](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger.rs#L2813) gives retained events stable IDs and records attention, source, causation and World identity. [Checked exits](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L530) produce separate completion, result or failure notices. | Compare with the ledger's exact expected IDs and review states across interrupted delivery. A progress frame or unverified exit cannot supply a missing notice. |
| [Ordinary CLI](../../../../crates/shell/src/execution/agents_cmd.rs#L692) | Selection and permission checks surround [read_inbox](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L46). It [lists obligations](../../../../crates/shell/src/execution/agent_runtime/state_store.rs#L3734), authenticates the session, World, Host lineage, backend, receipt and event, checks inspection rights and verifies the source before returning. JSON includes review state. | The obligations are listed before the inspection snapshot. Exercise a concurrent arrival or resolution. Show a coherent result or explicit refusal and retry. Do not assume checking each returned row proves completeness. |
| [Which notices appear](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L417) | The ordinary list includes checked terminal notices, attention-bearing questions, approvals and blockers, and Fork requests or recommendations with typed intent. Exact-ID reply validation can also find closed questions and approvals. [Typed replies](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L156) and [Fork checks](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/completion.rs#L313) share the reader. | Preserve exact retry and closed dispositions even when closed items leave the active list. No general review history, new acknowledgment command or additional notice producer is implied. The broader design's alerts and escalations do not automatically qualify for this World reader. |
| [Compatibility reads](../../../../crates/shell/src/execution/agent_runtime/compatibility.rs#L127) | The store combines legacy and materialized obligations and rejects duplicate IDs. The [session summary](../../../../crates/shell/src/execution/agent_runtime/compatibility.rs#L273) raises a stored pending count when necessary. A stale high value can remain. | Seed counts above and below the ledger result. Derive attention from unresolved attention-bearing obligations. A summary cannot replace the Host session authority's settled state or a Worker's distinct lifecycle state. |
| [Legacy inbox items](../../../../crates/shell/src/execution/agent_runtime/state_store.rs#L13269) | The older format collapses several kinds and review states. For instance, a resolved approval can display as acknowledged. [Legacy acknowledgment and dismissal](../../../../crates/shell/src/execution/agent_runtime/state_store.rs#L12799) modify an item. The ordinary CLI reads obligations directly. | This is a lossy compatibility view. Never reconstruct review state from it. Verify unread, acknowledged, resolved and dismissed ledger records separately, including an acknowledged blocker that still requires attention. |
| [Pending Host input](../../../../crates/shell/src/execution/host_inbox_materialization.rs#L80) | A [legacy transaction](../../../../crates/shell/src/execution/agent_runtime/state_store.rs#L10667) handles incoming records, local targeting, retries and materialization. The [direct Host source](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger/direct_host_inbox.rs#L169) has a separate history and receipts. Its typed request publisher is marked as unwired in production. | Preserve both sources and any pending input. Test late session arrival, repeated delivery and conflicting identity. An orphan or unknown source cannot be treated as a successful empty inbox. |

**Deletion boundary.** Only discard verified derived copies in a disposable
fixture. The public reader can operate without a persisted display row.
Where no disposable row exists, start a fresh process without one. Preserve
pending inputs, ledger records, receipts, journals, authority roots and
settlements. Missing or damaged authoritative evidence is a separate denial
test. It cannot be repaired by the projection.

## How a session could receive a claim

1. **Ordinary Linux stops early.** A [retained turn](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L12213)
   can schedule [ordinary discovery](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L11531).
   Its [entrypoint](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L245)
   explicitly refuses before checking the current run or changing the ledger.
   Keep this refusal intact. Passing helper tests cannot establish ordinary
   adoption. C2 needs a separately testable eligibility decision with
   authenticated inputs and no launch. C3 owns actual restoration.
2. **Reusable mechanics exist.** [Candidate selection](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L829)
   checks the router and kind policy. Priority is approval, blocker, Fork
   request, then follow-up, with time and ID breaking ties. Only these
   four kinds are supported here. The [ledger transaction](../../../../crates/shell/src/execution/agent_runtime/obligation_ledger.rs#L1631)
   verifies the authority binding and exact snapshot, rejects competing
   claims and joins an existing claim by the same owner. Test permutations,
   two claimants, separate sessions and restart using fresh authenticated
   state. A retry must leave the attempt count unchanged.
3. **Check when the claim is written.** The
   [other discovery path](../../../../crates/shell/src/execution/orchestrator_world_dispatch.rs#L13000)
   uses [session execution](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L375).
   The [authority-backed selector](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L1168)
   can fall back to a candidate without the policy filter. The ledger
   can record a claim before the [later policy and local Host checks](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L502).
   [Policy lookup failure](../../../../crates/shell/src/execution/agent_runtime/auto_attach.rs#L655)
   also reaches claim handling. The legacy path separately checks Host
   targeting before claim. These checks concern the order of writes in
   the helper. Ordinary discovery still refuses the operation.
4. **C2.3 test.** Inspect the durable writes between selection
   and settlement. With all kinds denied, policy unreadable or revoked,
   a foreign target, mismatched World or an attached or terminal session,
   require zero new claims and attempts, intact review state and no
   launch. Include one denied high-priority request alongside a permitted
   sibling. Check valid existing claims separately from new claims.
   Preserve legitimate failure diagnostics. Never enable the older
   launcher to demonstrate success.

## Proof still needed

| Gate | Next controlled observation | Limit |
| --- | --- | --- |
| RG-OBL-02 · C2.2 | Use the [three-Worker example](../C2-RECOVERY.md#when-you-come-back). Capture expected IDs, event references, dispositions and attention independently of the CLI. Compare two fresh reads before and after loss of derived views. Repeat after acknowledgment, resolution, dismissal and a new arrival. Include a different session, stale counts, incomplete evidence and an authentically empty set. | Check the actual CLI and ledger side by side. No duplicate, reopened or missing pending item, unrequested write, approval, inference or replay. Keep exact-ID reply and Fork checks green. |
| RG-ATTACH-01 · C2.3 | Run the selection and denial cases above against one consistent session snapshot. Verify that a restart and competing readers converge on at most one eligible claim without losing siblings. | Stop at the claim boundary. Router launch, settlement and manual reattach races belong to C3. |
| RG-BASE-03 · C2.4 | On the public Linux path park a Host, run unprefixed `ls` and `pwd`, verify the required `cd ../` denial, then target the Host again. Compare original and resumed session and UAA identifiers, accepted input count and CLI output. | [A3's differential evidence](../../evidence/baseline-behaviors-and-smoke-scenarios.md#a3-scoped-rg-base-03-disposition) left this full gate open. The [parked routing test](../../../../crates/shell/tests/repl_world_first_routing_v1.rs#L9106) was ignored in the published suite. Its implicit PTY check alone would still leave the command and cage clauses open. |
| Performance · C2.4 | Compare the published baseline and candidate with identical short and long histories, cold and warm. Measure elapsed inbox and claim time and repeated receipt and journal reads. | Preserve the [384 KiB cache and validation guarantees](REGISTRY-COMBINED-CACHE-20261221.md). Measure the inbox separately from Fork and Stop. |

## Reused test evidence

The local publication record is `.codex/publish-b32-b4-BAU4c9lb/`.
Match `commit-7`, `tree-7` and the crate entries in `final.sha256`.
For each name below the verified partition in
`ordinary/substrate_shell-c4c70d49d0d28789.json` has one matching
`... ok` in its partition log. These are selected prior passes.
The separate `ordinary/repl_world_first_routing_v1-76f7369cf044d48d.log`
records the ignored parked case. The [earlier Worker Fork exercise](CAPACITY-20261220.md#isolated-subscription-qualification)
also observed one request in the inbox and its later resolution on its own build.

```text
b21_retained_materializes_attention_obligation_before_terminal_cut_and_replay_is_noop
checked_world_terminal_projects_one_passive_completion_for_each_family
approval_response_closeout_marks_dismissed_review_state_for_deny
clarification_response_closeout_marks_follow_up_obligation_resolved
satisfied_attach_state_does_not_resolve_pending_obligation
successor_resume_complete_cut_with_unresolved_attention_advances_to_awaiting_attention
start_attention_rejects_a_noncanonical_materialization_cut
host_inbox_state_store_materialization_is_serialized_for_concurrent_repeat_runs
host_inbox_state_store_keeps_missing_session_records_pending_for_later_retry
test_direct_host_inbox_receipt_orphan_is_not_arrival
claim_session_auto_attach_coalesces_to_one_claim_and_persists_metadata
select_policy_eligible_attach_candidate_skips_denied_higher_priority_sibling
execute_router_auto_attach_for_eligible_sessions_resolves_policy_per_candidate_workspace
execute_session_auto_attach_fails_closed_before_launch_when_router_policy_is_disabled
execute_session_auto_attach_fails_closed_before_launch_when_target_host_is_foreign
post_hsa_auto_attach_claim_and_failure_settlement_are_exact_and_convergent
auto_attach_exact_retry_and_restart_join_one_applied_intent
claim_session_auto_attach_fails_closed_when_multiple_claims_exist
```

## Implementation and review boundary

Run the reconstruction test before proposing a product edit. If the
existing path passes, keep it and add regression coverage. The slice names `agent_runtime/{host_inbox,obligation_ledger,auto_attach,state_store}.rs`,
`execution/host_inbox_materialization.rs` and projection tests. The live
ordinary reader is in the child file `obligation_ledger/completion.rs`.
Record that discrepancy before any edit there. Treat callers, compatibility,
Host session authority, policy, supervisor, dispatch and provider code as
context. An out-of-scope defect needs its existing owner. Keep the
activated-store writer guard and the original continuity failure visible.

For C2.5 bind the code, tests, fixture identities and results to one Git
tree or base plus hashed delta. Review reconstruction and continuity, then
claim safety and policy against that same subject. Apply the
[review contract](../../contracts/development-review-and-remediation-contract.md)
and [closeout minimum](../../slices/README.md#slice-closeout-minimum).
Use one discovery cycle, consolidated blocking fixes if needed, fresh
focused closure and at most two supplemental cycles for directly caused
or exposed blockers. Record any review in
`.codex/c2-recovery/review-cycle.json` and validate it. Stop on a clean
review or unresolved scope, proof or budget limits. Only the tested,
reviewed production paths qualify for promotion.
