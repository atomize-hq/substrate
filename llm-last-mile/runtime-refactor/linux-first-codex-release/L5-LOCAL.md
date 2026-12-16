# Ordinary Codex on Linux · local preview review

**L5.1 passed local source review on December 16, 2026.**
The [ownership repair](#l51-ownership-handoff) addresses L5-R1 for graceful exit.
The [ordinary Linux preview](ROADMAP.md#l5--preview-documentation-landing-and-publication)
remains on hold for automatic Host continuation and final qualification.

## L5.1 ownership handoff

**Verified locally on December 16.** The [exit handler](../../../crates/shell/src/repl/authority_stop.rs)
now parks an idle Host with outstanding workers only after it verifies the
current owner, completed native turn, resumable identity and bound World.
Interactive exit stays connected if those checks fail. With workers already
settled, normal exit retains the checked Host Stop path.

The [recovery tests](../../../crates/shell/tests/repl_world_first_routing_v1.rs)
use isolated homes, a real Linux World service, PTY, cgroups and public
commands with simulated native backends and gateway responses. They reproduced
the old stranded `ActiveAttached` state before the repair. They now cover the
following outcomes.

- Reattach refuses to displace the original connected owner. After parking,
  competing reattachments produce one accepted successor with no prompt.
  A caller that loses the reply after acceptance can retry without replay.
- The original receipts and worker registration survive. A distinct follow-up
  uses the same worker history and cgroup. An exit requested during accepted
  work can queue behind that work. The native attempt runs once. This does
  not establish recovery after an arbitrary process kill.
- Both initial Stop policies cover idle workers and exit requested during work.
  Denial admits no worker Stop. Host Stop returns `retained_workers_pending`
  and preserves ownership. When current policy permits a fresh Stop, the
  successor receives an acknowledgment bound to the original registration
  and worker capability. Host Stop reaches terminal state, retires the original
  World and tolerates retry. No case authorizes cleanup while denial persists.

**Evidence.** Product commit `91ac8b8368e3e31a5c6a17936d83253b9b6b4474`, tree `a23e292361585a36ea9a30d62f52b9b406c850de`, based on `77200fc30`.
The private record under `.codex/l51-local/` uses SHA-256 over the hexadecimal
Git tree ID followed by a newline. `cycle.json` links the independent review
rounds. The first review identified a missing cleanup check after a denial
and a Fork fixture that never completed its Host turn. The follow-up
distinguished current Stop permission from immutable worker capabilities.
The final review found no blocking issues. The local log and binary manifest `verification.sha256` has SHA-256
`f28d4f74ef17fdd5cd8f6b2960a68e0866adb457652b988945634b660df8b365`.

| Check | Local result |
| --- | --- |
| Locked offline build, workspace formatting and Clippy with warnings denied | Passed. Both changed API doc tests compiled. |
| REPL and public controls | 8 and 6 passed, including stale ownership, Fork child continuation and settled exit. See `repl-rc3` and `public-rc3`. |
| Focused authority, control and Stop tests | 368 passed, 4 ignored in `units-rc`. The earlier `ut1` run also exercised the previously deferred protected positive `e3_e_selected_inventory_uses_distinct_roots_and_exact_shadow`. It failed with `UnsupportedConfiguration` and remains deferred. |
| World retirement and service drain | 2 World tests and 1 service test passed in `wtests` and `stests`. |
| Private diagnostics | Active World doctor reported success. Shim doctor and health exited zero but lacked passive World and dependency evidence in `doctor-rc2`. |

The handoff tests exercised one live World at a time. Unit tests checked
that retirement requires the exact owner and cgroup birth evidence. The
integration tests did not check a second live World during retirement.

The private runners `gates`, `check` and `unit` record the commands, selected
cases and isolation settings. Use a new log suffix for reruns to preserve
the evidence above. This is focused source verification. The original installed and account
results below remain tied to their earlier product. L5.3 must recheck the
delivered build, including the developer suite, real provider, diagnostics
and cleanup. Historical stranded sessions remain untouched.

## Original candidate and findings

**Original candidate.** Source installation on x86-64 Manjaro
with systemd, Rust 1.89.0 and provisioned Codex CLI 0.156.1. The installed
revision is `5f353d279c3a335a8da9857aacf346dfbfe5972b` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`. The earlier
developer run, installation and live calls are separate observations. Only
documentation changed between the tested product at `a3259b73c` and that installation.

Use the [source install](../../../docs/INSTALLATION.md#ordinary-codex-preview-on-linux),
[workspace settings](../../../docs/CONFIGURATION.md#ordinary-codex-workspace),
[control matrix](../../../docs/USAGE.md#ordinary-codex-controls-on-linux)
and [World exit contract](../../../docs/WORLD.md#ordinary-codex-session-lifetime).
The [README](../../../README.md#ordinary-codex-preview-on-linux) distinguishes
this checkout from published bundles. No push, hosted CI, merge, tag or public
release was performed. These results do not qualify other targets, protected
E3-F execution, Collider adoption or the full runtime refactor.

## What carries forward

| Area | Evidence on the delivered path | Limit |
| --- | --- | --- |
| Developer checks | [L1](../evidence/l1-540938d9f/README.md) and [canonical checks](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md#validation-on-the-canonical-product). Reconciled 5,000 unique cases across 184 targets against the result ledger. All four required refusal tests passed. | 4,897 passes, 16 benchmark smokes, 84 ignored and three named protected positives deferred. The original unseparated failure remains recorded. |
| Install and runtime | [L2](../evidence/l2-67fb4b351/README.md) followed by the [full developer install](VERIFICATION-20261215.md#installation-and-cleanup). Rechecked six installed Substrate artifacts against release outputs, all 25 shim targets and both workspace examples. | Fresh home. Passive health lacked World evidence and installer policy skipped the optional Gateway smoke. The live sessions exercised the configured Gateway. |
| Catalog, workspace and preflight | [L3 combined acceptance](VERIFICATION-20261215.md#l3-installed-product) at `1083a998b`. Catalog implementation unchanged. Workspace open, admission and config file link counts now use the native Linux type, unchanged in width on this target. Current tests include failed refresh retention, nonmutating cache status, approved initialization and refusal. Both fresh workspaces published their owners. | Keep L3's source, host and guest proof separate. The ignored installed catalog and private authority tests were not rerun as part of the standard suite. |
| Dispatch, policy and identity | [Consolidated changes](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md#how-the-product-was-assembled), [cache checks](../host-world-orchestration/evidence/PARSING-CACHE-20261215.md) and [live workload](VERIFICATION-20261215.md#installation-and-cleanup). All 12 exact continuations matched accepted work, answer, ledger and inbox obligation. | Receipts and admission checks still apply. Preserve failures and unknowns without replay. No automatic wake on routine completion. |
| Gateway and native completion | [L4 local decision](L4-CLOSEOUT.md) covers the response handling fix, later managed settings and end-to-end delivery through the installed Host. | Upstream retry and charge counts remain unknown. Startup metadata warnings occurred. A successful turn is separate from worker shutdown. |

## Exit and ownership

The L3 control ledger covers ordinary lifecycle behavior at its recorded
endpoint. The later change at `e075e59a6` added a checked Host Stop on normal
REPL exit. These observations predate the [L5.1 repair](#l51-ownership-handoff).

- **Settled workers.** The authenticated REPL follow-up test and terminal-drain
  test passed. All four real sessions confirmed worker Stop before exit, then
  recorded terminal Host Stop, World retirement and removal of their own cgroups.
- **Outstanding worker, including denied Stop.** The
  [retained continuation fixture](../../../crates/shell/tests/repl_world_first_routing_v1.rs)
  ran both the typed-submit and aliased-backend cases. The typed-submit policy
  allows Spawn and Fork only. With a retained registration, both fixtures
  preserved its history and `ActiveAttached` posture without a Host Stop
  transaction. These are controlled fixtures with a simulated Host.
- **Recovery boundary.** [Exit handling](../../../crates/shell/src/repl/authority_stop.rs)
  warns and returns before Host Stop. [Successor issuance](../../../crates/shell/src/execution/agent_runtime/host_session_authority/transition.rs)
  requires `ParkedResumable`, `DetachedReconciled`, `AwaitingAttention` or
  `StaleRecoverable`. The observed post-exit posture is ineligible. A successful
  public reattach test for an eligible session does not demonstrate handoff
  here. No live outstanding-worker recovery or eventual cleanup is claimed.
  Keep the owner connected until authorized settlement. Before supporting that
  exit path, prove one successor, the original worker and receipts, no repeated
  prompt, and eventual Stop and retirement under both Stop policies.

## Required repair

The December 16 independent review found **L5-R1** on tree
`1d094694d6526134903f6739bc3f9d2b5047755f`. The following requirements describe the
original finding. The source fix and its verification are recorded
[above](#l51-ownership-handoff). The private `l5-cycle.json` and `l5-discovery.md` preserve the
review, with subject SHA-256
`554e90bffaa4b2775175315da2a3d37469d274ed9d65cccad2b2b62c9e3b2f6a`.

The [durable session contract](../../23-host-orchestrator-durable-session-and-parked-resumable-ownership.md#acceptance-criteria)
requires an eligible parked session to retain its work. At the time of the finding, the
[REPL parking helper](../../../crates/shell/src/repl/async_repl.rs) persisted
runtime snapshots. Changing the shutdown mode alone does not demonstrate a
settled, owner-bound continuation in the [public reattach path](../../../crates/shell/src/execution/agents_cmd.rs).
Allowing a second owner to take over an attached session would violate the
ownership check. A valid repair changes durable authority and requires a
separate review of the ownership transition under the
[review contract](../contracts/development-review-and-remediation-contract.md#bounded-review-cycles).

1. Reproduce exit with an idle retained worker and with active work in isolated
   ordinary fixtures. Include policy allowing and denying worker Stop. Preserve
   existing sessions and never infer Stop permission from exit.
2. Bind detachment to the exact current owner, checked continuation and World.
   Preserve pending obligations and worker identity. Exercise stale ownership,
   competing reattach, an interrupted handoff and retry without replay.
3. Reattach once without submitting a prompt, then prove authorized continuation,
   worker settlement, terminal Host Stop and retirement of only the bound World.
   Retain the settled-exit regression and checked refusals under denied policy.
4. Revalidate affected developer, installed and provider claims against the new
   product. Complete independent focused review of L5-R1 before proceeding to L5.2.

## Fork boundaries

The public Host Fork test created one parked successor. Authorized direct
worker Fork has [earlier live native evidence](../host-world-orchestration/evidence/CURRENT-WORKER-20261203.md#direct-fork-allocation-and-provider-settlement).
Current regressions covered native completion adoption, exact retry and use of
the surviving child after source Stop. The December 15 single-worker policy
excluded Fork. No fresh live Fork is inferred.

[Worker-initiated proposals](../host-world-orchestration/evidence/TYPED-FORK-20261204.md)
reached the inbox. The attempted child failed during native handoff. Neither a
proposal nor a recommendation qualifies end-to-end child creation. This remains
outside the supported preview workflow. The direct worker and public Host
operations above retain their own checks.

## Reproducing the local checks

Private paths are relative to the [canonical checkout](../host-world-orchestration/README.md#locations).
The L5 evidence directory is `.codex/lf-l5-20261216/`. Its `check-l5.py`
compares the recorded inventory and case ledger, checks the manifests and
compares the documented configuration with the two installed workspaces.
`check-live.py` compares retained messages and terminal lines offline. Neither
program starts a model. The original run logs remain in
`.codex/consolidation-MpjDQWQh/final/` and `.codex/canonical-live-0dLeUrG8/`.

| Local artifact | SHA-256 |
| --- | --- |
| `current.product`, identical to the tested and installed 1,782-file manifests | `02bf45d74348306e31fcc008e1450e25d53fe10aacc26fc0110ddc5f1cb9648f` |
| `installed.sha256`, six Substrate artifacts and two provisioned binaries | `40c2c394214634aca702d1c74c2d349fcee6c48cd08c089087707ff939c44e82` |
| `result/inventory.jsonl` under the original final run | `6bfa8aa8852e4da459bfbcdbca09d48a3f7a4bb1281359ece37bcc18273034c9` |
| `result/full-case-results.tsv` under the original final run | `dc7bb5d3ca301527f6135ac566e450d3086c6d96e3e6b7fdd77ac048877a1cb1` |

The [L4 manifests](L4-CLOSEOUT.md#evidence-identity) bind the two provider
observations. The [existing backlog](../../../docs/BACKLOG.md#linux-developer-installs--validate-shim-targets-across-checkouts)
retains the same-version shim issue, generic cgroup investigation and deferred
profiling. None of those implies failure of the four observed retirements.
