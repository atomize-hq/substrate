# Cumulative engineering checkpoint · 2026-12-04

The ordinary subscription qualification used the existing `built_in:codex-subscription` and `gpt-6.1-terra` route. Provider TLS and actual native model turns were checked. Fresh workspaces, operations, workers and Worlds kept their own identity and physical resources. The tests preserved Start199 and earlier unresolved scopes without replay.

## Recoverable source and artifacts

P_FORK_OWNERSHIP is the private cumulative candidate. It contains the full binary-capable Git patch against `c128952e9580474f27ffa1cd52b0b12cf6a35cfb` and the three additional source files in that same patch. The patch SHA-256 is `1489b82a0c4fbcfc27bae56a2f1532267cf3a0b99460361064df10b5a7e26ad6`. Regenerating the tracked and untracked patch from A matched byte for byte. Reverse application against A and forward application against a temporary index at the stated base both passed. Use a separate checkout at the base for recovery, apply the patch there and verify its complete staged-plus-unstaged content before building.

`source-status.txt`, `untracked-implementation.txt`, `source-correspondence.txt`, `build-inputs.sha256` and `candidate-build.log` capture correspondence and the locked Linux release build. Cargo 1.89 and Rust 1.89 built the three packages `substrate`, `world-service` and `substrate-gateway` together using `cargo build --locked --offline --release -p substrate -p world-service -p substrate-gateway`. The exact hashes cover the five selected binaries and the installed native Codex runtime. The private archive preserves all five selected artifacts with hashes verified before and after packaging. The live service used the temporary override recorded alongside the manifest.

The cumulative source includes several distinct kinds of work.

- Product corrections cover guarded admission, exact retained startup and Stop, authenticated World custody and closeout, denied Spawn reservation publication, exact result retrieval and durable completion notices, parked retained handoff, scoped native Host routing, and typed Fork intent and review. The managed gateway refresh repeats full authentication on the typed monotonic advance and remains bounded.
- Diagnostic material includes earlier authority and observation probes, bounded listener closure reasons and a fixture-only home handoff trace. The history and shared validation experiments also remain in the cumulative patch. Evaluate and split them before product integration.
- Experimental accommodations include the twenty-minute observation window for the exact already-issued ordinary Fork, the harness's longer socket and observation windows, and a scratch workspace capacity that counts retained occupancy including preserved earlier claims. The default capacity was separately qualified live. The longer ordinary Fork window does not explain or correct the native reply failure.

`qualification-evidence/` preserves the exact final typed scope, pre-review inbox, refusal, transport state, supported Stops, terminal parent, physical World status and historical comparisons. The full private live series remains in Q. The source worker is stopped and the parent is Terminal. The current unregistered child has a pending Stop with no checked retirement and the authenticated World remains physically held. That evidence is insufficient to infer release of the cgroup or overlay.

## Verification record

- The coherent release build, formatting and diff checks passed. Capacity denial reproduced the orphan reservation before the correction. Afterward 40 ordinary integration tests passed and eight were ignored. Genuine denial at the configured capacity left no new reservation and the parent and World retired. [Spawn evidence](SPAWN-CAP-20261204.md).
- Six Fork regressions, 37 ledger cases and 18 dispatch and supervision cases passed. The eight isolated SDK JSONL tests passed. The separate SDK test copy omitted an unrelated custody-test initializer that predated the work. The installed release used the full production source.
- The broader ordinary run recorded 67 passing cases, eight ignored, and one `EAGAIN` during a successor transport fixture. The exact fixture passed in an isolated rerun. Five current World Service handoff tests passed, including valid, invalid, withheld and queued replies, exact argument shapes and owner-drop supervision. The checked-in test peers exercise the protocol with synthetic owners. They cannot establish which live native wait or I/O error caused the latest refusal.
- Private logs include `home-handoff-regression.log`, Q/native-typed-fork-qualification-20261204/shell-fork-final.log, Q/completion-inbox-live-20261204/ledger-regression.log, Q/completion-inbox-live-20261204/notification-supervision-shared-tests.log, and the ordinary and isolated successor logs in the corresponding retained park scopes.

## Observed timing

These are individual measurements from different experimental runs and authority-store sizes. Harness waits, provider work, shared validation and polling may overlap. Values with a file or observation endpoint measure when the evidence was observed.

| Workflow | Measured interval | Private evidence |
|---|---|---|
| Public World Task with completion inbox | 235.1 s from launch to observed park, 278.7 s to checked World exit, 408.0 s to the manually resumed Host's reported answer, 412.5 s to parent Terminal and verified physical retirement afterward. | Q/completion-ephemeral-live-20261204/qualification.log |
| Retained creation on the latest typed scope | 83.5 s from fresh REPL launch to checked Host readiness, about 854 s to durable source registration and 955 s to observed native source readiness. Includes Host startup and checked authority work on the installed store. | Q/retained-typed-fork-native-ownership-20261204/live.log and readiness.log, scoped R0 registered_at |
| Two attached retained continuations | 197.5 s and 179.9 s from the individual accepted receipt timestamps to each assistant answer event. Both results passed the terminal inspector. The later parent Stop took 5.1 s and REPL close followed after 1.6 s, with physical retirement checked afterward. | Q/world-result-20261204-retained-verified/operations.log and live.log |
| Retained work and delivery across park | 115.1 s from checked pending-at-park proof to observed checked terminal, then 11.5 s to the inbox observation. The manually resumed Host answered and exited 0. Its 13 min 19 s from the inbox observation also includes an attempted Fork and therefore does not isolate result-read latency. | Q/retained-park-fork-native-handoff-fresh-20261204/accepted-pending-at-park.json, terminal-after-park.json, inbox-after-terminal.json and resume.code |
| Checked direct native Fork and closeout | 238.6 s from observed source readiness to the checked direct Fork log and 841.6 s from initial REPL launch through parent and REPL settlement. Includes inherited answer, subsequent exact turns and native Stops. | Q/worker-current-20261203-fork-provider-terminal/readiness.log, direct-fork.log and live.log |
| Latest worker-requested Fork | About 773 s from the recorded authorized claim to the transport frame's timestamp. The native home reply refusal followed 45.6 s later. The exact parent Stop took 9.0 s. Physical close remained unresolved. | P_FORK_OWNERSHIP/qualification-evidence and scoped R0 Fork registry |

Post-park answer retrieval and native Host reporting qualified separately from closeout of the combined result-and-Fork experiment. The failed native Fork timings have no child readiness or completion measurement. Release, installation and full workspace performance qualification remain separate gates.

## Later timing and recovery boundary

The fresh 2026-12-04 diagnostic correlated SDK timeout, checked child termination and service `BrokenPipe`, and exposed an unintended historical observer recovery by REPL startup. The forward diagnostic service and restored temporary settings, exact source and artifact digests, new unresolved child scope, scoped historical comparisons and in-progress latency candidate are recorded in [Fork timing evidence](FORK-TIMING-20261204.md). The original cumulative patch and all prior evidence remain unchanged.


## Final live stop boundary

The final fresh public attempt reached its original source Spawn deadline without checked readiness and stopped before any worker proposal or Fork. Readiness appeared only afterward. Supported source Stop remained pending native retirement; parent Stop reached Terminal with World retirement unresolved. The World retains an active binding, empty cgroup and raw upper. Historical guards passed in this final scope; the earlier REPL observer change remains explicitly preserved. Forward service settings and temporary scratch were restored. The candidate is built and tested but its Fork callback and end-to-end lifecycle remain unqualified. See [exact timing, identities and settlement](FORK-TIMING-20261204.md).
