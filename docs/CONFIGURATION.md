# Configuration Reference

Environment variables and advanced configuration options for Substrate.

## Native durable Lane metadata on Linux

`substrate workspace lanes --request FILE` explicitly reads or changes Lane
names/purposes in an existing, genuinely initialized Workspace. It creates no
World and grants no execution, dispatch or filesystem access. Live World binding
and reassociation are not yet supported by this surface.

The request is a private, single-link regular JSON file owned by the invoking
native account (maximum 32 KiB). Its typed `WorkspaceLanesRequestV1` contains
`schema_version: 1`, the exact issued Workspace path/reference/incarnation, and
one operation: `create`, `update`, `get`, `list`, `original`, `history` or `recover`.
Request fields cannot supply an actor or permission. Responses use the typed
snake_case `WorkspaceLanesResponseV1`; success exits 0, refusals/uncertainty exit 2.

The accepted installed home's **covered** `policy.yaml` must explicitly contain
an exact `native_lanes` entry with `workspace_ref`, `workspace_incarnation` and
separate `read`, `create` and `update` decisions (`allow`/`deny`). Absence is denial.
Use the existing global policy editor for that installed home; a raw file edit
invalidates existing revision coverage. Workspace-scoped set/reset rejects this
field, including when the Workspace control directory aliases the installed
home. Whole-policy initialization/reset may remove grants. Covered set/reset
compares the parsed preimage under the owner lock, and rollback only restores its
own unchanged publication; a stale edit must be retried explicitly.

This is the existing trusted native-account identity, not human attestation.
Same-UID code that reaches the native ingress shares that identity. Workspace
policy, Profiles, environment selections and request bodies are not alternative
grant sources. A mutation requires current read permission plus its create/update
permission because it returns original/current metadata. Write revocation does
not hide an already committed original result while current read remains allowed.

Create binds the expected catalog incarnation (null only for genuine absence).
Update compares the selected Lane's metadata revision; sibling edits do not
invalidate it. List pagination binds a separate catalog incarnation/revision cut.
Operation keys are bounded and immutable: identical retries return the original
result, changed-input reuse conflicts. Catalogs refuse capacity exhaustion at
256 Lanes, 512 original mutations or 1 MiB; results are never silently pruned.

Only explicit `recover` can complete a sealed interrupted operation, under current
permission for its original action. An unconfirmed candidate remains uncertain,
even when its file is visible. Ordinary reads never initialize or repair. An
unpublished intent draft has no operation authority and does not block committed
reads; a new authorized mutation may replace it. Corrupt/unsafe files are retained
and refused. Crash recovery under unusual umasks before initial descriptor
permissions are established, arbitrary same-UID filesystem changes and universal
filesystem ABA are not qualified. The existing Workspace-open components remain
legacy association observations; they do not disclose this separately authorized
metadata catalog or establish World membership.

## Native Lane World binding on ordinary Linux

The bounded Linux 64-bit native surface is `substrate workspace lane-worlds
--request FILE`. It uses the same private request-file rules as Lane metadata,
with a `NativeLaneWorldRequestV1` body. Operations are `create`, `bind`, `move`,
`get`, `list`, `inspect`, `original`, `history`, `recover` and `retire`. `inspect`
runs one fixed trusted read-only metadata probe; it accepts no command, environment,
Task, Worker, PTY or protected execution request. General Task dispatch remains a
later milestone. Responses use `NativeLaneWorldResponseV1`.

The exact global `native_lanes` grant needs both `read: allow` and
`world_read: allow`. Existing metadata grants do not grant World access.
Mutations additionally require their `world_create`, `world_bind`, `world_move`,
`world_execute`, `world_recover` or `world_retire` decision. Inspection also needs
`world_retain` for a possible interrupted read-only view. Every decision defaults
to denial. Creation admits a persistent unbound reservation. Action revocation
prevents new admission; already completed originals remain readable while current
read permission survives. A prepared probe rechecks current execution permission
before consuming its admission. Native-account identity is not human attestation.

This opt-in service topology requires explicit separate sockets:

- Server: `SUBSTRATE_NATIVE_LANE_SERVICE_SOCKET=/absolute/owned/instance.sock`.
- Client: `SUBSTRATE_NATIVE_LANE_SOCKET=/absolute/owned/instance.sock`.

Start the existing `world-service` binary with its existing capability posture.
The parent directory must already be canonical, owned by the service account and
not writable by group/others. The socket is root-owned, group `substrate`, mode
0660. Startup refuses an existing socket or inherited listener. There is no
fallback to the ordinary socket, TCP, generic execution, automatic provisioning
or startup cleanup. The installer/default service configuration is unchanged.

The supported deployment is an isolated ordinary service with no protected
execution. Each process permits one traced probe at a time and preserves the
existing unclassified-child startup refusal. Independently started instances in
the same mount namespace and backend root can run sibling Worlds concurrently.
This does not establish cross-process protected execution exclusion or resume
protected E3-F.

The initial probe profile requires World enabled, `world.caged: false`,
`world.net.filter: false`, host-visible workspace isolation, unrestricted project
read/discovery, permitted `stat`, no approval requirement and no unenforced
resource limits. Stronger unsupported enforcement is refused. The view is kernel
read-only; there is no FUSE fallback. This is not writable materialization,
full filesystem caging, synchronization, promotion or E4 acceptance.

A World is born in a separate backend namespace with immutable native Workspace,
physical project, kernel cgroup and mount-namespace evidence. It is never adopted
from a generic/legacy World. Workspace owner state holds membership and original
results; a selected association includes its own revision. A→B→A changes that
revision, while sibling changes do not invalidate it. Reads describe durable
membership and never grant later use or repair physical resources.

Before a producer starts, its possible-launch hold is durable. The physical lease
survives a delayed child until its first exec; the child must enter the verified
cgroup before that exec. Move/retire require that lease, a drained descendant tree
and verified view disposition. Explicit recovery never repeats an uncertain probe.
An interrupted missing terminal result stays unknown, even after safe cleanup.
Recovery of an association publication rechecks its original grant and physical
custody. Earlier committed originals remain readable during later interruptions.

The owner bounds this profile to 16 Worlds per Workspace, 512 original operations
and 1 MiB per World record, without pruning results. The backend also bounds
reservations to 16 per native account. Completion capacity is reserved before a
probe or retirement. The fixed probe retains the shared redacted process telemetry
schema (32-event capture limit, explicit truncation, 128 KiB serialized bound).
No caller credentials are supplied to it. Cold recovery requires the original
boot, cgroup birth, directory custody and mount namespace; a missing original
birth is retained as uncertain rather than recreated under the old identity.

## Automatic Host continuation on Linux

Ordinary Codex sessions default to `inbox_only`. To let the Host request
automatic review for specific assignments, create
`$SUBSTRATE_HOME/host-continuation.yaml` (normally under `~/.substrate`).
The [installed Linux checks](../llm-last-mile/runtime-refactor/linux-first-codex-release/L5.3-QUALIFICATION.md) used
`host_directed`, `allowed: [on_completion]`, `batch_ms: 350` and `max_turns: 1`.
The following example also permits attention and failure triggers and raises
the limit to three automatic turns.

```yaml
mode: host_directed
allowed: [attention_required, on_failure, on_completion]
batch_ms: 350
max_turns: 3
```

Use a regular file owned by the launching user with no other hard links
and no group or world write access. The optional workspace file
`.substrate/host-continuation.yaml` can narrow permission and lower the
turn limit. To disable automation in one workspace, set `mode: inbox_only`.

| Mode | Eligible event |
| --- | --- |
| `inbox_only` | None. Results remain available for inspection. |
| `attention_required` | A checked request for input, approval or help with a blocker. |
| `on_failure` | A checked nonzero exit. |
| `on_completion` | Each checked assignment terminal, including failure. |
| `host_directed` | Only an explicitly requested mode in `allowed`. Omitting the choice leaves delivery passive. |

For `run_world_task` and `continue_world_worker`, set the optional
`arguments.host_continuation` to a concrete mode. For example, use
`"host_continuation": "on_failure"` alongside `payload`. A dispatch can
always choose passive delivery. A denied choice fails before dispatch.
Changing policy cannot retroactively authorize a receipt. An automatic
review never grants permission for a subsequent action.

Set `batch_ms` independently. Zero requests a separate turn for each result.
The default is 350 ms and the maximum is 10,000 ms. Only compatible,
accepted assignments in this session can delay a routine review. The oldest
ready result sets the deadline. The last eligible assignment and urgent
attention skip the wait. The Host still serializes its turns.

