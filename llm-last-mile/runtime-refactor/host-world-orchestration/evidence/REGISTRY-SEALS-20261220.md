# Retained registry decoding and seal costs

## Decision

Close this performance investigation on `962d7efe6`. The next milestone
is [C2 durable orchestration recovery](../../index/current.md#what-follows-ordinary-linux-qualification).
Start with the B4 prerequisite when authorized. The
[ordinary Linux ledger](../../linux-first-codex-release/ROADMAP.md#current-status-and-sequence)
accepts the L3 controls at its endpoint. The [slice record](../../slices/README.md#sequencing-rules)
still lacks B4 terminal proof, final review and closure for C2 eligibility.
This performance result cannot close that gap. C3 follows C2.

Long histories still cost time. Most checks span distinct observations.
The largest expense inside verification is building exact canonical bytes.
Keep the existing checks and defer further optimization. No product source,
authority scope, schema or release dependency changed in this pass.

## Linux measurements

Two pairs per scenario ran a clean release and a privately instrumented
release built offline from the same commit with Rust 1.89.0. Each pair
used the same authenticated [fixture](../../../../crates/shell/tests/support/worker_requested_fork/scaling.rs),
Gateway, pinned Codex 0.156.1 CLI and helper, and loopback provider in
separate installations. CPU sets 0/2/4 and 6/8/10 switched sides for the
second pair. The two observations per cell describe the scale of the work.
They cannot establish a speedup or regression. Use the [earlier matched
experiment](REGISTRY-GRAPHS-20261220.md#matched-linux-release-runs) for the
effect of sharing registration history.

The table gives means in milliseconds for the next Direct Fork through
the Host receipt, followed by a checked Stop. Each sequence kept one
source alive and stopped each of 21 children before creating the next.
MB is cumulative decimal input to full registry decodes, including repeated
reads. Component times come from the instrumented build only.

| Earlier Stops | Clean Fork | Timed Fork | Registry MB | Decode | Verify committed key and seals | Clean Stop |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 743 | 734 | 1.11 | 18.7 | 16.1 | 107 |
| 1 | 790 | 789 | 2.57 | 41.0 | 34.9 | 130 |
| 2 | 855 | 865 | 4.00 | 60.2 | 53.5 | 148 |
| 5 | 1,057 | 1,082 | 8.29 | 118.5 | 109.4 | 210 |
| 10 | 1,386 | 1,403 | 15.45 | 214.2 | 202.1 | 322 |
| 20 | 2,140 | 2,151 | 29.77 | 412.4 | 394.4 | 546 |

At depth 20 the two clean Forks took 2,170 and 2,110 ms. Their timed
partners took 2,164 and 2,138 ms. The union of full registry decoding and
committed-key verification occupied 807 ms, or 37.5% of the timed Fork.
The corresponding Stop spent 285 of 559 ms there, with 17 full decodes and
19 checks. These durations include ordinary scheduling and probe overhead.
They do not estimate the time recoverable by removing checks.

In the active population scenario, keeping five siblings
alive moved clean Direct Fork time from 719 to 913 ms, with 34 to 128 ms
in the two measured components. With three Workers the two Host approvals
of Worker-requested Forks took 860 and 930 ms. With two overlapping Tasks
the sixth retained place filled in 987 ms. The corresponding timing build
spent 117 ms on these checks. Neither retained registry decoding
nor committed-key verification overlapped any of the four paired Task
submission-to-provider windows. This says nothing about other Task checks.

## What the counters mean

The [previous probe](REGISTRY-GRAPHS-20261220.md#decoding-and-seals)
counted calls through one helper. Of its 101 calls, 54 decoded key
envelopes during verification and six decoded publication keys. The other
41 decoded registries. Twelve direct reads in `existing_admission_from_sources`
bypassed the helper, adding 6.71 MB at depth 20. Timing the typed
[canonical codec](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/canonical_json.rs)
captured all **53 registry decodes and 60 envelope decodes**. Every one
of the 42 timed history Forks had the same counts and 54 committed-key checks.

At depth 20, parsing and UTF-8 checks took 66 ms, typed deserialization
168 ms, and exact re-encoding and comparison 177 ms. All 60 envelope
decodes together took 1.1 ms. Verification spent 206 ms on whole-registry
claims, 92 on Forks, 68 on Stops, 23 on receivers and 4 on lifecycle.
Within the 394 ms of verification, canonical encoding took 348 ms (88%).
The balance includes copying, framing, identity checks, MAC computation
and comparisons. It is not a measurement of hashing alone. Eight claim
computations outside committed-key verification took a further 32 ms.
Nested intervals must not be added to their parents.

### Transaction boundaries

Timing records used static call sites, process and thread IDs, lengths
and timestamps. No key values, registry contents or authorization decisions
were recorded by the probes. The table groups full decodes and committed-key
checks by the enclosing [owned lock](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store/platform/transaction.rs).
The last row uses held physical sources with separate finalization.

| Scope per Direct Fork | Decodes | Checks | Combined ms at 20 Stops |
| --- | ---: | ---: | ---: |
| 21 captured reads, one pair per lock | 21 | 21 | 309 |
| 11 semantic transactions without publication, one pair per lock | 11 | 11 | 165 |
| Five Fork mutations with publication | 15 | 15 | 233 |
| One control publication | 3 | 3 | 47 |
| Held lifecycle sources outside those owned-lock intervals | 3 | 4 | 52 |

The 21 captured reads cover 12 existing admissions, eight launch resolutions
and one existing Fork read. The 11 other single reads cover seven graph
assemblies, two Fork operations, one admission record and one population
check. Each enters a separate authority observation.

Each publication processed an input, decoded a proposal and decoded the
freshly read predecessor. Checks covered the input, predecessor and
resulting sealed state. The [store](../../../../crates/shell/src/execution/agent_runtime/host_session_authority/store.rs)
rereads the registry and keys, verifies the source guard and checks again
after staging. The [publisher](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime.rs)
also checks predecessor continuity, immutable transfers and the resulting
seals. In the control publication the first input had the proposal's length
and differed from the predecessor. Treating every first read as a verified
predecessor would be incorrect.

## Bounds on follow-up work

- In the five Fork mutations the input and predecessor lengths matched.
  Those five predecessor decodes and checks took 79 ms in total at depth
  20. Equal lengths prove neither byte equality nor physical custody. This
  is an upper bound on the measured work in those calls, before any cost
  to prove equivalence. Retain fresh reads, every key and store check,
  revision and byte comparisons, source guards and staging finalizers.
- The [receiver](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_bootstrap_receiver.rs)
  checks the same in-memory registry and keys against the captured root
  and then the selected store. The second check took 7.4 ms per deep
  Fork. The two analogous [Stop checks](../../../../crates/shell/src/execution/agent_runtime/retained_worker_runtime/ordinary_stop.rs)
  took 15.4 ms together. These use held source callbacks. Extending the
  lifetime of secret material or dropping the second store binding is
  unwarranted. Do not carry a verified result across operations.
- If longer sessions become a priority, benchmark allocation and copying
  in canonical encoding first. Require identical bytes, refusal behavior,
  lineage, policy, ownership and custody checks, plus lifecycle, replacement
  and contention tests. Keep stopped registrations and existing lock scopes.

All 23 distinct Worlds retired and their private services were reaped.
The 12 paired installations and one mixed pilot passed. Eight clean release
cases covered Worker and Task capacity, last-slot contention, simultaneous
Forks, immediate and delayed success, failure and interruption. The timing
build repeated both contention cases. The full workspace suite was not
rerun. Local scripts, manifests, traces and per-run results remain under
`.codex/seal-cost-20261220/`. No live calls, shared service changes, UAA
upgrade, protected execution, C2 or C3 work took place.
