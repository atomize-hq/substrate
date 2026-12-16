# Private recovery and live windows

Use the shell names from [README](../README.md). P holds a private, independent baseline archive and binary diff, without a branch change. Base c128952e9580474f27ffa1cd52b0b12cf6a35cfb includes the assistant metadata fix. Full patch SHA-256 is f5d029f5c7a2d742dca76505828de9d16323d2d200fbd68f33232b29ba612892. It matched Q/read-coalesce-dec02/full.patch exactly. All 2,845 tracked paths, modes, symlink targets and regular file hashes matched after reconstruction. No untracked nonignored files in A at capture. The source snapshot excludes build outputs and repository history.

## Read-only preflight

```bash
git -C "$W" status -sb
git -C "$A" status -sb --untracked-files=all
git -C "$D" status -sb
git -C "$A" rev-parse HEAD
git -C "$A" diff --binary HEAD | cmp - "$P/full.patch"
sha256sum -c "$P/SHA256SUMS"
sha256sum -c "$P/artifacts.sha256"
systemctl show substrate-world-service.service substrate-world-service.socket -p ActiveState -p FragmentPath -p DropInPaths
sha256sum "$HOME/.substrate/bin/substrate" /usr/local/bin/substrate-gateway /usr/local/bin/substrate-world-service /var/lib/substrate/world-deps/codex-runtime/bin/codex
```

Compare with P/selection.json. A changed tree or install is drift to investigate, never an instruction to overwrite it. P/SHA256SUMS uses absolute paths at capture. P/source.json describes tracked file modes and digests or symlink targets. P/track is a frozen copy of these initial notes. Use live T for current state.

## Optional reconstruction in a fresh private directory

```bash
scratch=$(mktemp -d "$Q/recover-XXXXXXXX") &&
tar -xzf "$P/base.tar.gz" -C "$scratch" &&
GIT_CEILING_DIRECTORIES="$Q" git -C "$scratch" apply --check "$P/full.patch" &&
GIT_CEILING_DIRECTORIES="$Q" git -C "$scratch" apply "$P/full.patch"
```

Use the restored files for comparison. For work requiring Git history, use a new isolated checkout of the pinned base and apply the verified patch there. Never apply over A, W or D. Exact old binaries remain under Q/read-coalesce-dec02. P/artifacts.sha256 binds them to the patch. P/selection.json records installed and selected hashes separately. Rust and Cargo observed at checkpoint were 1.89.0. The original build environment was not independently reproduced.

## Test environment and harness

- Ordinary Host REPL workspace was /mnt/substrate-host-world-repl-20261201. Use the existing ChatGPT subscription, built_in:codex-subscription, gpt-6.1-terra, same account, provider, endpoint and billing. Verify effective policy and route before sending. No fallback. Keep credentials in the existing protected flow. Record only safe classifications and timings.
- In Q/read-coalesce-dec02 inspect validate.sh for release build and focused tests, live-window.sh for sampling, run-matched.sh for helper setup, runner-matched.py for service window and settlement, and measure-run.sh for analysis. **Do not execute the historical scripts unchanged.** validate.sh launches 95 and writes historical evidence. The original release build used locked offline Cargo with a separate target directory, packages substrate and world-service, and reused Q/parent-capture-cost-dec02/substrate-gateway. Rebuild affected packages and verify all selected hashes. Check disk headroom first.
- The old helper at Q/authority-cost-host-result-20261202/workload/timed-receipt-20261202.py polls inspect every two seconds. Replace that behavior only in a fresh copy. Adapt the runner's prompt, wait and settlement assumptions together. Observe independently without injecting additional Host turns. Do not use a terminal journal marker as the Host's reply.
- Allocate unused operation, session, request, artifact and evidence identities. Never reuse accepted inputs or resume an unknown run. Keep raw captures private. If acceptance is uncertain, record unknown and reconcile read-only before further action. Preserve prior evidence.

## Temporary service window

Capture current service and socket settings, executable hashes, drop-ins, effective policy, and ownership before changes. Avoid recording raw environment values. Prefer an isolated release build. Inspect historical paths and expected hashes for drift. Respect preexisting settings and active work. The historical service used a temporary runtime drop-in for gateway, measurement environment and service executable. Never replace permanent binaries with historical ones.

Arrange cleanup before mutation, including failure and interruption. Settle only owned work and verify the terminal or unresolved disposition. Once a current binary set owns new state, retain its authenticated selection or move forward to a coherent build. Verify actual executable paths and hashes, the installed socket and ACL, and owned process and cgroup state. Keep historical scopes intact and use fresh identities for later qualification. State the live service and temporary override disposition in CURRENT.
