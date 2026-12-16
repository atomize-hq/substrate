# C · Ordinary Spawn callback source check · 2026-12-06

**One candidate.** In `authenticate_ordinary_member_launch_source_v1`, resolve the retained worker cap and authenticate its full canonical E2 commitment using one existing guarded registry transaction. Both operations already read the same registry and keys in separate transactions, and both validate the selected commitment. Use the registry and commitment checks already present in those two functions. Preserve the full registry and graph validation, compatibility and refusal outcomes, and the separate selected admission and R0 ancestry joins. This is a source-supported candidate. Its runtime improvement and equivalence remain unmeasured.

## Why this cut

The ordinary home callback invokes `OrdinaryWorldEffectContextV1::revalidate_for_effect` once. Its initial live-bootstrap path evaluates the current Execute admission from `current_world_parent_policy`, observes and verifies current World custody, then evaluates the admission again through `revalidate_for_effect` after that observation. The two evaluations bracket the custody operation. Reuse would need to account for current policy, account, authority and admission changes during that interval. The earlier initial-Fork fix removed an outer check already covered by the Fork source join. The ordinary path does not have that same redundant wrapper. [Prior Fork correction](FORK-TIMING-20261204.md)

Inside either full evaluation the exact cap lookup and immutable commitment authentication reopen the E2 store separately. This is a smaller boundary than reusing a current effect across custody. Orca and Temporal informed checking the exact current claim inside its owner’s transaction. The inspected Codex path informed keeping the reservation and exact registration evidence distinct. Reuse the current E2 transaction and Substrate test seam. [A1 current authority patterns](A1-state.md#candidate-question-unsafe-transfer-and-smallest-discriminator) · [A2 lifecycle pattern](A2-harness.md#implication-for-b-and-discriminating-test)

## Evidence and limits

- The pinned disposable V3 source has the callback at `crates/world-service/src/member_runtime.rs:1686`, the before/after custody join at `crates/world-service/src/service.rs:963`, and both live-bootstrap evaluations at `crates/shell/src/execution/orchestrator_world_dispatch.rs:7803` and `:7836`.
- The cap lookup, commitment read and caller are in `crates/shell/src/execution/agent_runtime/dispatch_policy_commitment.rs:4935`, `:5068` and `:5615`. The indexed graph reported one direct caller and low risk. The pinned source also has the initial-Fork source caller at `orchestrator_world_dispatch.rs:5618`. The candidate needs an ordinary Spawn scope and the pinned source governs coverage.
- Ran the existing `test_ordinary_nonempty_spawn_routing_patch_mints_real_attestation` from C's hash-verified retained test binary in private synthetic scratch state. It passed. It exercises fresh Execute admission and checks that changed linkage is refused. The existing `missing_and_hash_invalid_legacy_caps_fail_typed_without_parent_reconstruction` test also passed from the same binary. Together they provide the healthy and refusal baseline. Equivalence and savings from a combined read remain unmeasured.
- Five saved ordinary callback intervals totaled about 117 seconds in combined effect/source validation. No retained subphase measurements attribute that time to the two E2 transactions. The older 4/32 readiness benchmark remains parked. No new build, service run or performance measurement was used. [Saved Spawn trace](ARCHITECTURE-INVESTIGATION-20261204.md#1-admission-and-readiness-latency)

If pursuing this candidate, make one bounded offline comparison using that existing test seam and the unchanged implementation as control. Show exact healthy results and integrity refusals, unchanged durable state, and one fewer guarded E2 transaction per affected evaluation. Measure its absolute cost before deciding whether to integrate. The full 4/32 history fixture is unnecessary for this narrower question.

A read-only host check during this pass showed 6.2 GiB available memory and 4 KiB free swap. A new shell test build needs a better build window.

## Completed paired E2 comparison

The corrected offline optimized test binary passed both existing tests and two additional graph/key checks. The combined FreshSpawn path was exercised, the observed outcomes matched and the tested synthetic authority tree was unchanged. In each of the eight healthy timed pairs, the full path entered two guarded E2 transactions and the combined path entered one.

The baseline median was 3.229 ms and the combined median was 5.924 ms. The median paired difference was 2.734 ms slower for the combined path. The second arm was faster in all eight pairs, so the timing establishes neither a reliable saving nor a reliable slowdown. The experiment measured only the inner E2 operation and does not attribute the saved callback delay.

Record the one-transaction reduction and park the change as a performance candidate. Keep the planned 4/32 readiness comparison separate and wait for a valid matched fixture. The monitored run produced no integration or live qualification.

The frozen private run report has SHA-256 `2408dc6059db7f7dc52fcfb57198beca40bfd7c3094616d2cf85d1fc8b0d628c`.
