# Host–World orchestration on Linux

Start with [current state](CURRENT.md) and the [consolidation record](evidence/CONSOLIDATION-20261215.md).
The canonical checkout contains the Linux runtime, regression tests and decisions.
[SERIAL](SERIAL.md) records the earlier cache-free implementation brief. The experiments,
kickoff prompts and approval boundaries below describe their original assignments.

[Capability matrix](ROADMAP.md) · [Decision history](DECISIONS.md) · [Completed research](RESEARCH.md) · [Reference library](REFERENCES.md) · [Runtime checkpoint](../slices/tasks/ongoing-work-completion-checkpoint.md)

## When reporting back

Lead with the user-visible outcome and next action. Give the actual code change, baseline and candidate identities, elapsed times, failed or outstanding checks, unresolved risks and any decision required. Update CURRENT and the affected matrix rows when evidence changes. Preserve original notes. No ceremony between routine edits.

## Locations

Use W for product changes and recovery. The other paths locate historical evidence.
Older reports use W for the archive. Private paths in these notes are relative
to that archive unless a different root is specified.

```bash
W=/home/spenser/__Active_code/substrate
archive=/home/spenser/__Active_code/.worktrees/substrate-runtime-refactor-product-authority-integration
A=/home/spenser/__Active_code/.worktrees/substrate-world-authority-startup-ab-20261202
D=/home/spenser/__Active_code/.worktrees/substrate-l3-delivery-20261130
T="$W/llm-last-mile/runtime-refactor/host-world-orchestration"
Q="$archive/.codex/orchestration/linux-first-codex-release-20261105/private/l4-response-20261201/product-delivery/host-world-live"
P="$Q/checkpoint-start95-20261203"
P_RESULT="$Q/checkpoint-world-result-current-20261204"
P_INBOX="$Q/checkpoint-world-completion-inbox-shared-20261204"
P_CAP="$Q/checkpoint-spawn-cap-20261204"
P_HOST_FORK="$Q/checkpoint-native-host-and-fork-20261204"
P_NATIVE_CURRENT="$Q/checkpoint-native-intents-and-gateway-20261204"
P_GATEWAY_DIAGNOSTICS="$Q/checkpoint-host-gateway-classified-20261204"
P_GATEWAY_SUCCESSIVE="$Q/checkpoint-successive-gateway-cuts-20261204"
P_RETAINED_PARK_REFRESH="$Q/checkpoint-retained-park-native-handoff-20261204"
P_FORK_OWNERSHIP="$Q/checkpoint-retained-fork-native-ownership-20261204"
F="$Q/launcher-timing-diagnostic-20261204"
U="$archive/.codex/phase-a-research-20261205"
R="$archive/.codex/orchestration/world-lane-state-environment-foundations-20261029"
```

- W is the sole product checkout. The archive, A and D retain the original measurements and source snapshots. Preserve them for comparison.
- Q is private local evidence. Keep raw logs, identities, prompts, credentials, provider data, builds and snapshots out of tracked documents. [Recovery and live windows](evidence/RECOVERY.md) covers the verified snapshot, scripts and restoration.
- P_RESULT records the earlier World result candidate and the coherent binary set used for public result qualification. The [result delivery evidence](evidence/RESULT-DELIVERY-20261204.md) identifies the scoped live checks.
- P_INBOX records the shared checked-terminal completion candidate and selected coherent binary set. The [completion inbox evidence](evidence/COMPLETION-INBOX-20261204.md) identifies the live scopes and remaining limits.
- P_CAP records the capacity-corrected source patch and coherent binary set. [Spawn evidence](evidence/SPAWN-CAP-20261204.md).
- P_HOST_FORK records the first exact native Host targeting and typed Fork candidate and its selected coherent binary set. P_NATIVE_CURRENT adds the authority observation and native MCP stream decoding corrections. P_GATEWAY_DIAGNOSTICS adds bounded, redacted listener-closure diagnostics. P_GATEWAY_SUCCESSIVE preserves the two-refresh managed gateway correction. P_RETAINED_PARK_REFRESH adds exact retained admission across a checked parking transition. P_FORK_OWNERSHIP adds a bounded native Fork ownership observation accommodation. It preserves the cumulative source correspondence, artifact identities and evidence at that stage. See the [typed Fork evidence](evidence/TYPED-FORK-20261204.md) and [gateway evidence](evidence/HOST-GATEWAY-20261204.md).
- [Cumulative checkpoint and timings](evidence/CHECKPOINT-20261204.md) records the qualification boundary, exact settlement and restoration procedure.
- [Roadmap](ROADMAP.md) holds the capability matrix and acceptance observations. [Decisions](DECISIONS.md) explains why the order changed. [Baseline](evidence/BASELINE.md) preserves timings, experiments and limitations.
- [World lifecycle comparison](evidence/WORLD-RETIREMENT-RESEARCH.md) preserves the connection to the World and Lane State Environment Foundations research, selected-sync implementation and B03. Use it for producer-loss recovery and exact World custody changes.


## Private continuity

R7 is archive/.codex/orchestration/host-world-v2-research-20261205. V is archive/.codex/host-world-serial-v3-20261207. The original v2 working documents, including uncommitted research, are preserved byte-for-byte in V/v2 with V/before.sha256. U still contains the five original research reports. R7 contains later findings. Keep private artifacts local. Never reset the worktrees or run the old launch scripts.
