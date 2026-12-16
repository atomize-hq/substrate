# Ordinary Linux preview verification through December 15, 2026

The [roadmap](ROADMAP.md#current-status-and-sequence) owns the release sequence.
This summary connects earlier installed proof to the canonical checkout. Each
result applies to its recorded revision and workload. Private evidence paths use
the [checkout map](../host-world-orchestration/README.md#locations). Below,
`R` means `archive/.codex/orchestration/linux-first-codex-release-20261105`
and `W` is the canonical checkout.

## L3 installed product

On November 30 the final acceptance at `1083a998b` closed L3-01 through L3-06
for the ordinary preview. It covered the combined installer and service,
shell and World behavior, catalog refresh and cached offline Start, native
Workspace initialization and preflight, ordinary controls and credential
handling. It combined source, component, host and installed guest observations.
The private preflight cases retain their original scope. Earlier failed runs,
unknown submissions and incomplete historical cleanup remain recorded.

The decision and six linked acceptances are in
`R/evidence/l3-67fb4b351/l3-meta-final-acceptance-20261130.md`. The directory
name identifies the starting revision. The accepted endpoint was `1083a998b`.

## L4 live account

The November 30 assignment allowed retries of settled failures for that
exercise, superseding the initial single-attempt plan. It prohibited replay
of accepted or uncertain inputs. Earlier failures and unknowns remain separate.
That exception grants no future traffic.

On December 1, after the Gateway response fix at `c128952e9`, the installed
`cli:codex-host` returned the expected answer on the configured OpenAI
`built_in:codex-subscription` route with `gpt-6.1-terra`. The native assistant record matched
the exact requested marker. The CLI verifier found the marker in an event.
The complete public event text was not retained. The CLI exited 0 and the runtime recorded
`PublicResponseDelivered` and `ResumableClean`. The monitor connected the
installed native process to the verified local Gateway listener. The upstream
endpoint was configured but was not independently observed. Upstream attempt
counts, retries and charges are unknown.

See `R/tasks/l4-hybrid-20261130.md` for the assignment and early failures.
The later successful check is in `R/private/l4-response-20261201/product-delivery/`
under `verify-installed-live.py`, `installed-live.jsonl` and
`installed-live-monitor.jsonl`.

### Direct delivery check on the canonical installation

On December 16, a read-only comparison matched the first five short prompts in
each fresh-default session to their native user messages, assistant replies and
complete lines in the captured terminal output. Each comparison used the same
session and the time window between successive submitted prompts. For two
through six minutes, both runs returned `120`, `180`, `240`, `300` and `360`
seconds in order. All ten native turn contexts recorded `gpt-6.1-terra`.
Both terminals exited 0. The installed verification below records their cleanup.
This is independent proof of delivery on `5f353d279`. It cannot reconstruct
the missing December 1 event.

## Installation and cleanup

The [canonical Linux checks](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md#validation-on-the-canonical-product)
ran on `a3259b73c`. Only documentation changed through the installed
`5f353d279`. The expanded product manifest matched. On December 15 the full
developer install used Rust 1.89.0 and Codex CLI 0.156.1 on x86-64 Manjaro/systemd.

```sh
scripts/substrate/dev-install-substrate.sh --profile release --provision-agent-runtime codex
```

The installed CLI, shim, Gateway, running service and static helpers matched
the release artifacts. Host, World and agent doctors passed. Passive health
reported `ok=false` with unavailable World evidence. Installer policy skipped
the optional standalone Gateway smoke. The live workspaces exercised the
Gateway directly through `substrate --world` and `::cli:codex-host`.

Each installation (separate prefix and fresh default home) ran a recall session
and a Python review session on the L4 model and subscription. Each session used
six Host turns and four World turns. All 12 continuations matched their original
worker, accepted input, checked result, ledger and inbox obligation. All four
workers stopped before exit. All four Hosts recorded Stop and all four
orchestration Worlds retired automatically. No test model process, network
namespace or nftables table remained. Exiting with an outstanding worker and
reattaching was outside these runs.

- An in-place install retained 25 links to the previous same-version checkout.
  CLI removal and redeployment restored them. The fresh install set them up
  correctly. [Shim follow-up](../../../docs/BACKLOG.md#linux-developer-installs--validate-shim-targets-across-checkouts)
- Twelve additional generic cgroups from installation and diagnostics were empty
  and removed separately. The six pre-existing groups were left alone. Registry
  metadata remained. Reuse and expiry need checking before calling this a leak.
  [World follow-up](../../../docs/BACKLOG.md#linux-world--check-reclamation-of-idle-generic-cgroups)
- The previous experimental home was preserved after recovery refused its older
  state format before any prompt. This preview assumes a fresh home. Migration
  of those 146 test sessions is outside scope.

## Installed timings

Medians per two-session sample, with the same prompts, model, toolbox and
200 ms inspection interval. The earlier trial used private services. The fresh
default used the normal system service. Samples are independent.

| Interval | Count per sample | Earlier trial | Fresh default |
| --- | ---: | ---: | ---: |
| First prompt to visible answer | 2 | 3.614 s | 2.837 s |
| Short follow-up to confirmation | 8 | 2.273 s | 2.603 s |
| Spawn to toolbox response | 2 | 1.628 s | 1.353 s |
| Continue to checked result | 6 | 4.517 s | 4.067 s |
| Host completion to confirmation | 10 | 91 ms | 94 ms |
| Worker completion to checked result | 6 | 385 ms | 384 ms |
| REPL exit | 2 | 314 ms | 279 ms |

Short follow-ups took 330 ms longer. The median time to the local Codex
completion record rose by 319 ms. These small samples establish a baseline
for [later profiling](../../../docs/BACKLOG.md#deferred--profile-longer-host-and-worker-sessions).
They do not establish a regression or a performance threshold.

Private evidence under `W/.codex/canonical-live-0dLeUrG8/` includes
`RESULTS.md`, `fresh/head`, `fresh/install.exit`, `fresh/comparison`,
`fresh/recall/results`, `fresh/review/results` and `fresh/resources.after`.
