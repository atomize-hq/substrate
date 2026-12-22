# Usage Guide

Daily usage patterns and integration examples for Substrate.

## Shell Usage

### Interactive Mode

```bash
substrate
# Substrate Shell v0.1.0
# Session ID: 018d1234-5678-7abc-def0-123456789abc
# Logging to: ~/.substrate/trace.jsonl
substrate> git status
substrate> npm test
substrate> exit
```

Normal interactive `exit` / `quit` ends the REPL with process exit code `0`. If the controlling terminal is revoked or disconnected after startup, the operator contract is the `0` versus `1` split: Substrate exits with code `1` and may emit one best-effort abnormal-terminal-loss diagnostic before it terminates. The landed macOS revoke harness in `crates/shell/tests/repl_tty_disconnect_macos.rs` is the highest-confidence proof for that path, not a blanket platform guarantee.

### Legacy REPL (fallback)

The async, event-driven REPL now powers interactive sessions by default and
streams agent output without busy-spinning. If you hit a regression, you can
drop back to the synchronous Reedline loop with:

```bash
substrate --legacy-repl
```

Use this flag only for troubleshooting; new features land exclusively in the
async path.

### Command Execution

```bash
# Single command
substrate -c "git status && npm test"

# Script execution with state preservation
substrate -f deploy.sh

# Pipe commands
echo "date" | substrate

# CI mode with strict error handling
substrate --ci -c "make test"
```

### Built-in Commands

The shell includes cross-platform built-ins handled without spawning a child process:
- `cd [dir]` - Change directory (supports `cd -`)
- `pwd` - Print working directory
- `export VAR=value` - Set environment variables
- `unset VAR` - Remove environment variables

`exit` / `quit` are intercepted by the interactive REPL loop and are not routed
through the builtin handler when running non-interactively (`substrate -c`,
scripts, etc.).

### Ordinary Codex controls on Linux

