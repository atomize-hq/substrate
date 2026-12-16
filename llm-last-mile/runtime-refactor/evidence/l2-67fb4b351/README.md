# L2 Linux source install and Codex provisioning

Private evidence paths use the [historical archive](../../host-world-orchestration/README.md#locations).

**PASS on 2026-11-27** for the x86-64 Manjaro/systemd host and source
`67fb4b351779202a82c69a85aff425f96d24d8c6`. This substantiates the
[installer and provisioning gate](../../linux-first-codex-release/ROADMAP.md#l2--sourcedev-installer-and-official-codex-provisioning).
L1 ran on `540938d9f`. The intervening commit changes only control-plane
documentation and evidence.

## Source and install

The installation ran from the clean source checkout at
`/home/spenser/__Active_code/substrate`, with Git tree
`3ae1b0b28df30ac4297bbea2f60b0a6d3b2dfefc`, Rust/Cargo 1.89.0,
the native GNU and `x86_64-unknown-linux-musl` Rust targets, and umask
`0022`. The host prerequisite inventory records tool and package versions.
The [dev install guide](../../../../docs/INSTALLATION.md#dev-convenience-scripts)
gives the platform requirements and invocation.

```bash
cargo clean
scripts/linux/world-provision.sh --home "$HOME/.substrate" --profile release --dry-run --sudo-noninteractive
scripts/substrate/dev-install-substrate.sh --profile release --provision-agent-runtime codex
```

The first install build was stopped before it created install state so the
final run could use the host's normal umask. A second `cargo clean` removed
that build before the real install. The dev installer rejected its own
`--dry-run` flag with exit 1. The Linux provisioner's dry run exited 0 and
left the install home, Cargo target, service sockets and group absent. The
real dev installer built from the empty target and exited 0 after syncing
`codex-runtime`.

## Gate evidence

| L2 requirement | Verified result | Receipt |
| --- | --- | --- |
| Source, release build and normal provisioning | Installer exit 0 with native and static release builds. Root-owned artifact record identifies the exact Git commit, tree and Cargo.lock. | `host-and-source.txt`, `initial-dev-install.exit`, `installer-key-lines.txt`, `artifact-provenance.json` |
| Binaries, shims and service | Installed CLI, shim, service, gateway, lifecycle executor, socket ACL helper and the static gateway/World entry match their source or build bytes. All 25 shims resolve to the candidate shim. The running service executable matches the installed binary. | `substrate-artifacts.sha256`, `shim-links.txt`, `systemd.txt` |
| Install metadata, socket access, runtime paths and authority | The active root-owned install record matches the selected home's physical identity. Home/config modes are 0700/0600. The World service, World socket and publisher socket are active and enabled. World socket mode is `root:substrate 0660`, the installed user has a named ACL, and an unprivileged capabilities request succeeds. The publisher socket is `root:root 0600`. | `artifact-provenance.json`, `install-state.json`, `systemd.txt`, `capabilities.json`, `world-doctor.out` |
| Official Codex main/helper and catalog metadata | Both 0.156.1 archives and both executables match the pinned sizes and SHA-256 digests. The active release record agrees with the installed file identities and records the bundled catalog digest. The configured `codex-runtime` package is present, and both runtime executables are available in World. | `artifact-provenance.json`, `applied.out`, `world-smoke.out` |
| Installed diagnostics | `world doctor --json`, `shim doctor --json` and `health --json` all emitted JSON and exited 0. World doctor reported healthy. The passive reports returned unavailable World and dependency evidence, with `health.summary.ok=false`. | `diagnostic-exits.tsv`, `world-doctor.out`, `shim-doctor.out`, `health.out` |
| Ordinary World execution | The installed CLI ran a shell command in a mount namespace distinct from the host. `codex` resolved to the provisioned World path and returned `codex-cli 0.156.1`. | `world-smoke.out`, `host-mount-namespace.txt`, `verify-l2.sh` |
| Restoration and host handback | The user requested removal of the previous active install followed by a fresh Codex-enabled dev install. The final readback verifies that install is active, the legacy active paths are absent, and startup files match their backups byte-for-byte outside the four intentionally removed Substrate PATH blocks. The prior linger setting, CI runner enablement and private backup custody were verified. The smoke environment ended with its subprocess. The host-change and live-validation window was explicitly released back to the user. | `initial-cleanup.log`, `host-restoration-readback.txt`, `host-handback.md`, `install-state.json` |

The installer ran without a gateway-smoke deferral flag. It installed the
gateway artifacts and skipped the optional lifecycle smoke when the fresh
configuration and policy failed its eligibility checks. The raw passive
diagnostic outcomes are preserved. Positive passive health is the separately
held Task 02. The reset combined the shipped uninstaller with manual removal
of remnants from active paths. Full shipped-uninstaller reset qualification
is tracked separately.

The scripts and commands used local checks and the pinned package downloads.
Installed ordinary workflows, explicit catalog behavior, Workspace, live
account qualification, and publication continue under L3–L5.

## Evidence custody

The private evidence directory (`archive/.codex/orchestration/linux-first-codex-release-20261105/evidence/l2-67fb4b351`)
holds the named receipts, the verification command and `SHA256SUMS`. The
original installer log remains at
`/tmp/substrate-dev-install-validation.4hknNc/dev-install.log`. The private
record retains the installer build and disposition lines separately from the
fresh readback.
