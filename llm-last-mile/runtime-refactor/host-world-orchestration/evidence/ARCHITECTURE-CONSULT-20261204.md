# Worker admission and historical integrity review

December 4, 2026 · Independent approach review · [ChatGPT conversation](https://chatgpt.com/c/6b139765-fc5c-83ea-b885-07517d60674a)

Advisory only; verify against local project truth and authoritative docs; do not reduce scope without user approval.

The ChatGPT interface showed Pro, 5 of 5, with Latest selected. The Claude Code adversarial request used claude-opus-5-5 with high effort and tools disabled. The provider rejected it for insufficient credit. No Claude findings were returned.

## Local reconciliation

The [offline evidence](ARCHITECTURE-INVESTIGATION-20261204.md) supports a comparison against the full validator. At four unrelated registrations, record resolution took 140–174 ms and final graph checks took under 0.2 ms. The approximately 6 ms of repeated history work within one lock epoch is a limited target. The larger estimate spans distinct guarded checks. The missing-object regression establishes the current refusal behavior. Moving detection later requires a separate decision. The [World custody research](WORLD-RETIREMENT-RESEARCH.md) and [draft B03](../../../../docs/contracts/draft/lane-world-binding.md) support keeping association, accepted work and physical retirement separate. No new runtime experiment or contract change was performed.

## ChatGPT Pro prompt

We are already working on this project task.

Task/spec: Review Substrate's Linux Host-to-World architecture for secure, bounded worker startup, completion and retirement as historical state grows. Answer these four questions independently.
1. Why should publishing one worker's readiness require validating unrelated workers at all? Identify necessary cross-session dependencies and accidental ones. Give a concrete counterexample to an unsafe shortcut.
2. Can we separate historical integrity verification from ordinary runtime admission while preserving our security guarantees? State the trust model, freshness and invalidation proof, crash behavior, and what to do if the current contract makes sublinear reads impossible.
3. Should settled historical workers be removed from the active validation population through an authenticated lifecycle mechanism? Distinguish occupancy, validation, preservation, late readiness and unresolved ownership. What conditions justify removal and what remains globally enforced?
4. How should this accommodate concurrent Worlds and workspace Lanes, including isolation, shared resources, capacity scope, reassociation and sibling safety? Which decisions belong now and what should wait?

Current approach: Repository-derived inference, subject to challenge. A Host dispatches one-shot tasks and retained workers inside an isolated World. The Host may park. A retained worker can continue, request Fork or recommend one. Host review authorizes a specific child. Direct Fork worked. Worker-requested child readiness and settlement remain open. We are considering a small offline prototype reusing session reads only within a demonstrably immutable authenticated snapshot while retaining each per-graph check. Compare that to changing the active-state architecture, and to keeping full validation. No redesign selected.

Project sources: This self-contained redacted brief is the complete review boundary. No repository access, prior reviews or external research required. Source observations below are inferences from the experimental candidate. Research includes Multi-Lane Worlds, draft B03 Lane–World binding, World and Lane State Environment Foundations report, B03/B05 plan and selected-sync TASK20 experiment. Treat research as design input, not deployed behavior.

Evidence, blockers, constraints, and validation:
A. Read-only authority snapshots acquire an exclusive root lock, reconstruct exact V3 histories for all sessions and validate global relations. Admission publication resolves each eligible registered graph including historical ones, checks registrations against authority and typed history, then validates the complete graph. It enforces uniqueness, coverage, actor/request, prior lineage, target World, population and authenticated evidence. Multiple checks may straddle different mutation boundaries. Equal revisions, same bytes or identical results alone cannot authorize reuse. Preserve fresh policy/account, revocation, file/directory and key custody, missing objects, substitution, exact identity, absence, cancellation, failure finalization and mutation checks. The current validator refuses a missing unrelated history object. Explicitly identify any proposal changing when such tamper is detected or which operations fail closed. Do not implicitly assume a new trusted database, writer or monotonic counter.

B. Controlled release-build offline test of actual mark_admission_routable_outcome. Three runs per size. Two synthetic authority sessions, one current worker, synthetic reservation proof instead of full ordinary reservation registry. Setup excluded. Times inclusive, do not add.
Unrelated registrations | publication ms | root acquisitions | root held ms | per-row resolution ms | full V3 walks | global history reads
0 | 53–57 | 25 | 52–56 | 23–28 | 28 | 140
2 | 115–148 | 53 | 113–146 | 81–104 | 60 | 300
4 | 180–216 | 81 | 176–212 | 140–174 | 92 | 460
At four, two unrelated records were Terminal. Five rows visited three times each, five graphs resolved, current graph checked twice, others once. Five distinct history references on counted paths. Not a complete I/O census. Within one lock epoch identical revision/reference signatures recurred in 11 walks with about 6 ms duplicate elapsed. Separately idealized repeated unrelated-session reads across different guarded moments give a 26–41 ms gross ceiling, not a demonstrated safe speedup. V3 native completion alone 39–45 ms with 22 walks for one synthetic worker. Separate fixed current read with 0/4/12 unrelated sessions read 3/11/27 history objects. One controlled 50 ms lock holder added about 50 ms wait. Seven focused guard tests passed. No extrapolation to live timing.

C. Prior snapshot, two populations. Capacity across the authority store was 39 gross minus 16 acknowledged Stops and eight pre-receiver closeouts = 15 counted (nine Spawn admissions, four unresolved Fork claims, two unmatched reservations lacking release proof). Fresh scratch workspace limit 15 denied Spawn. A separate observed default was five. Graph eligibility reconstruction instead found 33 registered candidates across 31 sessions, including 16 acknowledged Stops and eight pre-receiver closeouts. This is a static snapshot, not proof those rows all validated or today's population. Never conflate capacity and graph membership.

D. Live evidence. One Fork SDK terminated its launcher on a 60 s initialize timeout before a service reply after 62.855 s of checks, producing BrokenPipe. A candidate coalescing a redundant check was never exercised live on that callback. In another attempt source Spawn hit a 1450 s socket idle deadline. Readiness observed around 1874 s from a different start. Five serial source callback checks took about 117 s. Remaining delay unpartitioned. Stop accepted pending, no authenticated native retirement. Host Terminal, active World binding, empty cgroup, preserved overlay. Startup recovery once changed a historical observer without resubmitting input. Preserve unknown outcomes, never replay or force cleanup. Live work paused. No deadline or capacity increases as fixes.

E. Lane research. Multiple agents may share a World. A workspace should support concurrent lanes with different isolation, policy and environments. Draft B03 supersedes the earlier session-owned namespace idea. Workspace owns stable Lane identity and revisioned associations, Host session authority owns posture and session binding, one backend owns physical realization, receipt registry owns acceptance, supervisor owns terminal evidence, retained runtime owns workers. Accepted work retains original attribution. Fence new work before effective reassociation. Project baseline, mutable overlay, accepted bindings and Lane membership have distinct lifetimes. Selected-sync prototype could reopen an enrolled source by exact boot, owner, operation, directory and backing identity under backend lock. Selected-entry retirement preserves raw overlay and grants no execution cleanup. Local copies, SQLite races and interruptions do not prove production revocation, mounted custody or cross-owner crash recovery. Physical retirement requires exact original backend/store, World and generation, boot/hierarchy/cgroup birth evidence, settled work and owner joins, fenced admission, no in-flight ownership and durable outcome. Missing prior proof remains unknown. Preserve overlays and isolate siblings. Draft binding excerpt follows.
| Lane reference | Stable identity within its Workspace. A display name is not an authorization token. |
| World realization reference | Exact backend World identity and generation/realization discriminator validated by existing World owners. Do not repurpose generation to mean a sibling World or Lane. |
| Association reference/revision | Owner-issued evidence that this World is associated with this Lane at a specified revision. Changes create history, not retroactive relabeling. |
| Work/acceptance reference | Exact accepted task/turn identity from the existing acceptance owner; not a Lane, worker, provider session, or UI segment ID. |
| Configuration provenance | References to baseline, explicit overrides, effective desired configuration, and applied environment evidence; not one interchangeable hash or permission grant. |

Give a ranked first offline experiment and a falsifying result, race and corruption tests, minimum conditions for safe live qualification, and distinguish measured facts from hypotheses. Prefer a concise decision memo. No code patch.

Do not reduce the task or replace it with an easier alternative. Preserve the requested scope and project conventions.

Is the current approach the best way forward? Give a direct keep, adjust, or pivot recommendation; tradeoffs; what to keep/change first; inspections; validation; and pitfalls.

## ChatGPT Pro answer, as extracted

Recommendation: Adjust

Keep the proposed immutable-snapshot experiment as the first bounded offline experiment. Do not treat it as the main solution to historical growth. Preserve the full validator as the reference implementation and retain current failure behavior until an alternative has an explicit security argument.

The architectural direction worth investigating is ordinary operations over authenticated active obligations and necessary dependencies, with settled history leaving the active validation population through an authenticated lifecycle transition. That requires a deliberate decision about historical tamper detection.

The tradeoffs are:

Approach	What it offers	What it cannot yet establish
Keep full validation	Preserves the current store-wide refusal contract	Startup, completion and retirement costs independent of accumulated history
Reuse evidence within a proved immutable snapshot	Potentially removes redundant reconstruction while retaining graph checks	Elimination of historical graph membership, store-wide scans or long dependency chains
Authenticated active-state architecture	Best prospect for making ordinary work depend on current obligations	Safety without proving completeness, freshness, retirement and the revised archive-integrity contract

References below are to your supplied brief. I have not independently verified its repository observations.

What the evidence supports
Controlled measurements: publication rose from 53–57 ms to 180–216 ms between zero and four unrelated registrations; root acquisitions rose from 25 to 81, and full V3 walks from 28 to 92. This demonstrates amplification in that fixture, which used synthetic reservation proof. It does not establish live latency. [B]
Limited reuse opportunity: the identified within-epoch duplicate work was about 6 ms. The 26–41 ms figure crosses guarded moments and is an idealized gross ceiling, not demonstrated safe savings. Native completion also performed substantial reconstruction: 39–45 ms and 22 walks in its synthetic case. These inclusive measurements must not be added together. [B]
Different populations: the prior snapshot counted 15 capacity occupants and reconstructed 33 graph candidates across 31 sessions. It does not prove that all 33 were validated or describe today’s state. [C]
Live causality remains incomplete: the offline results do not explain the long callback/readiness delays. The unexercised coalescing candidate has no demonstrated effect on the failed live callback. [D]
1. Why should one worker’s readiness depend on other workers?

It should depend on other workers where they supply authority, hold conflicting claims or share an enforced resource. Readiness itself does not inherently require revalidating every historical worker.

Necessary cross-session dependencies include:

Authority and lineage: the source of the worker’s authority, prior lineage, and—for Fork—the source request, reservation and Host authorization of the specific child.
Conflicting ownership: other registrations, reservations or claims that could violate uniqueness, coverage or exclusive ownership. This includes unresolved claims whose Host has become Terminal.
Shared enforcement: current policy, account authority, revocation, World binding and capacity at their actual ownership scope.

A locally valid graph is insufficient if another graph contains a conflicting claim. Likewise, “no conflicting claim exists” requires authenticated completeness; selecting only the rows already believed relevant does not prove absence.

The likely accidental coupling is reconstructing complete unrelated histories repeatedly, or resolving settled graphs indefinitely because their registrations remain eligible. However, those reads currently also enforce store-wide historical integrity. They can be unnecessary to the meaning of readiness while remaining necessary to the current observable refusal contract. [A]

Concrete unsafe shortcut

Consider a shared admission limit of one:

Worker B has an unresolved Fork claim, which remains charged.
Its Host becomes Terminal and its cgroup is observed empty.
A shortcut excludes B from validation and accounting on those observations, allowing worker A.
B’s already initiated launcher later produces authentic readiness.

The shortcut has forgotten outstanding ownership and admitted beyond the accounted limit. A’s internally valid graph cannot resolve that error. This hypothetical schedule uses distinctions already material in the brief: unresolved Fork claims count, and Host Terminal can coexist with pending Stop and absent native-retirement proof. [C–D]

There is also a direct corruption counterexample: remove an unrelated required history object. The current validator refuses publication; a current-worker-only validator may publish. That is an explicit behavior change. [A]

2. Can historical integrity and ordinary runtime admission be separated?

Conditionally, yes. The brief does not establish that this can already be done while preserving every current guarantee.

Required trust and freshness proof

Before implementing reuse, inspect and document these obligations:

Obligation	Required proof
Trust and custody	Identify every principal that can mutate histories, registrations, directories, policy, account state and keys. Establish which mutations the root lock actually excludes.
Complete evidence	Bind reused material to exact authenticated objects, reference inventory, owners and relevant identities. Preserve uniqueness, coverage and absence proofs.
Invalidation	Enumerate all changes that invalidate a premise, including same-lock mutations, cancellation, failure finalization, ownership changes, recovery and independent policy changes.
Publication ordering	Preserve the original guarded boundaries, or prove an equivalent linearization point. Validate fresh premises before the durable effect under the existing mutation protocol.
Recovery	Discard uncertain volatile snapshots. Recover through existing authoritative evidence; an empty cache or index cannot establish that no obligation remains.

An exclusive root lock excludes participating writers; it does not alone establish immutable filesystem state. Immutable bytes in memory also do not prove that the original path still exists, its ancestor directories remain unchanged, or key custody remains valid.

Consequently, the narrow prototype should reuse only historical reconstruction whose premises remain valid within its proved scope. It must retain every graph predicate and every required fresh physical and authority check. End reuse on an invalidating mutation, guard release, recovery transition or uncertain error. Equal revisions, identical bytes and matching results cannot establish permission to reuse. [A]

Any index or SQLite projection remains derived state unless the existing authority protocol proves its completeness and freshness. A valid signature does not establish that a checkpoint is the newest one. Inspect the rollback protection that actually exists; do not assume a new monotonic counter or claim stronger protection than the underlying authority provides.

The impossibility boundary

Suppose publication must immediately reject deletion of any unrelated historical object, and those objects can change without a trusted, complete invalidation mechanism.

An algorithm that does not observe one such object cannot distinguish:

an intact store; and
the same store with that unobserved object deleted.

Under that model, worst-case sublinear reads cannot preserve the requirement. A signed summary or Merkle root does not prove that every referenced archive object still physically exists.

The available choices are therefore:

Retain full inspection.
Prove that existing custody and mutation mechanisms make unseen changes impossible.
Explicitly change when archive-only corruption is detected.
What the separated contract would change

A candidate contract could freshly validate current authority, active obligations, necessary historical conclusions and global conflict proofs. Raw archive corruption would then be detected during full verification/recovery or when affected raw history is reopened, potentially after an unrelated operation has succeeded.

That change must cover publication, completion and retirement explicitly:

All must refuse missing, corrupt or unknown evidence on which their authority transition depends.
Previously unobserved archive-only corruption could escape detection until a defined verification boundary.
My conservative starting policy would globally fence successful authority transitions once authority-store corruption is discovered. Any independently authorized native containment path should be specified separately; it cannot manufacture successful settlement.

Crash recovery must retain ambiguous obligations or refuse progress. It must never interpret a partially written projection, missing retirement record or interrupted transition as successful release.

3. Should settled workers leave the active validation population?

Yes, through an authenticated transition proving that no live obligation has been omitted. This is the stronger scalability direction, subject to the historical-integrity decision above.

The lifetimes must remain distinct:

Concept	What it establishes
Capacity occupancy	Whether an admission, reservation or claim remains charged under the accounting contract
Active validation membership	Whether the worker remains an ordinary graph-validation candidate
Surviving dependencies	Whether other work still needs its lineage, authorization or ownership evidence
Native settlement	Whether the original execution owners have authenticated the relevant terminal outcomes
Preservation	Retention of overlays, histories, accepted-work attribution and audit evidence
Late readiness	Whether initiated operations can still produce execution or attempt publication

An acknowledged Stop can have a defined accounting consequence without proving native retirement. Host Terminal, empty cgroup and preserved overlay likewise cannot substitute for the missing owner joins. The current live case remains unresolved. [C–D]

Conditions for removing active membership

Require:

Exact ownership joins: worker, operation, accepted work, session authority and original World realization agree across their existing owners.
An effective fence: new work and child obligations cannot enter through the retiring authority; races with initiated operations are resolved.
Settled or explicitly transferred obligations: accepted work, cancellation/failure finalization, reservations, Fork claims and in-flight ownership have authenticated outcomes.
Recoverable durability: the membership transition, retirement evidence and any accounting release have proved ordering and crash behavior.
Persistent rejection of resurrection: sufficient authenticated evidence remains to reject stale readiness, replay, identity reuse and double release.

A child may outlive its parent if its authority and obligations have become independently owned or durably transferred. Removing the parent from active membership must preserve the child’s necessary lineage.

Rejecting late readiness also does not prove that no late process exists. Any actual execution remains an obligation for the appropriate native owner.

Physical retirement is a separate operation. It requires the original backend/store, exact World and generation, boot/hierarchy/cgroup birth evidence, settled owner joins and durable outcome. Selected-entry retirement grants no execution cleanup; overlays remain preserved. [E]

Global uniqueness, coverage, policy, revocation, accounting and non-resurrection remain enforced at their original scopes.

Finally, retiring graph registrations solves only one growth source. Every authority snapshot could still scan all V3 histories, and a current worker could still have an unbounded lineage. A successful architecture must address eligible graphs, histories read and dependency depth.

4. Concurrent Worlds and workspace Lanes

Decide identity, ownership, accounting and fencing now. Defer general scheduling and migration machinery.

Preserve B03’s proposed ownership boundaries: Workspace owns Lane identity and association history; Host session authority owns posture and binding; backend owns physical realization; receipt registry owns acceptance; supervisor owns terminal evidence; retained runtime owns workers. These remain design inputs, not demonstrated production behavior. [E]

Decisions needed now
Keep references distinct. Carry Workspace/Lane identity, exact World realization, association revision, accepted-work identity and configuration provenance separately. A display name, provider session ID or configuration hash supplies none of the others’ authority.
Define actual isolation. Multiple agents sharing a World share some physical resources. Lane labels do not create isolation. Incompatible policy or environment requirements need separate realizations or proved internal separation.
Name capacity scope. The observed accounting was authority-store-wide, including denial in a fresh workspace. Preserve that scope until deliberately changed. Resolve the effective configuration behind the separate observations of five and fifteen; neither is a universal default. Per-Lane limits must not multiply a shared global allowance. [C]
Fence reassociation correctly. Fence new acceptance under the old association before the new association becomes effective. Already accepted work retains its original attribution and binding. Do not accidentally invalidate its legitimate completion or readiness merely because the current association revision changed; apply its retained binding and current authorization rules.
Protect shared and sibling resources. Retiring one worker or Lane must not retire a shared World or remove resources still owned by another participant. Match the original backend/store and physical birth identity; reused paths or names are insufficient.

Baseline, mutable overlay, accepted bindings and Lane membership have different lifetimes. Reassociation must not silently overwrite an environment still serving accepted work.

Separate Worlds also remain coupled through any shared authority store, capacity domain and root lock. Physical separation alone does not establish independent failure or availability domains.

Defer dynamic pooling, World migration, generalized association topology, broad lock sharding and per-Lane quota products until these boundaries are proved. The selected-sync experiment does not establish production mounted custody or cross-owner crash recovery. [E]

Ranked offline experiments
1. Differential snapshot-boundary experiment — first

Use the unchanged actual publication path as the reference. Retain every graph check and required fresh check.

First build a compact ledger of each reusable input: owner, mutators, protecting lock/custody, exact identity, invalidation events and final-use boundary. Then compare reference and candidate under deterministic mutation schedules.

Measure outcomes and durable effects alongside root acquisitions, wait/hold time, full walks, history reads and reuse invalidations. Keep historical population, active population and lineage depth distinguishable.

Safety falsifier: after initial materialization, delete or substitute an unrelated history at a point where the reference subsequently checks it. If the reference refuses and the candidate publishes, the candidate has changed the contract. Same-lock mutation or intervening revocation producing stale acceptance is equally disqualifying.

Strategic falsifier: safe reuse removes approximately the observed local duplication while cost continues growing with settled history. That falsifies snapshot reuse as the solution to bounded startup, although a small isolated optimization may remain worthwhile.

Do not expand reuse across guarded boundaries merely to pursue the larger gross ceiling.

2. Authenticated active-membership and historical-proof model

After specifying the integrity contract, model retirement, surviving lineage, unresolved claims and authenticated membership completeness.

Hold active obligations fixed while increasing preserved history. Count both graph work and underlying authority-history reads.

Falsifier: proving membership completeness or surviving ownership still requires reconstructing all historical sessions. The proposed transition has not yet achieved bounded ordinary work.

3. Ordinary lifecycle fixture

Replace synthetic reservation proof with the ordinary registry. Exercise startup, accepted work, cancellation/completion, settlement and retirement, including retained worker-requested Fork with Host authorization of the exact child.

Then add concurrent Worlds and reassociation races. This is required before retrying the failed live callback.

Required race and corruption cases
Injection	Required result
Policy/account change, revocation or key-custody change between guards	No stale authorization
Same-lock mutation or guard release after snapshot creation	Affected reuse invalidated
Missing history or file/directory substitution with unchanged bytes	Existing required refusal preserved
Duplicate foreign claim, missing registration or invalid absence proof	Uniqueness and coverage enforced
Two Worlds compete for the last shared slot	Capacity owner serializes the permitted outcome
Retirement races with readiness or Fork approval	No forgotten claim, resurrection or double release; actual late execution remains tracked
Crash around fencing, settlement, membership removal or release	Ambiguity remains an obligation; no inferred success
Reply lost after a durable effect	Recover the exact outcome; no automatic replay
Old authenticated projection presented after a known revocation	Freshness established through existing authority, or reuse remains unqualified
Reassociation races with acceptance; sibling identity is substituted	Original accepted attribution preserved, stale new acceptance fenced, sibling resources untouched
Minimum conditions for safe live qualification
Resolve or demonstrably contain existing unknown outcomes. No replay or forced cleanup. A fresh workspace is insufficient if it shares the same authority and capacity domain.
Pass the differential suite and ordinary reservation lifecycle. Include completion, failure finalization, recovery and worker-requested Fork settlement—not only direct Fork.
Obtain a coherent causal trace. Correlate request/queue time, root-lock wait, lock-held work, graph/history work, publication, reply, disconnect, native completion and settlement using explicit common timing boundaries.
Meet existing configured deadlines and capacity rules at representative active, historical and lineage sizes. Longer deadlines or larger limits do not qualify the architecture.
Progress through a contained lifecycle: one worker through authenticated settlement, then a retained worker’s authorized child, then concurrent Worlds and reassociation. Verify preserved overlays and sibling safety at each stage; stop progression on an unknown outcome.

## Claude adversarial prompt

The following instruction preceded the identical ChatGPT Pro prompt above.

You are an independent adversarial Claude Code reviewer. Attack the following architecture and proposed change before users do. Focus on the four questions. Give concrete failure sequences, races, security and isolation errors, leaks, silent data corruption, invalid inferences and the smallest falsifying experiments. Challenge the evidence and the proposed alternatives. No compliments. This is a design challenge using bounded experimental evidence and a draft contract diff excerpt. No tool use or other context.