Use the [source installation](INSTALLATION.md#ordinary-codex-preview-on-linux)
and [configured workspace](CONFIGURATION.md#ordinary-codex-workspace).
Run `substrate --world` in that workspace. At the Substrate prompt, the
following example makes a **real subscription request**.

```text
::cli:codex-host Reply only with the number of seconds in two minutes. No tools.
```

Wait for the answer and completion before sending another prompt. For the
example above the observed answer was `120`. Use the same Host selector for
follow-ups. Keep the exact orchestration session ID and worker receipts.

| Operation | Ordinary Linux behavior and limits |
| --- | --- |
| Start and follow up | The REPL targets the configured Host. Outside the REPL use `agent start` and `agent turn` with the exact backend and session as shown [below](#public-session-control). |
| Inspect and deliver results | `agent status` and `agent inbox` expose session state and checked notices. Reading an inbox does not start another model turn. |
| One-shot Task | The Host toolbox calls `run_world_task`. Check the terminal result in the inbox. A Task has no retained Worker to resume or stop. |
| Spawn and continue | The authorized Host toolbox starts a retained World worker and addresses subsequent work by receipt. A completed turn leaves the worker available. |
| Inspect, cancel and stop | Toolbox inspection reads a worker result. Cancel targets active work. Stop closes the worker. Host `agent stop` is a separate operation. Policy and exact identity apply to each. |
| Resume and reattach | A prompt-bearing Host turn can resume an eligible parked session. `agent reattach` restores eligible ownership without a prompt. It cannot replace an owner still recorded as attached. |
| Fork | `agent fork` creates a parked Host successor. Direct worker Fork is a separate policy-gated toolbox operation with its own capacity requirement. It was disabled in the tested one-worker configuration. Worker-initiated child creation is unqualified. |

**To retry automatic attachment after an interruption**, use the following
command in the original workspace on an ordinary Linux source build with
router recovery support.

```bash
substrate agent recover-attach --session <id> --json
```

This checks one session once. Automatic attachment is
[off by default](CONFIGURATION.md). It requires permission for the
request kind and a verified continuation of the original conversation.
The command can finish an interrupted attachment or its receipt. It
doesn't submit a prompt, grant approval or act on Worker requests.
The JSON `restored` flag reports a confirmed attachment from this call.
A false value can also mean the Host was already attached. Read `reason`
and check `agent status` and `agent inbox` before taking further action.
Use `agent reattach` for an explicit manual request.

**For automatic review**, configure [Host continuation](CONFIGURATION.md#automatic-host-continuation-on-linux)
before dispatch. A checked Task or retained Worker result can then start
another model turn, including after a successful park. An attached REPL
shows the response inline. Background reports under
`$SUBSTRATE_HOME/host-continuations/*.report` contain private model output.
Treat those files as sensitive. Check `agent status --json` and
`agent inbox --session <id> --json` before taking action.

If a watcher stopped or reached its 30-minute limit, run
`substrate --world agent continue-pending --session <id> --json` from the
same workspace. This command can spend model turns on eligible pending
receipts. It cannot retry an uncertain Host submission. Preserve unresolved
work for manual review. Worker Stop never generates another assignment.

**To close everything**, confirm Stop for each retained worker through the
authorized Host toolbox, then type `exit`. This is also the safe sequence for
the [earlier installed build](../llm-last-mile/runtime-refactor/linux-first-codex-release/VERIFICATION-20261215.md).

**To keep a worker for later**,
type `exit` and check the message. If exit is deferred, the Host stays
connected. Let the current Host turn settle and retry. If the REPL reports
that it preserved work, use the session ID it printed in the same workspace.

```bash
substrate agent reattach --session <id> --json
substrate agent inbox --session <id> --json
```

Reattachment restores control without submitting a prompt. After a policy-driven
World replacement, it requires a settled handoff and a verified chain to the
current World. The exception applies only to control. A new prompt or automatic
review still requires the original placement. If the reply is
lost, retry reattachment and check status before requesting new work. Send a
new `agent turn` only when you intend another turn. If Host Stop reports
`retained_workers_pending`, settle the workers first. See
[World lifetime and policy limits](WORLD.md#ordinary-codex-session-lifetime).

### Agent Commands

The successor agent control-plane surface lives under the singular
`substrate agent` namespace:

```bash
substrate agent list
substrate agent list --json
substrate agent status --scope world
substrate agent doctor --json
substrate agent toolbox status --json
substrate agent toolbox env
```

`substrate agents validate` remains available as the inventory-validation
compatibility leaf. It does not alias `substrate agent list`, `status`,
`doctor`, or `toolbox ...`.

Operator-visible identity rules on these surfaces:
- `backend_id` always renders as `<kind>:<agent_id>`.
- Pure-agent list rows omit `provider`, `auth_authority`, `world_id`, and `world_generation`.
- Pure-agent status rows omit `provider` and `auth_authority`.
- Pure-agent `source_kind=live_runtime` status rows carry authoritative `posture`, `attached_participant_id`, and `pending_inbox_count` from the session-root parent record.
- Pure-agent `source_kind=trace_fallback` status rows keep `posture`, `attached_participant_id`, and `pending_inbox_count` as explicit `null` in `--json`; human-readable output marks those fields as `<unknown>`.
- `world_id` and `world_generation` render only for world-scoped pure-agent session rows.
- Nested gateway-backed status rows stay separate from pure-agent rows and are the only rows that publish `provider` and `auth_authority`.
- Nested gateway-backed status rows depend on valid trace-side `parent_run_id` correlation; stale historical nested rows are ignored, and malformed selected-surface rows fail closed.
- `substrate agent doctor` now includes a `runtime_realizability` check after `orchestrator_selection`. For the selected orchestrator, it fail-closes on unsupported `config.kind`, unsupported `cli.mode`, unsupported shell-owned backend mapping, or an unresolved `config.cli.binary`.
- `substrate agent toolbox status` is a pre-runtime introspection surface: it projects the effective toolbox posture, the selected orchestrator identity, and either the active per-session UDS endpoint or the deterministic endpoint template when no orchestrator session is active yet. On Unix hosts, the endpoint path falls back to a short deterministic `/tmp/substrate-agent-toolbox/...` location when the normal `SUBSTRATE_HOME/run/agent-toolbox/...` UDS path would exceed platform socket-length limits.
- `substrate agent toolbox env` emits `SUBSTRATE_AGENT_TOOLBOX_ENDPOINT` and `SUBSTRATE_AGENT_TOOLBOX_VERSION` only when a current live host-scoped orchestrator session is present; otherwise it fails closed with exit `3`.
- The first live toolbox-backed world-dispatch bootstrap remains internal-only in this slice. There is still no public human CLI for `run_world_task` or `spawn_world_worker`; those verbs stay limited to same-session, same-world-binding orchestrator control-plane calls.
- Fresh toolbox dispatch needs an active World binding. The ordinary Linux example above uses the World-enabled REPL. A host-only Start without a binding rejects fresh World work with `missing_world_binding`.
- For the current direct `cli:codex-world` member runtime, the host-side effective policy must also allow `cli:codex-world` under `agents.host_credentials.read.allowed_backends`; when that exact backend is allowlisted, the launch path materializes an isolated per-member `CODEX_HOME` compatibility bridge from the host `~/.codex`.
- That compatibility bridge is intentionally transitional and narrow for the current file-backed direct-member path: it seeds auth artifacts plus only the bounded non-secret startup config needed for truthful launch, and it is not the final gateway-front-door architecture or a generic future-capability projection base.
- In full-isolation worlds, internal world-dispatch writes follow the ordinary pending-diff contract: relative workspace writes land in the world view first and become host-visible only after `substrate workspace sync --direction from_world` (or equivalent auto-sync); absolute host workspace paths are not valid writable targets from inside the member runtime.
- `spawn_world_worker` returns a retained receipt. `run_world_task` starts one-shot work. Check the corresponding terminal result before treating either task as complete.

For ordinary Linux sessions, use the orchestration session ID with the public
commands below. The runtime checks durable authority, including ownership and
World binding. A saved participant file, socket path or legacy session handle
alone cannot establish that a Host is reachable.

Trace is historical fallback only for `substrate agent status` gaps after live-state filtering. It can still contribute `source_kind=trace_fallback` pure-agent rows and trace-correlated `nested_llm_records`, but it never authorizes live posture truth for the three durable-session fields and never authorizes current-session toolbox state or `substrate agent toolbox env`.

Identifier ownership for durable sessions, participant lineage, shared-world binding, backend-native
continuity, and trace correlation lives in
`docs/internals/agent_runtime/session_identity_and_continuity.md`. This usage guide owns only the
public selector contract.

### Public Session Control

The public prompt-taking and control surface is intentionally narrow:

```bash
substrate agent start --backend <backend_id> --prompt "hello" --json
substrate agent start --backend <backend_id> --scope world --disable-capability event_stream --prompt "hello" --json
substrate agent turn --session <orchestration_session_id> --backend <backend_id> --prompt "next" --json
substrate agent inbox --session <orchestration_session_id> --json
substrate agent reattach --session <orchestration_session_id> --json
substrate agent fork --session <orchestration_session_id> --json
substrate agent stop --session <orchestration_session_id> --json
```

On Linux, recover an already recorded retained worker Stop using the exact worker and original Stop request IDs.

```bash
substrate agent stop --session <orchestration_session_id> --worker <worker_id> --pending-stop <stop_request_id> --json
```

This recovery checks current policy and the original admission. It closes only an interrupted Spawn whose durable receiver claim and transport frames are absent. The command sends zero worker requests and leaves the parent session open.

- `substrate agent start` is the canonical public root prompt-taking surface.
- Sanctioned non-REPL prompt-taking remains the explicit `substrate agent` namespace; `substrate -c`, `--command`, and piped stdin stay shell-wrap-only.
- Omitting `--scope` or passing `--scope host` preserves the current host-rooted root-start behavior.
- `substrate agent start --scope world` is the Linux-first public world-backed start surface in this slice. It still creates a host-rooted durable session, persists authoritative host-attach truth plus world binding before `start` returns, and keeps the public lifecycle host-rooted rather than exposing standalone member-root start/continuity.
- `--disable-capability <capability>` is the canonical public capability-narrowing flag for `start`; `--disable-cap` is the only alias. The supported narrowing family remains `session_resume`, `session_fork`, `session_stop`, `status_snapshot`, and `event_stream`.
- `substrate agent turn` is the canonical public follow-up surface and requires the exact pair `(--session <orchestration_session_id>, --backend <backend_id>)`.
- In a World-backed Codex session, `substrate agent turn --session <id> --backend cli:codex-host --prompt <prompt>` targets the authenticated native Host, including when a retained World worker remains available. The World member backend still targets the retained worker through its existing ownership checks.
- On Linux, `substrate agent inbox` reads checked World task and retained worker turn completion notices for the exact session. A notice includes the accepted receipt, terminal event, review state, and an answer event when the result inspector can return the answer. An attached Host retrieves answer content with `inspect_world_worker` and the receipt's exact target. The inbox read leaves review state intact. Routine completion notices are passive, and new model turns require a separate prompt-bearing action.
- When messaging policy permits, a worker can request or recommend a Fork. A proposal in the Host inbox does not establish child creation. Recommendations remain passive. End-to-end execution of a worker-requested Fork remains unqualified.
- `substrate agent reattach` is attached-owner recovery only for the same durable session; it does not submit a prompt and fails closed when durable continuity is absent or stale.
- `substrate agent fork` allocates a successor durable host session without reinterpreting it as a prompt-taking action; the returned successor starts as `parked_resumable` with no attached owner loop.
- `substrate agent stop` is the canonical closeout path for attached and parked durable host sessions.
- `substrate agent status --json` is the authoritative live-runtime read surface for `posture`, `attached_participant_id`, and `pending_inbox_count`; `born_unattached` remains specialized/legacy posture truth rather than the default public world-backed start posture.
- Public follow-up never falls back to `participant_id`, legacy `session_handle_id`, `active_session_handle_id`, or `internal.uaa_session_id`; those selector shapes fail closed.
- Session control uses the orchestration session ID. Prompt-bearing turns also require the exact backend ID. The pending-Stop recovery form above additionally requires its exact worker and request IDs.
- Explicit backend selectors identify the target. Configured selection defaults supply launch settings. A World member does not become an independent public session root.
- Prompt-bearing host execution and Linux world-member execution now fulfill through the gateway-mediated adapter seam while preserving the same visible `start` / `turn` / `reattach` / `stop` lifecycle contract.
- On Linux, exact world-member follow-up reuses the retained member slot and submits through the typed `/v1/member_turn/stream` path.
- Detached host recovery stays on `substrate agent reattach --session <orchestration_session_id>`.
- Non-Linux `substrate agent start --scope world ...` fails closed with `unsupported_platform_or_posture`.
- Detached world follow-up fails closed until `reattach` restores an active host owner.
- Pending work can move a session to `awaiting_attention`. The public inbox is read-only. There is no automatic resume from an ordinary success notice.
- `substrate -c`, `--command`, and piped stdin remain shell execution surfaces rather than agent-prompt aliases.

### Workspace History

Substrate also provides workspace-history commands that are separate from world pending-diff sync:

```bash
substrate workspace checkpoint
substrate workspace checkpoint --message "before upgrade"
substrate workspace rollback last
substrate workspace rollback cp/20260210T183823Z --force
```

- `workspace checkpoint` records a snapshot into Substrate's internal history store.
- `workspace rollback` restores a prior snapshot from that store.
- These commands do not use or mutate the user's `.git/`; they operate on Substrate's separate
  internal store under `.substrate/`.

Stable docs:

- `docs/reference/cli/workspace_history.md`
- `docs/internals/world/workspace_internal_git_model.md`

## PTY Support

Substrate automatically uses PTY for interactive commands:

### Automatic Detection

**TUI Applications**: `vim`, `less`, `top`, `htop`, `fzf`, `lazygit`
**Interactive Shells**: `bash`, `zsh` (without `-c` flag)
**Container Commands**: `docker run -it`, `kubectl exec -it`
**Git Interactive**: `git add -p`, `git rebase -i`, `git commit`

### Manual Control

```bash
# Force PTY for any command
substrate -c ":pty ls -la"

# Environment controls
export SUBSTRATE_FORCE_PTY=1      # Force PTY globally
export SUBSTRATE_DISABLE_PTY=1    # Disable PTY globally
export SUBSTRATE_PTY_DEBUG=1      # Enable PTY debug logging
```

## Command Interception & Manager Health

### Automatic Deployment

`substrate` still deploys shims on demand, but the installer no longer edits
`.bashrc`, `.zshrc`, or PowerShell profiles. Each CLI invocation builds a clean
PATH (`~/.substrate/shims:$SHIM_ORIGINAL_PATH`), exports
`SUBSTRATE_MANAGER_INIT`/`SUBSTRATE_MANAGER_ENV`, and sources the generated
manager snippet before executing your command. Host shells therefore keep their
original PATH and dotfiles.

```bash
substrate --shim-status   # show version + path
substrate --shim-deploy   # redeploy (idempotent)
substrate --shim-remove   # delete ~/.substrate/shims
SUBSTRATE_NO_SHIMS=1 substrate   # skip deployment for this invocation
```

On Linux, `substrate --shim-status[ --json]` also reports whether the world-service
socket is managed by systemd socket activation (`substrate-world-service.socket`)
or a manual listener, making it easier to distinguish provisioned services from
legacy bindings.

### PATH Isolation & Legacy Hosts

Compare the host vs Substrate PATH at any time:

```bash
printf "host PATH -> %s
" "$PATH"
substrate -c 'printf "substrate PATH -> %s
" "$PATH"'
```

Need to re-export manager snippets into a legacy shell? Run
`substrate shim repair --manager <name> --yes` to append the delimited block to
`~/.substrate_bashenv` (with a `.bak`). The CLI never edits the file unless you
explicitly request a repair.

### Manager Manifest & Overlays

- Shipping manifest: `config/manager_hooks.yaml`
- User overlay: `~/.substrate/manager_hooks.local.yaml`
- Override for tests/automation: `SUBSTRATE_MANAGER_MANIFEST=/path/to/manifest`

Each entry defines detect probes, init snippets, repair hints, and guest install
recipes. The manifest is platform-aware, and Substrate records the chosen path
in shim doctor output for transparency.

### Shim Doctor & Repair

```bash
substrate shim doctor              # text report (manifest, PATH, managers, hints)
substrate shim doctor --json | jq '.path'
substrate shim repair --manager nvm --yes
```

Doctor mode respects `HOME`, `USERPROFILE`, `SUBSTRATE_MANAGER_MANIFEST`, and
`SHIM_TRACE_LOG`, so tests can point it at temporary directories without touching
real dotfiles. Repair writes `~/.substrate_bashenv` (creating
`~/.substrate_bashenv.bak`) but leaves everything else untouched.

### Health Snapshots

Read the aggregate shim and World diagnostic summary with the health command:

```bash
substrate health             # text summary (shim doctor + world backend + world deps)
substrate health --json | jq '.summary'
substrate shim doctor --json # detailed shim-centric payload
```

`substrate health` is a thin summary over `substrate shim doctor` and the canonical machine-readable inputs are `.shim.world.status` and `.shim.world_deps.status`:
- `summary.missing_managers` – managers not detected on the host.
- `summary.world_ok` / `summary.world_error` – world backend health when the world is enabled.
- `summary.world_deps_missing` / `summary.world_deps_blocked` – enabled deps missing or blocked in the world.
- `summary.world_deps_error` – reason the dependency snapshot or its applied results are unavailable.
- Disabled mode sets `summary.world_ok = null`, omits `summary.world_error` and `summary.world_deps_error`, and keeps `summary.world_deps_missing` / `summary.world_deps_blocked` empty.

On Linux, `shim doctor` and `health` inspect shim configuration and collect
World evidence passively. With World enabled, the aggregate can report
`summary.ok=false` and unavailable World and dependency evidence even while the
live checks pass. For live verification, run `substrate world doctor --json`
and `substrate world deps current list applied --json`. A zero exit from
`health --json` means the command produced a report. Read `summary.ok` and its
error fields to interpret the result.

Machine-readable summary:

```bash
$ substrate health --json | jq '.summary | {ok, missing_managers, world_ok, world_deps_missing, world_deps_blocked, world_deps_error}'
```

When `.shim.world.status` is `disabled` and `.shim.world_deps.status` is `skipped_disabled`, the summary stays non-error and the human output prints the disabled contract lines instead of enabled-world remediation guidance.

Machine-readable JSON details and omission rules live in:
- `docs/contracts/diagnostics-json.md`

Both commands use the same shim report collector. The authenticated Linux
World diagnostics take their scope from the selected install and workspace.
Test fixtures are for controlled test contexts. Use the live commands above
for a support bundle that needs runtime observations.

### Manager Hints & Telemetry

When shims intercept a failing command they emit `manager_hint` events in
`~/.substrate/trace.jsonl` (and attach the latest hint inside doctor output).
Use those records to confirm hint deduplication or to troubleshoot missing
managers:

```bash
jq 'select(.manager_hint) | .manager_hint' ~/.substrate/trace.jsonl | tail -5
```

Enable verbose logging with `SUBSTRATE_MANAGER_INIT_DEBUG=1` or skip certain
managers entirely via `SUBSTRATE_SKIP_MANAGER_INIT` /
`SUBSTRATE_SKIP_MANAGER_INIT_LIST`.

### Temporary HOMEs & CI

All CLI entry points honor standard overrides so you can stage sandboxes for
integration tests:

```bash
TMP=$PWD/target/tests-tmp/doctor
mkdir -p "$TMP/.substrate"
HOME=$TMP USERPROFILE=$TMP \
  SUBSTRATE_MANAGER_MANIFEST=$TMP/manager_hooks.yaml \
  SHIM_TRACE_LOG=$TMP/.substrate/trace.jsonl \
  substrate shim doctor --json
```

Windows follows the same pattern using `USERPROFILE`.

### Claude Code / Editor Integrations

Assistants that expect a sourced `BASH_ENV` can still rely on the generated
`~/.substrate/manager_env.sh`, but most workflows simply launch `substrate -c` or
`substrate` interactively and let the pass-through model set everything up. If
an agent needs to seed host shells, run `substrate shim repair` for the relevant
manager and point `BASH_ENV` at `~/.substrate_bashenv` explicitly.

### World Commands

- `substrate host doctor [--json]` – host readiness for world routing (host prerequisites + transport readiness)
- `substrate world doctor [--json]` – world readiness report (includes host doctor + world-service facts)
- `substrate world gateway sync|status|restart` – operator gateway lifecycle/status entrypoints.
- `substrate world gateway status` is the stable operator entrypoint for gateway availability and discovery.
- `substrate world gateway status --json` is the authoritative machine-readable status surface for that entrypoint.
- Human-readable `substrate world gateway status` may abbreviate, but it does not redefine the machine-readable meaning.
- `SUBSTRATE_LLM_OPENAI_BASE_URL` and `SUBSTRATE_LLM_ANTHROPIC_BASE_URL` are the stable non-secret wiring exports; they point to Substrate-managed gateway endpoints for in-world clients, not upstream provider endpoints or a direct-host reachability guarantee.
- Exit `4` is reserved for actual absent component results: an explicit runtime `unavailable` response or a missing required gateway/world listener.
- Start and restart windows, connection-refused handoff gaps, and ready-timeout lifecycle failures are transient runtime failures and exit `3`, not `4`.
- Exit `2` remains invalid integration and exit `5` remains policy/safety failure.
- `substrate --no-world ...` – run commands directly on the host (no isolation)
- `substrate --world ...` – force world isolation for a single invocation even
  when install/config/env disables it (metadata remains unchanged)

- `substrate world enable` – provision the backend later if `--no-world` was
  used at install time; add `--provision-deps` to provision APT-backed world deps on supported guest backends
- `substrate world deps current list [available|enabled|applied] [--json]` – inspect the effective inventory/enabled/applied views for the current directory.
- `substrate world deps current sync [--dry-run] [--verbose]` – apply the effective enabled deps list into the world; APT-backed items are probe-only at runtime and remediate to `substrate world enable --provision-deps` when packages are missing.
- `substrate world deps current install <ITEM...> [--dry-run] [--verbose]` – apply specific deps immediately without changing enabled config; APT-backed items are probe-only at runtime.
- `substrate world deps global|workspace add|remove|reset` – edit enabled patches only (no install/uninstall).

#### macOS same-user Lima operator posture

For the hardened macOS same-user Lima path frozen in Slice 11 Packet 2:

- `supported`
  - `substrate host doctor [--json]`
  - `substrate world doctor [--json]`
  - `substrate world gateway sync|status|restart`
  - `substrate world enable`
  - `substrate world deps current sync` for dependency reconciliation inside the guest
- `degraded-but-supported`
  - `scripts/mac/lima-doctor.sh` as a wrapper that runs the routed doctor contract first and only escalates to guest-direct diagnostics after failure or explicit opt-in
  - `scripts/mac/lima-warm.sh` for create/warm/repair plus the current guest-local staged-workspace copy flow
- `breakglass`
  - raw `limactl shell`, plain SSH, direct guest `systemctl`, guest socket `curl`, guest `journalctl`, and host-side `SUBSTRATE_WORLD_SOCKET` override use
- `substrate workspace sync` exists, but it is not yet the frozen normal macOS same-user Lima sync/copy contract in this slice. The current interim macOS path remains the degraded-but-supported staged-workspace flow above.

World root (anchor) precedence, highest wins: CLI flags
(`--anchor-mode/--anchor-path`, legacy `--world-root-mode/--world-root-path`),
`.substrate/settings.yaml` in the launch directory, `~/.substrate/config.yaml`
`world:`, environment variables `SUBSTRATE_ANCHOR_MODE/PATH` (legacy
`SUBSTRATE_WORLD_ROOT_MODE/PATH`), then the default `project` mode (rooted at
the launch directory). Modes: `project` anchors to the launch directory,
`follow-cwd` tracks your working directory, and `custom` uses the path supplied
via `anchor_path` or `--anchor-path`.

The installer and `substrate world enable` keep `~/.substrate/config.yaml`
(`install.world_enabled: true/false`) and rewrite `~/.substrate/manager_env.sh`
so `SUBSTRATE_WORLD`/`SUBSTRATE_WORLD_ENABLED` reflect the latest state without
needing to source dotfiles manually.

## Configuration CLI

Before the REPL starts, Substrate exposes a `config` command group for managing
`~/.substrate/config.yaml` (or `%USERPROFILE%\.substrate\config.yaml` on
Windows). The current verbs are `config init`, which scaffolds/regenerates the
file, `config show`, which prints it in YAML (or JSON) form, and `config set`,
which edits dotted keys without opening an editor:

```bash
# Create ~/.substrate/config.yaml if it does not exist
substrate config init

# Regenerate the file even if it exists already
substrate config init --force
```

The command honors `SUBSTRATE_HOME`, making it safe to run from tests or
sandboxes. Shell startup and the installer scripts will emit a warning pointing
to `substrate config init` whenever the global config is absent, so re-running
the command is the supported remediation when the metadata is missing or
corrupted.

After the file exists, `substrate config show` prints the full contents with
redaction hooks for any future sensitive values. YAML is the default view:

```bash
$ substrate config show
install:
  world_enabled: true
world:
  anchor_mode: project
  anchor_path: ""
  root_mode: project
  root_path: ""
  caged: true
```

Use `--json` for automation (the same flag works on macOS/Linux and respects
`SUBSTRATE_HOME` overrides). Pipe to `jq` or the equivalent for readability:

```bash
$ substrate config show --json | jq '.'
{
  "install": {
    "world_enabled": true
  },
  "world": {
    "anchor_mode": "project",
    "anchor_path": "",
    "root_mode": "project",
    "root_path": "",
    "caged": true
  }
}
```

PowerShell users can call the same command and feed it through `ConvertFrom-Json`
to inspect the object:

```powershell
PS> substrate config show --json | ConvertFrom-Json | Format-List
install : @{world_enabled=True}
world   : @{anchor_mode=project; anchor_path=; root_mode=project; root_path=; caged=True}
```

When the file is missing the command exits non-zero with a reminder to run
`substrate config init`, matching the shell/install warnings.

`substrate config set key=value [...]` updates the same file with type-aware
validation and atomic writes. Provide one or more dotted keys to change several
fields at once:

```bash
$ substrate config set world.anchor_mode=follow-cwd world.caged=false
substrate: updated config at /Users/alice/.substrate/config.yaml
  - world.anchor_mode: "project" -> "follow-cwd"
  - world.root_mode (alias): "project" -> "follow-cwd"
  - world.caged: true -> false
```

Pass `--json` for automation; the payload summarizes every field that changed:

```bash
$ substrate config set --json install.world_enabled=false
{
  "config_path": "/Users/alice/.substrate/config.yaml",
  "changed": true,
  "changes": [
    {
      "key": "install.world_enabled",
      "alias": false,
      "old_value": true,
      "new_value": false
    }
  ]
}
```

On Windows, wrap each assignment in quotes so PowerShell keeps the backslashes:

```powershell
PS> substrate config set "world.anchor_mode=custom" "world.anchor_path=C:\Workspaces\repo" "world.caged=true"
```

Use `--no-world` (or `SUBSTRATE_OVERRIDE_WORLD=disabled`) to force pass-through mode temporarily.
`SUBSTRATE_WORLD_ENABLED` is exported state (output-only) and should not be set by users.
Legacy `SUBSTRATE_WORLD_DEPS_MANIFEST` is ignored by `substrate world deps` (packages/bundles contract).
Flags beat config/env: `--world` overrides disabled metadata/env, while
`--no-world` always opts out.
## Log Analysis

Commands are logged in structured JSONL format:

```bash
# View recent commands
tail -5 ~/.substrate/trace.jsonl | jq '.command'

# Analyze session activity
jq 'select(.session_id == "your-session-id")' ~/.substrate/trace.jsonl

# Command frequency analysis
jq -r '.command' ~/.substrate/trace.jsonl | sort | uniq -c | sort -nr

# Performance analysis
jq '.duration_ms // empty' ~/.substrate/trace.jsonl | awk '{sum+=$1} END {print "avg:", sum/NR "ms"}'
```

## Security Features

### Credential Redaction

Automatic redaction of sensitive information:

```bash
# Original command
curl -H "Authorization: Bearer secret123" api.example.com

# Logged as
["curl", "-H", "Authorization: ***", "api.example.com"]

# Disable redaction for debugging
SHIM_LOG_OPTS=raw curl -H "Authorization: Bearer token" api.com
```

### Emergency Bypass

```bash
# Bypass single command
SHIM_BYPASS=1 git status

# Complete system rollback
./scripts/rollback.sh
```

## Troubleshooting

### Debug Mode

```bash
# Enable comprehensive debugging
export RUST_LOG=debug
export SHIM_LOG_OPTS=raw      # or set to resolve to log resolved paths
export SUBSTRATE_PTY_DEBUG=1

# Test with debugging
substrate -c "git status"
```

### Common Solutions

| Problem | Solution |
|---------|----------|
| Commands not intercepted | Check PATH order, run `hash -r` |
| Infinite loops | Ensure shim directory not in `SHIM_ORIGINAL_PATH` |
| PTY issues | Check `SUBSTRATE_DISABLE_PTY`, enable debug mode |
| Permission denied | Verify shim binary permissions |

### Log File Management

```bash
# Check log file permissions
ls -la ~/.substrate/trace.jsonl

# Rotation is built-in and controlled via env:
#   TRACE_LOG_MAX_MB (default 100), TRACE_LOG_KEEP (default 3)
# Use external tools only for archival/compression if needed.
gzip ~/.substrate/trace.jsonl.*  # Optional archival step
```

## Integration Examples

### CI/CD Pipelines

```bash
# Strict error handling
substrate --ci -c "npm test && npm build"

# Continue on error
substrate --ci --no-exit-on-error -f integration-tests.sh
```

### Development Workflows

```bash
# Interactive development
substrate
substrate> git checkout feature-branch
substrate> npm install
substrate> npm test
substrate> git commit -m "Add feature"

# Automated workflows
substrate -f scripts/deploy.sh
```

For more advanced usage patterns and future capabilities, see [VISION.md](VISION.md).

## Graph CLI (mock backend)

Substrate includes a simple graph CLI backed by an in-memory mock service to preview graph features:

```
# Show status
substrate graph status

# Ingest your trace file
substrate graph ingest ~/.substrate/trace.jsonl

# List files changed for a span
substrate graph what-changed <SPAN_ID> --limit 100
```

Notes
- The mock backend does not persist across runs. A Kuzu backend is planned for Phase 4.5.
