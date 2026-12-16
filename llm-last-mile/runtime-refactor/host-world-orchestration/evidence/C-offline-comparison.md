# C · Offline worker-start comparison · 2026-12-05

**Result.** The bounded experiment ran against the real readiness publisher with synthetic E2 reservation authentication. The initial scoped candidate still refused when another session's history object was missing. A follow-up test-only guard adaptation failed to compile. C remains incomplete and has no qualifying correctness or performance comparison.

## What ran

The control and scoped probes used separately generated synthetic fixtures. Both exercised genuine E2 reservation authentication and the real Registered-to-Routable operation. The scoped probe replaced the whole-session history reconstruction with selected-history authentication while retaining the physical inventory, reachability and current registry checks.

| Case | Full validator | History-scoped probe |
|---|---|---|
| Healthy fixture | Returned success. Registry bytes changed. | Returned success. Registry bytes changed. |
| Selected descriptor changed between graph resolution and final publication | Refused. Registry bytes stayed unchanged. | Refused with a selected-object commitment mismatch. Registry bytes stayed unchanged. |
| History object missing from a different session | Refused. Registry bytes stayed unchanged. | Refused because the checked root still requires every non-released indexed object to exist. The intended success assertion failed. |

The healthy case did not assert exactly one durable publication. The scoped missing-unrelated case did not separately assert unchanged registry bytes. The overall probe exited 101 on the intended-success assertion. The results are from six separate fixtures, with no matched-input outcome, full refusal matrix, or timing and scaling study. The live Spawn delay remains unattributed.

## What the attempt established

The existing admission and Fork registries check current ownership and claim uniqueness. Capacity is reserved at issuance. The final locked transition determines the single publication or cancellation outcome. Preserve ordinary E2 reservation authentication at its existing pre-publication boundary. The evidence does not establish a new same-lock E2 reauthentication requirement.

There are two separate dependencies. The current validator reconstructs unrelated history and also checks the physical object inventory for the whole authority store. Changing the history reader left the inventory check intact. The selected descriptor case showed why the final physical check cannot simply be dropped. It refused after earlier graph resolution had already succeeded. A scoped replacement needs to verify the selected dependency objects at the final publication boundary and keep the applicable current registry and conflict checks.

The follow-up attempted to carry an existing selected-object guard into the final admission transaction. Its offline build failed at an inaccessible internal transaction type. Fixing that access would still leave the earlier whole-store inventory and reachability checks to address. One attempted edit also changed non-test branch text in the disposable copy, and that file was restored byte-for-byte. The protected product checkouts were untouched. This is evidence about the tested attempts. A correctly scoped reader and final guard remain possible and unproved.

## Next decision

Authorize a bounded design for **one** readiness publication that selects the necessary object references, authenticates and rechecks them at publication, and retains current registry and conflict proofs. Use existing record and guard APIs where possible. Bring back any exact missing dependency before proposing new infrastructure. A successful matched correctness probe would be the basis for a timing comparison with the unchanged validator.

The original required-proof finding C-G1 remains open. The task returned partial results and the comparison has no acceptance or waiver. No live operations or product edits occurred.

[Comparison proposal](SYNTHESIS.md#first-cut-worker-start-comparison) · [First-cut integrity decision](../DECISIONS.md#first-cut-worker-start-integrity--2026-12-05) · Exact Task report (`archive/.codex/orchestration/host-world-v2-research-20261205/evidence/C-guard-attempt-frozen.md`) · Offline probe output (`archive/.codex/orchestration/host-world-v2-research-20261205/C-scratch/construction/run-probe-4.log`)