`max_turns` limits consecutive automated turns per session across restarts.
The default is three, the maximum is 32 and zero disables automation.
A successful manual Host turn resets the count. See the
[operator controls](USAGE.md#ordinary-codex-controls-on-linux) for recovery.

## Core Environment Variables

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SHIM_ORIGINAL_PATH` | Clean PATH for binary resolution | *none* | `/usr/bin:/bin` |
| `SHIM_TRACE_LOG` | Log output destination | `~/.substrate/trace.jsonl` | `/tmp/trace.jsonl` |
| `SHIM_SESSION_ID` | Session correlation ID | auto-generated | uuid-v7-string |
| `SHIM_DEPTH` | Nesting level tracking | `0` | `0`, `1`, `2`... |
| `SHIM_BYPASS` | Emergency bypass mode | *none* | `1` |
| `SUBSTRATE_NO_SHIMS` | Disable automatic shim deployment | *none* | `1` |

## Advanced Shim Variables

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SHIM_CALLER` | First command in chain | *none* | `npm` |
| `SHIM_CALL_STACK` | Command chain (max 8, deduped) | *none* | `npm,node` |
| `SHIM_PARENT_CMD_ID` | Links to shell command | *none* | uuid-v7-string |
| `SHIM_LOG_OPTS` | Logging options | *none* | `raw`, `resolve` |
| `SHIM_CACHE_BUST` | Force cache invalidation | *none* | `1` |

## Shell Configuration

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SUBSTRATE_FORCE_PTY` | Force PTY for all commands | *none* | `1` |
| `SUBSTRATE_DISABLE_PTY` | Disable PTY globally | *none* | `1` |
| `SUBSTRATE_PTY_DEBUG` | Enable PTY debug logging | *none* | `1` |
| `SUBSTRATE_PTY_PIPELINE_LAST` | PTY for last pipeline segment | *none* | `1` |

## Agent Hub Configuration

Agent Hub successor routing is configured through the normal Substrate config and policy files.

Config keys:
- `agents.hub.orchestrator_agent_id` selects the canonical host-scoped orchestrator agent for `substrate agent status` and `substrate agent doctor`.
- Placement-aware `version: 3` agent inventory entries define one logical agent plus one or more realized placement rows; each exact `backend_id` is derived from the realized placement identity, for example `cli:codex-host` or `cli:codex-world`.
- The shell-owned v1 runtime only realizes selected orchestrators with `config.kind=cli`, `protocol=substrate.agent.session`, and `cli.mode=persistent`.
- `config.placements.<placement>.cli.runtime_family` is the inventory-only runtime-realization truth for shell-owned UAA candidates in placement-aware `version: 3` agent manifests. Supported values are `codex` and `claude_code`.
- Runtime realization still keys policy and exact backend routing off that placement-local exact `backend_id`. For example, `cli:codex-world` may realize the canonical `codex` runtime family while remaining a distinct exact backend id from `cli:codex-host`.
- `config.placements.<placement>.cli.binary` is also placement-local truth. The shipped `codex-world` placement declares the pinned release entrypoint `/var/lib/substrate/world-deps/codex-runtime/bin/codex`. The existing guest entrypoint `/var/lib/substrate/world-deps/bin/codex` also remains supported. Validation probes and preserves the declared entrypoint; it never substitutes the host shorthand `codex` or another installed path.

Policy keys:
- `agents.allowed_backends` remains the allowlist for exact agent adapter ids such as `cli:codex-host`, `cli:codex-world`, or `api:openai`.
- Existing `agents.allowed_backends` entries stay valid across the successor `substrate agent ...` command surface because the policy token is still the derived `backend_id`, not `client`, `router`, `protocol`, `provider`, or `auth_authority`.
- `agents.world_dispatch.*` is an internal steering-policy patch surface for orchestrator-owned host-to-world dispatch. It is deny-by-default, does not widen the public `substrate agent ...` CLI, and governs the live internal verbs `run_world_task`, `spawn_world_worker`, `fork_world_worker`, `continue_world_worker`, `inspect_world_worker`, `cancel_world_work`, and `stop_world_worker`.
- Slices `39` through `42` keep retained-worker approval/fork/follow-up/blocked obligation bootstrap plus typed host approval-response and clarification-response bootstrap on that same internal surface through seven deny-by-default keys: `agents.world_dispatch.obligations.approval_allowed`, `agents.world_dispatch.obligations.approval_response_allowed`, `agents.world_dispatch.obligations.follow_up_allowed`, `agents.world_dispatch.obligations.blocked_allowed`, `agents.world_dispatch.obligations.clarification_response_allowed`, `agents.world_dispatch.fork.requests_allowed`, and `agents.world_dispatch.fork.recommendations_allowed`.
- Slice `48` lands the first internal host-side router-owned local-session auto-attach execution boundary. It remains deny-by-default: `workflow.router.enabled` must be true, and the claimed obligation kind must also be allowed by the existing `agents.world_dispatch.obligations.approval_allowed`, `agents.world_dispatch.obligations.follow_up_allowed`, `agents.world_dispatch.obligations.blocked_allowed`, or `agents.world_dispatch.fork.requests_allowed` gate as applicable.
- Slice `49` adds no new policy keys, but it widens the local obligation envelope with bounded `origin_host_id` and `target_host_id` truth, stamps exact local host identity on locally produced obligations when available, and makes the router-owned auto-attach path fail closed with `wrong_target_host` if a local obligation explicitly targets a different host. This remains local-session-only and does not land `SUBSTRATE_HOME/host_inbox/`, remote ingress materialization, or cross-host delivery.
- Slice `50` adds no new policy keys, but it widens that same local obligation envelope with ingress-ready identity and causation fields: `ingress_source_kind`, `ingress_source_id`, `ingress_received_at`, `causation_event_id`, `causation_message_id`, and `causation_request_id`. The current local retained-worker producer stamps exact `local_runtime` ingress classification plus exact `request.run_id` receipt/request causation when known, preserves exact event/message ids only when the worker payload surfaces them directly, and keeps `thread_id` as payload-only metadata rather than promoting it to canonical message identity. This remains local-session-only and does not land `SUBSTRATE_HOME/host_inbox/`, remote ingress materialization, or cross-host delivery.
- Slice `51` adds no new policy keys, but it does land the first bounded `SUBSTRATE_HOME/host_inbox/` layer above the canonical local obligation ledger. Host-inbox records persist exact host-targeting, ingress, and causation truth plus durable `pending` / `materialized` / `failed_closed` materialization state, and a bounded host-side materialization pre-pass converts exact local records into canonical local obligations before router-owned auto-attach discovery runs.
- Slice `51` preserves the same hard boundaries: local obligations remain the canonical session-local deferred-work truth, router-owned auto-attach still consumes obligations only, wrong-host or otherwise invalid host-inbox records fail closed without creating local obligations, and this slice does not widen into new public CLI or daemon UX, new policy keys, remote sync, lease coordination, or broader cross-host delivery/federation mechanics.

## Ordinary Codex workspace

The tested Linux setup used a Codex subscription already authenticated on the
Host, a published workspace owner and a version 3 workspace inventory. In a
new trusted project, run `substrate workspace init` first. Merge the following
settings into `.substrate/workspace.yaml` without replacing unrelated settings.

```yaml
agents:
  enabled: true
  defaults:
    selection:
      harness: codex
      provider: openai
      connection_profile: built_in:codex-subscription
      model: gpt-6.1-terra
  hub:
    orchestrator_agent_id: codex-host
  toolbox:
    enabled: true
    bind:
      transport: uds
```

For the matching `.substrate/agents/codex.yaml`, start from the
[version 3 inventory](../config/agents/codex.yaml). The tested workspace
differed from that example in three ways.

1. Both `config.placements.host.selection` and `config.placements.world.selection`
   matched the complete selection above. The repository example names a different model.
2. Both placements used `cli.binary: /var/lib/substrate/world-deps/codex-runtime/bin/codex`.
3. The ordinary World placement omitted `runtime_projection`. Protected E3-F
   launches are unsupported in this preview.

Review `.substrate/policy.yaml` before enabling any access. The qualification
workspace allowed `cli:codex-host` and `cli:codex-world` under
`agents.allowed_backends`, `llm.allowed_backends` and
`agents.host_credentials.read.allowed_backends`. Its `llm.constraints` limited
routing to `substrate_gateway`, provider `openai`, protocol `openai.responses`
and authentication `codex_subscription`. The authorized credential policy
allowed the names `SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCESS_TOKEN` and
`SUBSTRATE_LLM_BACKEND_AUTH_CLI_CODEX_ACCOUNT_ID` in `llm.secrets.env_allowed`. Keep credential
values out of workspace files. A model name alone confers no account access.

For the worker exercise, `agents.world_dispatch` allowed only
`cli:codex-world` in the same session and World. It enabled ephemeral and
retained modes with one slot each and allowed `run_world_task`,
`spawn_world_worker`, `continue_world_worker`, `inspect_world_worker`,
`cancel_world_work` and `stop_world_worker`. Fork was disabled.
These permissions are specific to the exercise. Only enable actions you intend
to authorize.

After reviewing the files, [publish the workspace owner](#native-workspace-owner-publication-linux)
and verify the effective settings.

```bash
substrate workspace init --publish-owner
substrate config current show --json
substrate policy current show --json
substrate agent doctor --json
```

Confirm the intended Host, selection, allowed route and toolbox before
[starting a session](USAGE.md#ordinary-codex-controls-on-linux). Start binds
the selected configuration. Resume keeps the original selection and checks
current permissions. Catalog refresh cannot switch an active session.

## Managed Codex launches (Linux)

For ordinary gateway-managed Codex sessions, Substrate passes these defaults on
Host Start and Resume and writes them into each World worker's generated config.

| Native Codex setting | Effect |
| --- | --- |
| `otel.metrics_exporter = "none"` | Disables Codex metrics export and its shutdown flush. Substrate tracing and completion checks still run. |
| `features.plugins = false` | Disables native plugin loading and the associated startup catalog sync. The Substrate toolbox and built-in shell tools remain available under existing policy. |

These settings apply only to the managed process. They leave personal Codex files
and standalone CLI sessions unchanged. Substrate has no per-session plugin switch.
[Selective plugin support is deferred](BACKLOG.md#deferred--selective-native-codex-plugins).

## Descriptive model catalog (Linux)

Run `refresh` explicitly to fetch public chat metadata. Use `status` to check
freshness and `list` to explore the saved snapshot offline.

```bash
substrate agents catalog refresh --json
substrate agents catalog status --json
substrate agents catalog list
substrate agents catalog list --provider openai-codex
substrate agents catalog list --provider openai-codex --model gpt-6.1-terra --json
substrate agents catalog list --provider openrouter --model openai/gpt-6.1-terra --json
```

These commands use the accepted installed product home (or the explicit
`--install-prefix`). The private home must already exist. Both reads work without
creating directories, loading agent configuration, initializing tracing, or making
network requests.

`list` shows providers and their offering counts. With `--provider` it shows
that provider's offerings. `--model` requires a provider and matches the exact
offering ID, including case, slashes and spaces. JSON includes snapshot-wide
counts and freshness alongside the filtered results. A miss returns an empty
`offerings` array and a false `provider_listed` or `model_listed` for the missing
entry. Without a snapshot, `available` is false and the requested membership
fields are null. Both outcomes are successful lookups.

The public `openai-codex` subscription listing is separate from the `openai` API
listing and third-party listings. The ordinary Codex subscription configuration
still uses `provider: openai` with `connection_profile: built_in:codex-subscription`.
Keep the exact upstream model ID in the configured selection even if a private
or newly available model is missing from the catalog. Matching names or
`canonical_id` claims across providers never switch profiles. Discovering a
third-party model does not enable a new Codex route or establish account access,
CLI support or runtime compatibility.

Refresh makes one unauthenticated request to
`https://models.dev/experimental/v2.0/api.json?include=openai-codex&type=chat`.
It uses normal certificate validation, refuses redirects, disables ambient proxies
and connection reuse, and has a 15-second total network deadline. There are no background
refreshes, provider probes, or configurable production origins. Responses are
bounded to 32 MiB after decompression. Invalid UTF-8, duplicate keys (including
ignored fields), nesting beyond 32 levels, text or IDs beyond 4096 bytes, more
than 4096 providers or 131072 offerings, invalid identity controls, conflicting
map identities, and invalid required fields refuse publication. Opaque IDs retain
printable spaces exactly; they are never trimmed or interpreted as paths or routes.

The v2 snapshot retains each selected provider ID and label and each offering ID,
label, description, type, optional status, and optional `canonical_id`. Other
source fields are syntax-, size-, depth-, and duplicate-checked but are not
semantically validated or retained. Optional `canonical_id` values are unverified assertions by the upstream
response, not resolved or independently verified canonical models. Even a
well-formed invented ID can be accepted as a claim. The snapshot records origin,
schema and source digest for provenance; TLS authenticates the response origin,
not the truth of a claim or the deployed generator revision. V2 creates no
canonical model inventory. Existing v1 snapshots retain their distinct validated
attribution semantics and remain readable offline until a successful replacement.
Earlier v2 snapshots fetched with only `?type=chat` also remain readable and
report their original URL. Refresh explicitly to include Codex offerings. Older
binaries that only recognize the previous v2 URL cannot read the new snapshot.
The selected v2 chat view differs from v1: upstream omits the former
`google-vertex-anthropic` and `azure-cognitive-services` providers, and its audio
classification differs. No v1 provider aliases are synthesized.

Source URLs, packages and headers are inert and never used for routing. Metadata
does not grant compatibility, authentication, entitlement, policy, billing, or
model availability authority. Configured supported selections and pinned sessions
remain independent of public catalog membership. Refresh never writes defaults,
profiles, aliases, agent configuration or session records, and never selects a
fallback.

Storage is descriptor-relative under `<accepted-product-home>/model-catalog/`:
one `snapshot.json`, an optional bounded `refresh-failure.json`, and at most one
`publication.stage`. A directory lock serializes refreshes. Publication validates
the home, directory, file ownership/modes/ACLs, single-link regular files and held
preimages and verifies that the exact serialized snapshot can be decoded within
the storage bounds before it writes and fsyncs a same-directory stage, followed
by atomic rename and directory fsync. There is one committed snapshot bounded to 32 MiB, a failure
record bounded to 4 KiB, and one stage bounded to 32 MiB, within the 64 MiB
committed / 32 MiB staging / 96 MiB peak ceilings. Interrupted stages are removed
only by a subsequent explicit refresh after validation. Unknown or unsafe storage
entries refuse refresh rather than being repaired or deleted.

Status reports fetched UTC, age, source and normalized SHA-256 digests, actual
server validators, recorded failure/offline state and counts. Data becomes stale
after 24 hours or a failed refresh; future timestamps report clock uncertainty
and no definite age. A failed refresh retains the last validated snapshot, which
remains available offline with visible freshness. An error cannot change a
configured or running selection. `offline` records the latest failed refresh; it
does not actively test connectivity.

### Inspect the provisioned Codex model catalog

When Codex 0.156.1 reports missing metadata at startup, Substrate shows
“Codex is using fallback model metadata. Tool behavior and performance may differ.”
The REPL shows this status at startup. Attached follow-ups show the answer
without repeating the status. Headless Host JSON includes a status for each
Start or Resume that emits the advisory. Retained World turns filter these
status messages so they do not appear as Worker replies. The notice leaves
the selected model unchanged and says nothing about whether the request succeeded.

Use `inspect` to investigate a missing model metadata warning without starting
a session or refreshing the public cache.

```bash
substrate agents catalog inspect --model gpt-6.1-terra
substrate agents catalog inspect --json
substrate agents catalog inspect --provider openrouter --model openai/gpt-6.1-terra --json
```

The default provider is `openai-codex`. Omitting `--model` compares the union of
its cached offering IDs and the exact model slugs bundled with the provisioned
Linux CLI. The `models` array keeps public membership and native metadata separate.
For other provider IDs, including `openai`, the command only checks that provider's
public entries and reports `runtime.status` as `not_applicable`. It never infers
third-party compatibility from a matching subscription model.

| Result | Meaning |
| --- | --- |
| `public_listed` | Membership in the saved snapshot. Check `origin`, `stale` and `offline`. Without a cache this is null. |
| `bundled: true` | An exact slug exists. `native` includes its declared visibility, context settings, tool mode and Responses Lite setting when present. Hidden entries count. |
| `bundled: false` | The verified bundle lacks this exact slug. Codex may use fallback defaults. This does not establish that the model is unavailable. |
| `bundled: null` | No applicable or verified result. Check `runtime.status` for `unavailable`, `unverified`, `probe_failed` or `not_applicable`. |

For example, the 0.156.1 bundle lacks `gpt-6.1-terra` even when the public cache
lists it. Refreshing models.dev cannot supply native settings. The check makes
no prediction about aliases or dynamic metadata, the live model picker, account
access, actual context limits or successful tool execution. It leaves manual
selections, session pins and native warnings unchanged.

The only executable inspected is
`/var/lib/substrate/world-deps/codex-runtime/bin/codex`. Compare this path with
the configured placement before applying the result to a session. The command
checks file ownership, permissions, length and SHA-256 against the compiled
release selection. It derives `verified_version` from that match and runs
`debug models --bundled` on the same open file in a disposable private home
with a cleared environment. The subprocess has a five-second deadline and
a 4 MiB output limit. There is no PATH fallback, account query or automatic
startup probe. A completed diagnostic exits successfully even when evidence
is missing. Automation should check the reported status and nullable fields.
An unsafe or malformed public cache still fails the command.

### Model catalog transport tests

Source transport tests use a build-time-only loopback injection surface:

```bash
RUSTFLAGS='--cfg substrate_catalog_test_support --check-cfg=cfg(substrate_catalog_test_support)' \
  cargo test --locked -p shell --test model_catalog_refresh_linux -- --nocapture
```

Normal builds have no injection surface. These HTTP fixtures and baseline record
preservation tests do not qualify genuine shared V3 Start/Resume, an installed
binary, or the live models.dev origin.

The separately ignored installed-proof launcher requires
`SUBSTRATE_CATALOG_PROOF_PROFILE=/absolute/protected/profile.json` and the exact
test `test_installed_catalog_refresh_and_offline --ignored --exact --nocapture`.
Its closed version-1 JSON profile names `installed_binary`, `installed_sha256`,
`source_manifest`, `source_manifest_sha256`, distinct isolated `accepted_home` and
`empty_home`, and `preserved_artifacts` entries with absolute `path`, `sha256` and
`kind` (`config`, `selection`, `retained_session` are required). The protected
source manifest has `version`, physical `source_root`, exact Git `head`, and
`files` entries with relative `path` and `sha256` covering the tracked tree. Both
homes must already have private accepted custody and no catalog directory. The
launcher uses the exact executable for live refresh and process-local
`unshare --net` offline checks; missing profile, executable, namespace capability,
or live response fails visibly. It never changes machine networking or sends a
provider/model request. Authoring this launcher does not establish installed
qualification or provenance of supplied genuine session artifacts.

## Manager Manifest & Init

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SUBSTRATE_MANAGER_MANIFEST` | Override manifest path (base + overlay) | `<prefix>/versions/<version>/config/manager_hooks.yaml` | `/tmp/manager_hooks.yaml` |
| `SUBSTRATE_MANAGER_INIT` | Generated manager snippet path | `~/.substrate/manager_init.sh` | `/custom/init.sh` |
| `SUBSTRATE_MANAGER_ENV` | Tiny script sourced via `BASH_ENV` | `~/.substrate/manager_env.sh` | `/tmp/manager_env.sh` |
| `SUBSTRATE_MANAGER_INIT_SHELL` | Force a specific shell for detect scripts | host `SHELL` or `/bin/sh` | `/usr/local/bin/bash` |
| `SUBSTRATE_SKIP_MANAGER_INIT` | Skip manager init entirely | `0` | `1` |
| `SUBSTRATE_SKIP_MANAGER_INIT_LIST` | Comma-separated managers to skip | *none* | `nvm,pyenv` |
| `SUBSTRATE_MANAGER_INIT_DEBUG` | Verbose detection logging | `0` | `1` |
| `SUBSTRATE_SHIM_HINTS` | Disable/enable shim hint emission | `1` | `0` |
| `SUBSTRATE_POLICY_GIT_CACHE` | Cache policy repo git hash across commands (`0`/`false` disables caching per process) | `1` | `0` |

Release bundles place the manager inventory under
`<prefix>/versions/<version>/config/manager_hooks.yaml` (used by manager init / shim hints).

`substrate world deps` (packages/bundles contract) does **not** read legacy `world-deps.yaml`
overlay plumbing. World deps now uses:
- Inventory directories: `$SUBSTRATE_HOME/deps/` (global) and `<workspace_root>/.substrate/deps/` (workspace chain)
- Enabled patches: `$SUBSTRATE_HOME/config.yaml` (global) and `<workspace_root>/.substrate/workspace.yaml` (workspace)

World deps probe toggles:

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SUBSTRATE_WORLD_DEPS_SKIP_APT` | Skip in-world APT requirement probes during `substrate world deps current (sync|install)` (treat requirements as satisfied) | *unset* | `1` |
| `SUBSTRATE_WORLD_DEPS_SKIP_PACMAN` | Skip in-world pacman requirement probes during `substrate world deps current (sync|install)` (treat requirements as satisfied) | *unset* | `1` |

## World Configuration

Substrate distinguishes between:

- `SUBSTRATE_OVERRIDE_*`: operator-provided override inputs (read by the effective-config resolver).
- `SUBSTRATE_*`: exported state (written by Substrate; not consulted as override inputs).

### Override inputs (`SUBSTRATE_OVERRIDE_*`)

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SUBSTRATE_OVERRIDE_WORLD` | Override `world.enabled` | *unset* | `disabled` |
| `SUBSTRATE_OVERRIDE_ANCHOR_MODE` | Override `world.anchor_mode` (`workspace`, `follow-cwd`, `custom`) | *unset* | `workspace` |
| `SUBSTRATE_OVERRIDE_ANCHOR_PATH` | Override `world.anchor_path` (paired with `custom`) | *unset* | `/workspaces/substrate` |
| `SUBSTRATE_OVERRIDE_CAGED` | Override `world.caged` (boolean) | *unset* | `0` |
| `SUBSTRATE_OVERRIDE_WORLD_NET_FILTER` | Override `world.net.filter` (`true`, `false`, `1`, `0`, `yes`, `no`, `on`, `off`) | *unset* | `on` |
| `SUBSTRATE_OVERRIDE_POLICY_MODE` | Override `policy.mode` (`disabled`, `observe`, `enforce`) | *unset* | `enforce` |
| `SUBSTRATE_OVERRIDE_SYNC_AUTO_SYNC` | Override `sync.auto_sync` (boolean) | *unset* | `1` |
| `SUBSTRATE_OVERRIDE_SYNC_DIRECTION` | Override `sync.direction` (`from_world`, `from_host`, `both`) | *unset* | `from_host` |
| `SUBSTRATE_OVERRIDE_SYNC_CONFLICT_POLICY` | Override `sync.conflict_policy` (`prefer_host`, `prefer_world`, `abort`) | *unset* | `abort` |
| `SUBSTRATE_OVERRIDE_SYNC_EXCLUDE` | Override `sync.exclude` (comma-separated list) | *unset* | `.git,node_modules` |

Notes:
- When `<workspace_root>/.substrate/workspace.yaml` exists, `SUBSTRATE_OVERRIDE_*` is ignored for effective config.
- CLI flags override both config files and env overrides when a flag exists for the setting.
- `SUBSTRATE_OVERRIDE_WORLD_NET_FILTER` follows the same rule: it only affects no-workspace runs. The derived
  `SUBSTRATE_WORLD_NET_FILTER` export below is output-only and is never read as an override input.

### Exported state (`SUBSTRATE_*`, output-only)

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SUBSTRATE_WORLD` | Effective `world.enabled` exported as `enabled|disabled` | (derived) | `disabled` |
| `SUBSTRATE_WORLD_ENABLED` | Effective `world.enabled` exported as `1|0` | (derived) | `0` |
| `SUBSTRATE_ANCHOR_MODE` | Effective `world.anchor_mode` exported | (derived) | `workspace` |
| `SUBSTRATE_ANCHOR_PATH` | Effective `world.anchor_path` exported | (derived) | `/workspaces/substrate` |
| `SUBSTRATE_CAGED` | Effective `world.caged` exported as `1|0` | (derived) | `1` |
| `SUBSTRATE_WORLD_NET_FILTER` | Effective `world.net.filter` exported as `1|0` | (derived) | `0` |
| `SUBSTRATE_POLICY_MODE` | Effective `policy.mode` exported | (derived) | `observe` |
| `SUBSTRATE_WORLD_FS_MODE` | Active world filesystem mode (policy-controlled: `writable` or `read_only`) | (derived) | `read_only` |

`SUBSTRATE_WORLD_NET_FILTER` always reports the resolved effective value after config precedence and any eligible
no-workspace override have been applied. It does not mean filtering is active by itself; it only reports whether the host
may request enforcement.

### Netfilter request examples

- Allow-all posture: `world.net.filter=true` and canonicalized `net_allowed=["*"]` export `SUBSTRATE_WORLD_NET_FILTER=1`,
  but the host still does not request `isolate_network`. `WORLD_NETFILTER_ENABLE=1` does not change that allow-all
  outcome.
- Deny-all posture: `world.net.filter=true` and canonicalized `net_allowed=[]` cause the host to request deny-all
  isolation. In a no-workspace run, `SUBSTRATE_OVERRIDE_WORLD_NET_FILTER=on` can enable that gate temporarily; in a
  workspace run, the override is ignored and the workspace config remains authoritative.
- Restrictive allowlist posture: `world.net.filter=true` and canonicalized
  `net_allowed=["github.com","crates.io"]` cause the host to request isolation with that allowlist. The same restrictive
  policy does not request enforcement when `world.net.filter=false`.

Other world-adjacent variables:

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `SUBSTRATE_WORLD_REQUEST_PROFILE` | Sets the Agent API request `profile` for world-service executions (advanced/internal only). Built-in world-deps profiles such as `world-deps-provision` and `world-deps-probe` are reserved for Substrate’s own world-deps flows and are ignored when supplied through this env var; the operator-facing APT provisioning workflow remains `substrate world enable --provision-deps`. See `docs/reference/world/deps/README.md` and `docs/reference/world/deps/provisioning.md`. | *unset* | `wdap-smoke-profile` |
| `SUBSTRATE_SOCKET_ACTIVATION_OVERRIDE` | Force socket activation mode reporting (`socket_activation`, `manual`, or `unknown`) for diagnostics/tests | auto-detect via systemd | `socket_activation` |
| `SUBSTRATE_SYSTEMCTL_TIMEOUT_MS` | Timeout (ms) for `systemctl show …` probes used by Linux socket-activation detection; prevents hangs when systemd/dbus is unhealthy | `2000` | `250` |

Legacy environment variables `SUBSTRATE_WORLD_ROOT_MODE` / `SUBSTRATE_WORLD_ROOT_PATH` are still
parsed for compatibility.

### World root settings stack

Substrate resolves world settings from highest to lowest:

1. CLI flags (when a flag exists): `--world` / `--no-world`, `--anchor-mode` / `--anchor-path`, `--caged` / `--uncaged`
2. Workspace config: `<workspace_root>/.substrate/workspace.yaml`
3. Environment overrides: `SUBSTRATE_OVERRIDE_*`
4. Global config: `~/.substrate/config.yaml`
5. Built-in defaults

The `caged` setting prevents leaving the resolved root even when isolation is disabled.

Modes:

- `workspace` – anchor the overlay to the directory where `substrate` started.
- `follow-cwd` – recompute the root whenever the working directory changes.
- `custom` – use an explicit path (set via `anchor_path` or `--anchor-path`).

Both the global config and workspace config use the same schema:

```yaml
world:
  anchor_mode: workspace
  anchor_path: ""
  env:
    # When false (default), the world environment does not forward host env vars beyond Substrate's
    # deterministic baseline (PATH/HOME/XDG/etc). When true, Substrate may forward a small safe
    # allowlist of host env vars (locale/terminal/timezone), as defined by the world env contract.
    inherit_from_host: false
  # Legacy keys are still parsed for compatibility:
  root_mode: workspace
  root_path: ""
  caged: true
```

### Host-only driver helpers

- Unix (bash): use `scripts/dev/substrate_shell_driver` when invoking `target/debug/substrate` from shell scripts or automation. It resolves the workspace binary and injects `--no-world` unless `--world/--no-world` is already provided.
- Windows (PowerShell): use `pwsh -File scripts\\dev\\substrate_shell_driver.ps1` with the same behavior (`--bin` / `SUBSTRATE_BIN` override; injects `--no-world` unless explicitly overridden).
- Rust integration tests rely on `crates/shell/tests/common.rs::substrate_shell_driver()` to obtain an `assert_cmd::Command` with the same environment overrides. Reuse that helper instead of reimplementing binary lookup or TMPDIR wiring.

## Install Metadata (`~/.substrate/config.yaml`)

The installer and `substrate world enable` command keep a small metadata file at
`~/.substrate/config.yaml` with install-level fields under `install:`. The same
file can also carry the `world:` and `policy:` mappings when you want persistent defaults:

```yaml
install:
  world_enabled: true
world:
  root_mode: project
  root_path: ""
  caged: true
```

Unknown keys and extra tables are preserved for future expansion.

- Fresh installs write `world_enabled = true` unless `--no-world` is used.
- Use `--world` to force isolation for a single run even when install metadata
  or `SUBSTRATE_OVERRIDE_WORLD=disabled` disables it; metadata stays unchanged and `--no-world` still wins when provided.
- `substrate world enable` overwrites `install:` after provisioning succeeds and repairs malformed metadata.
- Legacy installs that still have `config.json` are read automatically, but new writes use `config.yaml`.
- The generated `~/.substrate/manager_env.sh` exports derived `SUBSTRATE_*` state so shims and subprocesses observe a consistent view of the effective config.
- Supported Linux/macOS provisioning helpers also wire `SUBSTRATE_HOME` into the
  `substrate-world-service` systemd unit and keep that exact path writable via
  `ReadWritePaths`. WSL helper scripts are intentionally fail-closed in this slice
  and do not claim that placement contract yet.

### World filesystem mode

Policies control whether the world filesystem is writable (overlay/copy-diff) or forced to
`read_only` via `world_fs.mode` in the effective policy (resolved from policy patches).

- `world_fs.mode: writable` (default): project writes land in the world overlay.
- `world_fs.mode: read_only`: the project is remounted read-only so both relative and absolute
  project writes fail (requires `world_fs.require_world: true`).

The shell exports `SUBSTRATE_WORLD_FS_MODE` with the resolved value for telemetry/replay and
surfaces it in `substrate host doctor --json` and `substrate world doctor --json` so policy
enforcement is visible without extra flags.

### Policy patches (`policy.yaml`)

Substrate policy files on disk are always *patch-only*: a sparse YAML mapping where omitted keys mean
“inherit”. The broker resolves a single effective policy for the current directory and all execution
paths (shell/shim/world-service) consume that same resolved policy.

Effective policy resolution order:

1. Defaults (built-in)
2. Global policy patch: `$SUBSTRATE_HOME/policy.yaml` (usually `~/.substrate/policy.yaml`)
3. Workspace policy patch: `<workspace_root>/.substrate/policy.yaml` (only when a workspace exists and is enabled)

Workspace discovery and the disabled marker:

- A workspace root is any directory with `<workspace_root>/.substrate/workspace.yaml`.
- If `<workspace_root>/.substrate/workspace.disabled` exists, that workspace is treated as non-existent for
  policy discovery and effective policy resolution (so the workspace patch is ignored).

Patch schema and failure behavior:

- The patch file must be a YAML mapping (`{}`) or `null` (treated as an empty patch).
- The patch schema is strict: unknown keys, type mismatches, invariant violations, and unreadable-but-present
  patch files are policy resolution errors and block broker-dependent execution (exit code `2`).
- Per-key merge strategy is `replace` when a key is present in a patch layer (including lists like `cmd_denied`).

Minimal patch example (workspace or global):

```yaml
world_fs:
  require_world: true
```

Internal host-to-world steering example:

- This surface is internal-only and deny-by-default. The built-in defaults keep `agents.world_dispatch.enabled=false`, keep the allowlists empty, require exact same-session and same-world-binding truth, disallow capability narrowing, and set both current concurrency caps to `0`.
- Current action ids accepted by `agents.world_dispatch.allowed_actions` are `run_world_task`, `spawn_world_worker`, `fork_world_worker`, `continue_world_worker`, `inspect_world_worker`, `cancel_world_work`, and `stop_world_worker`.
- Slice `39` adds three deny-by-default retained-worker event gates under this same internal patch surface: `agents.world_dispatch.obligations.approval_allowed`, `agents.world_dispatch.fork.requests_allowed`, and `agents.world_dispatch.fork.recommendations_allowed`.
- Slice `40` adds one more deny-by-default host-response gate under that same patch surface: `agents.world_dispatch.obligations.approval_response_allowed`.
- Slice `41` adds two more deny-by-default retained-worker obligation gates under that same patch surface: `agents.world_dispatch.obligations.follow_up_allowed` and `agents.world_dispatch.obligations.blocked_allowed`.
- Slice `42` adds one more deny-by-default host-response gate under that same patch surface: `agents.world_dispatch.obligations.clarification_response_allowed`.
- Slice `43` adds one more deny-by-default host-control gate under that same patch surface: `agents.world_dispatch.control.control_directives_allowed`.
- Slice `46` adds one more deny-by-default host progress-ack gate under that same patch surface: `agents.world_dispatch.control.progress_acks_allowed`.
- Slice `45` adds one more deny-by-default host-fork-command gate under that same patch surface: `agents.world_dispatch.fork.commands_allowed`.
- Slice `47` adds no new policy keys, but it does widen the live internal dispatch contract: active `run_world_task` now surfaces exact runtime-owned `task_run_id` truth, `inspect_world_worker` accepts `mode=ephemeral` only with that exact `task_run_id`, and `cancel_world_work` accepts `mode=ephemeral` only with that exact `task_run_id`; retained inspect/cancel still require exact `target_participant_id`.
- Slice `48` adds no new policy keys, but it does land the first internal host-side router-owned local-session auto-attach boundary. That path remains deny-by-default and requires `workflow.router.enabled=true` plus the relevant existing retained-obligation gate (`agents.world_dispatch.obligations.approval_allowed`, `agents.world_dispatch.obligations.follow_up_allowed`, `agents.world_dispatch.obligations.blocked_allowed`, or `agents.world_dispatch.fork.requests_allowed` as applicable). It is Linux-only in v1, local-session-only, continuity-first on persisted attach truth, and does not widen into a public router daemon UX, cross-host inbox, worker continuation, or review-state resolution.
- Slice `49` adds no new policy keys, but it does widen that same local-session obligation boundary with bounded `origin_host_id` and `target_host_id` truth and an exact local-host eligibility check on router-owned auto-attach. Foreign-targeted local obligations now fail closed with an explanation-ready `wrong_target_host` outcome before claim or launch; untargeted and same-host obligations preserve the landed Slice `48` behavior. This remains Linux-only in v1, local-session-only, and does not widen into `host_inbox`, remote ingress, or broader federation mechanics.
- Slice `50` adds no new policy keys, but it does widen that same local-session obligation boundary with ingress-ready identity and causation truth: `ingress_source_kind`, `ingress_source_id`, `ingress_received_at`, `causation_event_id`, `causation_message_id`, and `causation_request_id`. On the current Linux retained-worker producer path, locally persisted obligations stamp exact `local_runtime` ingress classification, exact `request.run_id` receipt/request-causation truth, and preserve event/message causation only when exact ids are surfaced directly in worker payload metadata. Missing exact event/message ids remain absent, `thread_id` remains payload-only thread identity, and this slice does not widen into `host_inbox`, remote ingress, or broader federation mechanics.
- Slice `51` adds no new policy keys, but it does land the first bounded host-global inbox layering seam under `SUBSTRATE_HOME/host_inbox/`. Host-inbox records remain a host-level ingress/materialization layer above canonical local obligations, persist durable `pending` / `materialized` / `failed_closed` outcome truth, and are materialized for the exact local host before router-owned auto-attach discovery evaluates canonical obligations.
- All ten approval/fork/follow-up/blocked/clarification/control/progress-ack gates default to `false`. When the worker-event keys are `false`, retained-worker `approval_request`, `fork_request`, `fork_recommendation`, `follow_up_question`, and `blocked` events emitted during `continue_world_worker` fail closed even if `continue_world_worker` itself is allowlisted. When `approval_response_allowed=false`, typed `continue_world_worker` `approval_response` payloads fail closed even if generic prompt-based continue remains allowlisted. When `clarification_response_allowed=false`, typed `continue_world_worker` `clarification_response` payloads fail closed even if generic prompt-based continue remains allowlisted. When `control_directives_allowed=false`, typed `continue_world_worker` `control_directive` payloads fail closed even if generic prompt-based continue remains allowlisted. When `progress_acks_allowed=false`, typed `continue_world_worker` `progress_ack` payloads fail closed even if generic prompt-based continue remains allowlisted. When `commands_allowed=false`, typed `continue_world_worker` `fork_command` payloads fail closed even if generic prompt-based continue remains allowlisted.
- Enabling the retained-worker event keys admits only durable local obligation production for retained-worker `approval_request`, `fork_request`, `fork_recommendation`, `follow_up_question`, and `blocked`.
- Enabling `approval_response_allowed` admits only the narrow typed host `approval_response` bootstrap over the existing `continue_world_worker` prompt seam with exact unresolved `ApprovalRequired` obligation binding and post-delivery closeout. It does not widen the public control surface, add broader control-directive/control-ack handling, allow child auto-allocation from worker-issued fork events, or imply a broader typed transport redesign.
- Enabling `clarification_response_allowed` admits only the narrow typed host `clarification_response` bootstrap over the existing `continue_world_worker` prompt seam with exact unresolved `FollowUpRequired` obligation binding, deterministic implementation-owned prompt rendering, and post-delivery closeout. It does not widen the public control surface, add broader host response/control classes, allow worker-issued fork execution, or imply a broader typed transport redesign.
- Enabling `control_directives_allowed` admits only the narrow typed host `control_directive` bootstrap over the existing `continue_world_worker` prompt seam with exact retained-worker identity binding and deterministic implementation-owned prompt rendering, plus the paired immediate retained-worker `control_ack` acknowledgement on that same live stream. It does not widen the public control surface, add typed `fork_command`, allow worker-issued fork execution, or imply generalized control transport or Family-2 router execution.
- Enabling `progress_acks_allowed` admits only the narrow typed host `progress_ack` bootstrap over the existing `continue_world_worker` prompt seam with exact retained-worker identity binding, deterministic implementation-owned prompt rendering, and delivery-only acknowledgement semantics. It does not widen the public control surface, create durable progress review state, imply completion or pause, or imply generalized typed host transport or Family-2 router execution.
- Enabling `fork.commands_allowed` admits only the narrow typed host `fork_command` bootstrap over the existing `continue_world_worker` prompt seam with exact retained-worker identity binding, deterministic implementation-owned prompt rendering, and reuse of the already-landed exact-source `fork_world_worker` bootstrap path to allocate at most one retained child with explicit source-to-child lineage. It does not widen the public control surface, allow worker-issued fork execution or auto-fork, or imply generalized typed host transport or Family-2 router execution.
- `fork_world_worker` remains internal, host-initiated, exact-source, and retained-to-retained in Slice `38`. On Linux in v1, an allowlisted exact-source fork request reuses the retained bootstrap seam to allocate one retained child in the same authoritative session and world binding, and returns explicit source-to-child lineage; non-Linux builds fail closed with `unsupported_platform_or_posture`.
- `inspect_world_worker` remains internal and dual-target in Slice `47`. In `mode=retained`, it still requires exact `target_participant_id` and returns an authoritative store-backed retained-worker snapshot without invoking world-side execution transport. In `mode=ephemeral`, it requires the exact active `task_run_id` surfaced by in-flight `run_world_task` execution and returns an authoritative active snapshot without mutating lifecycle state. Routed snapshot delivery is currently supported only on Linux in v1; non-Linux builds fail closed with `unsupported_platform_or_posture`.
- `cancel_world_work` remains internal and distinct from `stop_world_worker`. In `mode=retained`, it still requires exact `target_participant_id` and uses the dedicated private owner cancel surface to interrupt active retained work in flight and wait for authoritative cancelled closeout. In `mode=ephemeral`, it requires the exact active `task_run_id` surfaced by in-flight `run_world_task` execution and interrupts that one exact in-flight task with truthful cancel closeout distinct from retained cancel and stop semantics. Linux is the routed v1 platform; non-Linux builds fail closed with `unsupported_platform_or_posture`.
- `stop_world_worker` remains internal, retained-worker-only in v1, and is a durable closeout action distinct from `cancel_world_work`. On Linux in v1, an allowlisted exact-target stop request reuses the existing private owner stop surface to drive authoritative stopped closeout; non-Linux builds fail closed with `unsupported_platform_or_posture`.
- Current mode ids are limited to `ephemeral` and `retained`.
- Outside the ten narrow Slice `39`/`40`/`41`/`42`/`43`/`45`/`46` approval/fork/follow-up/blocked/clarification/control/progress-ack gates above plus Slice `48`/`49`'s explicit `workflow.router.enabled` conjunction with the relevant existing retained-obligation gate and exact same-host obligation targeting checks, Slice `50`'s local-only ingress/causation envelope widening, and Slice `51`'s bounded `host_inbox -> local obligation -> router` layering, this patch surface does not imply broader typed host response/control classes beyond the landed `approval_response`, `clarification_response`, `control_directive`, `progress_ack`, and `fork_command` bootstraps plus immediate same-stream worker `control_ack`, routed retained-child bootstrap reuse, retained promotion or future continuation of ephemeral work, auto-fork, remote ingress sync, lease coordination, cross-host delivery, or broader Family-2 autonomy/execution policy.

```yaml
agents:
  world_dispatch:
    enabled: true
    allowed_backends:
      - cli:codex-world
    allowed_actions:
      - run_world_task
      - spawn_world_worker
      - fork_world_worker
      - continue_world_worker
      - inspect_world_worker
    allowed_modes:
      - ephemeral
      - retained
    same_session_only: true
    same_world_binding_only: true
    allow_capability_narrowing: false
    max_live_retained_workers: 4
    max_concurrent_ephemeral: 2
    obligations:
      approval_allowed: false
      approval_response_allowed: false
      follow_up_allowed: false
      blocked_allowed: false
      clarification_response_allowed: false
    control:
      control_directives_allowed: false
      progress_acks_allowed: false
    fork:
      commands_allowed: false
      requests_allowed: false
      recommendations_allowed: false
```

For ordinary Linux Host dispatch, these two limits apply independently to
each orchestration session across its allowed backends.

- `agents.world_dispatch.max_live_retained_workers` counts each Spawn and
  each Fork once. With a limit of six you can use six independently spawned
  Workers, or two Spawns and four Forks in any permitted family tree. Idle
  Workers count. Pending reservations and uncertain launches still occupy
  capacity until checked closeout.
- `agents.world_dispatch.max_concurrent_ephemeral` limits simultaneous
  one-shot Tasks. Completed and confirmed cancelled Tasks free their places.
  A Task cannot be continued or forked.

These limits grant no actions or backends. Enable the corresponding mode and
actions separately. See [Worker lifetime and capacity](WORLD.md#worker-lifetime-and-capacity).

Policy patch management (CLI):

- Global: `substrate policy global init|show|set|reset`
- Workspace: `substrate policy workspace show|set|reset` (and `substrate policy init` to create the workspace patch)
- Effective policy: `substrate policy current show --explain`

For a minimal end-to-end verification run, see `scripts/linux/agent-hub-isolation-verify.sh`.

### Bootstrapping the config file

Use `substrate config init` whenever `~/.substrate/config.yaml` is missing (or
after manually deleting/corrupting it). The command scaffolds the default
`install:` and `world:` mappings, respects `SUBSTRATE_HOME`, and is available
before the shell/REPL starts. Pass `--force` to regenerate the file even if it
already exists. On Windows the same path lives under
`%USERPROFILE%\.substrate\config.yaml`. Shell startup and the install scripts
emit a warning that points to this command whenever the file is absent, so
running `substrate config init` is the supported fix.

### Inspecting the config file

`substrate config show` prints the current global config in a stable, redacted
format. YAML is emitted by default for humans, while `--json` produces a
machine-friendly payload for automation. Both commands honor
`SUBSTRATE_HOME`/`%USERPROFILE%` overrides and exit non-zero with a reminder to
run `substrate config init` if the file is missing.

Note: `config show` renders only the global config file (`~/.substrate/config.yaml`); per-directory overrides from `.substrate/settings.yaml` are applied when running Substrate (settings stack), not merged into `config show` output.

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

```bash
$ substrate config show --json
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

Sensitive fields will be replaced with `*** redacted ***` once such values are
stored in the config.

### Updating the config file

`substrate config set key=value [...]` edits `config.yaml` without opening a
text editor. Each dotted key is validated (anchor modes must be
`project`/`follow-cwd`/`custom`, boolean toggles accept `true/false/1/0`), and
all updates are applied atomically. Combine multiple assignments to keep related
fields in sync:

```bash
$ substrate config set install.world_enabled=false world.caged=false
substrate: updated config at /Users/alice/.substrate/config.yaml
  - install.world_enabled: true -> false
  - world.caged: true -> false
```

Anchor overrides update the legacy aliases automatically so the `world:` mapping
remains consistent:

```bash
$ substrate config set world.anchor_mode=custom world.anchor_path=/workspaces/substrate
substrate: updated config at /Users/alice/.substrate/config.yaml
  - world.anchor_mode: "project" -> "custom"
  - world.root_mode (alias): "project" -> "custom"
  - world.anchor_path: "" -> "/workspaces/substrate"
  - world.root_path (alias): "" -> "/workspaces/substrate"
```

Pass `--json` for automation—the response lists every changed key with its old
and new values:

```bash
$ substrate config set --json world.anchor_mode=follow-cwd
{
  "config_path": "/Users/alice/.substrate/config.yaml",
  "changed": true,
  "changes": [
    {
      "key": "world.anchor_mode",
      "alias": false,
      "old_value": "project",
      "new_value": "follow-cwd"
    },
    {
      "key": "world.root_mode",
      "alias": true,
      "old_value": "project",
      "new_value": "follow-cwd"
    }
  ]
}
```

PowerShell users can wrap each assignment in quotes to preserve backslashes:

```powershell
PS> substrate config set "world.anchor_mode=custom" "world.anchor_path=C:\Work" "world.caged=false"
```

Invalid keys or values abort the run without touching the file. As with the
other `config` verbs, `SUBSTRATE_HOME` / `%USERPROFILE%` controls where the file
lives so tests can redirect writes safely.

## CLI Flags

### Shim Management

| Flag | Purpose | Example |
|------|---------|---------|
| `--shim-status` | Show deployment status and version | `substrate --shim-status` |
| `--shim-deploy` | Force redeployment of shims | `substrate --shim-deploy` |
| `--shim-remove` | Remove all deployed shims | `substrate --shim-remove` |
| `--shim-skip` | Skip automatic deployment for this run | `substrate --shim-skip` |

### Other Flags

| Flag | Purpose | Example |
|------|---------|---------|
| `-c <command>` | Execute command and exit | `substrate -c "ls -la"` |
| `-f <script>` | Execute script file | `substrate -f script.sh` |
| `--ci` | CI mode (no banner, strict errors) | `substrate --ci -c "npm test"` |
| `--no-exit-on-error` | Continue on error in CI mode | `substrate --ci --no-exit-on-error` |
| `--pty` | Force PTY for command | `substrate --pty -c "vim"` |
| `--world` | Force world isolation for this invocation (overrides disabled install/config/env) | `substrate --world -c "npm test"` |
| `--no-world` | Disable world isolation for this run | `substrate --no-world -c "npm test"` |
| `--anchor-mode <mode>` | Select anchor strategy (`project`, `follow-cwd`, `custom`) | `substrate --anchor-mode follow-cwd -c "npm test"` |
| `--anchor-path <path>` | Explicit anchor when using `custom` mode | `substrate --anchor-mode custom --anchor-path /opt/work` |
| `--caged` / `--uncaged` | Toggle local caged root guard | `substrate --uncaged --anchor-mode project` |
| `--version-json` | Output version info as JSON | `substrate --version-json` |
| `--legacy-repl` | Fall back to the legacy synchronous REPL | `substrate --legacy-repl` |

> **Note:** `--async-repl` is still accepted for compatibility but no longer
> required—the async loop is the default interactive experience.

## Integration Variables

| Variable | Purpose | Default | Example |
|----------|---------|---------|---------|
| `BASH_ENV` | Bash startup script | *none* | `~/.substrate/manager_env.sh` |
| `TRACE_LOG_MAX_MB` | Log rotation size limit | `100` | `200` |
| `TEST_MODE` | Skip TTY checks in tests | *none* | `1` |

## Debug Configuration

### Comprehensive Debugging

```bash
export RUST_LOG=debug
export SHIM_LOG_OPTS=raw
export SUBSTRATE_PTY_DEBUG=1
export SHIM_CACHE_BUST=1
```

### Security Debugging

```bash
# Disable credential redaction
export SHIM_LOG_OPTS=raw

# Force filesystem sync for debugging
export SHIM_FSYNC=1
```

### Performance Analysis

```bash
# Force cache invalidation
export SHIM_CACHE_BUST=1

# Enable path resolution logging (sets resolve mode only)
export SHIM_LOG_OPTS=resolve
```

## Log Configuration

### Default Behavior

- **Location**: `~/.substrate/trace.jsonl`
- **Format**: JSONL (one JSON object per line)
- **Permissions**: 0600 (user-only access)
- **Rotation**: Built-in size-based rotation handled by the unified writer in `substrate-trace` (no shell-side rotation). Defaults:
  - `TRACE_LOG_MAX_MB=100` (rotate at ~100MB)
  - `TRACE_LOG_KEEP=3` (keep last 3 rotated files: `.1..=.<KEEP>`)
  - You can override these via environment variables. Use external tools only for archival/backup.

### Custom Log Destination

```bash
# Custom log file
export SHIM_TRACE_LOG="/var/log/substrate.jsonl"

# Temporary logging
export SHIM_TRACE_LOG="/tmp/debug.jsonl"
```

### Log Options

```bash
# Raw mode (no credential redaction)
export SHIM_LOG_OPTS=raw

# Include binary resolution paths
export SHIM_LOG_OPTS=resolve

# Switch between raw (no redaction) and resolve (log resolved paths) explicitly
# These modes are mutually exclusive
# export SHIM_LOG_OPTS=raw
# export SHIM_LOG_OPTS=resolve
```

## Security Settings

### Credential Protection

Default behavior redacts sensitive patterns:

- Authorization headers
- API keys and tokens
- Password flags
- Cookie values

Disable for debugging:

```bash
export SHIM_LOG_OPTS=raw
```

### File Permissions

Log files automatically created with restricted permissions:

```bash
ls -la ~/.substrate/trace.jsonl
# -rw------- (user-only access)
```

## Performance Tuning

### Cache Management

```bash
# Disable caching for testing
export SHIM_CACHE_BUST=1

# Monitor cache effectiveness
jq '.duration_ms' ~/.substrate/trace.jsonl | head -20  # Cold cache
jq '.duration_ms' ~/.substrate/trace.jsonl | tail -20  # Warm cache
```

### Resource Limits

Future configuration for Phase 4:

```bash
# CPU limits (planned)
export SUBSTRATE_CPU_LIMIT="2.0"

# Memory limits (planned)  
export SUBSTRATE_MEM_LIMIT="2Gi"

# Network egress budget (planned)
export SUBSTRATE_NET_BUDGET="1GB"
```

## Integration Patterns

### CI/CD Environments

```bash
# Non-interactive mode referencing the manifest + temp HOME
HOME=$PWD/target/tests-tmp/ci \
  SUBSTRATE_MANAGER_MANIFEST=$PWD/ci/manager_hooks.yaml \
  SHIM_TRACE_LOG=$PWD/target/tests-tmp/ci/trace.jsonl \
  substrate --ci -c "npm test"

# Capture a health snapshot for evidence logs
substrate shim doctor --json > artifacts/shim_doctor.json
substrate health --json > artifacts/substrate_health.json
substrate world doctor --json > artifacts/world_doctor.json
```

Key health fields to capture alongside these artifacts:

- `summary.missing_managers` lists managers not detected on the host.
- `summary.world_ok` / `summary.world_error` describe world backend health.
- `summary.world_deps_missing` / `summary.world_deps_blocked` describe enabled deps that are missing or require manual install.
- `summary.world_deps_error` is set when the world deps snapshot cannot be collected.

Example (macOS Sonoma / zsh, temp HOME):

```bash
TMP=$PWD/target/tests-tmp/macos-health
mkdir -p "$TMP/.substrate"
HOME=$TMP SUBSTRATE_MANAGER_MANIFEST=$TMP/manager_hooks.yaml \
  substrate health --json \
  | jq '.summary | {ok, missing_managers, world_ok, world_deps_missing, world_deps_blocked, world_deps_error}'
```

Need a legacy pipeline to inject snippets automatically? Run `substrate shim repair`
first, then export `BASH_ENV="$HOME/.substrate_bashenv"` explicitly for that job.

### Health Fixtures (Tests / Support)

To stub the expensive world checks, drop JSON fixtures under
`~/.substrate/health/`:

- `world_doctor.json` – consumed by `substrate shim doctor` and
  `substrate health` before falling back to `substrate world doctor --json`.
- `world_deps.json` – matches the world deps doctor snapshot schema used by
  `substrate shim doctor` / `substrate health` (leave it out to exercise the
  live world backend probes).

These overrides keep CI sandboxes deterministic while still exercising the same
code paths as production builds.

### Development Tools

```bash
# Inspect the runtime PATH Substrate will build
substrate -c 'printf "PATH -> %s\n" "$PATH"'

# Pin a shim manually (optional)
hash -p "$HOME/.substrate/shims/git" git

# Run doctor output during local debugging
substrate shim doctor
```

Use `SUBSTRATE_MANAGER_INIT_DEBUG=1` when iterating on manifest detection and
`SUBSTRATE_WORLD=disabled` if you need to run entirely on the host for a short
period.

For installation instructions, see [INSTALLATION.md](INSTALLATION.md).
For development configuration, see [DEVELOPMENT.md](DEVELOPMENT.md).
## Native Workspace owner publication (Linux)

An existing enabled Workspace can receive its initial Substrate owner identity with
`substrate workspace init [PATH] --publish-owner`. This explicit operation validates
the current native operator, existing trusted product home, Workspace settings and
physical root before publication. It preserves YAML, Git storage, `.gitignore` and
existing permissions. It cannot be combined with `--force` or `--examples`.

`substrate workspace status [PATH] --json` observes that identity without creating or
repairing state. Before publication it reports `OwnerStateMissing`; afterward a fresh
process reports `OwnerStateObserved`, the same opaque Workspace/store-incarnation
references and initial state revision `1`. Nested paths may select their enclosing
Workspace. Repeated publication preserves the record and returns `AlreadyPublished`.
Config/policy revisions, Lanes, destinations and consumer read authorization remain
explicitly `Unsupported`. This status grants no execution or consumer capability.

The strict partial owner record is `.substrate/workspace-state.v1.json`, created with
mode `0600`. It binds the native owner, existing product home, physical Workspace and
control directories, and its own file identity. Ordinary owner-controlled `0755`
Workspace/control directories are supported. Group/other write access, special mode
bits, extended/default ACLs and symlink aliases are refused without changing them.
Ancestors must be root/native-owned, ACL-free and protected against other writers;
shared `/tmp` ancestry is unsupported. Moving/copying/rebinding owner state is not
supported. Malicious same-owner/root activity, same-inode restores and universal ABA
detection are outside this initial physical-binding model.

Publication holds an advisory directory lock, exclusively stages
`.substrate/.workspace-state.v1.pending`, syncs the file, publishes with a no-replace
rename, then syncs the directory. Status returns `PublicationInProgress` while the
exclusive lock is held. A pending entry or corrupt/conflicting state blocks further
publication and observation; reads never clean or complete it. Failure diagnostics
report the phase and known/uncertain staging/publication/durability effects. A failure
after rename can leave a visible valid owner record with unconfirmed durability. A
later read observes that record without retroactively confirming the failed write.

### Exact native current-actor reads and first association (Linux)

`substrate workspace current-actor --request FILE` requests one exact nonsecret
current-actor projection. The strict bounded version-1 JSON contains exact existing
Workspace, session, agent backend, World/generation, Lane/association/custody selectors
and a mandatory held HSA observation. The actual native principal must be the genuine
Workspace owner. Both native and service boundaries independently authorize the read
from current held global/Workspace policy sources using existing patch precedence.
`workspace_authority.current_actor_read` is a distinct optional `allow`/`deny` decision;
absence or denial refuses. It does not alter serialized execution `Policy`, existing
HSA capabilities, execution policy snapshots, or permission for another operation.

`substrate workspace publish-association --request FILE` explicitly requests the
first association of one already-existing service-owned World. It separately requires
`workspace_authority.association_publish: allow`; the read permission cannot authorize
it. The service invokes the Workspace owner publisher while retaining its actual
backend custody and exact HSA observation. No validation grant is issued. Publication
creates only `.substrate/workspace-association.v1.json`, using its own exclusive pending
file and no-replace publication. Both are mode `0600`, owned by the genuine native
Workspace owner; no existing ownership or owner-v1 bytes change. Interrupted pending
state refuses reads and further publication without cleanup or automatic repair.

Publication reports staging, visibility and directory-sync evidence separately. An
unknown transport outcome is represented as unknown effects, never as no writes.
The immutable first association has its own Lane, incarnation and revision `1`; it
does not implement reassociation or general Lane management. Backend custody is bound
to the existing producer incarnation and monotonic in-process revision. A service
restart/recovery or unsupported producer invalidates the old reference and does not
repair the association. Reads neither start a service nor create/recover/attach/adopt
a World, and use one authenticated UDS request connection without retries or fallback.

The result is a bounded current-actor projection, not P1 `EligibleObservation`, a
stable cut across every invalidator, a reservation, or permission for later execution.
Policy removal revokes subsequent reads/publications. Observed changes during a read
refuse a positive reply; complete monotonic policy/config ABA coverage remains future
work. Ordinary owner-v1 status continues to report identity-only component coverage.

### Native Workspace open and no-send preflight (Linux)

`substrate workspace open /absolute/workspace` performs a current owner read. A valid
configured Workspace returns `Loaded` without setup approval. Missing owner identity,
partial initialization, disabled or invalid boundaries are diagnosed without repair or
parent fallback. Optional owner components report their actual availability; `Loaded`
does not establish destination eligibility or runtime liveness.

The independent sparse policy operations are `workspace_authority.workspace_load`,
`workspace_authority.current_actor_read`,
`workspace_authority.association_publish`, and `workspace_authority.initialize`. Each
requires an explicit `allow` under the existing global/Workspace policy precedence;
missing decisions deny. `workspace_load` authorizes the local settings/component load;
`current_actor_read` only authorizes the exact current-actor projection and preflight.
Neither read permission grants the other or permits initialization/publication.
Execution permissions grant none of these operations. An
absent initialization offer binds the native carrier and held-home physical identity as
well as exact settings and effects. The typed
`workspace initialize-approved --request FILE` operation applies one approval only
with current native owner and initialization permission. Denial/cancellation writes
nothing. Initialization creates Workspace settings, a genuine owner identity and empty
Lane/association collections; it creates no World, execution destination or credentials.
An interrupted operation remains incomplete on reopen.

`workspace preflight --request FILE` uses a strict exact current-actor request and the
separate authenticated native UDS `/v1/workspace/preflight` endpoint. It checks native
caller/home, Workspace, selected Lane/World/generation, HSA and existing backend custody
with two bounded owner collects and current read authorization. No lock spans IPC.
`EligibleObservation` contains opaque identities and owner revisions, with no later
send, execution, reservation, history or delegation authority. Later operations must
reauthenticate and authorize independently. The service also watches the existing Root
installed-home registry before opening its configured capability and through final
current-authority validation. Head/record changes, restoration, watch loss or overflow
refuse the bounded cut. The native local open/init constructor binds the actual native
UID/account and held carrier-selected owner root; it does not independently read the
Root-only installed-home registry.

Explicit settings writers keep per-source `.<filename>.owner-revision.v1.json` records
beside global or Workspace YAML, with checked counters, physical source commitments and
incomplete-publication markers. These records are outside HSA's closed `authority-v1`
layout. Reads never create them. Every consumed absence, including an optional policy or
enabled marker, requires an explicit owner-published monotonic tombstone. A legacy
configured source can load while its exact cut reports unsupported revision coverage. Unmediated changes or incomplete coverage
refuse eligibility. Existing immutable Workspace identity/first-association V1 records
retain their schemas. Explicit `publish-world-association` updates use independently
revisioned per-session `workspace-world-<session digest>.v1.json` records; unrelated
session updates do not advance the selected association's cut. Matching genuine first
association identities are reused. Each selected publication also writes an exact
`.<association filename>.source-cut.v1.json` snapshot receipt binding the selected
record and immutable Workspace owner source. Its `.source-cut.v1.pending` marker
prevents partial publication from becoming eligible. Missing receipts never enroll
on read. The new association-update response reports association and receipt effects
separately for each attempt; R08 publication effects/wire stay unchanged. These are
source-owner mutations, never read effects.

The integration proof launcher is
`SUBSTRATE_PREFLIGHT_PROOF_PROFILE=/absolute/protected/no-send-profile.json cargo test -p shell --test consumer_admission_preflight_linux test_real_workspace_open_init_and_existing_world_no_send -- --ignored --exact --nocapture`.
The strict protected profile binds exact native/writer artifacts, actual native caller,
owner request, UDS, measured fixture roots and an exact initialization offer. Missing
profile, genuine state or IPC fails visibly. Private source proof is distinct from
installed/kernel qualification. Native WorldFork and trailing-retained Stop support
remain bounded by their existing producers; no eligibility is manufactured for an
unsupported population.
