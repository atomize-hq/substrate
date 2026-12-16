# Canonical Linux product checkout · December 15, 2026

Use `/home/spenser/__Active_code/substrate` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap` for source changes,
tests, and runtime-refactor planning. The [worktree map](../README.md#locations)
keeps the original private evidence discoverable. The other checkouts are
historical inputs. Their uncommitted files may duplicate changes that are already
part of this branch.

## How the product was assembled

| Canonical revision | Origin and coverage |
| --- | --- |
| `67fb4b351` | Starting point with the [Linux developer checks](../../evidence/l1-540938d9f/README.md) and [source install evidence](../../evidence/l2-67fb4b351/README.md) for the November builds. |
| `c128952e9` | Four existing commits brought forward by fast-forward. They cover runtime and tracing, installer ACLs, catalog and workspace repairs, and Codex response handling. |
| `493f6f81f` | [Cache-free dispatch](CACHE-FREE-LANDING-20261215.md) from the product difference between `c128952e9` and `65b007752`. |
| `6211cad38` | [Bounded parsing cache](PARSING-CACHE-20261215.md) from `5f2ea0c1b`. |
| `2dce48a43` | [Managed Codex defaults](CODEX-DEFAULTS-20261215.md) from `a223d9614`. |
| `e075e59a6` | Reviewed nine-file exit and World cleanup change from the original integration worktree, including regression tests. |
| `520c385e2` | Consolidated operating guidance, decisions, checkpoint and evidence references. |
| `a3259b73c` | Repaired six Linux file link-count assumptions discovered by the ARM64 build. |

At `e075e59a6` the 93 changed product paths matched the runtime-refactor checkout at
`a223d9614` with its nine cleanup edits. All 133 files in
`docs/guidance/substrate-evidence` retain their original blobs and modes.
The two histories used the same finding number for different issues. The
[review inventory](../../06-review-finding-inventory.md) keeps the original
Candidate 30 entry as RR-RF-0008 and records the resolved Host–World matrix
wording issue as RR-RF-0010.

## Exit contract

The local REPL keeps its Stop endpoint available while it resolves the current
Host and checks the worker roster. A settled session uses the same checked Stop
protocol as the public command. Outstanding workers defer Host cleanup with a
warning. The local connection closes, and durable reattachment remains unproven.

After the PTY drains and its tracee exits, the World service can wait up to 24
seconds for a populated terminal cgroup to become idle. It checks eligibility
before waiting and revalidates authority, work settlement and cgroup identity
before retirement. A read error ends the wait. Replacement keeps its immediate
idle check.

## Linux portability

The ARM64 GNU build first failed in configuration projection, then in direct
Host inbox verification. Linux `nlink_t` is 32 bits on that target and 64 bits
on x86-64. Four private metadata snapshots now keep the native type. The two
boundaries that need `u64` use a lossless conversion. The before/after file
identity checks, link-count requirements and serialized Codex record are unchanged.

The repaired ARM64 workspace and telemetry shared library built with Rust 1.89.0
and a GNU cross compiler in an offline container. ELF headers confirmed AArch64
for the CLI, World service and telemetry library. This covered compilation and
linking only.

## Validation on the canonical product

The Linux build and test directories held a private snapshot of `a3259b73c`.
The SHA-256 of the sorted 1,780-file product manifest was
`82a1fe3a7ed8ed9f43cf8c74422f7f039ee74aa3a13f6f3a57a61e17d0cbe8d2`.
The following check includes both additional tracked files in `tools/` and
reproduces the expanded manifest digest
`02bf45d74348306e31fcc008e1450e25d53fe10aacc26fc0110ddc5f1cb9648f`.

```sh
git ls-files -z -- Cargo.toml Cargo.lock crates src tools vendor scripts tests config .github |
    xargs -0 sha256sum | sha256sum
```

| Check | Result |
| --- | --- |
| Rust 1.89.0 on Linux x86-64 | Formatting, workspace all-target checks, default and strict Clippy, workspace debug build, release build, documentation generation and 163 doctests passed. |
| Packaging and scripts | The native telemetry library, CLI version smoke check, all 82 tracked shell scripts at ShellCheck warning level, and the installer provisioning context and ACL regression passed. |
| Linux cross-builds | The ARM64 GNU and x86-64 musl distribution builds passed. The musl build still warns about the existing `libc::time_t` alias in `e3_config_projection_prepare.rs`. The additional musl telemetry link and loader checks passed using the Rust toolchain's bundled unwinder. |

### Workspace test results

Both the integrated cleanup build and the repaired product passed the
[Linux preview test gate](../../evidence/l1-540938d9f/README.md#protected-deferrals-and-refusal-results).
Cargo ran with `test --locked --offline --workspace --all-targets --no-fail-fast`
and a runner that routes cases to their required Linux fixtures. Across 184
targets, each of the 5,000 inventory entries had exactly one result.

| Outcome | Count |
| --- | ---: |
| Passed | 4,897 |
| Failed or unreached | 0 |
| Criterion smoke checks passed | 16 |
| Declared ignored | 84 |
| Previously approved protected deferrals | 3 |

The passing total includes 4,777 ordinary tests, 85 authenticated scenarios
and 35 tests using other Linux fixtures. Both new regressions passed. One
verifies checked Host Stop after a completed follow-up. The other verifies
observed idle before World retirement and termination of the wait on error.

The two runs took 38m04s and 32m07s respectively, with overlapping builds.
The final run retried two fixture startup failures, a missing fork observation
script and a busy cgroup. Both scenarios passed on the same binaries. The
per-case ledgers matched byte for byte, SHA-256
`dc7bb5d3ca301527f6135ac566e450d3086c6d96e3e6b7fdd77ac048877a1cb1`.
Private logs and the final ledger are under
`W/.codex/consolidation-MpjDQWQh/final/` in the canonical checkout.

### Installed path

The test installed matching release copies of the CLI, shim, Gateway, World
service and World entry helper under temporary paths with a private systemd unit.
It published a fresh workspace owner, checked configuration and policy, and
verified the installed Codex selection. Host, agent and World diagnostics passed.
The active applied inventory showed `codex-runtime` present. The World executed
a marker command and `codex --version` returned `codex-cli 0.156.1`. Shim deploy,
status, removal and the subsequent absence check passed.

The passive shim and health reports lacked World and dependency evidence.
`health.summary.ok` was false, consistent with the
[Linux diagnostics contract](../../../../docs/contracts/diagnostics-json.md#linux-passive-world-diagnostics).
In a separate negative control with no listener, the Host and World doctors
returned 4. The active installed checks above used the running private service.

The private service stopped and its installation, workspace, state and staging
directories were removed. Shared binary and authority hashes, socket identity
and ACL, and systemd service state matched the pre-run observations. This run
made no provider requests and did not upgrade the shared installation. Hosted CI
and native macOS and Windows checks remain outstanding.
