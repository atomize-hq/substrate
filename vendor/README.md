# Unified Agent API snapshot

Substrate uses the three UAA crates from [staging commit `e76e1acc`](https://github.com/atomize-hq/unified-agent-api/commit/e76e1acc81fa3676009e94b1476f34ac7085cba7). This is an unpublished snapshot. The package manifests still say `0.3.7`. Keep the repository-relative `[patch.crates-io]` entries until a published replacement passes Substrate qualification. The Codex CLI and code-mode host remain pinned separately at `0.156.1`.

UAA owns process settlement, startup diagnostics, streaming and the opt-in Codex MCP observation handles. Generic tool events carry metadata only. Substrate validates the private Worker Fork result and owns admission, identity and durable delivery. See [Worker Fork requests on Linux](../docs/WORLD.md#worker-fork-requests-on-linux).

## Reproduce the snapshot

1. Export the exact UAA commit above with `git archive`. From its root run the following with Cargo 1.89.0 and a populated offline registry.

   ```sh
   for crate in codex claude_code agent_api; do
       cargo +1.89.0 package --locked --offline --no-verify --allow-dirty \
           --manifest-path "crates/$crate/Cargo.toml"
   done
   ```

2. Extract each archive from `target/package` into the directory named for its package, stripping the versioned outer directory. Omit `Cargo.lock`, `Cargo.toml.orig` and `.cargo_vcs_info.json`. Use the normalized Cargo manifests and the Substrate workspace lockfile. Every other packaged file matches staging, including both licenses.
3. Verify the file list and SHA-256 digests against [the custody manifest](unified-agent-api-custody.json). It also records the original registry commit, published archive digests and the [reconstruction patch](unified-agent-api-custody.patch). To reconstruct from published 0.3.7 instead, extract its three verified archives with the same exclusions. From their common parent outside a Git checkout run `git apply /path/to/unified-agent-api-custody.patch`. This patch includes normalized manifests. A null base digest denotes a new file.

## Verify the integration

Run `cargo +1.89.0 metadata --offline --locked --format-version=1` and check that the three UAA manifest paths are under this directory. The vendored crates are excluded from workspace membership. The shell package runs the supplied custody tests against the resolved dependencies.

```sh
cargo +1.89.0 test --offline --locked -p shell \
    --test sdk_codex_terminal_custody --test sdk_claude_terminal_custody \
    --test sdk_codex_process_settlement \
    --test sdk_codex_startup_probes --test sdk_codex_startup_diagnostics
```

Codex Exec and Resume probe add-directory support in the request's effective working directory and environment. Streaming reuses that attempt's result. Each new request still checks executable custody, current policy and native admission.
