# Host–World v3.1 · Reference library

For long Fork histories, start with the [registry comparison and local index experiment](evidence/REGISTRY-REFERENCES-20261220.md).
See [later findings](RESEARCH.md#later-source-findings) and the [serial brief](SERIAL.md) for historical context. Original discovery catalog follows.

## Local research library

U is the private directory in [README](README.md#locations). Private records remain in the archive. Follow the original report links from the readouts if the local library is unavailable. No new research was performed for this index.

| Pass | Material | Coverage |
|---|---|---|
| 1 | Dispatch and original conversations (`archive/.codex/phase-a-research-20261205/dispatch.md`) · Priorities and source links (`archive/.codex/phase-a-research-20261205/reports/READOUT.md`) · Original bundle (`archive/.codex/phase-a-research-20261205/Substrate-Phase-A.zip`) | Three Deep Research reports |
| 1 | Harnesses (`archive/.codex/phase-a-research-20261205/reports/Agent-Harnesses.docx`) | Codex, DeepSeek Harness, OpenCode, Cline, Goose, Gemini CLI, Qwen Code, Hermes Agent, Pi |
| 1 | Orchestration (`archive/.codex/phase-a-research-20261205/reports/Multi-Agent-Orchestration.docx`) | LangGraph and Deep Agents, Codex, OpenHands SDK and Agent Server, Temporal, Dapr, Ray Core, Mastra, Orleans. Restate is a supplemental comparison. |
| 1 | Sandbox and microVM lifecycle (`archive/.codex/phase-a-research-20261205/reports/Sandbox-and-microVM-Lifecycle.docx`) | E2B Runtime, containerd, microsandbox, OpenSandbox and Fast Sandbox, Kata, Firecracker, gVisor, Cloud Hypervisor, runc, Lima |
| Supplemental | Stably Orca and companion CLIs (`archive/.codex/phase-a-research-20261205/reports/Orca.md`) | Pinned source, worker query tests, scoped wake, process evidence and adapter boundaries |
| 2 | Pinned source checks, rankings and conversations (`archive/.codex/phase-a-research-20261205/pass2/READOUT.md`) · Exclusions (`archive/.codex/phase-a-research-20261205/pass2/exclusions.txt`) · Original bundle (`archive/.codex/phase-a-research-20261205/pass2/Phase-A-Second-Pass.zip`) | Independent discovery excluding prior candidates. No second sandbox survey. |
| 2 | Harnesses (`archive/.codex/phase-a-research-20261205/pass2/Harnesses.docx`) · Brief (`archive/.codex/phase-a-research-20261205/pass2/1.txt`) | loop, Codewhale, VTCode, yoagent, claux, e-agent, rhema, tau, aether, Caboose |
| 2 | Orchestration (`archive/.codex/phase-a-research-20261205/pass2/Orchestration.docx`) · Brief (`archive/.codex/phase-a-research-20261205/pass2/2.txt`) | AWS CLI Agent Orchestrator, tuios, Herdr, agetor, rove, Agent of Empires, agent-fleet, taskfleet, orchestrel, fab |
| Independent | Additional source checks (`archive/.codex/phase-a-research-20261205/pass2/READOUT.md`) | jcode, OrchestratorInc/agent-orchestrator and Vibe Kanban |

## First comparisons and secondary sources

- **A1** · [Orca](https://github.com/stablyai/orca/tree/43a802f67806803487b2b4bc966b422515a17545) has worker query and mailbox scaling tests. [jcode](https://github.com/1jehuang/jcode/blob/b111ae6e73a1538e25f1d2e86b3a8dc59956c33f/crates/jcode-base/src/session/resume_cache.rs) has resume metadata and backfill. [Codewhale](https://github.com/codewhale-hq/Codewhale/blob/8df76dd3f076d49243c2919502476bdca6cca8d9/crates/engine/src/session_projection.rs) offers a projection whose input cost needs checking. [Temporal](https://github.com/temporalio/temporal/blob/main/docs/architecture/history-service.md) separates mutable state and history. Use AWS CAO for bulk lookup, Cline and DeepSeek Harness for write amplification. A discovery index alone cannot authorize execution.
- **A2** · [Codex registry](https://github.com/openai/codex/blob/main/codex-rs/core/src/agent/registry.rs) and [DeepSeek Harness sessions](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/subsystems/session.md) anchor the native lifecycle. Check OpenCode and Hermes for missing comparisons. Use Orca adapters to separate what a CLI guarantees from what the orchestrator infers. Treat Qwen Code and Gemini CLI as related implementations. Codewhale was DeepSeek TUI and is distinct from DeepSeek Harness.
- **A3** · [Orca orchestration](https://orca.dev/docs/cli/orchestration), [Herdr](https://github.com/herdrdev/herdr), [Agent Orchestrator](https://github.com/OrchestratorInc/agent-orchestrator) and [LangGraph](https://github.com/langchain-ai/langgraph) cover ownership, fairness and parked parents. Use Agent of Empires for admission and attach, AWS CAO for live inventory, tuios for disconnect, OpenHands and Restate for durable resumption, Vibe Kanban for worktree isolation. The second readout pins the inspected implementations.
- **A4** · [microsandbox](https://github.com/superradcompany/microsandbox), [containerd shim manager](https://github.com/containerd/containerd/blob/main/core/runtime/v2/shim_manager.go) and [E2B](https://github.com/e2b-dev/runtime/blob/main/docs/ARCHITECTURE.md) anchor custody after owner loss. Use Fast Sandbox, Kata and Firecracker for generations, partial cleanup and VM mechanics. Read the [Lane research crosswalk](evidence/WORLD-RETIREMENT-RESEARCH.md), [multi-lane design](../../../docs/ideas/multi-lane-worlds.md) and [binding draft](../../../docs/contracts/draft/lane-world-binding.md) before proposing ownership changes. Keep accepted work bound to its original World.

Prefer relevant maintained Rust implementations, MIT then Apache-2.0, with roughly 5,000 stars as a flexible discovery signal. Record why a smaller project earns attention. Check exact component licenses, notices and upstream lineage before reuse. Star counts and first-visible-input claims cannot establish dispatch performance. No third-party benchmark was reproduced here.

## Local engineering record

| Question | Evidence |
|---|---|
| What was optimized and frozen? | [Baseline](evidence/BASELINE.md) · [Recovery](evidence/RECOVERY.md) · [Cumulative source and timings](evidence/CHECKPOINT-20261204.md) |
| What crossed a parked Host turn? | [196](evidence/ASYNC-196.md) · [197](evidence/ASYNC-197.md) · [198](evidence/PUBLIC-198.md) · [Worker](evidence/CURRENT-WORKER-20261203.md) · [Result](evidence/RESULT-DELIVERY-20261204.md) · [Inbox](evidence/COMPLETION-INBOX-20261204.md) |
| What must stay preserved? | [199](evidence/RETAINED-199.md) · [Diagnosis](evidence/RETAINED-199-DIAGNOSIS.md) · [Recovery limits](evidence/RETAINED-199-RECOVERY.md) · [World custody](evidence/WORLD-RETIREMENT-RESEARCH.md) |
| Where did the current route fail? | [Capacity](evidence/SPAWN-CAP-20261204.md) · [Gateway](evidence/HOST-GATEWAY-20261204.md) · [Typed Fork](evidence/TYPED-FORK-20261204.md) · [Joined timing and latest state](evidence/FORK-TIMING-20261204.md) |
| Which claims are measurements? | [Offline results](evidence/ARCHITECTURE-INVESTIGATION-20261204.md) · [Pro consult](evidence/ARCHITECTURE-CONSULT-20261204.md) · [Independent Claude review and comparison](evidence/CLAUDE-ADVERSARIAL-20261205.md) |
| Which contracts govern? | [Source and slice map](DECISIONS.md#contracts-and-source-map) · [Checkpoint](../slices/tasks/ongoing-work-completion-checkpoint.md) · [Linux scope](../linux-first-codex-release/DECISION.md) · [Linux sequence](../linux-first-codex-release/ROADMAP.md) |

Private offline reproduction notes are F/offline-architecture-20261204/README.txt and F/offline-publication-20261204/README.txt. Preserve the original build, fixtures and snapshots in place. The private continuity archive contains the notes and research library only. It is insufficient to rebuild A on its own.

Thread provenance, if needed on the original host, includes [functional runs](codex://threads/01a23caa-6440-7290-94f9-0bee1baabcad?hostId=remote-ssh-codex-managed%3Af1c601ce-d1dd-4102-a148-5fd48d41368a), [Fork timing](codex://threads/01a2427e-e70c-77c3-8e80-2754b5de14f4?hostId=remote-ssh-codex-managed%3Af1c601ce-d1dd-4102-a148-5fd48d41368a), [offline investigation](codex://threads/01a2434c-f90c-7fa1-9251-4a460680704d?hostId=remote-ssh-codex-managed%3Af1c601ce-d1dd-4102-a148-5fd48d41368a) and [Lane experiment](codex://threads/01a18947-94cf-7fa3-a069-cca24c26acbf?hostId=remote-ssh-codex-managed%3Af1c601ce-d1dd-4102-a148-5fd48d41368a).
