# Codex upgrades and Unified Agent API

**December 16, 2026 · L5.2c deferred, still unqualified.** Keep the ordinary
Linux preview on the provisioned Codex 0.156.1 CLI and matching helper.
The [local qualification](L5.3-QUALIFICATION.md) covers that pin only.
First migrate to released UAA crates on that same pair. Revisit the CLI
upgrade separately after cutover. Any
defect reproduced on the supported path still counts against that preview.

## What changed

The [live comparison](L5-LOCAL.md#l52c-codex-runtime-comparison) at
`0731c8e98` completed on 0.156.1. On 0.167.1 the Host encountered two
Gateway 502 responses and a stream decode error before dispatch. We do
not know the cause or the first failing CLI version.

The 19 stable tagged source catalogs from 0.156.1 through 0.167.1 show
[Sol arriving in 0.159.1](https://github.com/openai/codex/releases/tag/rust-v0.159.1)
and [Terra arriving in 0.165.0](https://github.com/openai/codex/releases/tag/rust-v0.165.0).
The [Terra record](https://github.com/openai/codex/commit/126a0ee92ed2c5e73cd8a8f7e37563e8527552d7)
is identical across the last four tags. For `gpt-6.1-terra`, supplying that
record to 0.156.1 in a temporary test home switched the request from nine
top-level tools to Responses Lite. With that record both CLIs completed
three local tool turns including two resumes against the synthetic Gateway
fixture. This isolates a metadata effect. It does not explain the live failure
or justify overriding the production catalog. Private evidence is in
`W/.codex/l52c/research/comparison.md` and the adjacent captures.

## Proposed ownership

Extend the existing Unified Agent API (UAA) release process. The proposal
below has not been adopted upstream.

| Owner | Responsibility |
| --- | --- |
| UAA Codex wrapper and maintenance tooling | Compare versioned CLI and helper behavior, bundled model records, tool declarations, request shapes, JSONL events, Start and Resume. Test fallback and native catalogs with synthetic responses. Keep Codex-specific behavior in its adapter. |
| UAA shared API | Expose portable diagnostics, session identity, cancellation and process completion guarantees. Keep backend-specific details available for diagnosis. |
| Substrate | Choose and provision the exact tested pair. Own provider routing and credentials, Gateway translation and redaction, toolbox policy, Host and World behavior, cleanup and installed live qualification. |

Keep public models.dev listings, native metadata and actual provider access
distinct. Compare exact provider and model selections, including third-party
and manually configured models. An upstream compatibility result informs
Substrate's upgrade decision. It cannot by itself promote a runtime.

## Upstream handoff

**December 17 sequencing.** Wait for UAA [PR #373](https://github.com/atomize-hq/unified-agent-api/pull/373)
to merge. Verify inclusion in the current remote `staging` history before
creating a separate worktree from that exact tip. Coordinate required CI
and merge order with the parallel UAA work. Earlier overlap counts are
snapshots. Recompute them on the selected base.

The Substrate snapshot at `542d7cf75` has 14 paths changed since `91cd0f53e`
under `vendor/`. Four overlap the 32 paths in the custody patch, giving
42 distinct paths to review. Compare the original custody implementation,
the current vendored behavior and upstream together. Preserve both runtime
contracts and newer upstream behavior. Verify committed Codex and Claude
Code artifacts, capability matrices, support-depth wiring and any affected
capability evidence. Check both the exact integrated revision and the
published crates against the installed Substrate path before removing
the overrides and copies.

At the earlier inspection the local `atomize-hq/unified-agent-api` checkout was on
`staging` at `1f38133f`, 279 commits behind the verified remote
`staging` tip `644ee59e`. Remote default `main` was `203440ca`.
Use a refreshed integration base when work begins. At `644ee59e`,
`cli_manifests/codex/OPS_PLAYBOOK.md` describes release watch, snapshot
comparison and explicit promotion. `cli_manifests/codex/latest_validated.txt`
names 0.156.1. Extend that process with model and protocol checks.

1. **Reconcile all vendored changes.** Substrate's [Cargo overrides](../../../Cargo.toml)
   select three local 0.3.7 packages. The [custody manifest](../../../vendor/unified-agent-api-custody.json)
   and [patch](../../../vendor/unified-agent-api-custody.patch) describe the
   earlier state at `91cd0f53e` against UAA `416c0949`. Run
   `git diff 91cd0f53e HEAD -- vendor/` in Substrate to include later work.
   At `0eac5e079`, eight files differed from the manifest, including fork,
   event mapping, JSONL and JSON-RPC changes and tests. Two overlap its
   original 32 patched paths. Of 38 distinct source and test paths, 14 also
   changed upstream by `644ee59e`. Review those overlaps individually.
   Include the [L5.2d fix](L5-LOCAL.md#l52d-startup-diagnostics) in the
   inventory. Port the startup parser, redacted errors and status mapping
   together. Check exhaustive matches for the new `ThreadEvent` variant and
   preserve its output-only marker. Carry over the sanitized 0.156.1 fixture
   and parser cases from `crates/shell/tests/sdk_codex_startup_diagnostics.rs`.
   Keep Substrate's direct Host mapping and public no-replay tests in sync.
   Preserve tests for terminal custody, cancellation, startup probes, event
   handling, fork and resume.
2. **Separate the crate migration from the runtime upgrade.** Port the
   changes to UAA's `agent_api`, `codex` and `claude_code` crates. Validate
   UAA and Substrate with 0.156.1 held fixed. After an authorized crate
   release, update exact dependencies and the lockfile, verify registry
   resolution without local patches and repeat integrated checks before
   retiring the vendored copies.
3. **Identify the failing boundary.** Add safe Gateway failure-stage and
   status or event diagnostics without prompt, body or credential capture.
   Compare 0.164.0 and 0.165.0 around the catalog change, then test later
   candidates. Hold the catalog constant when isolating CLI changes and
   hold the CLI constant when isolating metadata. Check classic tools,
   Responses Lite, errors and resumed tool history. Preserve any failure
   as a regression test in the responsible repository.
4. **Qualify before promotion.** Recheck installation, model selection and
   the normal Gateway path with the exact candidate. Obtain a fresh live
   budget. Verify one-shot Tasks and retained Workers, automatic Host
   follow-up, timing, settlement and cleanup. Keep the prior working pair
   available until the candidate passes review.
