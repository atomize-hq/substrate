# Stage 5.1 — durable native Lane metadata · 2026-12-24

**Status: bounded native metadata source accepted; full Stage 5.1 remains open.**
The user separately authorized Stage 5.1 in canonical
`/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`, baseline
`e18575b83ecda4dbf729d196dc5996c9b5c71b43`.

This independently executable increment extends the existing native Workspace
association owner with durable Lane metadata. It does not satisfy live World
binding/reassociation acceptance. The pending scope choice is whether to finish
metadata first or also admit the necessary producer/admission fencing amendment.
No dependent fencing implementation or later Stage 5 work follows implicitly.

## Delivered boundary

- Native `workspace lanes --request FILE` and typed transport intent/responses;
  create/read/list/name-purpose update, immutable original results/history and
  explicit original-operation recovery. No World selection, launch, bind or move.
- Existing installed native-account identity, exact Workspace reference/incarnation,
  physical home/root/control and self-bound catalog identity. No human-attestation,
  managed-role or hostile same-UID protection claim. Explicit covered installed-home
  `native_lanes` grants separately permit read/create/update; mutations also need read.
- Current policy revision and its directory lock are retained through publication or
  disclosure. Workspace/Profile/environment/request data cannot replace that source.
  Workspace policy set/reset refuses native grant edits even on a home/control alias.
  Whole-policy force/reset may revoke; it cannot install a new list. Set/reset now
  parses one preimage and compares source/physical directory/covered revision under
  the existing writer lock; rollback can restore only its own exact publication.
- A strict bounded catalog alongside frozen V1 owner/association records. It has its
  own incarnation, independent Lane metadata revisions and a separate list cut.
  Legacy session-keyed and first-association records remain historical/current within
  their original scope; they are neither migrated nor treated as durable membership.
  Existing Workspace-open components do not disclose the new separately authorized
  catalog. Limits are 256 Lanes, 512 original mutations and 1 MiB; no history pruning.
- Sealed canonical intent precedes candidate creation. Drafts are inert; ordinary reads
  neither repair nor initialize. The pending candidate's last key stays uncertain
  until explicit recovery confirms durability. Recovery verifies the original key,
  current action grant, exact base and one-operation unchanged-history extension.
  It cannot invent a replacement Lane/result. Initialization-pending, unsafe, corrupt,
  stale or unowned state refuses without hidden cleanup.

