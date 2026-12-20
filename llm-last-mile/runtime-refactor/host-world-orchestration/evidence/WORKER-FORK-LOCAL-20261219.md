# Worker-requested Fork on ordinary Linux · 2026-12-19

The [December 4 request](TYPED-FORK-20261204.md) stopped before a checked child outcome. The [timing trace](FORK-TIMING-20261204.md) put the authenticated launcher reply after the SDK's 60-second initialization deadline. Fresh local fixtures on `d1b31d1fb` completed initialization inside that deadline. They do not recreate the historical account or store. No timeout changed.

## What the fixture exposed

A session handle could release Toolbox success while the child's first provider response was still withheld. The Host refreshed its Toolbox before initial registration advanced authority, so its next call encountered a stale episode. Independently, review settlement entered a legacy writer that rejects activated Host authority. The caller discarded the failure. The request remained pending, unread and eligible for automatic attachment even after both Workers stopped. A passive recommendation ID could also initiate a launch.

The ordinary Fork observer now waits for checked native completion, the matching terminal and durable registration before advertising readiness. The existing episode refresh still checks the same publisher, participant and episode. The Host validates the original receipt and journal event and checks the canonical request file before issuance. After registration it verifies the same source, World, deterministic claim and checked child under matching authority observations. A conditional write resolves only that request and supersedes any eligible or claimed attachment. An identical retry joins the same resolution. If the write fails, the error identifies the registered child so the Host can retry the same request without another native launch.

## Local proof and limits

The [Linux regression module](../../../../crates/shell/tests/support/worker_requested_fork/mod.rs) uses a scripted attached Host and real Codex 0.156.1 for the Worker and child. A [loopback Responses fixture](../../../../crates/shell/tests/support/worker_requested_fork/responses.py) supplies model replies. The test exercises the managed MCP tools, private intent delivery, authenticated dispatch, native Fork, explicit resume IDs and public inbox. No account or external model service participates.

Run each ignored case in `repl_world_first_routing_v1` by exact name in a fresh authenticated Linux test installation. The supervisor supplies a private home, installation witness, service socket, PID and cgroup namespaces, loopback-only networking, and the verified 0.156.1 CLI and code-mode host in `/bin-fixture/pinned`. Never use a shared runtime home. The machine-local runner and original reproduction are preserved separately.

| Case under `worker_requested_fork::` | Required observation |
| --- | --- |
| `test_immediate_child` | The response already has checked registration. An exact retry joins one child. The original Host independently continues and stops both Workers. |
| `test_delayed_child` | While the provider is held, there is one claim, no completion, no registration, no review change and no successful response. |
| `test_interrupted_child` | With the request file unavailable during settlement, the Host receives the registered child ID and explicit uncertainty. Restoring the request permits state-only reconciliation. |
| `test_failed_child` | A local provider error before checked completion leaves one unresolved claim. Review remains unchanged and retry refuses redelivery. |

All four cases passed on the local candidate based on `d1b31d1fb`. The existing authenticated exact-retry test also passed. All four cases now refuse a substituted ID, a passive recommendation, a duplicate request ID and a misplaced request before admitting the real request. The three successful paths check the source-only marker in the child, distinct native identities, independent accepted turns and answers, both Stop acknowledgments, parent Terminal and disappearance of the World cgroup. The private supervisor recorded a retired World binding after each run.

The earlier performance pass qualified 4,939 enabled workspace tests, 16 benchmark checks and 165 documentation tests after reruns. Three ACL checks needed the isolated Rust 1.89 toolchain link restored. A parked-continuation test hit its Host-ready timeout three times under load. With matched CPU affinity it passed with unchanged deadlines on both debug builds (129.04 and 129.69 seconds) and both release builds (30.32 and 30.36 seconds). Those are complete two-session case times. The cause of the earlier timeouts is uncertain. Formatting and strict all-target Clippy passed. The workspace inventory kept 91 declared ignores and three deferred protected cases separate. The opt-in results above are additional.

The separate native Gateway Fork and World history controls passed with isolated local services and a loopback DNS responder. One extra World fault control stopped at its missing-session diagnostic on both untouched `d1b31d1fb` and the candidate. Both refused the unknown ID without new work but returned a redacted nonzero exit instead of `session not found`. The later fault checks in that test remain unqualified here.

