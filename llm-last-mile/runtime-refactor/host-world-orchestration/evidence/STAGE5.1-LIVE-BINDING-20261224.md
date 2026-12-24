# Stage 5.1 — native live World binding and fencing · 2026-12-24

**Status: Stage 5.1 accepted for the bounded ordinary Linux native source profile.**
Controlled public CLI/service qualification and independent owner/backend acceptance
passed. This completes durable native Lanes, live World binding and quiescent
reassociation within the reviewed fixed read-only producer profile below.
The user expressly authorized the bounded producer/admission amendment after the
[accepted native metadata increment](STAGE5.1-NATIVE-LANES-20261224.md) at
`90120cca0604914b1d895801a44d5972d6ac4d3d`. Work remains in canonical
`/home/spenser/__Active_code/substrate`, branch
`feat/internal-host-orchestrator-world-dispatch-bootstrap`.

## Delivered boundary

The existing Workspace owner now holds durable live membership, per-World
association revisions, immutable original results/history and possible-launch
records. A backend-issued physical World has an immutable native Workspace/project,
directory, cgroup birth and mount-namespace witness. Its reserved ID/root is separate
from generic cache/adoption and legacy associations. Generic GC/purge excludes these
IDs; no legacy World is migrated or adopted. Bind/move retains the same physical
World/generation. A → B → A advances the association revision and rejects the old
selector; unrelated sibling changes leave the selected association valid.

`workspace lane-worlds --request FILE` and the typed dedicated UDS route implement
create, bind, move, get/list, history/original, explicit recover and retire. Current
covered native-account grants separately govern World read/create/bind/move/execute/
retain/recover/retire. Metadata read alone grants no World access. The actual peer,
accepted installed-home identity, exact Workspace and current policy remain the
authority source; requests provide neither an actor nor a command/environment.

The first real producer is a fixed trusted, traced read-only `stat` probe, using
the existing primary helper and shared redacted process telemetry. This is an
ordinary Linux 64-bit, World-enabled, non-caged, unfiltered-network, host-visible
profile with unrestricted project read/discovery and no approval or unsupported
enforcement requirement. Unsupported stronger policy refuses. Kernel read-only
OverlayFS is mandatory; there is no FUSE or stderr-driven execution retry.
This probe provides an actual producer for fencing and reassociation proof; it is
not general Task/Worker/PTY dispatch or D1 writable private materialization.

Before fork, the Workspace owner seals possible launch and reserves both original
completion revisions and bounded output capacity. A single-use permit rechecks
current execution permission before consumption. The physical exclusion descriptor
survives fork until the child writes itself to the verified cgroup before its first
exec. Reassociation/retirement require that exclusion, the original whole descendant
tree drained and verified view disposition. Current policy/Workspace locks are
released before process I/O. Missing terminal evidence stays an unknown original
outcome, even after safe cleanup. Recovery never reruns the probe or remints a
missing World. Failed final disclosure after a durable effect returns Uncertain.

The explicit opt-in service starts a separate socket and route set in the existing
binary/capability posture. It refuses an existing socket or inherited listener;
there is no generic execution/protected route or default-service fallback. One
traced probe per service process is admitted. Independently started instances in
the same mount namespace and backend root support concurrent sibling producers.
Existing unclassified-child startup refusal remains. Cold recovery requires the
original boot, mount namespace and physical birth. Protected coexistence, reboot
reconstruction and deployment readiness are not established by this source profile.