The [ownership amendment](../STAGE4.3-OWNERSHIP-CONTRACTS.md)
and [configuration/API guide](../../../../docs/CONFIGURATION.md#native-durable-lane-metadata-on-linux)
carry this bounded profile. H-01 is resolved only for its explicit native metadata
permission source; broader management/agent authority remains held. H-02–06 retain
their dependent scopes. E3 → E4 remains open and protected E3-F stays deferred.

## Verification and review

Private evidence root:
`W/.codex/stage51-durable-lanes/run-20261224-dBRacetw/`.
Existing D1/C3 infrastructure and D1's mutable build cache were reused; frozen D1
source, evidence and qualification binaries were preserved. Rust 1.89.0, lockfile,
offline dependencies, one build job, 8 GiB memory and 150% CPU scope bounds were used.
Builds were serialized. No account access was available in that environment.

| Check | Result / evidence |
| --- | --- |
| Missing implementation discriminator | `build/owner-red.log`: genuine native settings/owner setup succeeds; missing feature returns Unsupported instead of Applied. Grant/schema red controls are retained separately. |
| Review defect regressions | `build/edge-red.log`: 8 passed, 2 failed exactly on premature Original and owner-visible initialization-pending mutation. These are product failures in the pre-repair candidate. |
| Native metadata/control delta | `build/native-final.log`: **18 passed**, 4.33 s including two child entry helpers. Covers original-result stability after rename and write revocation; read denial; altered-input conflicts; exact scope/default denial; sibling CAS/list cuts; concurrent initial creation; strict replacement refusal; current initialization pending; inert partial draft; staged/published recovery; native CLI malformed/private-file refusals and successful restrictive-umask creation. |
| Actual process death / continuity | Same target self-SIGKILLs real CLI child processes at draft partial, sealed intent, candidate partial and published cuts. A fresh native invocation refuses unconfirmed originals and recovers the exact sealed operation. A separate cold child reads a created Lane without creator context. No World/session registry supplies its identity. |
| Existing affected library controls | `build/existing-controls.log`: **63 passed, 1 ignored**, 6.49 s. Existing Workspace-open/owner/settings and policy command/model tests; new Stage 5.1 tests excluded from that repeat. |
| Existing public policy CLI | `build/policy-cli-controls3.log`: **6 passed**, 1.42 s. Previous attempt failed before product execution because the isolated Rustup alias was absent; corrected by linking its already-mounted pinned toolchain. Original log retained. An earlier wrong test executable path also remains recorded. |
| Existing public Workspace owner | `build/owner-cli-controls.log`: **8 passed, 1 baseline fixture failure**. `test_workspace_owner_actual_named_masked_default_acls_are_rejected` fails at fixture ACL installation, `Invalid argument (os error 22)`, identical to frozen C3 baseline `W/.codex/c36-return-repair-20261222.OUQKqU3X/workspace-baseline-public/workspace_owner_linux.log`. No unrelated repair or new baseline rebuild. |
| Broker / execution policy | `build/broker-green.log`: all **91** broker library tests passed, including strict grant parsing and unchanged serialized execution policy. Later changes are formatting/doc only in that component. |
| Request schema | `build/wire-green.log`: positive typed intent and rejection of supplied actor/live association kinds passed. |
| CLI build | `build/cli-build.log`: actual root CLI build passed. No installation/publication of these binaries. |
| Formatting / Clippy / doctests | Workspace formatting and diff hygiene passed. `build/clippy.log`: all-target Clippy for shell, broker and transport types passed with warnings denied. `build/doctests.log`: **109 passed** (42 shell, 4 broker, 63 transport). |
| Required diagnostic capture | `build/diagnostics.log`, `build/result/{world-doctor,shim-doctor,health}.*`: isolated uninstalled prefix. World doctor exits 4 for unavailable infrastructure; shim doctor/health exit 1 for missing manager manifest. These are retained readiness limits, not installed qualification or new product regressions. |

Fresh targeted independent **GPT-6.2 Sol Extra High**, standard/default speed,
reviewed the authority and implementation under the user's Astra-unavailable fallback.
It required the concrete durability, pre-intent crash, recovery ordering, initial
permission, initialization boundary, history-prefix, descriptor source, CLI and
policy-writer fixes above, then independently confirmed the supported source profile.
`review/independent-review.md` retains its conclusion; `review/source.sha256` binds
14 changed Rust files (manifest SHA-256
`3b597a34be9b4178cf356994b47d658a44cac1220a2fbde5d90189401a1119ae`).
The reviewer did not run tests or live account calls. Final bounded acceptance was independently reconfirmed against the complete 14-file manifest and recorded test results.

The existing [C3.6 workspace attempt and baseline classification](C3.6-WORKSPACE-VERIFICATION-20261222.md)
are reused for unchanged targets; this is no new clean full-workspace claim.
[C3.6 installed acceptance](C3.6-REASSESSMENT-20261222.md) and
[D1 private evidence](D1-PRIVATE-PROTOTYPE-20261224.md) retain their original scope.
Both Codex 0.156.1 qualification binaries, vendor overrides, selection/Resume and
Host Start/Resume and World execution implementations are untouched; all 90 account reservations remain consumed.
No live runtime/model turn, service change or developer installation occurred.

The publication/lock mechanics follow the existing source owners and primary Linux
[`fsync`](https://man7.org/linux/man-pages/man2/fsync.2.html) and
[`flock`](https://man7.org/linux/man-pages/man2/flock.2.html) contracts: directory
sync is separate from file sync, and duplicated descriptors share the same lock.
No performance optimization or verification bypass was introduced. Metadata history
work is bounded, but 1/2/4/8-World scale and installed metadata latency are unqualified.

## Remaining Stage 5.1 acceptance

Actual live World membership still needs a provably disjoint producer/admission
profile with backend-issued durable generation/custody, all-producer fencing,
retained state/cleanup and explicit interrupted-operation recovery. The existing exact-custody
reader requires an active shared producer, not quiescence or absence of delayed PTY,
REST, descendant or cold-recovery execution. Generic cached/cold adoption and both
legacy association owners must be mutually excluded before durable live binding.
Do not claim A → B → A stale-move rejection, exact generation/association revision,
or full Stage 5.1 acceptance from these metadata tests.

Only this live-association contract/implementation remains a Stage 5.1 gate; unrelated
Worker successor, environment, sync/cache and orchestrator holds are not prerequisites
for the independent metadata increment. Protected E3-F is not resumed. E4 remains
separately gated by E3 and its actual Host visibility/reconciliation evidence.

Recovery for arbitrary raw same-UID changes, same-inode restores/universal ABA,
remote-filesystem semantics, or process death under an unusual umask before initial
fd permissions are established is not qualified; unsafe artifacts remain refused.