The subsequent first Host terminal fix passed 4,942 enabled tests, 16 benchmark checks and 165 documentation tests on the first complete run. All earlier test identities, routes and results matched. The three new cases passed. Strict Clippy and formatting passed. The four opt-in Fork scenarios and exact retry passed again. Separate native Gateway Fork and World history passed with the same outstanding World fault diagnostic.

## Matched local release timings

The reference is the local Fork repair above, including its registration and settlement guarantees. The candidate removes duplicate row validation and checks the receipt and child against one authenticated snapshot per decision. The loader still scans the session to reject duplicate obligation IDs. The producer must still check the canonical location, publish conditionally and reauthenticate after a native effect. No timeout, retry budget or Codex launch setting changed.

A common authenticated driver ran 16 matched pairs per history size, alternating which build went first. Both used Rust 1.89.0 release builds, the same scripted Host and loopback Responses, and real Codex 0.156.1 Workers. All 64 fresh Worlds retired. The first three blocks overlapped other local work. The fourth followed the workspace suite. Every sample is included.

Times are milliseconds. Prior and candidate columns show medians. The change column is the median of within-pair differences, with negative values indicating a faster candidate. The range describes the middle half of the paired differences. Spawn precedes the measured source turns. Continue ends at the acceptance receipt. Direct Fork is a later control after the requested child stops.

| Source turns | Action | Prior ms | Candidate ms | Paired change ms | Middle 50% of changes | Faster pairs |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Source Spawn | 878.0 | 877.9 | -24.7 | -25.2 to +33.0 | 11/16 |
| 1 | Continue with request | 442.4 | 439.0 | -2.2 | -16.7 to +18.8 | 10/16 |
| 1 | Worker-requested Fork | 784.5 | 772.1 | -3.3 | -18.1 to +7.3 | 11/16 |
| 1 | Exact retry | 192.8 | 184.1 | -7.5 | -10.1 to -4.4 | 15/16 |
| 1 | Direct Fork | 858.8 | 873.1 | +9.4 | -2.6 to +27.4 | 4/16 |
| 1 | Child Continue | 686.7 | 683.4 | +3.3 | -4.9 to +9.4 | 7/16 |
| 1 | Source Continue | 595.0 | 594.1 | +0.5 | -10.2 to +17.9 | 8/16 |
| 4 | Source Spawn | 902.5 | 903.1 | +0.1 | -74.8 to +131.8 | 8/16 |
| 4 | Continue with request | 482.6 | 481.1 | +3.0 | -5.0 to +7.2 | 7/16 |
| 4 | Worker-requested Fork | 832.9 | 832.1 | -3.1 | -31.9 to +5.1 | 9/16 |
| 4 | Exact retry | 204.7 | 197.3 | -7.8 | -10.8 to -5.7 | 13/16 |
| 4 | Direct Fork | 907.4 | 906.3 | +14.6 | -12.6 to +28.5 | 7/16 |
| 4 | Child Continue | 730.8 | 737.2 | +6.6 | -3.0 to +25.4 | 6/16 |
| 4 | Source Continue | 633.9 | 637.5 | +7.1 | -9.2 to +18.7 | 6/16 |

