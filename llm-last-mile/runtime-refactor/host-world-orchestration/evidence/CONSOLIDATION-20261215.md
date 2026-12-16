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

The resulting 93 changed product paths match the runtime-refactor checkout at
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
