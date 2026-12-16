# Worker admission review and comparison · December 5, 2026

Claude Code authenticated with Claude.ai Pro, API key excluded. The tool-free challenge used high effort. Model usage reported claude-opus-5-5. This completes the previously blocked review in the [Pro consultation](ARCHITECTURE-CONSULT-20261204.md). Claude received the saved challenge prompt and same evidence, without Pro’s answer. Both reviews are advisory and based on a bounded brief.

## Local assessment

Both reviewers want the full validator kept as a reference. Pro would test safe read reuse first. Claude would first measure more realistic histories and try mutations between lock acquisitions. Start with the unchanged publication path, independently varying active records, settled history and lineage depth. Record end-to-end and per-stage timing, contention and durable effects. Interleave cancellation, revocation, duplicate reservation use and last-slot competition. Compare against the permitted ordering of events. Measure reuse only after this establishes the baseline.

The [measured evidence](ARCHITECTURE-INVESTIGATION-20261204.md) shows about 6 ms of apparent duplicate work in one lock epoch. Safe savings remain unproved. An idle benchmark cannot establish the cost of a longer uninterrupted lock under contention. A fast offline run cannot rule out population-dependent live contention. No observed race was demonstrated by this review. The failed live scope cannot establish that all prior workers lack retirement proof. Worker settlement and retirement of a shared World require distinct evidence. Checking only signed heads would miss deletion beneath an unchanged head. Preserve existing refusals unless that contract is explicitly changed.

## Claude response, verbatim

# Decision memo: Linux Host→World worker admission as history grows

## Bottom line: ADJUST, and demote the read-reuse prototype

Keep full validation as the correctness oracle and the fallback path. Do not make "reuse session reads inside an immutable authenticated snapshot" the first prototype. Its demonstrated safe ceiling is about 6 ms of about 200 ms (around 3%). The larger 26–41 ms cross-guard figure is exactly the reuse that A forbids. Because it keeps every per-graph check, it does not change the scaling. It also does nothing for the live failures in D, which are two orders of magnitude larger than anything measured offline.

Do these first:
1. Partition where live time actually goes.
2. Test whether the current multi-epoch publication is even a consistent cut.
3. Design authenticated settlement, so settled workers leave the deep-validation population. Capacity stays on its own separately-proven ledger.
4. Add a sealed historical summary with an explicit freshness and detection-latency contract.

Per-World lock partitioning waits.

---

## Measured facts vs. hypotheses

| Measured (bounded, offline unless noted) | Hypothesis / unproven |
|---|---|
| Publication grows about 30–35 ms, 14 root acquisitions and 16 full V3 walks per unrelated registration at n≤4 | Linear growth continues at n≈33 or with realistic history lengths (it may be superlinear if per-graph checks read global history) |
| Root held ≈ total publication time, spread over 25–81 acquisitions | The acquisitions compose into one consistent cut |
| Terminal rows were still resolved and validated | Excluding settled rows recovers most of the cost |
| Within-epoch duplicate walks ≈ 6 ms | Cross-epoch reuse is safe (A says it is not, as stated) |
| A 50 ms holder adds about 50 ms of wait | Lock contention explains live delay |
| Live: 62.855 s of checks before a 60 s SDK init timeout; about 117 s for five serial callback checks (~23 s each); remaining delay unpartitioned | Admission-population cost is the dominant live term. **Nothing measured supports this.** At n≤4 the cost is ~0.2 s, and the live delay is ~23 s per check. |
| Stop accepted as pending, with no authenticated native retirement; startup recovery mutated a historical observer | Settled history is immutable |
| Capacity was 15 counted vs 33 graph candidates (static snapshot) | Either number describes today's population |

**The key invalid inference to avoid:** offline scaling at n≤4 does not explain live minutes. Until live time is partitioned, any admission-path optimization is a guess about the wrong bottleneck.

---

## Q1. Why validate unrelated workers at all?

