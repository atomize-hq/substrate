**Kind:** evidence/regression
**Status:** canonical
**Canonical for:** exact extracted `Baseline behaviors that all tracks preserve` and `Cross-gate smoke scenarios` bodies; bounded A3-scoped `RG-BASE-03` disposition
**Authority scope:** documentation decomposition only; exact extracted evidence/regression source bodies plus the bounded A3-scoped `RG-BASE-03` disposition outside those bodies
**Baseline behaviors source provenance:** extracted byte-for-byte from [`../05-debug-regression-ledger.md#baseline-behaviors-that-all-tracks-preserve`](../05-debug-regression-ledger.md#baseline-behaviors-that-all-tracks-preserve), baseline lines 80–92 inclusive (`3644` bytes); this exact source body is preserved independently between its matching boundary markers below
**Baseline behaviors source SHA-256:** `5f9ec8d98324015986c846208db1c567b49c909baa714428ac3a644709fe9132`
**Cross-gate smoke scenarios source provenance:** extracted byte-for-byte from [`../05-debug-regression-ledger.md#cross-gate-smoke-scenarios`](../05-debug-regression-ledger.md#cross-gate-smoke-scenarios), baseline lines 93–192 inclusive (`11714` bytes); this exact source body is preserved independently between its matching boundary markers below
**Cross-gate smoke scenarios source SHA-256:** `586e5402b92b6e4e98ab7cbdd04e67121ff209ccf23c7f1ff115c188bedbca85`
**Source relationship:** the preserved bodies are distinct extractions with separate provenance and are not represented as one contiguous source span
**Supersedes:** canonical ownership of the extracted source bodies; the source headings remain compatibility anchors; the bounded A3-scoped `RG-BASE-03` disposition resolves only A3 completion responsibility against the unchanged gate
**Superseded by:** none
**Receipt boundary:** [`../review-control/README.md`](../review-control/README.md) remains the canonical receipt, review-record, and closeout artifact store
**Authority boundary:** this evidence/regression owner does not satisfy a gate, claim a current pass, authorize implementation, promotion, remediation, dispatch, or successor authority
**Projection consumers:** [`README.md`](README.md), [`../index/README.md`](../index/README.md)

# Baseline behaviors and smoke scenarios

Context note: the exact fourteen historical B1/B2.1 names and production routes referenced by RG-DIFF-01's source-relative phrase `inventory above` remain canonically owned in [`../b1-b2-1/evidence-regression.md#b1b21-core-recovery-and-b1b21-0-recorded-result`](../b1-b2-1/evidence-regression.md#b1b21-core-recovery-and-b1b21-0-recorded-result). This destination-local link clarifies that referent only; it does not duplicate or re-extract packet-local evidence and does not change any evidence, gate, implementation, or authority status.

**Current A1/A2/A3 baseline disposition:** the preserved baseline rows below remain byte-stable.
[A1.4's terminal closure](../slices/tasks/a1-4-auto-attach-producer-adoption.md#terminal-closure)
records the positive real-path Linux wall at implementation commit
`9cb9fc78b8f2efdc7a8e90a456f6abaf13dbf851`. `RG-BASE-01` and `RG-BASE-02` are green for A1.
The [A2 terminal closure](../slices/a2-host-execution-episode-demotion.md#terminal-closure) records
the installed-witness S1 Start/Turn/reattach/Stop proof and the exact-parent differential at
implementation commit `1d7176a25b7662368e6e1fb3f65b3521e6cab78b`; `RG-BASE-01` remains green
through A2, and the A1-owned `run_stop` semantics remain unchanged. The
[A3 terminal closure](../slices/a3-persistence-and-compatibility-split.md#terminal-closure) records
the read-only compatibility boundary at implementation commit
`627e0febf9e0a5143a8b92ba54f1c9377d3ffae5`; `RG-BASE-01` remains green through A3. The
historical row wording below remains the permanent behavior contract rather than current status.

## Later ordinary Linux witness

The [C2.5 decision](../host-world-orchestration/evidence/C2-DECISION-20261221.md) records the later
explicit public Host turn on the original session and UAA thread after
ordinary shell commands and the required cage denial. The A3 disposition
below describes its own historical revisions. The C2 decision leaves
those results and the activated-store guard unchanged.

## A3-scoped RG-BASE-03 disposition

`RG-BASE-03` remains open, blocking, unwaived, and unchanged as a stable gate. The full later
targeted-host-turn/UAA continuity witness is not green. Its existing downstream proof owner is
[C2](../slices/c2-inbox-and-auto-attach-projections.md#rg-base-03-continuity-proof-owner-projection), whose
declared prerequisites include A3 and B4; B4 transitively supplies E2, B2.2, and B3.2. The
dependency direction therefore does not make that full witness an A3 prerequisite or authorize A3
to implement later HSA settlement, receipt/supervisor, retained-lifecycle, or obligation-cut
semantics.

For A3 only, the `RG-BASE-03` completion observation is bounded to honest differential evidence at
the persistence/compatibility boundary: canonical and compatibility behavior remains unchanged;
unprefixed `ls`/`pwd` remains usable; the policy-required `cd ../` cage denial remains; compatibility
reads perform zero mutation; and the extraction introduces no regression relative to the exact
baseline. A candidate-specific persistence or compatibility defect still blocks A3; matching a
baseline failure is not a waiver or a pass.

The exact baseline is commit `d6c06082c9287256a9d56005991bf9962059660c`, tree
`cae84c2add3b1820fa305d353b1b09608da1dd94`, with parent
`1d7176a25b7662368e6e1fb3f65b3521e6cab78b`. That baseline and the protected A3 extraction
identified by final `compatibility.rs`
`6206353354fd2467ac8c8043e7cf917500dbcf1de005d53510d27f75e33e6da7`, `state_store.rs`
`2c8c042cf356bc4e757cf4e077437727dd8ed82bcb914e001b4234c540c1f17b`, and `mod.rs`
`1b6bbba0ebaf0640116a90d2d86fade126e6fe2bc587f1ddd0b42f838fea56e3` fail identically at the
later post-HSA legacy-writer rejection boundary. This records a shared later lifecycle blocker, not
an A3-created pass or an A3 implementation obligation. It neither dispatches C2 nor marks the full
`RG-BASE-03` witness green; A3's terminal status is recorded only in its closure owner.

<!-- exact-extracted-body:baseline-behaviors:start -->
## Baseline behaviors that all tracks preserve

These rows define permanent behavior contracts, not current pass claims. Any row explicitly marked
open remains a blocking regression gate until its named owner and real-path proof close it.

| Gate ID | Baseline | Required proof |
|---|---|---|
| **RG-BASE-01** | Public world-scoped start → turn/reattach → stop; **open, blocking, and not waived** | A1.2 must supply exact parked-successor `Attach`/`ResumeOneTurn` application. The held A1.3-P0 and A1.3 records remain preserved but cannot be dispatched. A1.3-P1 must atomically land the new authority-managed public Start/turn/reattach transport path, exact startup/post-turn actor-event resolution on the real public CLI/helper/REPL path, and only the strictly mechanical projection of already HSA-authorized correlation through the exact retained-turn `orchestrator_world_dispatch.rs` acceptance-context construction/projection seam and into the existing B1 acceptance-context field, without legacy authority writes, readiness/process inference, auto-attach drift, B1 semantic ownership changes, or C1/B3.1 semantic changes. Exact session and world binding survive; stop reaches durable terminal truth even when transport posture changes. Stale lifecycle/world-binding overwrite remains rejected. Prove unsafe other-principal authority fails closed separately, then run the positive smoke against an owner-only private bootstrap home with exact type/`0700`, descriptor identity/replacement safety, qualified access/default `NoData` under authoritative mode bits, and no effective other-principal authority; `NoData` is not physical-absence proof. This gate is neither permanently expected to fail nor successful until that real-path wall is green. |
| **RG-BASE-02** | REPL first-dispatch `run_world_task` binding repair | Correct binding succeeds; stale/mismatched world generation fails closed; no generic binding synthesis on unrelated surfaces. A host runtime may carry exact parent-session world binding while its descriptor and participant manifest remain host-scoped. |
| **RG-BASE-03** | Parked host ordinary-command and continuity parity | Unprefixed `ls`/`pwd` remain usable; policy-required `cd ../` cage denial remains; later targeted host turn reuses session/UAA continuity; public CLI parity stays green. |
| **RG-BASE-04** | Retained spawn/fork/exact continue/exact stop plus ambiguity close | Exact source and child handles route correctly; backend-only follow-up with multiple retained workers fails closed; source detached stop and child live-transport stop remain valid. |
| **RG-DIFF-01** | Monotonic broad-suite differential; a historical failure becoming a pass is neither automatic success nor automatic regression | Apply the exact-name and normalized-signature transition gate in `04`. Preserve complete inventories and artifact hashes; prove every historical failure-to-pass transition through the exact baseline and current full production dispatcher; inspect test and assertion diffs; map the causal change to the owning slice and symbol; and prove no direct resolver, transport, receipt, supervisor, helper, bypass, weakened enforcement, renamed/replaced/ignored test, weakened assertion, removed behavior, or unrelated capability loss. The exact fourteen-test B1/B2.1 inventory above retains every historical name and original production-level assertion. A lower-level substitute is `RegressionMasked`; any otherwise uncertain transition is `BaselineRegressionAmbiguous`. Either classification keeps the owning closeout open, and neither can count as `FailToPass` proof. Independent review is mandatory. |

<!-- exact-extracted-body:baseline-behaviors:end -->

<!-- exact-extracted-body:cross-gate-smoke-scenarios:start -->
## Cross-gate smoke scenarios

### S1 — Authority survives episode loss

1. Start a world-scoped host session and retain a worker.
2. Kill the current helper/episode and remove its private socket.
3. Read durable authority, worker manifest, and any active receipt.
4. Reattach or perform sanctioned durable closeout.
5. Prove no stale episode write regressed the authority revision.

Covers: `RG-AUTH-01`, `RG-AUTH-02`, `RG-CLOSE-01`, `RG-BASE-01`.

### S1A — Revision-bound host transitions survive helper loss and replay

1. Before any production Start, classify genuinely absent, interrupted-initialization, valid-existing, unsupported-pre-A1, and corrupt/unsupported stores. Reject malformed, partial, unreadable, symlinked, permission-invalid, and unsupported roots without generating a replacement store ID. Persist the same normalized physical bootstrap home in the init marker, greenfield certificate, and root; pass its opened handle through the bounded StateStore/config/policy/inventory entry points; change/remove ambient home values between each call and prove no reread; reject a copied/rebound authority tree; and crash/restart after marker, key, root, and marker-cleanup steps without changing store/home identity.
2. Completely and safely enumerate both pre-A1 session/participant authority collections before certificate publication and every semantic transaction. Prove component-by-component no-follow traversal from the trusted home rejects ancestor symlinks, unsafe owner/mode/ACL, cross-device rebinding, and scan-to-publication identity replacement. Prove validated empty collections permit greenfield certification, while any artifact is `UnsupportedLegacyState` without parsing/conversion and unreadable, permission-invalid, symlinked, or partially enumerable collections fail closed. Every pre-A1 read-decide-write-remove-rename transaction retains the opened trusted physical root, descendant handles, exact identity, activation observation, and root lock through final file/directory `fsync`; it never rereads `SUBSTRATE_HOME`, uses ambient CWD, reconstructs an absolute descendant path, or releases the lock early. In a real subprocess, rename/replace/rebind the lexical root after lock acquisition and prove original/replacement identities explicitly: the replacement receives zero writes, temps, removals, or `fsync`-dependent publication, and a lock on the former root is never represented as protection for the replacement. Serialize every in-repository pre-A1 writer on the same root lock before activation; after init-marker or root publication it rejects before mutation. No missing row or compatibility projection satisfies absence.
3. Exercise every A1 object kind against its exact V1 schema, file bytes, typed path, and commitment variant/domain. Reject cross-kind/schema/domain substitution; require `run_present=0x01` and the exact non-empty parent-intent run ID for every sensitive domain, with golden negative fixtures for absent/empty/different runs. Crash before/after each temp-file fsync and rename: recognized operation-bound temps are removed and never promoted, while unsafe/unrecognized temps fail closed. For pending initialization, validate a reused key only against the init marker and re-fsync the file plus `keys/` before root publication. Crash between first-use kind/version directory creation and every directory/parent fsync; only safe empty closed directories survive without object authority. Crash after object rename but before root commit; restart must classify the safe unindexed file as a retained non-authoritative orphan, and only a retry with the complete ref, exact parent intent/run/store context, and verified bytes may adopt it. Exact retry must treat every reservation, tombstone, transition intent, issuer-request index, application-journal, and object-index entry as semantic authority occupancy and may join only complete matching committed state. Rotate and retire HMAC keys across crashes before/after key publication, root selection, retirement root commit, and key deletion; after reconciliation and immediately before root publication, validate the complete candidate against the exact locked root/revision, home/store identity, key registry/files, active/verification/retired constraints, reachable objects, semantic maps/indexes/journal, empty pre-A1 collections, and unchanged physical root. Old referenced keys remain verification-only, key loss or post-reconciliation invalidity fails before publication with zero semantic mutation, and crash/restart plus exact retry converge.
4. Issue a public A1.2 `Start` intent against greenfield-certificate-proven `ExpectedAbsent`, then terminate delivery once while `Issued`, once after plan load/removal but before claim, once while `Claimed`, once after initial authority birth, and once after input acceptance but before success is observed.
5. Restart and retry the exact intent; prove missing plan transport is reproduced from the retained payload, pre-application cases safely resume/reconcile, and committed/accepted cases join one immutable result without another namespace, authority revision, participant allocation, or input delivery. Prove payload cleanup occurs only after exact terminal handoff, with crashes/failures before and after the `ReleaseEligible` root commit, transport deletion, object-directory fsync, and `Released` root commit for both present and already-absent transport bytes.
6. Repeat public CLI and real REPL `Attach` and `ResumeOneTurn` against exact revisions, including bounded auto-attach plan production, and prove the same bootstrap-home/workspace/world/descriptor/attach/resume/policy commitments reach application.
7. Reject stale revision, substituted plan, cross-kind ref, payload/hash mismatch, wrong caller/source/target/lineage, wrong bootstrap home/workspace/world generation, missing/copied greenfield certificate, compatibility-derived absence, pre-A1 artifacts, missing key, expired intent, superseded claim, and conflicting replay before authority mutation.
8. Run public world-scoped start → reattach → stop and prove exact session/world binding plus durable terminal truth are unchanged.

The deterministic parked-successor portion of this scenario is:

1. Persist current `Active` / `ParkedResumable` durable authority.
2. Remove all episode-local PID, handle, helper-readiness, and prompt-stream state.
3. Invoke the public prompt-bearing turn or explicit reattach path.
4. Resolve the exact current authority revision/hash and authoritative lineage.
5. Issue and apply `ResumeOneTurn` for the public turn or `Attach` for explicit reattach.
6. Preserve the exact session identity and world binding.
7. Revision-authorize exactly one successor participant and retain immutable input handoff when
   present.
8. Launch the helper/REPL execution episode only after durable application.
9. Retry the exact request and join the committed intent/application without a second successor.
10. Stop the same session and reach durable terminal truth.

Covers: `RG-AUTH-01`, `RG-AUTH-02`, `RG-AUTH-03`, `RG-BASE-01`, `RG-BASE-02`.

### S2 — Receipt, supervisor, obligation, cancel

1. Accept one ephemeral task from its exact pre-terminal B0 acknowledgement, durably claim the
   stream in B2.1 before any subsequent frame, and prove the production path never attempts legacy
   active-task registration. Blocking inspect/wait and narrowly adapted cancel consume exact
   receipt/supervisor truth, and foreground drop does not erase the accepted or supervised work.
2. Continue an exact retained worker, persist its B1 accepted active-run identity, hand the same B0
   stream to B2.1 with no observation gap, and prove the foreground may remain a blocking waiter
   without retaining observation ownership.
3. Normalize one supported provider attention shape before `AgentEvent` construction, emit one
   B3.1 event with exact target/run/thread/class/attention/causation identity, and prove B2.1
   journals it durably and C1 materializes one obligation before the terminal event. Prove an
   ambiguous or malformed attention-driving provider shape fails before emission rather than
   becoming progress or no-attention, and prove host JSON-pointer parsing cannot repair it. For
   every post-ack retained `Event` frame, prove either the typed member reaches the journal/cut or
   the stream and Complete cut fail closed; no event is silently dropped or left untyped.
4. Drop callers and restart the supervisor during both accepted families, then replay duplicate
   frames/events and prove the claim, journal, receipt, obligation, ledger revision, watermark, and
   terminal state remain idempotent. Missing exact terminal truth remains interrupted/nonterminal.
5. Query C1 before and after the exact terminal cut; prove Pending first, then Complete for both
   empty/no-attention and non-empty/attention dispositions without consulting projections. The
   Complete snapshot's ordered event vector must join exhaustively to every retained B2.1 `Event`
   ref in scope, including typed non-attention events.
6. After B2.2/B3.2, receive the accepted receipt before terminal exit and cancel by
   `active_run_id` in the same host turn.

Covers: `RG-EVENT-01`, `RG-RECEIPT-02`, `RG-RECEIPT-03`, `RG-SUP-01`, `RG-SUP-02`,
`RG-MSG-01`, `RG-CANCEL-01`, `RG-OBL-01`, `RG-OBL-02`, `RG-OBS-01`.

### S3 — World-UAA mediation under narrowed policy

1. Spawn/continue world Codex with write narrowed to `src/parser.rs`.
2. Prove shell and provider-native edit can modify that file.
3. Prove shell, direct edit, and write-capable tool cannot modify `README.md` or escape root.
4. Repeat with broker unavailable and require fail-closed behavior.
5. Join each operation to the receipt's immutable policy hash.

Covers: `RG-UAA-01`, `RG-UAA-02`, `RG-UAA-03`, `RG-POLICY-01`, `RG-POLICY-02`.

### S4 — Host visibility and failure truth

1. Run equivalent writes under host-visible and full-isolation policies.
2. Verify exact visibility/reconciliation semantics.
3. Force a non-zero UAA turn after a permitted write.
4. Prove durable failed active-run state, retained authority behavior, diagnostics, and file visibility outcome independently.

Covers: `RG-SYNC-01`, `RG-WORKER-EXIT-01`, `RG-OBS-01`.

### S5 — Existing gateway carrier preservation and direct Codex adoption

1. Run the existing launcher/consumer regression baseline: validated `GatewayAuthBundleV1`, raw-secret env scrubbing, one-time gateway consumption, and fresh bundle delivery on restart.
2. Resolve a credential source on the host and launch the exact managed in-world gateway without copying the secret payload into a world-visible runtime home.
3. Start direct world Codex with a per-worker Substrate-owned projection that points provider traffic at that gateway; do not seed a host auth file in contract-correct mode.
4. Join the envelope, accepted policy snapshot, projection identity, exact gateway receiver, and non-secret handoff evidence for the same world generation.
5. Prove the UAA child and descendants cannot inherit the secret FD or raw secret and that no secret-bearing runtime-native file is created.
6. Exercise duplicate consume, wrong gateway/world generation, expiry, unavailable handoff, and unavailable gateway adoption; require fail-closed behavior.
7. Exercise the explicitly named compatibility copy mode separately and prove it is logged, has retirement metadata, and cannot satisfy contract-promotion evidence.
8. Inspect logs/traces/manifests for secret payloads, secret-bearing paths, and reusable secret-derived hashes; none may appear.

Covers: `RG-CONFIG-02`, `RG-CONFIG-03`, `RG-CONFIG-04`, `RG-UAA-02`, `RG-UAA-03`, `RG-OBS-01`.

<!-- exact-extracted-body:cross-gate-smoke-scenarios:end -->
