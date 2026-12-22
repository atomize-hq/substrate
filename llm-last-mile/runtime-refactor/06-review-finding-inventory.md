# Review Finding Inventory

## Purpose

This is the single durable inventory for valid, non-blocking `P3` and `P4` findings discovered
while reviewing runtime-refactor packets. It is separate from
[`05-debug-regression-ledger.md`](05-debug-regression-ledger.md): `05` owns product/runtime defects,
proof gates, and regression obligations, while this file owns optional review and process debt.

This inventory is not an acceptance bypass. An entry cannot waive, downgrade, or conceal a `P1`
or `P2`, and no blocking finding may be placed here to complete the current packet.

## Priority and status

| Priority | Meaning | Completion effect |
|---|---|---|
| `P3` | Useful hardening or improvement without demonstrated failure of the selected integrated outcome | Non-blocking; retain here unless fixed safely inside the authorized packet |
| `P4` | Minor polish, naming, formatting, or consistency issue with no correctness effect | Non-blocking; retain here unless a deterministic local correction is already authorized |

Statuses are `open`, `accepted`, `scheduled`, `resolved`, or `superseded`. `accepted` means the
finding is consciously retained as non-blocking debt; it does not mean the underlying concern is
false or fixed.

## Admission and maintenance rules

1. The parent validates each finding against current authority, live repository truth, and the
   selected integrated outcome before admitting it.
2. Reviewer wording alone does not set priority. The raw review and its original verdict remain
   immutable evidence when the parent or human disposition assigns a different current priority.
3. `P1` and `P2` never enter this inventory as unresolved debt for a completed packet. They require
   remediation and closure review or a bounded non-completed stop.
4. A valid unfixed `P3` or `P4` uses one stable `RR-RF-####` ID. Rediscovery appends evidence to the
   existing row when scope, violated concern, and failure mode are the same.
5. New evidence may promote an inventory item to `P1` or `P2`. The active packet then follows the
   blocking workflow in `04`; this inventory supplies history, not a waiver.
6. A resolution records the fixing commit or artifact and the review/proof that closed it. Do not
   delete historical rows.
7. Inventory maintenance is mechanical only when it transcribes an already-dispositioned finding
   without changing priority, scope, acceptance, or contract meaning. Any such semantic change is
   material and requires review.

## Inventory