**Necessary cross-session dependencies.** These are global facts, not global deep walks.
- **Uniqueness of every identifier ever issued:** worker, request, Fork claim, reservation, receipt. Absence is a global property. Proving it needs either a complete scan or an authenticated complete index.
- **Capacity occupancy:** Spawn admissions, unresolved Fork claims, and unmatched reservations lacking release proof, in every session within the capacity scope.
- **Lineage:** the ancestors of the current graph, and the claim/authorization record for this specific child. This is cross-session only along the lineage path.
- **World binding exclusivity:** no two live owners on one World realization/generation, cgroup, or overlay.
- **Global policy, account, revocation and key custody:** read fresh, but they are not per-session.

**Accidental dependencies.**
- Re-running full typed-history, actor/request and graph-internal validation on unrelated *settled* graphs on every publication.
- Visiting each row three times across separate lock epochs. This is where the cross-epoch "duplicates" come from.
- **Availability coupling.** One missing unrelated history object blocks every admission everywhere. This is a global denial-of-service lever: one corrupt session freezes all Worlds. Fail-closed should cover the *dependency cone* (lineage, shared binding, capacity contribution treated as worst-case), not the universe. That is a policy change and must be decided explicitly.
- The root lock as a cross-World serialization point. A slow publication in World 1 eats World 2's 60 s init budget.

**Counterexample to the shortcut "validate the current graph plus non-Terminal unrelated rows":**
1. Session B forks child *c*. Claim F_B consumes reservation R7. Host B parks.
2. Host B's Stop is acknowledged and its row goes Terminal. Native retirement is unauthenticated (exactly D). *c*'s launcher is still initializing.
3. Session A requests Spawn. The shortcut skips B, so F_B is not counted (14/15 instead of 15/15). A's reservation proof references R7, and the double consumption goes undetected because B's history was skipped. A is admitted.
4. *c*'s late readiness arrives. Its publication validates graph B, but nothing fences a Terminal Host.

Result: *c* becomes routable. There are now 16 workers against a limit of 15, two consumers of R7, and a worker running under a Terminal Host with no reviewer.

Root error: **Host Terminal ≠ worker settled**, and **registration status ≠ typed-history truth.**

A second variant: a pre-receiver closeout where Spawn had already launched a process that connects late. "Pre-receiver" proves no connection happened. It does not prove no launch happened.

---

## Q2. Separating historical integrity verification from runtime admission

**Trust model (state it explicitly or the design is unfalsifiable).**
- The Host principal owns the authority store. World processes must not be able to write it. Verify there is no shared mount, fd leak or path from the World.
- Adversaries are: compromised World or worker code, crashes and torn writes, recovery bugs (D shows one exists), and operator restore.
- **Whole-store consistent rollback is undetectable today and stays undetectable** without an external monotonic anchor. Say so; do not claim it.
- The MAC/signing key for any seal is Host-custodied, distinct from World-reachable material, and itself subject to revocation.

**Construction: a seal plus a delta, not a cache.**
- Under the root lock, after a full validation pass, write an authenticated **settlement seal**. It covers:
  - the exact covered session set;
  - each session's head reference and object digests;
  - the key IDs used;
  - derived facts: consumed identifiers, lineage edges, residual capacity charges, and residual unknowns.
- Admission then does:
  - (a) verify the seal's authenticity;
  - (b) check that every covered session's head still matches the seal;
  - (c) fully validate the current graph, its lineage cone, and every unsealed or changed session;
  - (d) read fresh policy, account, revocation and custody state. **Never sealed.**