Exact retry was faster in 28 of 32 pairs. The median gain for the full Worker-requested Fork was about 3 ms at both sizes. Spawn arm medians were within 1 ms. Continue receipts varied in both directions. Direct Fork was slower in 21 of 32 pairs, with median paired increases of 9.4 and 14.6 ms. Six of eight direct controls were slower in the last block. Treat this as a possible regression. The direct control follows the requested child in the same session, so these runs cannot isolate the cause. The [fresh-session comparison](#direct-fork-in-fresh-sessions) below removes the preceding request and child. Increasing the source history from one to four turns does not establish behavior in a long-running store.

## Source Spawn and selected history

A fresh source Spawn overlapped completion of the first attached Host turn. A diagnostic build observed the selected history read expecting V3 root revision 13 and capturing 14. The attached-turn count changed from zero to one. The read correctly refused the different root with `AuthorityRootReplaced` before any native Worker callback. This demonstrates a cause of the observed refusal. The original uninstrumented incident cannot be attributed conclusively.

The Linux history reader now keeps the same authority lock from semantic preflight through authentication of the selected chain and final verification. Callers supplying an earlier V3 root still require full equality. A deterministic local comparison published a second continuation in the old gap and reproduced the refusal. On the candidate the competing writer encountered the held lock. The reader saw the original chain and the next read saw both versions. The regression checks one preflight and one lock acquisition. Replacing the root with identical bytes still fails on both a present and an absent session.

## First Host terminal publication

In earlier fresh source-only fixtures, both builds reached Worker readiness without a checked first Host terminal. Exit stayed deferred. Two disposable diagnostic runs observed failures in current Host run custody finalization and in the revision check between the Gateway observation and the separate registered-source read. The uninstrumented attempts do not identify which refusal occurred. These runs do not measure the frequency of the race.

The prior reader failed a controlled overlap with `attached REPL root moved during capture`. A Worker could advance the revision between Host authentication and the read of the registered source. On the new path, native completion is checked before locking. The writer authenticates the original current Host, Start, workspace, descriptor, exact continuation registration and native thread against one existing V3 root. It holds the same lock through publication and revalidates physical custody at the write boundaries. An exact duplicate joins without another write. A conflicting terminal or a replaced root still fails.

The [three regression tests](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/current_host_run.rs) exercise both publication orders, one lock acquisition, one durable record, changed registration, conflicting evidence and byte-identical physical substitution. Of 15 prior-build startup probes, three reached Worker readiness without recording the first Host terminal. All 14 candidate probes recorded it. Thirteen reached Worker readiness and exited cleanly. Seven of those also counted native launches directly and observed exactly one each. One failed earlier in Spawn as described below. The probes varied scripted Host timing and issued Spawn without waiting for the first terminal. These counts do not estimate incidence. No product sleep or automatic retry was added.

## World publication during Spawn

One fresh fixture refused with `World publication authority moved during current-run capture` before a Worker launched. The first Host terminal was already durable at revision 12. A disposable diagnostic copy of the **prior** build paused between the two reads in [ordinary World publication](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/world_bound_controller/publication.rs). It captured revision 11, then revision 12 with the terminal present, and refused at the unchanged equality check. This reproduces the mechanism. The uninstrumented failure does not identify the exact intervening writer.

The same diagnostic reproduced 11 → 12 on the build with the Host terminal fix. The [publication reader](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/world_bound_controller/publication.rs) now derives the active controller, original Start or unique applied successor, typed Host run and canonical publication proof from one existing, read-only V2/V3 snapshot. The lock precedes root capture. It is released before external selection checks or any World operation. The existing effect owner still checks the exact observation and root bytes. A proof captured before a later write cannot authorize work against the newer preimage. The Gateway API and general current-authority resolver are unchanged.

A [controlled writer test](../../../../crates/shell/src/execution/agent_runtime/ordinary_world_integration_tests.rs) advanced the Start submission barrier. The previous build refused the capture when its read lost custody. On the candidate the writer encountered the held lock, the initial capture completed and the old proof was refused after publication. A fresh proof was accepted. Separate cases refused replacement of the workspace and byte-identical substitution of the authority file. Six authenticated startup probes exercised both publication orders with one native Worker launch, a durable first Host terminal and clean exit each. The timing offsets are private fixture inputs. They do not estimate failure rates. No product retry or delay was added.

## Direct Fork in fresh sessions

The same two optimized builds from the earlier timing table ran 16 additional matched pairs per history size. Each fresh session had only ordinary source turns before its first Direct Fork. No Worker request, recommendation, retry or other child preceded it. The common driver checked registration, distinct native identities, inheritance, independent continuation, Stop and retirement in 64 separate Worlds. The CPU set and order were balanced. Some blocks overlapped local builds or tests.

| Source turns | Earlier repair (ms) | Performance pass (ms) | Median paired change (ms) | Middle 50% (ms) | Slower pairs |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 735.0 | 741.4 | +6.8 | −17.2 to +21.5 | 9/16 |
| 4 | 804.8 | 782.8 | −4.9 | −46.8 to +27.0 | 7/16 |

The earlier slowdown after a requested child did not recur consistently in fresh sessions. The paired change in native initialization was +0.93 and +0.03 ms. The included home history read changed by +0.70 and +0.77 ms. These controls do not rule out an order effect, a small regression or a cost in longer histories. No Direct Fork authority check was changed.

A second driver alternated the fresh and post-request sequences on both builds in 32 Worlds. In all 16 comparisons within the same build and source-turn count, the later Direct Fork took longer. The median difference was +112.8 ms. The interval from call entry until the native MCP receive timer was armed grew by 72.2 ms. Time from native child and pipe settlement to the response grew by 23.3 ms. These intervals include multiple operations. They do not identify a validation cost. The paired build changes after the request in this smaller sample were −0.2 and −25.0 ms, four pairs per size. The earlier build-to-build slowdown remains unconfirmed. Both builds show a clear cost associated with the longer sequence.

The immediate comparison for the **Host terminal change** used another 16 fresh-session pairs per size. During workspace qualification the paired Direct Fork changes were +6.17 and +5.65 ms. After qualification they were −4.66 and −4.94 ms. Pooled changes were +0.65 and −2.19 ms, with 15 of 32 slower. The secondary Spawn measurement shifted by +0.12 and +24.99 ms. The latter equals one PTY polling interval. Spawn precedes the differing turn counts. The following comparison timestamps the read that completes the readiness message.

## Spawn timing and accumulated session cost

An authenticated private PTY driver measured Spawn from command submission to the read containing the last readiness byte. The result includes transport and scheduling. It removes the previous 25 ms polling step from the measurement. No timing code runs in the product.

The immediate comparison for the **World publication change** after workspace qualification used the same optimized builds and driver within each pair. Each build ran the same sequence in a fresh World. The order was balanced across one and four source turns and across plain sessions and sessions with a requested child, exact retry, child Continue and Stop. Changes are medians of paired differences in milliseconds. Negative means faster.

| Operation | Pairs | Paired change | Middle 50% |
| --- | ---: | ---: | ---: |
| Spawn to readiness | 16 | −10.74 | −22.2 to +3.0 |
| Direct Fork | 16 | +2.66 | −11.7 to +21.4 |
| Continue receipt | 16 | −8.92 | −12.8 to −1.2 |
| Worker-requested Fork | 8 | −2.92 | −9.4 to +4.9 |
| Exact request retry | 8 | −0.77 | −4.4 to +0.2 |

Ten of sixteen Direct Fork pairs were slower. A small regression remains possible. Excluding the first two pairs that could overlap a separate fixture build gave −7.93 ms for Spawn and +1.27 ms for Direct Fork. All pairs remain in the table. A separate 32-pair run during workspace activity gave −10.64 and +5.42 ms with wider spreads.

The full preceding sequence increased Direct Fork time in 8 of 8 comparisons on each build. The median increase was 110.88 ms before the change and 103.53 ms after. Four additional one-turn rounds on the candidate isolated the larger cost to an earlier child lifecycle. A Direct Fork and Stop added 96.00 ms over plain sessions. Completing a requested Fork and stopping the child added 89.54 ms over a pending request. A pending request with recommendation alone changed time by −0.79 ms, an exact retry by +2.85 ms and an earlier child Continue by +14.73 ms. The full sequence added 110.41 ms, including 72.07 ms before native initialization and 24.19 ms after child and pipe settlement. These windows span multiple operations. They do not identify a specific expensive check. All 120 timed Worlds retired.

Workspace qualification passed 4,945 tests, 16 benchmark checks and 165 documentation tests. The three new World publication cases accounted for all changes to enabled test results. Formatting and strict workspace Clippy passed. The separate optional native fault fixture still failed on the expected missing-session wording. Later assertions in that fixture remain unqualified.

## Earlier child still active

A separate local control allowed three retained Workers. It issued two successive Direct Fork calls with the same source and prompt and no Worker obligation. With the first child registered and unstopped, both attempts on each build reached a second native app-server registration and refused child home handoff during [parent validation](../../../../crates/world-service/src/service.rs). The Host saw an unknown or refused initial execution. The redacted detail does not establish the failing predicate or the second effect outcome. The private supervisor reaped the four failed fixtures. Normal durable retirement was not established for those cases. All four controls with the earlier child absent or stopped passed and retired under the same limit.

The refusal on both builds prevents assigning the additional time to Stop alone. The following investigation used new authenticated fixtures and did not redeliver any historical input.

## Active sibling investigation

The [retained slot rule](../../../../crates/world-service/src/member_runtime.rs) allows a primary and one direct child per session, World generation and backend. A bootstrapping or resumable child occupies that slot. The existing test `register_member_rejects_second_live_fork_child_in_same_slot` requires refusal even when overall Worker capacity remains. The defect is **late detection**. It leaves durable work unresolved and reports an ambiguous outcome to the Host.

The [Fork publication transaction](../../../../crates/shell/src/execution/agent_runtime/dispatch_policy_commitment.rs) checks the source and overall capacity. World Service reserves a fresh participant ID and consumes the one-use receiver. Native startup begins before member registration checks the shared slot. The instrumented sequence was occupied slot, failed registration, [cancellation and disposal](../../../../crates/world-service/src/prompt_fulfillment.rs), then a [closed native effect owner](../../../../crates/world-service/src/service.rs) at home handoff. The warning named parent validation because the closed-owner check is the first check there. The callback did not reach parent-policy comparison. The Host received `ordinary_initial_execute_refused_or_unknown`.

The refusal reproduced with three and four allowed Workers, a different second prompt, a 1.5 second gap and a first child created through a settled Worker request. At response and 800 ms later, the new sender claim matched a consumed receiver. The original child record was unchanged. There was no second guest invocation, loopback child request, transport Start, completion, registration or durable retirement. The app-server wait and pipe joins settled and the test supervisor reaped the service. Private World state still reported active. This evidence applies to the sampled order only. Treat existing uncertain attempts as consumed. Eight slot, source and history unit tests passed.

**Proposed repair** keeps the one-child rule. At new Fork issuance, after handling exact joins, use the existing locked admission and policy population to reject an occupied direct-child slot before publishing another commitment or sender claim. Include unresolved reservations and pending Stop. Require checked retirement or acknowledged Stop to free capacity. Preserve the service's stale-entry rules and promotion when the primary leaves. Reserve the actual slot atomically before receiver consumption and native startup, with final registration still authoritative. Test concurrent fresh calls, exact joins, unresolved claims, Stop races, controller changes and replacement after checked closeout. No product change was made in this investigation.

## Accumulated Direct Fork cost

Four matched rounds used one ordinary source turn, a three-Worker limit and fresh authenticated private Worlds. The unmodified release took a median 745 ms with no earlier child, 875 ms after one stopped child and 956 ms after two. Within-round median increases were 130 and 106 ms. All eight steps were slower. Two calls above 1.2 seconds remain included. Early runs overlapped a separate unit-test build. A three-round release repeat after compilation measured medians of 735, 823 and 902 ms, with paired increases of 85 and 96 ms. All six steps were slower. Across both comparisons and the extra controls, 36 successful fixtures retired normally and 13 active-sibling fixtures refused. The traced subset showed the same order in all four cases.

Private timing copies measured intervals without changing the release binaries. Overlapping times within each group were counted once. The retained admission registry accounted for the largest measured increase, about 47 ms per earlier child. Its canonical decoder ran 103 times including nested calls, and the key loader checked the registry seals 55 times at each depth. Aggregate decoder input grew from 0.92 to 2.08 to 3.21 MB per Fork, including repeated visits. Policy registry work added roughly 11 ms per step. Individual policy commitment validations grew from 1,258 to 1,717 to 2,176 across 128 registry checks. World effect revalidation remained at 34 calls. Authority root decoding grew by about 1 ms per step.

Each of seven [Fork registry operations](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_fork.rs) resolves the [registered graphs](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs) again. Each earlier registration added seven exact-current resolutions across the call. Inside those seven operations the resolutions took about 6, 10 and 15 ms. These observations overlap other work and do not predict optimization gains.

Before the initialization receive timer was armed, retained admission work took 21 ms with no prior child, 39 ms with the first still live and 50 ms after Stop. This shared interval isolates contributions from both registration history and Stop without treating a refusal as a fast successful Fork. After correcting admission, first evaluate sharing the authenticated admission decode between the target-open and population checks within one locked publication. Keep fresh authorization across effects, complete graph and seal checks, exact joins, physical revalidation and the bounded V3 parsing cache.

Installed and live Worker-requested Fork remain open. Preserve unresolved historical attempts. Keep the Codex pair pinned and all three UAA vendor overrides in place. Publication and registry cutover remain separate. C2 durable orchestration recovery precedes C3 reattachment and ownership recovery. Protected execution stays deferred pending an explicit decision.
