# Diagnostics JSON Contract

This document is the durable machine-readable contract reference for:

- `substrate shim doctor --json`
- `substrate health --json`

Related references:
- `docs/USAGE.md`
- `docs/reference/env/contract.md`
- `docs/adr/implemented/ADR-0036-world-disabled-first-class-status-in-health-and-shim-doctor.md`
- `docs/adr/implemented/ADR-0037-doctor-health-attribute-why-world-is-disabled.md`

## Compatibility Policy

- additive-only
- existing fields must not be renamed or removed
- consumers must ignore unknown fields and unknown enum values

## Shim Doctor Status Fields

### `.world.status`

- type: string enum
- required when `.world` is present
- allowed values:
  - `healthy`
  - `needs_attention`
  - `disabled`
  - `unknown`

Semantics:

- `disabled`: effective config resolved `world.enabled=false`; backend probing was skipped
- `healthy`: effective config resolved `world.enabled=true` and the backend probe succeeded
- `needs_attention`: effective config resolved `world.enabled=true` and the backend check failed
  or its evidence was unavailable. Read `.world.error` for the reason.
- `unknown`: reporting could not determine the state

Legacy field rule:

- `.world.ok` remains additive/legacy and is not the canonical disabled-state classifier

### `.world_deps.status`

- type: string enum
- required when `.world_deps` is present
- allowed values:
  - `ok`
  - `error`
  - `skipped_disabled`
  - `unknown`

Semantics:

- `skipped_disabled`: effective config resolved `world.enabled=false`; applied probing was skipped
- `ok`: snapshot collection and applied probing succeeded
- `error`: snapshot collection or applied probing failed, or applied evidence was unavailable
- `unknown`: reporting could not determine the state

Legacy field rule:

- `.world_deps.error` and `.world_deps.report.applied_error` remain legacy error surfaces, but
  `.world_deps.status` is the canonical machine-readable classifier

## Health JSON Shape

`substrate health --json` contains:

- top-level `shim`: the full `substrate shim doctor --json` payload
- top-level `summary`: a derived summary

Canonical summary inputs for world-disabled behavior are:

- `.shim.world.status`
- `.shim.world_deps.status`

## Disabled-World Omission Rules

When effective config resolves `world.enabled=false`:

- shim doctor:
  - `.world.status` must be `disabled`
  - `.world.details` must be omitted
  - `.world.error` must be omitted
  - `.world_deps.status` must be `skipped_disabled`
  - `.world_deps.report` must be omitted
  - `.world_deps.error` must be omitted
- health summary:
  - `.summary.world_ok` must be `null`
  - `.summary.world_error` must be omitted
  - `.summary.world_deps_error` must be omitted
  - `.summary.world_deps_missing` must be `[]`
  - `.summary.world_deps_blocked` must be `[]`
  - `.summary.failures` must not include failures caused solely by the disabled short-circuit

## Enabled-World Rules

When effective config resolves `world.enabled=true`:

- `.world.status` must not be `disabled`
- `.world_deps.status` must not be `skipped_disabled`
- `.world_deps.status` must be `error` when either:
  - `.world_deps.error` is present
  - `.world_deps.report.applied_error` is present

## Linux Passive World Diagnostics

With World enabled, the Linux shim and health reports collect authenticated
install and workspace scope without connecting to the World service or running
World and dependency probes. When passive runtime evidence is unavailable, the
shim report uses `.world.status=needs_attention` with
`passive world doctor unavailable` and `.world_deps.status=error` with
`passive runtime health evidence unavailable` in `.world_deps.report.applied_error`.
The health summary reports `ok=false` and copies the reasons into
`world_error` and `world_deps_error`. A process exit of zero means the command
generated its report.

Use `substrate world doctor --json` and
`substrate world deps current list applied --json` to verify live runtime
behavior.