| ID | Priority | Status | Scope / packet | Summary | Evidence | Why non-blocking | Target |
|---|---|---|---|---|---|---|---|
| `RR-RF-0001` | `P3` | `accepted` | RP4 cache-only proof supervisor | Bind the reviewed controller bytes to execution rather than trusting a pathname plus earlier hash. | [`05` RP4 ledger](05-debug-regression-ledger.md#rp3rp4rp5-closeout-ledger); `/home/spenser/.cache/substrate-runtime-refactor/rp4-rp5-closeout-20260725T184536Z/rp4-attempt8-review-persistence.txt` | The affected file is bespoke cache-only orchestration, not Substrate product code or the canonical wall runner. No substitution was observed, and the focused, authenticated, canonical-wall, differential, authority, and restoration results remain independently inspectable. | Unassigned process-tooling hardening; no automatic remediation authority |
| `RR-RF-0002` | `P3` | `accepted` | RP4 cache-only proof supervisor | Fsync the parent directory after atomic manifest/result replacement before claiming crash durability. | [`05` RP4 ledger](05-debug-regression-ledger.md#rp3rp4rp5-closeout-ledger); `/home/spenser/.cache/substrate-runtime-refactor/rp4-rp5-closeout-20260725T184536Z/rp4-attempt8-review-persistence.txt` | The concern affects only crash durability of bespoke cache artifacts. The reviewed files survived and matched their recorded hashes; no product/runtime or canonical-wall result is invalidated. | Unassigned process-tooling hardening; no automatic remediation authority |
| `RR-RF-0003` | `P3` | `accepted` | RP4 cache-only proof controller | Persist the final post-persistence verdict in the controller packet rather than only in memory. | [`05` RP4 ledger](05-debug-regression-ledger.md#rp3rp4rp5-closeout-ledger); `/home/spenser/.cache/substrate-runtime-refactor/rp4-rp5-closeout-20260725T184536Z/rp4-attempt8-review-persistence.txt` | The persisted packet still contains the independently evaluable clean proof results; the omission weakens self-attestation/reporting only and does not change those results. | Unassigned process-tooling hardening; no automatic remediation authority |
| `RR-RF-0004` | `P3` | `accepted` | Review-control validator CLI | Add automated CLI-level tests for `--next-cycle supplemental_causal` with missing and supplied `--causal-evidence-ref`; current tests exercise `validate_next_cycle` directly. | Different-fresh closure review `/root/closure_review_process_calibration`; [`test_validate_review_cycle.py`](review-control/test_validate_review_cycle.py) | The closure reviewer manually verified that the CLI rejects missing causal evidence and accepts a supplied ref. Current behavior is correct; the gap affects future regression detection only. | Future review-control test hardening; no automatic remediation cycle |
| `RR-RF-0005` | `P3` | `accepted` | R4 rejected-response metadata | Rejected-response metadata still prints the older generic requirement constant while actual admission enforces the stronger protected identifier-and-CDHash requirement. | [R4 authority/security review](review-control/r3-mac-evidence-recovery-r4-review-authority-security.md); [R4 review-cycle record](review-control/r3-mac-evidence-recovery-r4-review-cycle-record.json) | It affects rejected-response diagnostic metadata only; actual XPC admission and effect paths enforce the stronger protected identity and CDHash requirement. | Future macOS response-metadata hardening; no automatic remediation authority |
| `RR-RF-0006` | `P3` | `accepted` | E3 authority-correction review | Consider a dedicated, privileged Linux inet-diag/sock-diag observation component for stronger independent cross-process listener ownership and inventory evidence; exact source at `138864a26dbc4721366c6cc8934d464d1929a189` has no such local helper. | E3 review `/root/e3_authority_review_2`; recovery disposition dated 2026-09-02 | E3 remains an unimplemented specification. Its required listener-ordering and readiness claims can be specified within the fence-named descriptor-pinned gateway authority and probe without inventing another product module or ABI. A separate observer is defense-in-depth and would expand the E3 implementation fence. | Future Linux gateway-observation hardening; requires separate admission and does not authorize E3 remediation |
| `RR-RF-0007` | `P3` | `accepted` | Linux preview L1 Task 02 config provenance fixture | An absolute `XDG_RUNTIME_DIR` that points to a missing directory takes precedence over a usable private `HOME` and can make fixture setup panic. | Task 02 implementation discovery, D02-01 (`archive/.codex/orchestration/linux-ordinary-green-meta-01a1e1ca/evidence/02-config-provenance/implementation-discovery.txt`), frozen patch `1829dc8c…7f1ec2` | The reviewer identified the case by source inspection. The valid private runtime directory used for the required Linux run reached all four original assertions, which passed. | Optional fixture robustness under a stale runtime environment |
| `RR-RF-0008` | `P3` | `accepted` | Candidate 30 ordinary retained World Turn | Add focused client tests for malformed or unrelated refusal responses and their treatment during receipt handoff. | Candidate 30 discovery review `/root/c30_exact_review`, advisory `C30-P3-01`, patch `204dc853a6e4880a00f8decb81e875563d84aaed877de1c64a5792b354e23525` | The classifier requires the exact conflict response and preserves generic handling for other cases. Authenticated stale-refusal and successful retained Turn regressions passed. | Future transport regression coverage |
| `RR-RF-0009` | `P4` | `accepted` | Host-to-World continuity CR-01 and OWNER-01 | The Host final column uses visible display timing. Run 94 showed 82.765 s vs 82.764 s for the internal final event. | [Baseline](host-world-orchestration/evidence/BASELINE.md) and private read-volume-dec02/host-result-94.json | A 1 ms endpoint gap changes rounding only. All visible times verified. | Label the display endpoint on the next timing update. |
| `RR-RF-0010` | `P3` | `resolved` | Host-to-World continuity GA-01 | Matrix wording may imply completion opt-in is already selected. | [Matrix](host-world-orchestration/ROADMAP.md) and [open decision](host-world-orchestration/DECISIONS.md) | The decision explicitly leaves opt-in open. Current observation does not change policy. | Resolved 2026-12-03 in the matrix. Verified against the open decision that observation comes first and per-dispatch opt-in remains a proposal. |
| `RR-RF-0011` | `P3` | `open` | Ordinary Linux L5.2 | A second Task launch in the same private home can fail before acceptance during overlapping work. | [Local record](linux-first-codex-release/L5-LOCAL.md#local-verification) and private `more-t2`, `t21`, `t22` | The observation concerns admission. The scheduler tests exercise accepted assignments and make no concurrent-launch claim. | Reproduce the child-home handoff separately with the deployed backend and verify failure cleanup. |
| `RR-RF-0012` | `P3` | `open` | Ordinary Linux L5.2, L52-C2 | Loss of the parked watcher after the last observer has finished and before a claim can leave work waiting for explicit recovery. | [Local record](linux-first-codex-release/L5-LOCAL.md#local-verification) and private `closure.md` | The journal retains the result. An operator can run `continue-pending` before any uncertain attempt. Automatic recovery after arbitrary process loss remains unproved. | Exercise late loss with a busy Host and evaluate bounded supervision without replay. |
| `RR-RF-0013` | `P3` | `open` | Ordinary Linux C3.5 | Rechecking a settled request adds reads and latency compared with the C2 refusal. | [Initial comparison](host-world-orchestration/evidence/C3-DELIVERY-20261222.md#performance-against-published-c2), [repeat measurements](host-world-orchestration/evidence/C3-CLOSURE-20261222.md#performance-against-published-c2), and [optimized C3 public recovery checks](host-world-orchestration/evidence/C3.6-ASSESSMENT-20261222.md#installed-release-recovery-check-cost) | Both repairs added 1,005 reads against C2. Median increases were 72.79 ms and 136.86 ms in the instrumented path. Optimized repeated CLI checks took 33.50 ms disabled, 56.43 ms settled with four notices and 113.75 ms with 23. No periodic polling. Natural settled-repeat frequency and new read counts remain unverified. | Reduce redundant reads while preserving current authority, policy, key, preparation and receipt validation. |

The E3 authority-correction reviews produced no valid unfixed `P4` observation. This transcription
does not admit or dispatch E3 and does not authorize work on `RR-RF-0006`.
