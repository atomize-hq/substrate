# Cache-free retained dispatch landing · 2026-12-15

## Local scope

The integration branch is `feat/runtime-refactor-e3-f-retained-codex-implementation`, based here on `fe1f698967877c16ce9889844001a51b9b82b2cb`. The product source combines the runtime work through `c128952e9580474f27ffa1cd52b0b12cf6a35cfb`, its verified 63-path overlay and the frozen cache-free changes through the retained dispatch comparison. The private observation manifest starts with `3bf60e6b`. The syntax experiment, benchmark instrumentation and earlier cache experiments remain separate.

The 187 product paths match the tested source byte for byte. The product-only Git tree before adding this record is `aae4f1c1400a8c36471b9906161b902166e09d95`. The private 2,848-file verification manifest has SHA-256 `2fdfabf7b52d4b80993a7c65cdb1fa88876a504d200e11fbbab26d66bb0b4c64`. Differences between the source snapshot and the integration branch outside those paths are confined to documentation and research records. Existing working-copy edits remain separate.

## Correctness and recovery

- Launch selection and request identity use the canonical bytes of the current decision. A retained dispatch observation reads the registration, typed Worker graph and admission under one authority lock. The next decision obtains fresh evidence. Release, policy, Stop and Fork checks retain their own boundaries.
- Review covered identity and key changes, authentication before use, publication ordering, partial writes and recovery. Injected sync errors at both publication and recovery boundaries for policy and supervisor storage produced all four expected refusals. This verifies error handling on the test filesystem. Physical power loss and media failure remain unqualified.
- Host enrollment and task delivery use the same signed session owner. Fixtures distinguish invalid seals from authenticated schema or ancestry mismatches. The tests exercise current participant identity, native input, durable admission, terminal replay and actual Worker Stop.
- A successful World replacement already retires the old producer before its PTY closes. The producer records that transition only after the backend completes replacement. Close still drains the PTY, confirms the tracee was reaped and verifies the old cgroup is absent. Removing a registry entry alone cannot confirm replacement. Normal terminal retirement still authenticates the exact Stop and settled work.
- The REPL Stop socket uses its original applied Start revision even when passive registration advances the delivery revision. A reattached Host with a still-routable Worker reports unresolved World retirement and retains the admission and cgroup. The successful public shutdown case explicitly stops its Worker first.

## Validation

Rust 1.89.0, Linux x86-64, locked offline dependencies, private homes and synthetic providers. The Linux runner inventories Cargo artifacts and checks every expected case against the ordinary, authenticated or dedicated Host fixture result. It uses the same fixture profiles and protected exclusions as the November 27 Linux gate.

- Formatting, default and warning-denying workspace Clippy, all-target workspace checks, debug workspace build, clean-target checks and release build, telemetry library, CLI version, documentation and 163 doctests passed. ShellCheck passed for 81 scripts.
- The x86-64 musl workspace distribution build passed with the existing `libc::time_t` deprecation warning. The static target skipped the telemetry shared library. A separate dynamic musl build using the Rust toolchain's musl unwinder produced the shared library and the musl loader resolved its dependencies.
- Shell lifecycle checks used a disposable install prefix. Deploy, status after deployment, shim doctor, health and removal succeeded. Status reported the expected absence before deployment and after removal. Host and World doctors returned 4 with no installed listener in the isolated namespace. The provisioning-context test used a simulated PID 1 and real ACL operations on private mapped users.
- Earlier runs exposed a missing fixture home directory, one child-environment read failure and a timeout waiting for a retained-turn terminal observation. Restoring the test home's expected directories fixed the fixture setup. The World target passed on replay. The retained-turn case passed five isolated repetitions and the full shell run without a timeout change.

### Final workspace run

`cargo test --locked --offline --workspace --all-targets --no-fail-fast` completed on all 184 targets with the profiled runner. The runner and Cargo both returned zero. All 4,996 discovered entries were accounted for.

| Outcome | Count |
| --- | ---: |
| Standard runner passed | 4,774 |
| Authenticated fixture passed | 84 |
| Dedicated Host fixtures passed | 35 |
| **Total tests passed** | **4,893** |
| Failed or unreached | 0 |
| Benchmark entries exercised in test mode | 16 |
| Declared ignored | 84 |
| Protected positives deferred | 3 |

The three standing exclusions were `test_e3f_authoring_producers_reject_wrong_kind_and_source_substitution`, `test_e3f_e2_policy_input_parity_and_parent_reconstruction` and `e3_e_selected_inventory_uses_distinct_roots_and_exact_shadow`. The test-mode benchmark entries do not measure performance. The earlier 24-run ext4 comparison remains the performance evidence for the frozen observation change. It measured paired median savings of 139 ms through first input and 47 ms for second Continue, with mixed results for individual stages. There was no new timing campaign on the integrated build.

## Remaining boundaries

The landing is local. Hosted CI, native macOS and Windows checks and the Linux AArch64 cross-build remain outstanding. Local cross-checks could not supply the Windows SDK tools, Apple SDK or AArch64 Linux target and linker. Installed service qualification, live model calls and changes to caching remain separate decisions.
