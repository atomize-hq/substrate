# Ordinary Codex on Linux · local preview review

**L5.1 passed local source review on December 16, 2026.**
The [ownership repair](#l51-ownership-handoff) addresses L5-R1 for graceful exit.
The [ordinary Linux preview](ROADMAP.md#l5--preview-documentation-landing-and-publication)
remains on hold for automatic Host continuation and final qualification.

## L5.2 automatic Host continuation

**Local candidate `30ecdcabf`, December 16, 2026. Qualification open.** [Operator settings](../../../docs/CONFIGURATION.md#automatic-host-continuation-on-linux)
default to passive delivery. Only checked assignments can trigger a turn.
A separate scheduler uses the authenticated result and current permissions.
An inbox read or a control-only reattach cannot trigger a prompt.

### L5.2a provider-aware discovery

**Local source check on December 16, 2026.** The [catalog commands](../../../docs/CONFIGURATION.md#descriptive-model-catalog-linux)
use an explicit models.dev refresh and offline lookups by provider and offering.
A debug build with a private prefix fetched 329 providers and 9,813 offerings,
including nine under `openai-codex`. With networking disabled, the same build
found `gpt-6.1-terra` separately under `openai-codex` and `openai`, and
`openai/gpt-6.1-terra` under `openrouter`. These counts describe one snapshot.

An unlisted `private/acme-v2` inventory validated before and after refresh.
A forced offline refresh failed, preserved the snapshot and inventory hashes,
and left the last result readable with stale and offline flags. Source tests
cover Host and World selection and refusal of mismatched providers.

This check made no inference requests. Public metadata supplies no native Codex
capabilities or account entitlement.

### L5.2b native Codex catalog inspection

**Local source check on December 16, 2026.** With networking disabled, a
source-built CLI used [catalog inspect](../../../docs/CONFIGURATION.md#inspect-the-provisioned-codex-model-catalog)
to verify the provisioned 0.156.1 executable against the embedded release
record and read its bundled catalog. The L5.2a snapshot listed nine Codex
offerings. Four matched bundled slugs exactly. OpenAI API and OpenRouter
lookups made no subscription comparison. The public snapshot hash was
unchanged. Inspection without a cache still reported native metadata.

| CLI evidence | Bundled slugs | Exact `gpt-6.1-terra` metadata |
| --- | ---: | --- |
| Provisioned 0.156.1 | 11 | Absent. Codex may use fallback defaults. |
| Previously captured 0.167.1 bundle | 12 | Present. The record declares a 500,000 context window, `code_mode_only` and Responses Lite. |

In private mount namespaces, a missing binary and a substitute executable
both left native membership unknown. The command did not execute the substitute
or fall back to PATH. Source tests also covered hidden entries, malformed data,
timeouts, output limits and failed public refreshes.

**Connected-host check for 0.156.1.** In the ordinary host network namespace,
`strace -f -e trace=%file,%network,%process,io_uring_setup` followed the
source-built CLI and its children for both the Terra lookup and the full
comparison. Each run used an empty caller home and the same public snapshot.
Both produced the same results as the disconnected checks apart from snapshot
age. The verified child ran `codex debug models --bundled`. Its only socket
operation was a local Unix socket pair. Neither trace showed a network connection
attempt, account-file lookup or keyring access. Codex looked for `.env` in its
empty temporary directory and found no file. The parent reaped the child and
removed that directory in each run. The public snapshot digest stayed unchanged.

These observations apply to the pinned executable with SHA-256
`0b2e9301d6100dddda3b9d5c80ebaeaa3a2f1962388f2f36f6b96a9f08b1f33f`.
The production probe uses a private home and a cleared environment. It does
not create a network namespace. Repeat the connected and disconnected checks
when qualifying a new binary.

The L5.2b diagnostic made no account or inference calls. It leaves the
fallback warning visible. The [runtime comparison](#l52c-codex-runtime-comparison)
below tests the candidate separately.

### L5.2c Codex runtime comparison

**Upgrade deferred on December 16, 2026.** The [UAA and Substrate follow-up](CODEX-UPGRADES.md)
retains this failed qualification. L5.2d and L5.3 proceed on 0.156.1.

**Original comparison.** On Substrate
`0731c8e98`, the installed 0.156.1 workload completed. The 0.167.1 Host
turn was interrupted after repeated transport failures before Worker dispatch.
There is no candidate end-to-end latency or speedup estimate.

#### Live comparison

Two isolated Linux installations used identical debug builds of Substrate,
shim, Gateway and World service, separate homes and temporary services, and
the same REPL prompt through `substrate --world` and `::cli:codex-host`.
Both used `built_in:codex-subscription`, `gpt-6.1-terra`, the same dispatch
helper and a one-turn automatic continuation limit. The Host was to use
the toolbox to start a retained Worker, wait for bootstrap, then ask that
Worker to recall a random code with `on_completion` enabled.

| First observation | 0.156.1 | 0.167.1 |
| --- | ---: | ---: |
| Launch to REPL prompt | 2.92 s | 2.84 s |
| Prompt submission to Host ready | 2.03 s | 2.10 s |
| Prompt submission to Worker `READY` | 9.40 s | No Worker |
| Prompt submission to Host `ACCEPTED` | 13.94 s | No acceptance |
| Receipt capture to automatic Host answer | 18.81 s | No receipt |
| Receipt capture to durable `Completed` | 19.58 s | No receipt |

One run per version. Both REPLs fell back to the plain reader after the
terminal cursor query timed out. Host readiness measures control attachment.
The last two timings use a roughly 70 ms observer and include the requested
nine-second wait. They overlap the initial Host turn. The [earlier Worker
check](#fresh-worker-verification) measured 21.27 s and 22.12 s at a different
revision. These samples cannot establish a performance trend.

**0.156.1** emitted the Terra metadata and event-context warnings. The Host
parked, resumed automatically and returned the exact code once. One inbox
notice matched the retained Worker and receipt
`wwa_01a280f7-701a-7520-a449-f8e438d333b2`. The Worker exited its turn with
code zero, the Host report ended in success and the journal recorded one
completed turn. Control-only reattach took 18.63 s, Worker Stop 1.05 s and
Host Stop 2.85 s, including the test launcher. The report and journal hashes
stayed unchanged across those operations.

**0.167.1** showed no metadata warning in the observed REPL output. Codex
reported two HTTP 502 responses from the local Gateway at 16.12 s and
36.67 s after submission, with a stream decode error at 22.17 s. The operator
interrupted native reconnects at 42.39 s. The control stream ended without
completion and the native turn was aborted. There was no observed Worker,
receipt, inbox notice or automatic continuation. A clean REPL exit does
not count as inference success.

The authorized maximum was four model turns per version. The baseline used
two Host and two Worker turns. The candidate started one Host turn. No
manual resubmission or fallback followed. Upstream request counts and charges
are unknown. Both Hosts reached terminal state, both World bindings retired,
and neither run left a live session, tracked process, World cgroup or toolbox
socket. Both temporary service units stopped and their runtime directories
were removed. The default socket remained active, the installed pair matched
its original hashes and four earlier continuation journals were unchanged.

#### Offline evidence and next action

- The stock [0.167.1 release](https://github.com/openai/codex/releases/tag/rust-v0.167.1)
  Linux x86-64 musl CLI and code-mode helper archives matched the published
  SHA-256 digests. The executables matched the local npm pair. Both versions
  passed static ELF checks and client and service hash comparisons. World and
  agent doctors were healthy. This used private mounts over existing developer
  install resources. Candidate provisioning through the release installer
  remains unverified.
- A fresh disconnected catalog check confirmed Terra is absent in 0.156.1
  and present with Responses Lite and `code_mode_only` in 0.167.1. Both
  versions passed three turns with real local tools and history verification
  through the Gateway's loopback-only synthetic `gpt-6-astra` fixture.
  A private copy changing only the fixture model literals to Terra passed
  the same three turns with 0.167.1. The Lite-only fixture rejected 0.156.1's
  fallback request, which advertised nine top-level tools instead of using
  `additional_tools`. These fixtures use synthetic responses and credentials.
- Focused checks passed for 12 release-manifest cases, 41 shell cases, the
  separate native catalog capture, 47 Gateway unit cases and 51 Responses
  conformance and Codex round-trip cases. These were targeted checks.

The Gateway's `TransportDrift` category covers multiple provider and protocol
failures. The live evidence cannot distinguish an upstream rejection from a
transport or translation failure. When reopening L5.2c, capture a bounded failure stage and
safe status or event category without bodies, credentials or prompts. Reproduce
the failing case offline before changing transport behavior. A fresh live
comparison needs separate authorization. Keep startup warning handling separate.

Private evidence under `W/.codex/l52c/` includes `scope`, `acquire2.log`,
`elf.log`, `catalog/`, `offline*.log`, `terra/delta`, `terra/test*/`,
`compare.log`, `recheck.log` and `156/verified.json`. Each version directory
holds the manifests, `worker.times`, `worker.observed`, `worker.inbox`,
`worker.retirement`, `worker.status` and `cleanup.log`.

### L5.2d startup diagnostics

**Local source checks, December 16, 2026.** Based on `8e90c2a40`. The stock
Codex 0.156.1 CLI and matching helper verified against the pinned hashes.
In a loopback-only namespace, the CLI emitted the pre-turn metadata advisory
for `gpt-6.1-terra` on Start and Resume with both Host and World provider
configurations. The bundled `gpt-6-astra` control omitted it. The patched UAA
backend also drove the real CLI through Start and Resume in both configurations.
Each Terra invocation produced one notice, one answer and a successful exit.
A local Responses fixture supplied the answers. No account requests were made.

The [parser rule](../../../vendor/unified-agent-api-codex/JSONL_COMPAT.md#startup-metadata-notice)
recognizes the exact advisory immediately after the thread opens. Both
adapters emit a fixed status without raw model text. No turn ID is assigned
to the notice. A genuine error, malformed record or missing terminal retains
its own handling. The public Linux fixtures verified the REPL startup notice,
a single follow-up answer, terminal cleanup and headless Host JSON Start and Resume.
With only the thread and warning followed by exit zero, Start reported
`owner_unreachable`. Retrying the same Start refused replay. Only one native
invocation was recorded.

The retained Worker test dispatched a fixture through the Linux World service.
It emitted the advisory at Start and Resume in the same World cgroup with
the same native history. The retained turn filtered the status and returned
exactly one reply between acceptance and successful completion. The test
also checked the durable receipt, terminal exit and idempotent Stop.

Local checks passed across 42 focused shell unit tests, 23 SDK tests, 14
vendored parser and accessor tests and six public control tests. Two older
identity and protocol probes remained gated. Workspace formatting and strict
shell library and test Clippy passed. Separate vendor formatting checks found
only pre-existing differences in `mapping.rs`. The active World doctor passed.
In the disposable prefix, shim doctor and health exited zero but reported
incomplete passive evidence and missing managers. These checks do not
establish installed health.

Private evidence lives under `W/.codex/l52d/` in `native/result`, `bridge.log`,
`red`, `sdk2`, `unit2`, `vendor-final`, `public7`, `world2`, `clippy3` and
the doctor JSON reports. [L5.2c remains deferred](CODEX-UPGRADES.md). L5.3 still
requires final installed validation and separately authorized live checks.

### Fresh Worker verification

**Passed locally on December 16, 2026.** In a separate private Linux installation
using the reviewed binaries from `30ecdcabf`, the retained Worker recalled
the exact random code from its bootstrap turn. The Host parked, resumed
automatically, reported just that code and parked again. The checked notice,
Worker identity and single completed claim matched receipt
`wwa_01a28056-c533-77b3-bb4a-4877228fe0ba`. The Worker exited its turn with
code zero. The Host report ended in `success`.

| Observed from receipt capture | Elapsed |
| --- | ---: |
| Host reported the exact answer | 21.27 s |
| Continuation journal recorded `Completed` | 22.12 s |

These are first observations sampled about every 70 ms. They include the
requested nine-second wait. This is one correctness check, not a benchmark.
Some Codex events lacked a `turn_id` and produced wrapper warnings. The
checked result, final report and durable settlement were all present.

Control-only reattach restored the Host. Worker Stop acknowledged the exact
participant. Host Stop returned `terminal` without warnings. The World binding
was `retired`, its cgroup and toolbox socket disappeared, and only historical
trace records remained in session status. The journal and report hashes did
not change during reattach or either Stop. The temporary service was then
stopped and its private runtime directory removed.

This check used five authorized `gpt-6.1-terra` turns in total. The first Host
encountered the original installation's one-Worker limit because the earlier
uncertain registration remained. No new Worker started there. That Host
exited cleanly and its cgroup disappeared. The separate installation kept
the same limit and used two Host and two Worker turns. All three original
continuation journals remained byte-identical. The live run establishes
fresh-session settlement. The shared-history regression below uses a fixture.

Private evidence in `W/.codex/l52/live2/` includes `verified.json`,
`worker.observed`, `worker.inbox`, `worker.attach`, `worker.worker-stop`,
`worker.stop`, `worker.retirement` and `pre-stop.sha`. The refused attempt
is recorded separately under `W/.codex/l52/live/worker2*`.

### Live observations

The following observations predate the repair.

Private Linux installation with the configured Codex subscription and
`gpt-6.1-terra`. Each scenario used a fresh workspace. The same isolated
installation held the sessions. A test assignment included a deliberate
nine-second sleep. The times below run from receipt capture to the first
Host report containing the exact answer. They include World execution and
model latency. The parked reports came from the background process.

| Case | Acceptance receipt | Provider turns | Observation |
| --- | --- | ---: | --- |
| Attached Task | `wwa_01a28011-b948-7cc1-9ecb-3ce55c1b7389` | 3 | Early exit deferred, exact automatic reply inline, subsequent exit terminal |
| Parked Task | `wwa_01a28012-4c6b-7350-8200-aca0d882f929` | 3 | Exact automatic reply in 19.65 s, successful settlement and Host Stop, World removed |
| Parked retained Worker | `wwa_01a28013-22af-7b50-84f0-335fa1d06f09` | 4 | Exact recall in 26.04 s, Host publication failed after output |

The Worker result was checked and its exit code was zero. The automatic Host
turn remains uncertain in `aos_cca900e120faad3788795a30c6ab773f`. Control-only
reattach refused a conflicting request and Host Stop refused the outstanding
Worker registration. The World cgroup had no processes. Preserve the journal
and pending request. Do not replay the turn. An earlier environment check
failed before provider startup. The isolated World service
`substrate-l52-2018220.service` remains available for control and inspection.
The normal system service was left unchanged.

The subsequent regression uses two sessions sharing one installation.
Publication had tried to validate an earlier terminal session with only part
of its signed history. The writer now loads all required signed owner records
before validating the candidate. The installed fixture exercised a parked
Task followed by a parked Worker, automatic delivery, reattach, Worker Stop,
Host Stop and cgroup removal. The model stand-in does not qualify the repaired
real-provider path.

### Local verification

Private artifacts are under `W/.codex/l52/` in the canonical checkout.
The installed Linux tests use a PTY, World service, gateway and cgroups with
a deterministic Codex stand-in. The CLI SHA-256 is
`427003e1d7f31fc50dbafca68f6f6af9aaf7137db1a0662b77300ea66fe7fb06`.
The fresh Worker check used the same CLI.

| Evidence | Coverage |
| --- | --- |
| `reg29`, `t29` | 10 installed fixture cases passed. Attached and parked Task and Worker delivery, default passive mode, denied dispatch, checked failure, burst, separate turns, an interrupted watcher and a slow peer |
| `repl-c27`, `public-c27` | 8 REPL recovery cases and 6 public controls passed on the same CLI |
| `unit27`, `doc-29` | 384 selected unit tests passed, 4 ignored and 2 focused doctests passed. The protected E3 inventory test was excluded. |
| `fmt-29`, `clippy-29` | Workspace formatting and strict all-targets Clippy passed. |
| `doctor27` | Active World doctor passed. Shim doctor and health exited zero but lacked passive World evidence. Health also reported missing managers. |

The ready burst used the busy Host lease while assignments settled in
sequence. Earlier overlapping launches failed during child-home handoff.
Investigate concurrent admission separately under `RR-RF-0011` in the
[review inventory](../06-review-finding-inventory.md). Urgent attention,
peer Stop during a wait, policy revocation, budget exhaustion and uncertain
claims have focused logic coverage. This is not live proof of those cases.

Discovery flagged a scheduler that waited for all observers (L52-D1) and
a lost wake after watcher interruption (L52-D2). Parking now starts the
watcher before joining observers. Completion and the final join can wake
pending work again. The interruption test kills the watcher while a result
is still outstanding. If it dies after the last wake but before claiming
work, an operator may need the [explicit recovery command](../../../docs/USAGE.md#ordinary-codex-controls-on-linux)
(L52-C2, `RR-RF-0012`). Never retry an uncertain submission.

Closure requested a direct deadline measurement (L52-C1). The revised
fixture observed the parked scheduler waiting with an available Host.
It claimed the first receipt after 8,073 ms for an 8,000 ms window while a
24-second peer was outstanding. The test allows 500 ms for polling and
verification. It measures the UUIDv7 claim time from the signed first-ready
timestamp and checks Host invocation separately.

The independent supplemental review found no blocking issue in the revised
timing proof. Its scope was local source verification under the
[review contract](../contracts/development-review-and-remediation-contract.md).
It did not certify a future orchestration handoff or its role requirements.
The private `cycle.json` validated for the reviewed product tree
`90b5c9a59e31b580d305c358e2f367e5da2396b0`. The nine-case rerun finished
after review. All nine passed.

The original account checks used ten confirmed model turns and reserved
one failed launch. The [fresh Worker check](#fresh-worker-verification) used
a separate authorization. The [L5.2 acceptance criteria](ROADMAP.md#automatic-host-continuation)
distinguish the remaining coverage limits above from this live result.
L5.3 has not started.

## L5.1 ownership handoff

**Verified locally on December 16.** The [exit handler](../../../crates/shell/src/repl/authority_stop.rs)
now parks an idle Host with outstanding workers only after it verifies the
current owner, completed native turn, resumable identity and bound World.
Interactive exit stays connected if those checks fail. With workers already
settled, normal exit retains the checked Host Stop path.

The [recovery tests](../../../crates/shell/tests/repl_world_first_routing_v1.rs)
use isolated homes, a real Linux World service, PTY, cgroups and public
commands with simulated native backends and gateway responses. They reproduced
the old stranded `ActiveAttached` state before the repair. They now cover the
following outcomes.

- Reattach refuses to displace the original connected owner. After parking,
  competing reattachments produce one accepted successor with no prompt.
  A caller that loses the reply after acceptance can retry without replay.
- The original receipts and worker registration survive. A distinct follow-up
  uses the same worker history and cgroup. An exit requested during accepted
  work can queue behind that work. The native attempt runs once. This does
  not establish recovery after an arbitrary process kill.
- Both initial Stop policies cover idle workers and exit requested during work.
  Denial admits no worker Stop. Host Stop returns `retained_workers_pending`
  and preserves ownership. When current policy permits a fresh Stop, the
  successor receives an acknowledgment bound to the original registration
  and worker capability. Host Stop reaches terminal state, retires the original
  World and tolerates retry. No case authorizes cleanup while denial persists.

**Evidence.** Product commit `91ac8b8368e3e31a5c6a17936d83253b9b6b4474`, tree `a23e292361585a36ea9a30d62f52b9b406c850de`, based on `77200fc30`.
The private record under `.codex/l51-local/` uses SHA-256 over the hexadecimal
Git tree ID followed by a newline. `cycle.json` links the independent review
rounds. The first review identified a missing cleanup check after a denial
and a Fork fixture that never completed its Host turn. The follow-up
distinguished current Stop permission from immutable worker capabilities.
The final review found no blocking issues. The local log and binary manifest `verification.sha256` has SHA-256
`f28d4f74ef17fdd5cd8f6b2960a68e0866adb457652b988945634b660df8b365`.

| Check | Local result |
| --- | --- |
| Locked offline build, workspace formatting and Clippy with warnings denied | Passed. Both changed API doc tests compiled. |
| REPL and public controls | 8 and 6 passed, including stale ownership, Fork child continuation and settled exit. See `repl-rc3` and `public-rc3`. |
| Focused authority, control and Stop tests | 368 passed, 4 ignored in `units-rc`. The earlier `ut1` run also exercised the previously deferred protected positive `e3_e_selected_inventory_uses_distinct_roots_and_exact_shadow`. It failed with `UnsupportedConfiguration` and remains deferred. |
| World retirement and service drain | 2 World tests and 1 service test passed in `wtests` and `stests`. |
| Private diagnostics | Active World doctor reported success. Shim doctor and health exited zero but lacked passive World and dependency evidence in `doctor-rc2`. |

The handoff tests exercised one live World at a time. Unit tests checked
that retirement requires the exact owner and cgroup birth evidence. The
integration tests did not check a second live World during retirement.

The private runners `gates`, `check` and `unit` record the commands, selected
cases and isolation settings. Use a new log suffix for reruns to preserve
the evidence above. This is focused source verification. The original installed and account
results below remain tied to their earlier product. L5.3 must recheck the
delivered build, including the developer suite, real provider, diagnostics
and cleanup. Historical stranded sessions remain untouched.

## Original candidate and findings

**Original candidate.** Source installation on x86-64 Manjaro
with systemd, Rust 1.89.0 and provisioned Codex CLI 0.156.1. The installed
revision is `5f353d279c3a335a8da9857aacf346dfbfe5972b` on
`feat/internal-host-orchestrator-world-dispatch-bootstrap`. The earlier
developer run, installation and live calls are separate observations. Only
documentation changed between the tested product at `a3259b73c` and that installation.

Use the [source install](../../../docs/INSTALLATION.md#ordinary-codex-preview-on-linux),
[workspace settings](../../../docs/CONFIGURATION.md#ordinary-codex-workspace),
[control matrix](../../../docs/USAGE.md#ordinary-codex-controls-on-linux)
and [World exit contract](../../../docs/WORLD.md#ordinary-codex-session-lifetime).
The [README](../../../README.md#ordinary-codex-preview-on-linux) distinguishes
this checkout from published bundles. No push, hosted CI, merge, tag or public
release was performed. These results do not qualify other targets, protected
E3-F execution, Collider adoption or the full runtime refactor.

## What carries forward

| Area | Evidence on the delivered path | Limit |
| --- | --- | --- |
| Developer checks | [L1](../evidence/l1-540938d9f/README.md) and [canonical checks](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md#validation-on-the-canonical-product). Reconciled 5,000 unique cases across 184 targets against the result ledger. All four required refusal tests passed. | 4,897 passes, 16 benchmark smokes, 84 ignored and three named protected positives deferred. The original unseparated failure remains recorded. |
| Install and runtime | [L2](../evidence/l2-67fb4b351/README.md) followed by the [full developer install](VERIFICATION-20261215.md#installation-and-cleanup). Rechecked six installed Substrate artifacts against release outputs, all 25 shim targets and both workspace examples. | Fresh home. Passive health lacked World evidence and installer policy skipped the optional Gateway smoke. The live sessions exercised the configured Gateway. |
| Catalog, workspace and preflight | [L3 combined acceptance](VERIFICATION-20261215.md#l3-installed-product) at `1083a998b`. Catalog implementation unchanged. Workspace open, admission and config file link counts now use the native Linux type, unchanged in width on this target. Current tests include failed refresh retention, nonmutating cache status, approved initialization and refusal. Both fresh workspaces published their owners. | Keep L3's source, host and guest proof separate. The ignored installed catalog and private authority tests were not rerun as part of the standard suite. |
| Dispatch, policy and identity | [Consolidated changes](../host-world-orchestration/evidence/CONSOLIDATION-20261215.md#how-the-product-was-assembled), [cache checks](../host-world-orchestration/evidence/PARSING-CACHE-20261215.md) and [live workload](VERIFICATION-20261215.md#installation-and-cleanup). All 12 exact continuations matched accepted work, answer, ledger and inbox obligation. | Receipts and admission checks still apply. Preserve failures and unknowns without replay. No automatic wake on routine completion. |
| Gateway and native completion | [L4 local decision](L4-CLOSEOUT.md) covers the response handling fix, later managed settings and end-to-end delivery through the installed Host. | Upstream retry and charge counts remain unknown. Startup metadata warnings occurred. A successful turn is separate from worker shutdown. |

## Exit and ownership

The L3 control ledger covers ordinary lifecycle behavior at its recorded
endpoint. The later change at `e075e59a6` added a checked Host Stop on normal
REPL exit. These observations predate the [L5.1 repair](#l51-ownership-handoff).

- **Settled workers.** The authenticated REPL follow-up test and terminal-drain
  test passed. All four real sessions confirmed worker Stop before exit, then
  recorded terminal Host Stop, World retirement and removal of their own cgroups.
- **Outstanding worker, including denied Stop.** The
  [retained continuation fixture](../../../crates/shell/tests/repl_world_first_routing_v1.rs)
  ran both the typed-submit and aliased-backend cases. The typed-submit policy
  allows Spawn and Fork only. With a retained registration, both fixtures
  preserved its history and `ActiveAttached` posture without a Host Stop
  transaction. These are controlled fixtures with a simulated Host.
- **Recovery boundary.** [Exit handling](../../../crates/shell/src/repl/authority_stop.rs)
  warns and returns before Host Stop. [Successor issuance](../../../crates/shell/src/execution/agent_runtime/host_session_authority/transition.rs)
  requires `ParkedResumable`, `DetachedReconciled`, `AwaitingAttention` or
  `StaleRecoverable`. The observed post-exit posture is ineligible. A successful
  public reattach test for an eligible session does not demonstrate handoff
  here. No live outstanding-worker recovery or eventual cleanup is claimed.
  Keep the owner connected until authorized settlement. Before supporting that
  exit path, prove one successor, the original worker and receipts, no repeated
  prompt, and eventual Stop and retirement under both Stop policies.

## Required repair

The December 16 independent review found **L5-R1** on tree
`1d094694d6526134903f6739bc3f9d2b5047755f`. The following requirements describe the
original finding. The source fix and its verification are recorded
[above](#l51-ownership-handoff). The private `l5-cycle.json` and `l5-discovery.md` preserve the
review, with subject SHA-256
`554e90bffaa4b2775175315da2a3d37469d274ed9d65cccad2b2b62c9e3b2f6a`.

The [durable session contract](../../23-host-orchestrator-durable-session-and-parked-resumable-ownership.md#acceptance-criteria)
requires an eligible parked session to retain its work. At the time of the finding, the
[REPL parking helper](../../../crates/shell/src/repl/async_repl.rs) persisted
runtime snapshots. Changing the shutdown mode alone does not demonstrate a
settled, owner-bound continuation in the [public reattach path](../../../crates/shell/src/execution/agents_cmd.rs).
Allowing a second owner to take over an attached session would violate the
ownership check. A valid repair changes durable authority and requires a
separate review of the ownership transition under the
[review contract](../contracts/development-review-and-remediation-contract.md#bounded-review-cycles).

1. Reproduce exit with an idle retained worker and with active work in isolated
   ordinary fixtures. Include policy allowing and denying worker Stop. Preserve
   existing sessions and never infer Stop permission from exit.
2. Bind detachment to the exact current owner, checked continuation and World.
   Preserve pending obligations and worker identity. Exercise stale ownership,
   competing reattach, an interrupted handoff and retry without replay.
3. Reattach once without submitting a prompt, then prove authorized continuation,
   worker settlement, terminal Host Stop and retirement of only the bound World.
   Retain the settled-exit regression and checked refusals under denied policy.
4. Revalidate affected developer, installed and provider claims against the new
   product. Complete independent focused review of L5-R1 before proceeding to L5.2.

## Fork boundaries

The public Host Fork test created one parked successor. Authorized direct
worker Fork has [earlier live native evidence](../host-world-orchestration/evidence/CURRENT-WORKER-20261203.md#direct-fork-allocation-and-provider-settlement).
Current regressions covered native completion adoption, exact retry and use of
the surviving child after source Stop. The December 15 single-worker policy
excluded Fork. No fresh live Fork is inferred.

[Worker-initiated proposals](../host-world-orchestration/evidence/TYPED-FORK-20261204.md)
reached the inbox. The attempted child failed during native handoff. Neither a
proposal nor a recommendation qualifies end-to-end child creation. This remains
outside the supported preview workflow. The direct worker and public Host
operations above retain their own checks.

## Reproducing the local checks

Private paths are relative to the [canonical checkout](../host-world-orchestration/README.md#locations).
The L5 evidence directory is `.codex/lf-l5-20261216/`. Its `check-l5.py`
compares the recorded inventory and case ledger, checks the manifests and
compares the documented configuration with the two installed workspaces.
`check-live.py` compares retained messages and terminal lines offline. Neither
program starts a model. The original run logs remain in
`.codex/consolidation-MpjDQWQh/final/` and `.codex/canonical-live-0dLeUrG8/`.

| Local artifact | SHA-256 |
| --- | --- |
| `current.product`, identical to the tested and installed 1,782-file manifests | `02bf45d74348306e31fcc008e1450e25d53fe10aacc26fc0110ddc5f1cb9648f` |
| `installed.sha256`, six Substrate artifacts and two provisioned binaries | `40c2c394214634aca702d1c74c2d349fcee6c48cd08c089087707ff939c44e82` |
| `result/inventory.jsonl` under the original final run | `6bfa8aa8852e4da459bfbcdbca09d48a3f7a4bb1281359ece37bcc18273034c9` |
| `result/full-case-results.tsv` under the original final run | `dc7bb5d3ca301527f6135ac566e450d3086c6d96e3e6b7fdd77ac048877a1cb1` |

The [L4 manifests](L4-CLOSEOUT.md#evidence-identity) bind the two provider
observations. The [existing backlog](../../../docs/BACKLOG.md#linux-developer-installs--validate-shim-targets-across-checkouts)
retains the same-version shim issue, generic cgroup investigation and deferred
profiling. None of those implies failure of the four observed retirements.
