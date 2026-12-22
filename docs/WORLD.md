# Substrate World: Architecture, Behavior, and Operations (Linux & macOS)

This document describes the world execution model, transport topology, and validation evidence used by Substrate. It is descriptive context for `docs/contracts/gateway/runtime-parity.md`, `docs/contracts/gateway/operator-contract.md`, and `docs/contracts/gateway/status-schema.md`; it does not redefine those operator contracts.

Status: Linux host-native and macOS Lima-backed worlds are the supported provisioning paths in this slice. Windows/WSL helper scripts are intentionally fail-closed until their placement contract matches the Linux-first runtime contract.

---

## Ordinary Codex session lifetime

On the [tested Linux setup](INSTALLATION.md#ordinary-codex-preview-on-linux),
the Host controls work in a bound World. A completed turn can leave the worker
available for another prompt. A worker Stop, a Host Stop and retirement of the
World are separate events.

- **To retire the World**, obtain a checked Stop for each retained worker
  through the authorized Host toolbox. A reply or cancellation alone leaves the
  worker registered. After settlement, normal REPL exit asks the attached owner
  to stop the Host. The four earlier live sessions followed this path.
- **To leave work available**, exit after the Host turn settles. Substrate
  verifies the owner, completion and World before parking. A policy-driven
  World replacement needs a committed history from the original World to the
  current producer and matching policy. If the handoff cannot be verified,
  interactive exit is deferred. A parked session preserves outstanding work
  and receipts. On source builds with automatic Host attachment, the
  REPL finishes observing accepted work, then checks once for requests
  that arrived while the Host was still attached. Recovery can restore
  ownership before exit returns. The inbox keeps the original reviews.
  Use [reattach](USAGE.md#ordinary-codex-controls-on-linux)
  for control. The [qualification record](../llm-last-mile/runtime-refactor/linux-first-codex-release/L5.3-QUALIFICATION.md)
  distinguishes simulated replacement from live Worker recovery.
- **Let the REPL finish exiting.** On the current Linux source build, the
  Host can park before the REPL process exits. The process waits for the
  results of work it already accepted, even with automatic review disabled.
  A slow Worker can delay exit. Forcing the process to quit can interrupt
  delivery to the inbox.
- **Automatic review is optional.** With [Host continuation](CONFIGURATION.md#automatic-host-continuation-on-linux)
  enabled, an outstanding Task can also keep its World available on exit.
  A retained Worker may remain idle after delivering a checked result.
  Close the Host only after outstanding work and authorized Worker cleanup.
- **Worker Stop still requires permission.**
  If current policy denies worker Stop, the Host and World stay available.
  Once an authorized policy change permits Stop, the Host can issue a fresh
  request for that worker. Its execution capabilities stay fixed. After
  confirmed worker settlement, use
  `substrate agent stop --session <id> --json`. The service verifies the
  bound World and idle cgroup before retirement.

The repair covers graceful handoff. It does not recover older sessions left
marked attached with no reachable owner. Preserve their records and inspect
status and inbox. Never resend an uncertain prompt to recover ownership.

[Generic idle cgroups](BACKLOG.md#linux-world--check-reclamation-of-idle-generic-cgroups)
from installation or diagnostics have a separate lifecycle.

### Worker lifetime and capacity

In an ordinary Linux orchestration session, multiple Workers may use the same
backend and World generation. Each Spawn or Fork needs one available retained
place under the [effective dispatch policy](CONFIGURATION.md). A permitted
Fork can itself be a source. The new Worker has its own participant ID and
native session ID. Its immediate source stays recorded even when that source
stops. Use the exact participant ID to continue or stop each Worker.

The Host orders concurrent Spawn and Fork requests before admitting them
against its current authority. A Fork requires an idle, registered source.
Related Workers share a native history store with one writer at a time.
The retained limit describes how many Workers can be held, not how many
writes to the same store can overlap. Sending Stop does not by itself free
a place. Wait for checked retirement. Never retry ambiguous native work as
a new request solely to reclaim capacity.

The Host starts one-shot World Tasks under a separate concurrency limit
for the orchestration session. Use the Host's `task_run_id` for Inspect or
Cancel. Task results remain inspectable after the Task finishes without
occupying retained capacity.

When policy allows, a retained Worker can request or recommend a Fork of
itself. The Host decides whether to create that child. Workers cannot start
or own World Tasks. If a Worker suggests a Task in a message, the Host can
dispatch it and pass the result back to the Worker. The
[Worker-owned World Tasks proposal](BACKLOG.md#deferred--worker-owned-world-tasks)
is deferred.

### Worker Fork requests on Linux

During an admitted Codex Worker turn, current permissions determine which
self-fork tools the in-world Gateway offers. A request calls for Host attention.
A recommendation is passive. Neither creates a child or grants approval.

Only a separately admitted retained Fork may launch Codex 0.156.1 with
`--config 'sandbox_mode="danger-full-access"' app-server`. This mirrors
the existing external sandbox selection in the Fork RPC. Substrate World
provides isolation. The launch check rejects other overrides and extra
arguments. Start and Resume remain on their separate exec path.

The Gateway validates the reason, goal and handoff summary without keeping
a queue. Its acknowledgement means validation succeeded. A crash before the
World records the event can still interrupt delivery. Check the durable
receipt before retrying an uncertain action.

The World reads the private MCP completion beside its metadata on the same
Codex stream. It checks the admitted session, per-turn scope, allowed tool and
exact echoed arguments. The scope and response ID help detect replays and
confer no permissions. Separate calls with identical arguments stay distinct.
A repeated response is suppressed, and conflicting reuse ends the turn as
indeterminate. Only the checked Worker event carries the intent. Generic tool
events remain metadata-only. The Host applies current policy before acting.

To approve a Worker request, the Host supplies the request's
`fork_obligation_id` and the original source participant to `fork_world_worker`.
A recommendation ID cannot authorize a launch. Success requires checked
native completion, durable registration of the child and resolution of the
exact request. The Host can then continue either Worker in the same session.

If registration succeeds but review settlement is unconfirmed, keep the
reported child ID. Retry only the identical request to reconcile the ledger.
An ambiguous native attempt remains unresolved and cannot send the input
again. A new direct Fork is a separate action.

## 1) Overview

A “world” is a reusable Linux execution context providing:
- Process isolation and resource controls (per‑world cgroup v2)
- Network scoping and logging (nftables in a per‑world named netns)
- Filesystem isolation for non‑PTY execs (overlay/copy‑diff)
- A stable API surface for the Substrate shell and agents

Two cooperating components:
- `substrate` (shell): orchestrates execution, tracing, and routing (non‑PTY via REST, PTY via WS)
- `world-service`: runs inside the target Linux environment and exposes a small API over a Unix domain socket (`/run/substrate.sock`)

On Linux the agent runs directly on the host. On macOS the agent runs inside a Lima VM; the shell ensures transport forwarding (prefer VSock, fall back to SSH UDS) back to the guest socket.

Helper scripts (`scripts/mac/lima-*.sh`, `scripts/mac/smoke.sh`) keep the Lima environment reproducible.

`/tmp` is included in the guest unit’s `ReadWritePaths` list so replay and shim flows can surface temp‑file diffs on both platforms. On macOS/Lima, `scripts/mac/lima-warm.sh` now renders the authoritative guest `substrate-world-service.service`/`.socket` contract from `scripts/mac/lima/units/`, wires `SUBSTRATE_HOME` into that service unit, and keeps that path writable under `ReadWritePaths`, so manager/config/runtime state lands in the same canonical home on Linux host-native and macOS Lima guest paths.

### Transport boundary and multi-user posture

These socket ACL details are runtime transport facts, not a second operator contract.

- The authorization boundary for world-service requests is the OS-level transport ACL (Linux: Unix socket ownership/mode for `/run/substrate.sock`).
- On Linux, `/run/substrate.sock` MUST be owned by `root:substrate` with mode `0660` (`srw-rw----`).
- Managed gateway runtime diagnostics under `/run/substrate/substrate-gateway-runtime/` use that same `substrate` group boundary on Linux and in the macOS Lima guest path: directories remain `0750`, runtime files remain `0640`, and they are not expected to be world-readable.
- Access to the socket is granted by membership in the `substrate` group; verify with `id -nG "$USER"`, grant with `sudo usermod -aG substrate <user>`, and re-login so the new group membership takes effect.
- On multi-user hosts, operators MUST ensure only intended users are members of the `substrate` group.
- Platform-specific transport differences stay confined to the hidden backend layer; this section records the socket ACL and reachability facts that support the runtime parity contract.

---

## 2) Execution Paths (Linux & macOS)

Always-on by default (unless disabled via `SUBSTRATE_WORLD=disabled`):

- Non-PTY commands
  - Shell POSTs to `world-service /v1/execute` over a Unix socket (Linux) or forwarded socket (macOS). The shell auto-starts or ensures availability before sending the request.
  - Response returns `exit`, `stdout_b64`, `stderr_b64`, `scopes_used`, and `fs_diff` (when available). The shell attaches `fs_diff` to the span on both platforms.

- PTY commands (interactive/TUIs)
  - Shell connects a WebSocket to `world-service /v1/stream` over the active transport.
  - The agent allocates a PTY and spawns the child inside the session world, forwarding I/O, window resize, and signals.

- REPL integration
  - The Substrate REPL can force PTY per‑line using the `:pty ` prefix. The shell strips this prefix before sending the command to the agent.
  - Persistent-session startup keeps a caller-shape split: sync shell/bootstrap callers continue to
    use sync `PlatformWorldContext.ensure_ready()`, while the macOS async REPL startup path now
    uses a dedicated async readiness seam that delegates back into backend-owned Lima readiness.
  - `SUBSTRATE_WORLD_SOCKET` keeps exact bypass semantics for persistent-session startup. When that
    override is set, the shell connects directly to the requested socket instead of invoking the
    platform readiness seam first.

- Fallback
  - If `world_fs.require_world=false` and the agent/socket is unavailable (or a transport handshake fails), the shell prints exactly one warning and runs on the host path for that command. Subsequent commands continue to attempt world routing.
  - If `world_fs.require_world=true`, Substrate fails closed when the world backend is unavailable (or disabled via `--no-world`/`SUBSTRATE_WORLD=disabled`) instead of falling back to host execution.

Windows/WSL helper support is intentionally fail-closed in this slice. The older WSL bootstrap path is not documented here as a supported operator flow because its socket/group and `SUBSTRATE_HOME` placement do not yet match the Linux/macOS contract.

### Shared-owner world reuse (Linux-source contract, macOS/Lima parity)

Substrate now has two reuse modes in the shared `world-api` contract:

- `reuse_mode=generic_compatible` is the legacy/default reusable-world lookup.
- `reuse_mode=shared_orchestration` activates explicit shared-owner reuse with:
  - `orchestration_session_id`
  - `action=attach_or_create`
  - `action=replace_expected_generation { expected_generation, reason }`

When explicit shared-owner reuse is active, the authoritative proof surface is `WorldHandle.shared_binding`:

- `orchestration_session_id`
- `world_id`
- `world_generation`
- `binding_state`

Identifier placement note:
- This document owns the meaning of shared-world proof fields (`world_id`, `world_generation`,
  `binding_state`) only.
- The broader session/participant/trace continuity map lives in
  `docs/internals/agent_runtime/session_identity_and_continuity.md`.

Current enforcement boundary:

- Linux remains the source-of-truth implementation for owner-bound shared-world reuse semantics, and those semantics live in `crates/world`.
- On Linux, the persisted authority is `SessionWorldMetadata` in `crates/world/src/session.rs`; there is no shell-owned co-authoritative binding store in this slice.
- `set_shared_binding_state()` is the only shared-binding mutation path, and `persist_metadata()` writes `session.json` atomically.
- Reuse requires both exact owner match and compatible world inputs; generic compatibility alone is not enough.
- Same-owner Linux shared-world ensure/replace paths are serialized by a backend-local mutex in `crates/world` so attach/create and replace do not race each other inside one backend instance.
- When a caller explicitly requests shared-owner reuse, the proof echoed back to request/PTY callers must describe the same `orchestration_session_id` and `world_id`, and the proof must be in `binding_state=active`. `active` remains the only binding proof downstream surfaces may expose or accept.
- On macOS, the supported Lima-backed transport path now preserves the same explicit shared-owner proof contract: the shell forwards `SharedWorldOwnerSpec`, requires `ready.shared_world` / `WorldHandle.shared_binding` proof, and keeps replacement fail-closed on the forwarded guest path.
- On macOS, explicit shared-owner requests still reject when callers bypass the Lima-backed path with `SUBSTRATE_WORLD_SOCKET`, because that override skips the authoritative forwarded transport.
- Windows still rejects explicit shared-owner requests before bootstrap/fallback logic runs in this slice.
- Windows/WSL readiness split work in this slice is internal-only parity hardening. It does not
  create a supported Windows persistent-session shell caller.

Replacement and recovery guarantees on Linux:

- `replace_expected_generation` runs in four stages inside `crates/world`: pre-commit the current world to `binding_state=replacing`, commit the replacement world as `binding_state=active` with `world_generation + 1`, roll the old world back to `active` if replacement creation fails, then finalize the old world to `binding_state=replaced`.
- The commit window is intentionally two-phase: recovery may observe either one `active` world or one lone `replacing` world for an owner, but never treat `replacing` as a downstream proof state.
- Recovery reconciles a lone `replacing` world back to `active`, prefers a newer `active` world over an older `replacing` world, and fails closed on ambiguous same-owner states or malformed owner metadata.
- Ownerless legacy metadata, partial owner metadata, and `replaced`/`abandoned` bindings are never reusable for shared-owner flows.

Deliberate boundary for later lanes:

- Runtime-state projection of the active binding into shell-owned live state remains PLAN-04.
- Invalidation/replacement registry semantics for generation changes and non-`active` binding states remain PLAN-05.
- This document does not claim restart persistence or cross-generation invalidation behavior beyond the current Linux backend reuse proof.

---

### Native Linux provisioning helper

- Run `scripts/linux/world-provision.sh` from the repository root (without `sudo`) to install the
  world-service under `/usr/local/bin`, write the `.service` **and** `.socket` units,
  and enable socket activation. The script uses `sudo` for filesystem and systemd operations and
  will prompt if elevated credentials are required.
- The generated service unit exports `SUBSTRATE_HOME` (default: `<invoking-user-home>/.substrate`,
  or the explicit `SUBSTRATE_HOME` you pass to the helper) and keeps that path in
  `ReadWritePaths` alongside `/var/lib/substrate`, `/run`, `/run/substrate`, `/sys/fs/cgroup`,
  and `/tmp`.
- The root service also allows writes to exactly `/run/user/0/substrate/worlds`
  beneath `ProtectHome=read-only`, retaining `ProtectSystem=strict`. Before each
  start (including boot and restart), a privileged `systemd-tmpfiles --create`
  pre-start command uses `/etc/tmpfiles.d/substrate-world-registry.conf` to create
  missing registry directories. Existing directory ownership, modes and session
  entries are preserved, with no timed cleanup. Installer rollback restores the
  configuration; normal uninstall removes it without deleting this registry.
  Registry metadata remains volatile across reboot; this provides readiness for
  fresh worlds rather than persistence of existing worlds.
- The helper ensures the Linux `substrate` group exists, adds the invoking user when possible,
  and rewrites the socket/service units so `/run/substrate` is recreated as
  `root:substrate 0750`, `/run/substrate.sock` is created as `root:substrate 0660`,
  and a systemd `ExecStartPost=` hook reapplies named-user ACLs for the current `substrate`
  group population whenever the socket is recreated. This preserves the durable
  `root:substrate 0660` contract while making fresh installs usable immediately from shells
  whose live supplementary groups are still stale. Managed gateway runtime artifacts under
  `/run/substrate/substrate-gateway-runtime/`
  stay group-readable (`0750` directories, `0640` files).
  If it cannot add you automatically it prints `sudo usermod -aG substrate <user>`. If ACL
  tooling is missing, the helper reports a degraded state and the current shell may still need
  `exec newgrp substrate`. Run
  `loginctl enable-linger <user>` on hosts with systemd/logind (the script reports the current
  status) so socket activation survives logout or reboot.
- After provisioning, verify the listener, units, and capabilities:
  ```bash
  systemctl status substrate-world-service.socket --no-pager
  systemctl status substrate-world-service.service --no-pager
  systemctl show substrate-world-service.service -p CapabilityBoundingSet -p AmbientCapabilities
  sudo ls -l /run/substrate.sock
  sudo getfacl -cp /run/substrate.sock
  sudo curl --unix-socket /run/substrate.sock http://localhost/v1/capabilities | jq .
  substrate host doctor --json | jq '.host.world_socket'
  substrate --shim-status | grep 'World socket'
  ```
  The socket listing should show `root substrate 0660`, and `getfacl` should show any immediate
  named-user ACL bridge entries with a trailing `+` on `ls -l`. If it does not, rerun the
  provisioning helper or the installer to refresh the socket/service units and ACL bridge. Gateway
  lifecycle failures that reference `/run/substrate/substrate-gateway-runtime/.../*.log` should
  point at files readable by the `substrate` group after reprovision.
  The host-scoped doctor JSON surfaces `host.world_socket`:
  ```json
  {
    "mode": "socket_activation",
    "socket_path": "/run/substrate.sock",
    "socket_exists": true,
    "access": {
      "active_process_has_socket_group": false,
      "account_is_in_socket_group": true,
      "named_user_acl_grants_rw": true,
      "authorization_source": "named-user-acl",
      "status": "ok.named_user_acl"
    },
    "probe_ok": true,
    "probe_error": null,
    "systemd_error": null,
    "systemd_socket": {
      "name": "substrate-world-service.socket",
      "active_state": "listening",
      "unit_file_state": "enabled"
    },
    "systemd_service": {
      "name": "substrate-world-service.service",
      "active_state": "active",
      "unit_file_state": "enabled"
    }
  }
  ```
  `substrate --shim-status[ --json]` prints the same detection so operators immediately know
  when socket activation is managing the transport instead of a manual bind. The doctor payload
  also distinguishes active-group access from named-user ACL access and reports degraded ACL-tool
  states, plus `world_fs_mode` (`writable` or `read_only`) so policy-driven filesystem settings are
  visible without digging through trace logs.
  If `world_fs.isolation=full` + `world_fs.mode=writable` allowlisted writes fail with `EPERM`,
  confirm `cap_chown` is present in the service's `CapabilityBoundingSet`/`AmbientCapabilities`
  (overlayfs copy-up may require it to preserve ownership/metadata).
- Need to hand off a reproducible verification run? Execute `scripts/linux/world-socket-verify.sh`
  (see `docs/reference/world/verification/linux_world_socket.md`) to provision the socket, capture
  doctor/shim-status JSON, and optionally uninstall the units afterward.
- Provisioning is idempotent; rerun the helper whenever the agent binary
  changes or the units need to be repaired. Set `SUBSTRATE_WORLD_SOCKET` to
  override the default `/run/substrate.sock` path if your deployment uses a
  non-standard location.

---

## 3) macOS Architecture (Lima)

Substrate on macOS uses a Lima VM (“substrate”) to host the world-service. The hardened guest
listener remains `/run/substrate.sock`; the shell guarantees the VM, agent, and a supported
host-side forwarding adapter are ready before routing commands.
Hosted installer behavior coverage on macOS flows through this Lima-backed Linux guest/world-service path; package-manager selection itself remains Linux-only and does not define native macOS package-manager selection.

- Provisioning & lifecycle
- `scripts/mac/lima-warm.sh` starts or creates the VM from `scripts/mac/lima/substrate.yaml`, installs required packages, and renders the authoritative guest units from `scripts/mac/lima/units/substrate-world-service.service.tmpl` plus `scripts/mac/lima/units/substrate-world-service.socket` so fresh create and warm/repair load the same systemd contract. That contract writes to `/run/substrate.sock` as the only hardened default guest listener, preserves managed gateway runtime artifacts under `/run/substrate/substrate-gateway-runtime/` with the same `substrate`-group boundary inside the guest, exports `SUBSTRATE_HOME=<guest-home>/.substrate`, and keeps that path plus `/tmp` in `ReadWritePaths`.
  - `scripts/mac/lima-stop.sh` shuts the VM down cleanly; `scripts/mac/lima-doctor.sh` remains the deeper troubleshooting helper once the routed CLI proof below has already failed.
  - The helper scripts stage the active project path into the guest-local workspace root at `/var/lib/substrate/staged-workspace/current` via `limactl copy`; broad host-home visibility and a mounted `/src` checkout are no longer the hardened default ingress path.
  - If full isolation writable allowlists fail with `EPERM` in the guest,
    breakglass diagnosis can confirm the guest service has `cap_chown`:
    `limactl shell substrate systemctl show substrate-world-service.service -p CapabilityBoundingSet -p AmbientCapabilities`

- Routed readiness order for an already provisioned backend
  1. `substrate host doctor [--json]`
  2. `substrate world doctor [--json]`
  3. `substrate world gateway sync|status|restart` (`status --json` is the authoritative machine-readable gateway posture)
  4. `scripts/mac/smoke.sh` for routed PTY, non-PTY, and replay proof
  5. `scripts/mac/lima-doctor.sh`, `substrate sudo journalctl ...`, `limactl shell ...`, in-guest `systemctl`, and in-guest `curl` only after routed checks fail or when explicitly doing breakglass diagnosis
  - This preserves the same-user limitation: Lima still does not provide the Linux ownership boundary even when the routed readiness path is healthy.
  - Lima documents `limactl shell` as an SSH-backed guest access path and documents plain SSH as an interoperability path for software that expects SSH connectivity; in this slice both remain guest access / breakglass evidence rather than the supported listener contract.
  - `SUBSTRATE_WORLD_SOCKET` stays advanced/test/breakglass on macOS; it is not the default readiness path.

- Transport selection (host ⇄ guest)
  1. VSock via `vsock-proxy` (preferred when Virtualization.framework exposes VSock; host-visible at `127.0.0.1:17788`)
  2. SSH Unix domain socket forwarding (`~/.substrate/sock/agent.sock`) as the supported fallback host-side adapter
  3. retained compatibility references to `127.0.0.1:17788` may still appear, but they do not define an automatic backend fallthrough to raw TCP
  - The backend prefers VSock and then SSH UDS; failure logs include remediation hints and the shell degrades to host execution after a single warning if the supported adapters fail.
  - These are host-side adapters back to the same guest socket at `/run/substrate.sock`; they are not additional hardened guest listeners.
  - Host loopback reachability at `127.0.0.1:17788` is transport-dependent: on the supported path it can be the VSock host-side endpoint, and retained compatibility references may still point at that loopback address, but it is not proof of a guest TCP listener or of an automatic raw TCP fallback. The current default stack intentionally skips SSH TCP fallback unless a guest TCP↔UDS bridge was added explicitly.
  - For async persistent-session startup on macOS, the shell now awaits the backend-owned async
    readiness path before opening `/v1/stream` unless `SUBSTRATE_WORLD_SOCKET` is explicitly
    overriding the transport.

- Logs & diagnostics
  - Agent logs live in the guest: `substrate sudo journalctl -u substrate-world-service -n 200` (the CLI shells into Lima automatically) or manually via `limactl shell substrate sudo journalctl -u substrate-world-service -n 200`. Treat both as post-failure/breakglass diagnosis rather than the normal readiness proof.
  - Forwarding issues surface in shell `DEBUG` logs with the selected transport. `scripts/mac/lima-doctor.sh` mirrors doctor CLI checks after the routed proof path has already been attempted.

- Validation
  - `scripts/mac/lima-doctor.sh` and `scripts/mac/smoke.sh` preserve routed CLI proof priority but also resolve canonical units through the same project-path-or-script-dir contract that `scripts/mac/lima-warm.sh` uses, render those units locally, and compare them against the loaded guest `substrate-world-service.service`/`.socket` captured via `systemctl cat`, so fresh-create and repair parity is proven explicitly instead of inferred. When verifying the opt-in netfilter posture, run those parity checks with `SUBSTRATE_WORLD_NETFILTER_ENABLE=1` so the expected render matches the requested host-side contract.
  - `scripts/mac/smoke.sh` exercises non‑PTY, PTY, and replay flows on macOS and asserts that the replay `fs_diff` contains project paths.
  - `scripts/mac/orchestration-smoke.sh` warms Lima, runs the live `world-mac-lima` backend smoke example, and then runs the macOS-targeted orchestration regression tests that cover shared-owner attach/create, replacement, lazy member launch, targeted follow-up reuse, guest-owned cancel, and shared-world mismatch rejection.
  - `scripts/mac/smoke.sh --world-disabled-diagnostics` verifies the explicit world-disabled macOS diagnostics path without promoting guest-direct breakglass checks to the default proof wall.
  - `scripts/linux/agent-hub-isolation-verify.sh` verifies `world_fs.mode=read_only` and `world_fs.isolation=full` enforcement (on macOS it drives the Lima-backed world). WSL-specific provisioning helpers are intentionally disabled in this slice.

## 4) Isolation Details (Linux)

Per session world (identified by `WORLD_ID`, e.g., `wld_01994…`):
- Named network namespace: `substrate-<WORLD_ID>`
  - Created best‑effort on world setup; `lo` brought up
  - Netfilter rules installed in this netns when available
- Netfilter rules (nftables)
  - Table: `substrate_<WORLD_ID>` (inet)
  - Deny-all installs no DNS allow rule; restrictive allowlists permit DNS only to the configured resolvers from `/etc/resolv.conf`, plus the resolved destination IPs for allowed domains, and log drops with prefix `substrate-dropped-<WORLD_ID>:`
- Cgroup v2 path: `/sys/fs/cgroup/substrate/<WORLD_ID>`
  - Resource limits applied best‑effort; PTY children are attached to this cgroup
- Filesystem isolation
  - Overlay: non‑PTY and PTY runs execute against a per-session overlay so changes are contained to the world (and can be diffed for non‑PTY runs).
  - `world_fs.mode=read_only`: the project mount is remounted read-only so both relative and absolute project writes fail (and if mount namespaces are unavailable, Substrate fails closed rather than risking an absolute-path escape).
  - `world_fs.isolation=workspace`: bind-mounts the overlay root onto the project path inside a private mount namespace to prevent absolute-path escapes back into the host project; other host paths are still nameable. On Linux, Substrate applies best-effort host write protection (Landlock) so paths outside the project are not writable, but reads are not restricted.
  - `world_fs.isolation=full`: builds a minimal rootfs and `pivot_root`s so host paths are no longer nameable; only a small set of mounts exist (system dirs read-only, `/project` + the project absolute path, fresh `/tmp` tmpfs, `/proc`, `/dev` read-only, plus `/var/lib/substrate/world-deps` read-write).
  - In full isolation, `world_fs.read.allow_list` and `world_fs.write.allow_list` control which project paths are readable/writable. If unset, Substrate defaults them to `["."]` (the entire project). `world_fs.discover` is optional and defaults to mirror `read`.
  - `fs_diff` is returned for non‑PTY `/v1/execute`; the PTY streaming API does not include `fs_diff` today.

---

## 5) Agent API (over UDS)

This section describes Substrate's local host/world transport API over the `world-service` socket. It is not the external Unified Agent API (`unified-agent-api` on crates.io; imported in Rust code as `agent_api`) used for CLI-agent runtime abstraction.

Socket: `/run/substrate.sock`

- `GET /v1/capabilities`
  - Version and feature list for readiness probes
- `GET /v1/doctor/world`
  - World enforcement readiness report (guest-kernel + agent view; used by `substrate world doctor`)
- `POST /v1/execute` (non‑PTY)
  - Body: `{ cmd, cwd, env, pty: false, agent_id, budget?, profile?, policy_snapshot, shared_world?, world_network?, world_fs_mode? }`
  - `shared_world` request shape: `{ orchestration_session_id, action }`
  - Returns: `{ exit, span_id, stdout_b64, stderr_b64, scopes_used, fs_diff?, shared_world?, ...process_telemetry }`
  - `shared_world` response shape is the authoritative echoed proof:
    `{ orchestration_session_id, world_id, world_generation, binding_state }`
- `GET /v1/stream` (WebSocket, PTY)
  - Client → Server frames (text JSON):
    - `{"type":"start","cmd":"bash -lc '<raw>'","cwd":"/path","env":{...},"span_id":"spn_...","cols":<u16>,"rows":<u16>}`
    - Legacy `start` does not support `shared_world`.
    - Persistent session start:
      `{"type":"start_session","protocol_version":1,"cwd":"/path","env":{...},"policy_snapshot":{...},"shared_world?":{...},"world_network?":{...},"cols":<u16>,"rows":<u16>}`
    - `{"type":"stdin","data_b64":"..."}`
    - `{"type":"resize","cols":<u16>,"rows":<u16>}`
    - `{"type":"signal","sig":"INT|TERM|HUP|QUIT"}`
  - Server → Client frames:
    - Persistent-session ready:
      `{"type":"ready","session_nonce":"<hex32>","world_id":"wld_...","cwd":"/path","protocol_version":1,"shared_world?":{...}}`
    - `{"type":"stdout","data_b64":"..."}`
    - Persistent-session command completion:
      `{"type":"command_complete","seq":<u64>,"token_hex":"<hex32>","exit":0,"cwd":"/path"}`
    - `{"type":"exit","code":0}`
    - `{"type":"error","code":"...","message":"...","fatal":true,"seq?":<u64>}`
- `GET /v1/trace/:span_id` (placeholder)
- `POST /v1/request_scopes` (placeholder)
- `POST /v1/gc` (netns GC; see §10)

Notes
- Protocol is stable; no TLS by design (UDS only).
- The shared-world proof is additive. Generic callers omit `shared_world` entirely and do not receive owner-bound proof fields.
- PTY shared-world requests must use `start_session`; the agent rejects `shared_world` on legacy `start`.
- `profile` is an advanced request field used for backend-specific execution posture. For example,
  `substrate world enable --provision-deps` sets `profile=world-deps-provision` so provisioning can
  run with the expected world-service behavior. On guest Linux agents, that profile is executed via a
  transient `systemd-run` unit so the normal `substrate-world-service.service` sandbox can stay
  hardened. Internal world-deps profiles are reserved for Substrate’s built-in flows and are not
  selected through `SUBSTRATE_WORLD_REQUEST_PROFILE`. Runtime `substrate world deps current ...`
  commands do not use the provisioning profile and never perform runtime APT mutation.
- Provisioning-time APT and runtime fail-early details live in:
  `docs/reference/world/deps/README.md`
  and `docs/reference/world/deps/provisioning.md`

---

## 6) Shell Behavior

- Default‑on world (Linux, macOS)
  - On startup, the shell ensures a session world and sets `SUBSTRATE_WORLD=enabled` plus `SUBSTRATE_WORLD_ID`.
  - macOS builds warm the Lima VM, establish forwarding, and reuse the same backend factory used on Linux.
  - The gateway lifecycle/status meaning is owned by the runtime parity contract; this section only records how the shell reaches the agent on each platform.
- Routing
  - Non‑PTY: POST to `/v1/execute` over UDS (Linux) or the forwarded socket/port (macOS).
  - PTY: use WS to `/v1/stream` over the active transport; host fallback only occurs when `world_fs.require_world=false`.
  - Explicit shared-owner requests keep Linux as the source contract, but the supported macOS/Lima path now forwards the same attach/create and replacement proof flow instead of rejecting before bootstrap. Windows still rejects explicit shared-owner requests before bootstrap/fallback rather than silently degrading to generic reuse.
- Prompt safety
  - The REPL wraps PTY runs in `reedline::suspend_guard()` to avoid prompt corruption during external output.
- Readiness & auto‑spawn
  - The shell probes `/v1/capabilities`; if stale socket is found, it removes it.
  - If the agent isn’t running, the shell attempts to spawn it (Linux dev flow: `target/debug/world-service`).
  - macOS invokes the Lima backend ensure path to boot the VM and wire up its tunnel.
  - Windows/WSL helper flows are intentionally fail-closed in this slice; see `docs/reference/world/platforms/windows-wsl-setup.md`.
- Fallback
  - With `world_fs.require_world=false`, exactly one warning is printed if the world cannot be reached; execution continues on the host in that situation.
  - With `world_fs.require_world=true`, world routing failures are treated as hard errors (no host fallback).

### World Dependencies (`world deps`)

`substrate world deps` applies inventory-defined packages/bundles into the world so
tools are runnable under Substrate’s world shell contract (no user rcfiles).

Inventory sources (merged, unless configured otherwise):
- Built-in inventory (shipped with Substrate; can be hidden via config)
- `$SUBSTRATE_HOME/deps/` (global inventory)
- `<workspace_root>/.substrate/deps/` (workspace inventory chain; nearest wins)

Enabled config sources (merged by scope):
- `$SUBSTRATE_HOME/config.yaml` (global patch)
- `<workspace_root>/.substrate/workspace.yaml` (workspace patch)

Key commands:
- `substrate world deps current list [available|enabled|applied] [--json]`
- `substrate world deps current sync [--dry-run] [--verbose]`
- `substrate world deps current install <ITEM...> [--dry-run] [--verbose]`
- `substrate world deps global|workspace add|remove|reset` (edit enabled patches only)

Legacy `world-deps.yaml` overlay plumbing and `SUBSTRATE_WORLD_DEPS_MANIFEST` are ignored.

---

## 7) Logging & Telemetry

- Policy snapshot behavior and the trace fields `policy_resolution_mode`, `policy_snapshot_schema`, and `policy_snapshot_hash` are documented in `docs/TRACE.md`.
- The archived `docs/project_management/_archived/world-service-policy-snapshot/policy-snapshot-spec.md` remains historical background only.
- Windows spans include an optional `fs_diff.display_path` map pairing canonical WSL paths with native Windows paths for telemetry consumers.

- world-service (PTY)
  - Logs: client connected; `start cmd=… cwd=… span_id=… cols=… rows=…`;
  - In‑world details: `world_id=… ns=… cgroup=… in_world=true` on PTY start
  - Forwarded signals: `ws_pty: forwarded signal <SIG> to pid <PID>`
  - Exit: `exit exit_code=…`; `session closed`
- Netfilter logs
  - Dropped packets are logged with prefix `substrate-dropped-<WORLD_ID>:` (subject to kernel/syslog visibility)

---

## 8) Environment Variables

- Core
  - `SUBSTRATE_WORLD=enabled|disabled` (default: enabled on all platforms – the shell flips it to `enabled` after `ensure_world_ready` succeeds)
  - `SUBSTRATE_WORLD_ID` (set by the shell on ensure)
  - `SUBSTRATE_AGENT_ID` (tracing/attribution; defaults to "human")
- PTY/WS
  - `SUBSTRATE_WS_DEBUG=1` (prints “using world-service PTY WS” on connect)
  - `SUBSTRATE_FORCE_PTY` / `SUBSTRATE_DISABLE_PTY` (developer toggles)
- GC Configuration
  - `SUBSTRATE_NETNS_GC_INTERVAL_SECS` (default 600; 0 disables periodic)
  - `SUBSTRATE_NETNS_GC_TTL_SECS` (default 0 meaning disabled)

---

## 9) Validation (Quick Start)

- Build & run agent
  - `cargo build && cargo build -p world-service`
  - `RUST_LOG=info target/debug/world-service &`
  - `ls -l /run/substrate.sock`

- Non‑interactive PTY over WS
  - `target/debug/substrate --pty -c "bash -lc 'echo hello && sleep 1 && echo done'"`

- Interactive PTY (robust echo)
  - `SUBSTRATE_WS_DEBUG=1 target/debug/substrate --pty -c "bash -lc 'printf \"TYPE> \"; IFS= read -r line; printf \"OK: %s\\n\" \"\$line\"'"`

- Signals
  - While running the above (waiting for input): `kill -INT $(pgrep -n substrate)`

- REPL PTY
  - `target/debug/substrate`
  - `substrate> :pty bash -lc 'printf "TYPE> "; IFS= read -r line; printf "OK: %s
" "$line"'`

- Isolation checks
  - `ip netns list | grep substrate-`
  - From agent logs: use `world_id` to inspect `/sys/fs/cgroup/substrate/<WORLD_ID>`

- macOS quick validation
  - `target/debug/substrate host doctor --json | jq .`
  - `target/debug/substrate world doctor --json | jq .`
  - `target/debug/substrate world gateway sync`
  - `target/debug/substrate world gateway status --json | jq .`
  - `target/debug/substrate world gateway restart` when validating managed lifecycle recovery after routed proof is already established
  - `PATH="$(pwd)/target/debug:$PATH" scripts/mac/smoke.sh` (non‑PTY, PTY, replay + fs_diff assertion)
  - `PATH="$(pwd)/target/debug:$PATH" scripts/mac/orchestration-smoke.sh` (Lima warm + live backend reachability + shared-owner/member-runtime orchestration contract regressions)
  - `scripts/mac/lima-doctor.sh` for deeper post-failure diagnosis after routed checks fail
  - `substrate sudo journalctl -u substrate-world-service -n 200` (or `limactl shell substrate sudo journalctl -u substrate-world-service -n 200`) only when guest-level diagnosis is needed

---

## 10) Troubleshooting

- No WS debug line / no agent logs
  - The shell fell back to host PTY. Ensure `SUBSTRATE_WORLD=enabled` or start the agent (`/run/substrate.sock` must exist) and re‑run.
- “Exec format error” running `world-service`
  - You’re trying to run a binary built for a different arch/OS. Build within the container/host you’re running on.
- `stty -a` fails in REPL without PTY
  - Use the PTY path (`:pty …` in REPL or `--pty -c` on CLI). `stty` requires a real TTY.
- Quoting one‑liners
  - Prefer the single‑quote trick shown above; unescaped inner double quotes will break `-c` arguments.
- macOS fallback warnings every command
  - Run `scripts/mac/lima-doctor.sh` to confirm virtualization support, VM status, agent socket, and forwarding binaries. Address any `[FAIL]` entries before re-running the shell.
- macOS vsock unavailable
  - The backend falls back to SSH UDS; it intentionally skips automatic SSH TCP fallback. If VSock is expected, confirm `vsock-proxy` exists in `$PATH` and Lima is running with `vmType: "vz"`.

---

## 11) Netns GC (Implemented)

Goal: Safely garbage‑collect orphaned `substrate-<WORLD_ID>` netns and best‑effort teardown of related nftables and empty cgroup dirs.

Implemented features:
- Triggers
  - Startup sweep (once), periodic sweep (default every 10 minutes; configurable), and `POST /v1/gc` endpoint for on-demand GC.
- Conservative delete criteria
  - Name matches `substrate-wld_`
  - `ip netns pids <ns>` has no PIDs
  - `/sys/fs/cgroup/substrate/<WORLD_ID>/cgroup.procs` empty or missing
  - Optional TTL guard via `SUBSTRATE_NETNS_GC_TTL_SECS`
- Actions (best‑effort)
  - `ip netns exec <ns> nft delete table inet substrate_<WORLD_ID>` (ignore errors)
  - `ip netns delete <ns>`
  - Remove empty cgroup dir
- Reporting & logs
  - JSON report: `{ removed: [..], kept: [{name,reason}], errors: [{name,message}] }`
  - INFO summary per sweep; DEBUG reasons per namespace

### Host cleanup helper

- The host CLI exposes the same inventory via `substrate world cleanup`. Without flags it reports idle/active namespaces, cgroups, and host-level nft tables plus the exact manual commands needed to purge them.
- Add `--purge` (and run as root/CAP_NET_ADMIN) to delete idle `substrate-<WORLD_ID>` netns entries, their nft tables, and matching `/sys/fs/cgroup/substrate/<WORLD_ID>` directories.
- macOS + Lima breakglass: run the helper inside the guest (`limactl shell substrate sudo substrate world cleanup --purge`).
- When purge isn't available, follow the printed instructions (`sudo ip netns exec ... nft delete table inet substrate_<WORLD_ID>`, `sudo ip netns delete ...`, `sudo rm -rf /sys/fs/cgroup/substrate/<WORLD_ID>`).

### Isolation fallback diagnostics

- World/replay components now log which network-scoping strategy is active:
  - Primary path installs nft rules inside the dedicated netns.
  - If the host refuses `ip netns add`, the code falls back to socket cgroup matching and scopes nft rules to `/sys/fs/cgroup/substrate/<WORLD_ID>` so host processes are not impacted.
  - When neither netns nor writable cgroups are available, nft scoping is disabled and warnings point to `substrate world cleanup --purge` to remove leftovers before retrying.
- These logs surface in `--replay-verbose` output (`[replay] warn: using socket cgroup fallback...`) and in world-service traces (`[agent] netns ... unavailable`).
- Replay stays agent-first on Linux; when `/run/substrate.sock` is unhealthy it emits a single `[replay] warn: agent replay unavailable (<cause>); falling back to local backend. Run `substrate world doctor --json` (or `substrate host doctor --json` for transport-only checks) or set SUBSTRATE_WORLD_SOCKET to point at a healthy agent socket before switching to the local backend/copy-diff. Copy-diff retries log `[replay] warn: copy-diff ...` with the attempted scratch root so you can adjust disk space or set `SUBSTRATE_COPYDIFF_ROOT`.

---

## 12) Limitations & Next Steps

- PTY overlay fs_diff is intentionally deferred; non‑PTY continues to provide `fs_diff`.
- Windows/WSL provisioning helpers remain unsupported in this slice and exit fail-closed instead of mutating the guest.
- Next steps
  - Consider PTY overlay or post‑exit diff per span as a follow‑up phase

---

## 13) Naming Conventions

- World ID: `wld_<UUIDv7>`
- Netns: `substrate-<WORLD_ID>`
- Netfilter table: `substrate_<WORLD_ID>` (inet)
- Netfilter log prefix: `substrate-dropped-<WORLD_ID>:`
- Cgroup: `/sys/fs/cgroup/substrate/<WORLD_ID>`
- Socket: `/run/substrate.sock`
  - Replay prefers this agent socket when it responds and emits a single `[replay] warn: agent replay unavailable (<cause>); falling back to local backend. Run `substrate world doctor --json` (or `substrate host doctor --json` for transport-only checks) or set SUBSTRATE_WORLD_SOCKET to point at a healthy agent socket before switching to the local backend/copy-diff when unavailable.

---

## 14) Pointers & Related Docs

- Implementation plan (phase): `docs/ALWAYS_IN_WORLD_PTY_EXECUTION_PLAN.md`
- Earlier roadmap: `docs/PHASE_4_5_ALWAYS_WORLD_IMPLEMENTATION_PLAN.md`
- Architecture: `docs/ARCHITECTURE.md`
- Policy broker: `docs/BROKER.md`
- Telemetry: `docs/TELEMETRY.md`, `docs/TRACE.md`