- **Invalidation.** Any head change, any covered key revoked, or any recovery action that touches a covered session (D's observer mutation) invalidates the seal. The fallback is full validation: fail-slow, never fail-open.
- **Crash behavior.** Write the seal as temp, fsync, rename, then fsync the directory, under the lock.
  - A torn write leaves the old seal. Old seal with newer heads means a mismatch, so full validation runs.
  - Rolling back only the seal also means a mismatch.
  - A partial session rollback to sealed heads is caught by lineage from unsealed descendants, the same parity as today.

**Changes in tamper detection. These must be approved explicitly.**

| Event | Today | Proposed |
|---|---|---|
| Missing or substituted object in a *settled* session | Next admission fails | Detected by the head/digest check only if head reference ⇒ object digest. A deleted file under an unchanged head is detected **at the next integrity sweep**. Admissions fail closed if the sweep is overdue past window W, or W=0 by stat-ing every sealed path (O(objects) metadata, still linear). |
| Same bytes, different custody (symlink, directory swap, owner) | Caught by custody checks | Must stay per-admission for heads. Settled object custody moves to the sweep. **This is a change.** |
| Key revocation | Fresh | Fresh. The seal is invalid if it lists the revoked key. |

**If the current contract makes sublinear reads impossible: it does.** Without a covering commitment, proving "no mutation among n sessions" requires looking at n things. The options, ranked:
1. Bound n with settlement plus an archive move (a crash-safe mutation under the lock). Cost becomes linear in *active* sessions plus O(n) cheap head stats. **Recommended default; no contract change.**
2. A root commitment over session heads, updated atomically with every authority mutation under the existing exclusive lock. This is not a new writer, but it is a **new trusted artifact and a contract change**. It still does not detect whole-store rollback.
3. An external monotonic anchor. Out of scope per A.

---

## Q3. Authenticated lifecycle removal: yes, but split the five concepts

| Concept | Leaves deep validation when settled? | Rule |
|---|---|---|
| **Occupancy** (capacity charge) | Separately | Released only with release proof per charge. An unmatched reservation or unresolved claim stays counted forever until proven. Capacity is a ledger, not graph membership (C: 15 vs 33). |
| **Validation** (deep per-publication walk) | Yes | Only after settlement conditions hold; its facts move into the seal. |
| **Preservation** (history, overlays, evidence) | Never deleted by settlement | Settlement grants no cleanup authority. |
| **Late readiness** | Must be fenced | A settled worker's identity appears in the sealed consumed/tombstone set. Any later readiness is rejected and recorded as unknown, never routed. |
| **Unresolved ownership / unknown outcome** | No | Stays active and conservatively charged; never replayed, never force-cleaned. |

**Settlement requires all of the following, bound to exact identities:**
- authenticated supervisor terminal evidence;
- native retirement proof: empty cgroup, plus boot ID, hierarchy and cgroup birth evidence matching the original realization and generation;
- all child claims resolved (admitted-and-settled, or released with proof);
- all reservations released with proof;
- no in-flight acceptances in the receipt registry;
- the World binding released;
- admission fenced for that worker;
- a full validation pass at seal time;
- a durable authenticated settlement record under the lock.

**Consequence the plan has not faced.** Under D, *no live Stop qualifies*, because there is no authenticated native retirement. Pre-receiver closeouts qualify only with launch-absence proof. In live terms, lifecycle exclusion would remove almost nothing until retirement proof exists. Retirement evidence is therefore on the critical path, not optional.

**Still enforced globally after removal:**
- identifier uniqueness (sealed consumed set);
- lineage edges needed by descendants;
- residual capacity;
- World binding exclusivity;
- fresh policy, account, revocation and custody state;
- periodic integrity sweep of sealed history with bounded W.

---

## Q4. Concurrent Worlds and Lanes

**Races and errors to design against:**
- **Reassociation escalation.** A worker is accepted under (L1, r5). Reassociation to L2 at r6 takes effect. Readiness then arrives and is validated against the *current* association, so the worker inherits L2's policy and environment. **Rule:** readiness is validated against the acceptance-time association revision. If that revision is fenced, reject with outcome unknown. Reassociation takes effect only after workers at the prior revision have settled or are explicitly carried with original attribution. Forbid live-worker reassociation for now.
- **Two owners, split brain.** The workspace issues association revisions; Host session authority owns session binding. Without an ordering rule, the Host can bind to revision r while the workspace has already fenced r. The draft excerpt must name which owner's revision wins and how the fence is observed.
- **Sibling safety.** Siblings need distinct realization references (draft is correct: never overload generation). Retirement evidence must include boot ID, because cgroup paths are reused across boots. Retiring a selected entry must provably touch only that sibling's overlay; test with a shared baseline.
- **Shared resources.** The root lock, key custody and the capacity pool are cross-World coupling today. One slow World consumes another's init budget.

**Gaps in the draft excerpt:**
- no capacity-scope field;
- no worker→Lane membership revision;
- no settlement or retirement reference;
- no fence revision distinct from the effective revision;
- the readiness publication does not carry the acceptance reference.

**Decide now:**
- Record scope attribution (workspace, Lane reference, association revision, World realization reference, acceptance reference) *at write time* on every capacity charge, claim and readiness record, so future partitioning needs no retroactive relabeling.
- Make capacity scope explicit in the contract: workspace limit 15 vs default 5 — which scope counts?
- Validate readiness against acceptance-time association.
- Scope fail-closed to the dependency cone.

**Wait:**
- per-World or per-Lane locks (they need a global invariant ledger plus lock ordering root→world);
- Lane-level capacity policy;
- live reassociation of running workers;
- cross-owner crash recovery;
- production revocation and mounted custody (the selected-sync prototype does not prove these).

---

## Ranked offline experiments

**E1 (first): cost and latency decomposition at realistic shape.**
- Synthetic store shaped like C: about 33 graphs, mixed settled and unsettled, history length ×1 and ×10.
- Run three modes: baseline; an oracle that excludes settled graphs (test only); and single-epoch publication (all three row passes inside one lock acquisition).
- Separately, replay the live callback timeline with per-phase timestamps: lock wait, publication, SDK, I/O.
- **Falsifier:**
  - If baseline at n=33 is far below 23 s per check, the population is not the live bottleneck. Stop optimizing admission and chase the unpartitioned term.
  - If oracle exclusion saves less than half, or the remaining cost still grows with settled count, absence and uniqueness proofs dominate. Lifecycle removal alone is insufficient, and you need the seal or a root commitment.

**E2: is the current check a consistent cut?**
Inject a conflicting mutation between root acquisitions k and k+1 of one publication. Mutations to try: a concurrent claim on the last slot, consuming the same reservation, a Stop, a revocation.
- **Falsifier:** if the final commit does not detect it, today's full validation is not a snapshot. Fix that before anything else.
- Because root hold time already ≈ publication time, merging into one epoch costs nothing in hold time.
- Also verify that every writer (recovery, World-side helpers, any non-cooperating writer) actually takes the advisory lock.

**E3 (last): the read-reuse prototype**, within one epoch only, as a micro-optimization once E2 holds.

---

## Race and corruption tests

1. Late readiness after settlement, after a Terminal Host with Stop pending, and after a pre-receiver closeout with a launched process.
2. Two concurrent publications competing for the last capacity slot, interleaved across epochs.
3. Seal torn at each fsync point; seal-only rollback; partial session rollback to sealed heads.
4. Missing, substituted and cross-session-swapped (validly authenticated) history objects, in settled and active sessions. Assert the detection point against the table above.
5. Identical bytes with symlink or directory substitution; owner or mode change.
6. Key revocation and policy/account change after sealing.
7. A recovery action mutating a historical observer must invalidate the seal and must not resubmit input.
8. Reuse of a settled worker, request, claim or reservation ID is rejected.
9. Capacity charge kept when a settled graph lacks release proof.
10. Readiness arriving across reassociation; sibling retirement isolation; cgroup path reuse across reboot.
11. Crash mid-publication: the outcome stays unknown, with no replay and no forced cleanup.

## Minimum conditions for live qualification

- The live timeline is partitioned, and the change is shown to remove the dominant term with margin. **No deadline or capacity increases.**
- E2 passes, or is fixed.
- Authenticated native retirement exists before any settlement-based exclusion goes live.
- The worker-requested child readiness and settlement paths are exercised.
- The fail-closed set is unchanged, or each change (detection window W, dependency-cone scoping) has been explicitly approved.
- Settlement and seal are advisory: disabling them reverts to full validation, which must still pass.
- Single World first. Multi-World and Lanes are not qualified by this work.

## Pitfalls

- Treating Host Terminal, an acknowledged Stop, or a pre-receiver closeout as settled.
- Conflating the capacity ledger with graph membership.
- Keying reuse on revision or bytes.
- Calling 6 ms a fix.
- Extrapolating n≤4 offline timings to live behavior.
- Assuming history is immutable when recovery already mutated it.
- Introducing a de facto trusted counter without naming it a contract change.
