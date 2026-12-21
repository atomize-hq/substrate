# B4 evidence and C2 eligibility · 2026-12-21

**C2 remains on hold.** The ordinary Linux preview has accepted controls.
The [sequencing rule](../slices/README.md#sequencing-rules) also requires
closure of [B4](../slices/b4-receipt-targeted-cancel-inspect-stop.md),
which depends on [B3.2](../slices/b3-2-retained-receipt-messaging-and-lifecycle.md).
This evidence check records the outstanding decision under
[checkpoint obligation 7](../slices/tasks/ongoing-work-completion-checkpoint.md#finite-completion-obligations).
It does not issue an independent review verdict or change the slice contract.

## Source and acceptance

All subjects below are ancestors of the tested checkout. B4 landed
directly on B3.2, which landed directly on B2.2.

| Subject | What can be reused | Open question |
|---|---|---|
| E2-RM `2012bb8b5` | The November 1 R14 decision accepted the historical implementation using final review, proof and exact source correspondence. | The earlier acceptance record was missing. The November decision supplies acceptance. Do not reopen. |
| B2.2 `0e16a88b2` | [October 27 acceptance](../slices/b2-2-foreground-receipt-return.md#terminal-closure--2026-10-27) covers foreground receipt return on that Linux subject. | No new prerequisite. |
| B3.2 `1026f495f` | Landed retained receipt, messaging and lifecycle work. November covered the ordinary preview population. | The original proof, final source-bound CLEAN review and acceptance were not recovered. A later B4 test using this parent cannot supply them. |
| B4 `5e972add6` | Landed receipt-targeted inspection, cancellation and Stop controls, with later ordinary qualification. | The final review and disposition of findings, proof and acceptance tied to the landed nine-file change remain unverified. |
| L3-05 `2d76c9d6f` and L3 `1083a998b` | [Ordinary Linux acceptance](../linux-first-codex-release/VERIFICATION-20261215.md#l3-installed-product) includes the C01–C31 control evidence at its recorded scope. | The L3-05 decision expressly excludes whole B3.2/B4 historical closure and C2 eligibility. |

The September B4 archive includes earlier focused passes, adverse reviews
and broad runs that exited 101. The landed full-index binary diff from
B3.2 hashes to `59e5951e4f89f39767eb68f901c3c60ecf64cb7d1b6397f2989c0f4219594162`.
The preserved Y8zxj7 patch hashes to
`659eafef05775df79001a0bc55b7e49ead55dc047ac6e155a47d6813a7d24f66`.
The later blocked eight-path candidate omits the supervisor file present
in the landed nine. The old reviews cannot establish either a final pass
or a current product failure.

## What an acceptance decision must cover

| Owner and gate | Evidence to join to a single accepted source |
|---|---|
| B3.2 · RG-RECEIPT-02, RG-MSG-01, RG-WORKER-EXIT-01, RG-BASE-04 and durable RG-ADMISSION-01 | Exact receipt and message causation, delivery, park and exit, exact retry, interruption and restart before and after registration and transport claim. Hold capacity until durable resolution and then admit the eligible successor. |
| B4 · RG-CANCEL-01/02 | A same-turn Continue returns an active receipt. Cancel selects that exact run. Distinguish live, pending, terminal, absent, unreachable, invalid, mismatched, ambiguous and denied outcomes. Repeated terminal requests cannot send again. |
| B4 · user/tool RG-ADMISSION-01 | Inspect and cancel pending Spawn by exact issuer and participant before registration, before transport, during uncertainty and after routability or termination. Preserve denied and invalid no-effect cases. |
| B4 · RG-CLOSE-01 and RG-BASE-04 | Keep Cancel, unresolved admission and worker Stop distinct. Verify exact source and child routing, ambiguous selection refusal, unreachable-owner closeout, checked retirement and capacity. |
| B4 · cancellation portion of RG-OBS-01 | Join request, accepted run, session and World through actual tool dispatch, observation after waiter drop and durable terminal evidence. Preserve the [ledger's limits](canonical-issue-ledger.md) on component substitutions and separate D3 integration. |

The November decision distinguished ambiguous delivery from duplicate
pending targets. A valid pending identity is unique. Corrupt duplicates
fail closed. Active-target ambiguity and policy denial were assessed using
source and bounded exercised controls. Preserve those limits without
requiring an impossible valid duplicate or claiming a multiple-active
native execution.

## Current Linux checks

The isolated offline build used `98dd9817c9e787ff4b58a0a509f4fd213878df46`
with the existing Phase 1 crates diff SHA-256
`048160777335c9a8d10eb9f9b43433d02a060984132c38e9acc42682b0cacad1`.
Before the supplemental test, the crates, vendor tree, workspace manifest
and lockfile matched the canonical checkout. Rust 1.89 built the shell
library tests with the locked workspace in a private network namespace.

| Test population | Final result |
|---|---:|
| All shell library tests prefixed `b4_`, plus 21 ordinary owner and control tests | 127/127 |
| Additional admission, registration, retry, supervisor, messaging, contract and detached Stop controls | 156/156 |
| Dispatcher, toolbox, observer, waiter-drop, replay and cancellation checks | 24/24 |
| Separate November test for pending wrong issuer and policy revocation | 1/1 |

The first three groups contain 307 distinct current tests. The last used
a second private binary with the original 8,138 added bytes from the
November test patch. Its insertion point moved. The assertions were
unchanged and removing the added bytes reproduced the current source.
The fixture verified invalid target and policy refusal with no delivery
or physical state change.

The initial 127-case group recorded 126 passes and one setup failure.
Rebuilding the supplemental binary during that run unlinked the original
test executable's pathname. The runtime rejected the deleted CLI path
before the unqualified-Stop test reached dispatch. That test passed alone,
with three adjacent cases and in the complete rerun against an immutable
copy of the original executable. The competing-registration test also
records an expected losing subprocess. Its parent checked the single
winner and absence of partial authority.

These are targeted component and route checks. They do not reproduce
the full historical command inventory, an installed end-to-end native
run, a live provider session or a fresh independent review. In particular,
the current retained acceptance test uses real receipt producers and a
controlled cancellation callback. Do not infer the entire live tool and
supervisor sequence from that test alone.

## Disposition

Use a specific final proof or review receipt if one becomes available.
Otherwise the recommended decision is to authorize **present acceptance
on one frozen current source** as the basis for C2 eligibility. Record
that scope explicitly. Reuse each applicable November assertion, map the
subsequent source changes, and exercise only missing production-path joins.
Obtain an independent review of that exact subject, resolve any material
findings, then record separate B3.2 and B4 decisions in dependency order.
Preserve the original September uncertainty. No registry redesign, live
subscription traffic or protected execution is implied by that work.

## Evidence locations

Use the [checkout map](../host-world-orchestration/README.md#locations).
Private records remain local.

- Under `archive/.codex/orchestration/e3f-retained-next-20261022/evidence/task23/`,
  see `meta-acceptance-and-closure.txt`, `final-result.md`, `b32-recovery.md`
  and `b4-recovery.md`. These distinguish acceptance of the recovery work
  from acceptance of the three implementations.
- Under `archive/.codex/orchestration/linux-first-codex-release-20261105/evidence/l3-67fb4b351/`,
  see `l3-meta-final-acceptance-20261130.md`, `05-meta-final-acceptance-20261130.md`
  and `05-b4-residual-20261130/`. The latter's interim clause table must
  be read with the final C25/C28 disposition and owner assessment.
- Under `W/.codex/b4-eligibility-20261221/`, `subject` records the ancestry,
  source and executable fingerprints. `archive.sha256` identifies the private
  inputs checked here. `verification` and `evidence.sha256` cover test
  selections, first results, reruns and the private supplemental test.