The [ownership amendment](../STAGE4.3-OWNERSHIP-CONTRACTS.md#stage-51-native-live-world-amendment--source-acceptance)
and [configuration guide](../../../../docs/CONFIGURATION.md#native-lane-world-binding-on-ordinary-linux)
describe these operations, authority and bounds: 16 Worlds per Workspace and 16
retained reservations per native account, 512 original operations and 1 MiB per
World, 32 telemetry events/128 KiB serialized telemetry. Exhaustion refuses before
possible effects; original results are never silently pruned.

## Controlled evidence

Private root `W/.codex/stage51-durable-lanes/fencing-20261224-1yqq8wf1/`.
The existing D1 disposable namespace launcher and mutable build cache were reused.
Frozen metadata/D1/C3 source and qualification binaries were preserved. D1's
`qualified-binaries.sha256` still verifies both frozen inputs. Rust 1.89.0,
locked offline dependencies, one build job, 8 GiB/150% CPU build scopes and
4 GiB/150% CPU runtime scopes were used serially. No credentials/network or
provider/model requests were available to the qualification environment.

| Criterion | Evidence and result |
| --- | --- |
| Genuine public identity, grants and membership | `runtime/public-07.log`: **1 complete integrated case passed**, 3.70 s. Actual CLI and default-feature service binaries, native peer UID, covered global policy editor, genuine Workspace owner and installed bootstrap authority. Two real Worlds/two Lanes; execution denial/revocation, original-key conflict, exact A → B → A stale rejection, immutable originals, membership pagination cuts and history. Both read grants remain allowed in this public run. |
| Concurrent production and reassociation exclusion | Same run: both actual producer cgroups populated concurrently on the same relative project path, separate service processes sharing one physical backend root. Same-process additional probe Busy; moving the active World Busy; sibling completion proceeds independently. Current execute revocation blocks an unconsumed permit, while accepted completion facts survive later action revocation. |
| Interrupted acceptance, no replay and cold continuity | Same run: accepting daemon killed after durable possible-launch and kernel placement. Lost client response is Uncertain. Explicit recovery proves original custody/drain/mount disposition and records missing terminal as InterruptedInspection/unknown. Original result repeats without execution. Cold restarted service reads the same membership; retirement and original retirement recovery preserve identity/history. |
| Delayed placement and remaining descendants | `runtime/kernel-04.log`: **2 passed**, 0 ignored in the explicitly selected kernel run. Inherited exclusion remains after producer-parent close, before child placement; surviving descendant population blocks reuse. Original retirement absence is verified. |
| Physical custody and cleanup | Same kernel cases reject dangling pending/birth markers, noncanonical immutable birth bytes, stale view targets and occupied empty lower. The complete mount set is validated before any detach; a refused cleanup retains both original mounts. Live/retired paths use the same strict custody checks. |
| Workspace journal interruption | `build/final-source-verification.log`: **1 publication case passed** across sealed intent, before rename and published cuts. Ordinary reads do not repair; explicit original-operation recovery publishes the same World identity. Completion-size reservations and earlier immutable original disclosure were independently reviewed. |
| Metadata/grant/wire delta | Same log: **16 metadata-filtered cases**, **1 exact grant case** and **1 strict wire case** passed. The shell case with only metadata grants proves zero-effect refusal without World-read permission; public-07 separately proves execution revocation. Existing accepted metadata evidence remains valid; it is not replaced by this smaller affected repeat. |
| Mandatory pre-exec placement and internal provenance | `build/preexec-red.log` / green and `build/env-authority-red.log` / green retain failing-before/passing-after discriminators. Green provenance case, three existing environment-map controls and pre-exec case pass. Optional placement removes internal helper keys; required placement sets them only from the owner. Unrelated environment values remain. |
| Existing Workspace public CLI | `build/workspace-cli-final.log`: **8 passed, 1 baseline fixture failure**. `test_workspace_owner_actual_named_masked_default_acls_are_rejected` fails while installing the fixture ACL at line 534, `Invalid argument (os error 22)`, exactly as frozen C3 baseline `W/.codex/c36-return-repair-20261222.OUQKqU3X/workspace-baseline-public/workspace_owner_linux.log` and the accepted metadata run. No unrelated remediation or new full-workspace clean claim. |
| Source checks | `build/final-source-verification.log`: **145 doctests passed** (42 shell, 5 broker, 18 client, 64 types, 15 world, 1 service); workspace formatting and all-target Clippy for these six affected packages passed with warnings denied, including the final file-creation ordering correction. |
| Required diagnostics | `runtime/public-07/work/diagnostic-status.json` and captured outputs retain the same uninstalled-prefix limits as accepted metadata: world doctor exit 4 for unavailable infrastructure; shim doctor/health exit 1 for missing manager manifest. No installed-readiness claim or unrelated repair. |

`runtime/public-07-binaries.sha256` freezes the qualified default-feature binaries
and controller. `review/source.sha256` binds all 22 changed Rust files; manifest
SHA-256 `57fe816ceb675499a0cf2df2924e362f8c142c810f88edbeddc51d63b040e33c`.
All source bytes match the controlled build tree. The default production binaries
were built separately after test-support targets; the fixture does not replace the
service's production authority or capability configuration.

## Preserved failures and costs

`runtime/kernel-02.log` preserves a real read-only mount failure: a single lower
layer was rejected with EINVAL. The correction uses two owned/verified lower layers
and the same kernel read-only requirement; no weaker fallback was added. The final
kernel and public cases pass. `runtime/public-03.log` preserves a real integration
failure before physical birth: fresh owner-file setup remained Uncertain after
transferring ownership under the service's existing capabilities. The retained log
does not include the syscall error; source inspection identified the ordering issue.
Setting 0600 while
the service still owns the file, then transferring it with CAP_CHOWN, corrects the
ordering without adding capabilities or weakening validation. Independent review and
public-06/public-07 confirm the corrected path.

Public-01/02 failed fixture prerequisites (explicit prefix and Workspace marker).
Public-04 used a controller XDG/backend root different from the service; the fixture
now uses the same root for that direct permit check. Public-05 reused a stale test
binary before its build finished and is **unqualified**. Public-06 passed the full
production flow; public-07 adds pagination/history and three unpaused timing samples.
These attempts are retained and do not consume model turns.

Using the existing public-operation timer, public-07 measured create at 151.785–
182.033 ms, bind 80.732–84.224 ms and quiescent moves 71.099–85.639 ms. Three
unpaused steady probes took **237.417, 243.005 and 239.684 ms** (median 239.684 ms).
Deliberately frozen, Busy, stale or revoked operations are excluded from that probe
summary. There is no matched predecessor for this new surface or agreed numeric
threshold. These small controlled observations establish neither installed latency
nor a C3.6 regression/improvement. Existing verification reads remain intact;
1/2/4/8-World scale and RR-RF-0013 remain with their existing milestones.

## Review and decision

Targeted independent GPT-6.2 Sol Extra High review at standard/default speed used
the existing authorized Astra-unavailable fallback. Separate owner-state and
backend reviews required capacity-before-effect, immutable-prefix originals,
honest post-effect uncertainty, strict immutable birth/pending presence and
whole-mount-set validation corrections, then confirmed those deltas. The actual
service file-permission ordering and internal placement provenance corrections were
also independently confirmed. Final independent owner-state and backend assessments
both support bounded Stage 5.1 acceptance with no remaining product blocker in this
profile. Both verified the evidence limits; the backend reviewer independently
matched the 22-file manifest to both canonical and controlled build trees. Their
one final evidence correction separates public execution revocation from the
missing-World-read grant shell test. That correction is incorporated above.
`review/independent-acceptance.md` retains the conclusions and final CLI baseline
classification. Reviewers relied on recorded runtime results; they did not run live
account calls. The final CLI repeat confirms eight passes and the exact existing
ACL fixture limitation; it adds no new product finding.

Accepted metadata, C3.6 and D1 evidence retain their original scope. E3 → E4 is
unchanged; protected E3-F stays deferred and whole E3/E4 remain open. H-01 is
resolved only for this explicit native-account profile; Worker succession,
environment, file-effect/synchronization, broader dispatch and orchestrator scopes
remain with their dependent milestones. Stage 5.2 is not released by this record.
Both Codex qualification binaries stay at 0.156.1; vendor overrides, configured
selection and cache bounds are untouched. All **90** model reservations remain
consumed; this increment used **zero** additional model turns. Developer installation
and its services were not changed.
