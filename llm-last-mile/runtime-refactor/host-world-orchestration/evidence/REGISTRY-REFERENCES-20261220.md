# What the reference implementations teach us about long Fork histories

**Recommendation.** Keep the [V1 performance work](REGISTRY-SCALING-20261220.md#proposed-implementation-order)
first. Use Temporal's pending-child transitions to design an offline model
of active claims. Borrow Orca's missing-index test and jcode's interrupted
checkpoint test. Compare that model with the complete V1 result before
designing a new store. No database or format change is required to run
this comparison.

## Where the previous research is

The [research archive](../RESEARCH.md#assignment-history) and
[reference library](../REFERENCES.md#local-research-library) index the
December 5 discovery reports and pinned source checks. The most useful
starting points for this problem are the [A1 state comparison](A1-state.md),
[Substrate validation inventory](B-validation.md#check-inventory) and
[synthesis](SYNTHESIS.md#three-approaches). The original two discovery
readouts are under `U/reports/READOUT.md` and `U/pass2/READOUT.md` in the
[private archive](../README.md#locations).

The earlier [offline readiness comparison](C-offline-comparison.md#what-ran)
already tried narrowing the history read. Removing a referenced object
from another session still caused refusal because the physical inventory
check remained. Substitution of the selected descriptor after resolution
also caused refusal. These were synthetic readiness cases on separate
fixtures. They give us two regression tests, not a Fork speed estimate.

## What to reuse

### Temporal for the active set and the rebuild

At the A1 revision, [initiation and start](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow/mutable_state_impl.go#L6840-L6929)
track the child by its initiating event and later bind the started run.
[Completion](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow/mutable_state_impl.go#L7016-L7023)
removes that pending entry. The [mutation](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow/mutable_state_impl.go#L8158-L8179)
contains separate upserts and deletes for child state. The
[history replayer](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow/mutable_state_rebuilder.go#L416-L482)
uses the same transition methods. A stopped parent can therefore be out
of the active set in our model while its original identity remains
available to a descendant.

Two details fill gaps in the earlier comparison.

- **Publication.** The [SQL update path](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/common/persistence/sql/execution.go#L334-L360)
  appends history before the shard-locked state update. It checks the
  [expected execution version or event position](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/common/persistence/sql/execution_util.go#L606-L642)
  and applies [child map changes](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/common/persistence/sql/execution_state_map.go#L196-L237).
  Test interruption between staging evidence and activating the new
  generation. Durable evidence alone cannot grant a second launch.
- **Rebuild.** The [administrative rebuild](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow_rebuilder.go#L161-L213)
  uses the current history branch and database version. It
  [retains selected transition metadata](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/ndc/state_rebuilder.go#L152-L222),
  [sets an update condition and refuses newly generated history events](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow_rebuilder.go#L238-L296).
  Specify which facts require an independent original witness. Rebuilding
  must never manufacture a native start, retirement, policy grant or
  additional delivery.

Do not equate a workflow completion with a checked Worker Stop. Temporal's
[pending deletion helper](https://github.com/temporalio/temporal/blob/d9be6bb79636fe8bf7d42ad7b396776679732a79/service/history/workflow/mutable_state_impl.go#L2230-L2249)
can log a missing entry and return success. Substrate must preserve its
current treatment of uncertain claims and conflicting evidence. The
database's concurrency controls also cannot replace filesystem custody.

### Orca for the incremental index test

Orca [checks selected ownership and process identity](https://github.com/stablyai/orca/blob/43a802f67806803487b2b4bc966b422515a17545/src/main/runtime/orchestration/db/worker-terminal/worker-terminal-transfer.ts#L37-L81)
separately from its [reverse lookup](https://github.com/stablyai/orca/blob/43a802f67806803487b2b4bc966b422515a17545/src/main/runtime/orchestration/db/worker-terminal/worker-terminal-prior-owner-index.ts#L1-L107).
A recognized append adds only the outgoing owner to the index. The
[writer](https://github.com/stablyai/orca/blob/43a802f67806803487b2b4bc966b422515a17545/src/main/runtime/orchestration/db/worker-terminal/worker-terminal-resource-store.ts#L190-L239) still parses and
rewrites the ordered history array. A small index update does not
establish bounded total work.

I adapted the [upstream regression case](https://github.com/stablyai/orca/blob/43a802f67806803487b2b4bc966b422515a17545/src/main/runtime/orchestration/db/worker-terminal/worker-terminal-prior-owner-transfer.performance.test.ts#L41-L105)
to an in-memory SQLite 3.53.4 database with a minimal resource table.
The harness expanded the pinned SQL templates and reproduced the
installer's trigger comparison and transaction in Python. It did not run
the TypeScript application. Each case started with a complete index,
removed one old reverse entry while retaining the source history, checked
the installer with intact triggers, then appended a new owner.

| Prior owners | New reverse entries | Older entries still missing | Entries after forced rebuild |
| ---: | ---: | ---: | ---: |
| 25 | 1 | 1 | 26 |
| 50 | 1 | 1 | 51 |
| 100 | 1 | 1 | 101 |
| 1,000 | 1 | 1 | 1,001 |

The installer skipped repair when the trigger definitions matched.
A non-append rewrite reconciled the index and rollback restored its
previous state. Removing the update trigger and reinstalling rebuilt the
complete index. This deliberately tests an index discrepancy. It does
not establish that Orca loses entries during ordinary operation.
The private harness and output are in `.codex/registry-prior-art-20261220/`.

For Substrate, an index miss must never free a place, prove an unused
request ID or authorize a retry. Count both changed index entries and
all bytes processed by the source writer.

### jcode for the interrupted checkpoint

The Rust [save path](https://github.com/1jehuang/jcode/blob/b111ae6e73a1538e25f1d2e86b3a8dc59956c33f/crates/jcode-base/src/session/persistence.rs#L695-L820) selects a snapshot or
appends changes and checkpoints a growing journal. Its [replay filter](https://github.com/1jehuang/jcode/blob/b111ae6e73a1538e25f1d2e86b3a8dc59956c33f/crates/jcode-base/src/session/persistence.rs#L57-L115)
addresses a crash after snapshot publication but before old journal
removal. Reproduce that boundary with the exact generation and operation
identity. Preserve the previous result with no second release. Transcript
timestamp heuristics and [tolerant recovery](https://github.com/1jehuang/jcode/blob/b111ae6e73a1538e25f1d2e86b3a8dc59956c33f/crates/jcode-base/src/session/persistence.rs#L132-L181)
are unsuitable for authoritative claims.

## Smallest useful prototype

1. Use the same authenticated inputs for the full V1 reader and an
   in-memory model with no effect permissions. Include reservations,
   transfers, unresolved native claims, pending Stops and checked
   retirement. Track exact outcomes, parent links and uniqueness evidence
   separately from the set consuming capacity.
2. After each transition, compare the incremental model with a fresh
   reconstruction from original evidence and the existing V1 decision.
   Check occupied identities, retry result, applicable refusal, ancestry,
   policy and ownership. Compare the underlying evidence too. Agreement
   between two implementations sharing a transition bug is insufficient.
3. Stop a parent while a grandchild remains live. Omit an index entry,
   substitute a descriptor, remove unrelated required history, race a
   stale writer and interrupt checkpoint publication. Require the current
   refusals, unchanged authority on refusal and no duplicate effects.
4. Measure the same 0–100 Stop curve, separately counting bytes read,
   bytes rewritten, typed conversions, index updates, rebuild time and
   lock duration. Include all physical finalizers. Follow the existing
   [performance gates](REGISTRY-SCALING-20261220.md#proposed-performance-gates).
   If the model needs to skip a required check to win, retain V1.

This source review and isolated SQL check provide a test design. No
upstream suite or Substrate performance experiment ran in this follow-up.
No product code, live provider, shared service, UAA dependency or C2/C3
work was involved.
