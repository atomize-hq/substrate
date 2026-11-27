# L1 ordinary Linux developer gate

**PASS on 2026-11-27** for source `540938d9f439ce508624f42f986bded23a8127c0` on the selected x86-64 Manjaro/systemd host. Cargo and the complete verified gate both exited `0`. This closes [LF-L1](../../linux-first-codex-release/ROADMAP.md#l1--ordinary-linux-developer-checks-and-refusal-gate) for that candidate. Current-candidate installer, installed workflows, live-account qualification, and preview publication remain under L2–L5.

## Coverage

The [case ledger](cases.tsv) accounts for all 4,911 Cargo-discovered entries, and the [target ledger](targets.tsv) records the Cargo runner exit for all 183 targets, including targets with zero tests. See the [verified summary](verified-summary.json) for the original gate counts.

| Disposition | Count | Evidence |
| --- | ---: | --- |
| Ordinary tests passed | 4,811 | 4,692 in the standard runner, 84 with authenticated bootstrap, and 35 with verified Host fixtures |
| Benchmark smoke cases passed | 16 | All discovered Criterion entries ran in Cargo test mode |
| Declared ignores | 81 | Discovered with libtest and retained in the case ledger |
| Approved protected positives deferred | 3 | Exact names below |
| Failed or unreached ordinary cases | 0 | Full configured test stage exited `0` |
| Doctests passed | 151 | Workspace doctest command exited `0` |

The following stages also exited `0`: formatting, default and strict workspace Clippy, the warm and clean all-target checks, workspace debug build, standard release build, ShellCheck, workspace docs, telemetry distribution build, and CLI version. The check in a private, initially empty Cargo target supplied the clean-build condition.

## Verified test configuration

The gate used Rust `1.89.0`, locked offline dependencies, default workspace features, serial libtest execution, and umask `022`. It ran from a private Git archive with zero mismatches across 2,837 tracked blobs. The scratch source root used mode `0755` for mapped namespace traversal. The private home, runtime, cache and configuration directories used mode `0700`.

The workspace command was `cargo test --locked --offline --workspace --all-targets --no-fail-fast` with a profiled Cargo runner. The runner checked the selected libtest population for each artifact against Cargo's inventory. The gate required a successful receipt for each of the 119 routed cases before it could return success. The [case ledger](cases.tsv) names each route. The 35 Host cases used mapped ACL/ownership, device, publisher, system certificate, or native process-ownership fixtures. All 84 authenticated cases used private installed identity and gateway witnesses with local fixture services.

The serial shell target passed its 2,030 standard-runner tests in **1,846 seconds** under a 3,600-second watchdog. The aliased World-routing case ran on its own with its original readiness assertion and passed in **307.29 seconds** overall. The retained World turn passed in **235.75 seconds** under its 420-second allowance. Authenticated Fork-child Continue passed in **565.68 seconds**, and the serial Workspace owner case passed in the shell target. The verified release binary had SHA-256 `af385717ba0c1c2f030655c57373b61afffbcd4fcb6b106c2fc401cb647c865a`.

## Protected deferrals and refusal results

The gate deferred these three protected positive cases:

- `execution::orchestrator_world_dispatch::tests::test_e3f_authoring_producers_reject_wrong_kind_and_source_substitution`
- `execution::orchestrator_world_dispatch::tests::test_e3f_e2_policy_input_parity_and_parent_reconstruction`
- `execution::agent_runtime::host_session_authority::facade::e3_e_authenticated_read_tests::e3_e_selected_inventory_uses_distinct_roots_and_exact_shadow`

All four required refusal cases ran and passed.

| Behavior | Test |
| --- | --- |
| Refuse held inventory ingress before callback | `test_v3_ordinary_world_passes_and_held_ingress_refuses_before_callback` |
| Keep protected routes absent from the baseline router | `e3_routes_are_absent_from_baseline_router_before_body_read` |
| Refuse ordinary initial streaming without a peer | `test_ordinary_initial_stream_refuses_missing_peer_before_body` |
| Refuse protected initial control without a peer | `test_initial_control_refuses_missing_peer_before_body` |

## Earlier unseparated workspace result

The [earlier unseparated summary](unseparated-summary.json) preserves exit `101` on the same commit. Its 183 targets yielded 172 passes, 10 failures, and one timeout. The raw inventory recorded 115 failed and 1,063 unreached cases. The verified run supplied the missing Host and authenticated fixture profiles and replaced the earlier 1,200-second shell watchdog. The unseparated exit remains a historical failure.

The control worktree retains the verified raw output, commands, configuration and per-case receipts under `.codex/orchestration/l1-full-verified-540938d9f-y8TELT/result/`. The unseparated output is under `.codex/orchestration/l1-linux-gate-540938d9f-xj0Ph1/result/`. Verify archived raw logs with these SHA-256 values:

| Raw log | SHA-256 |
| --- | --- |
| Verified `cargo-tests.log` | `142846ba82c8f8ba6753919478f41a4ce22a25fb4ab7b8bd34dbd721cd201472` |
| Unseparated `tests.log` | `5db6d179af07afb9d136cd264be2f5441c29451adb9980f092da3cf125d88237` |
