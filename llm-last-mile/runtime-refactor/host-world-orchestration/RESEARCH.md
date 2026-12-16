# Host–World v3.1 · Research archive

Discovery, B and A1–A4 are complete. [Synthesis](evidence/SYNTHESIS.md) and C inform [serial implementation](SERIAL.md). The table records prior work. Original assignment instructions and experiment proposals remain in the private v2 snapshot.

## Later source findings

See the Task 07 history (`archive/.codex/orchestration/host-world-v2-research-20261205/tasks/07.md`), source comparison (`archive/.codex/orchestration/host-world-v2-research-20261205/evidence/task07-source-comparison-original.md`), producer analysis (`archive/.codex/orchestration/host-world-v2-research-20261205/opus-source-producer-consult-yecYzh/recommendation.md`), World replacement analysis (`archive/.codex/orchestration/host-world-v2-research-20261205/opus-world-replacement-consult-gdrkON/recommendation.md`) and startup source review (`archive/.codex/orchestration/host-world-v2-research-20261205/opus-linux-fast-track-consult-XoKmZF/recommendation.md`). The last brief omitted the 31-minute observation. Use its code leads with the [saved timestamps](evidence/ARCHITECTURE-INVESTIGATION-20261204.md#saved-latest-spawn-timestamps). No new baseline-only assignment.

## Historical v2 sequence

**Decision to reach** — What is the least work Substrate must do before a real task, continuation or Fork can proceed safely? Start with publishing one worker as ready. A good answer names the protected facts, shows who owns them after a crash and predicts how cost changes as unrelated work accumulates.

## Assignment history

Discovery closed with [five reports, supplemental source checks and two reviews](REFERENCES.md). Assignment B was accepted on December 5, 2026 after paired review and focused verification of the timing evidence. All four comparisons followed. They inform the implementation directly.

| Order | Assignment | First trace and question | Output under evidence/ | State |
|---|---|---|---|---|
| 1 | B · Substrate | Follow one accepted Spawn through native completion and routability publication. Why do inactive rows enter the critical path? | [B-validation.md](evidence/B-validation.md) | Accepted · 2026-12-05 · V3 Task 01a247af-54e3-72c0-ac8f-f1a1e6cb3e78 |
| 2 | A1 · Current state and history | Orca filtered worker inventory, jcode resume index, Codewhale session projection and Temporal child start. Where is authoritative current state maintained and repaired? | [A1-state.md](evidence/A1-state.md) | Accepted · 2026-12-05 · Task 01a247d1-6576-7341-8ad9-719596499984 |
| 2 | A2 · Native harness | Codex reservation to child registration, Fork, exit and slot release. Compare jcode, Codewhale and DeepSeek Harness for continuation, compaction and recovery. | [A2-harness.md](evidence/A2-harness.md) | Accepted · 2026-12-05 · App Task 01a247e3-25b7-7d93-ac27-9836adeb5e8a |
| 2 | A3 · Orchestration | Orca dispatch to parked parent, durable answer and owner transfer. Compare Herdr detach, Agent Orchestrator reconciliation and LangGraph/Deep Agents completion. | [A3-orchestration.md](evidence/A3-orchestration.md) | Accepted · 2026-12-05 · App Task 01a247e3-29b8-71d3-8c47-ed5a97151de9 |
| 2 | A4 · World lifecycle | microsandbox Stop after a timeout and containerd shim recovery after controller death. Compare E2B ownership and partial cleanup. | [A4-world.md](evidence/A4-world.md) | Accepted · 2026-12-05 · App Task 01a24810-7e25-7292-81eb-f47c60e4059d |
| 3 | Coordinator | Join B to A1–A4, flag contradictions, recommend one design and one falsifiable experiment. | [SYNTHESIS.md](evidence/SYNTHESIS.md) | Complete · Originating chat signed off on C |
| 4 | C · Offline worker-start comparison | Verify one selected readiness proof and existing shared current evidence, then measure the scoped path. | [Initial probe](evidence/C-offline-comparison.md) · [Scoped design](evidence/C-scoped-readiness-design.md) · [Reviewed retirement follow-up](evidence/C-RETIREMENT-20261205.md) · 4/32 result (`archive/.codex/orchestration/host-world-v2-research-20261205/evidence/C-readiness-432-resumed-result.md`) | Synthetic retirement guard verified · Four-unit smoke passed · Expanded benchmark parked · 32-unit match and timings unverified |
| 5 | Ordinary Linux retained-worker startup | Apply scoped validation from Host dispatch to usable readiness and verify the whole startup path offline. | [Proposed scope](DECISIONS.md#proposed-linux-startup-implementation--2026-12-06) | Task 07 stopped · Superseded by [serial engineering](SERIAL.md) |

## After a decision

The [operative packet](SERIAL.md) replaces the former task process. Earlier dual consult (`archive/.codex/orchestration/host-world-v2-research-20261205/linux-startup-dual-consult-uO65aW/guidance.md`) · Originating advice (`archive/.codex/orchestration/host-world-v2-research-20261205/originating-spawn-blocker-consult/response.md`) · Task 07 blocker (`archive/.codex/orchestration/host-world-v2-research-20261205/evidence/task07-comparison-return-meta-message.md`) · Preserved v2 sequence (`archive/.codex/host-world-serial-v3-20261207/v2/RESEARCH.md`).

Maintain the original comparisons as references. Selected producer attribution, active claims, physical supersession and logical retirement are distinct obligations. The held trial supplies no behavior evidence. A successful compile alone cannot settle them.
