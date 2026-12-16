# Baseline before asynchronous investigation · 2026-12-03

Use Q from [README](../README.md). Private evidence stays local. These are individual measurements across changing builds, tracing, waiting behavior and growing history. No controlled speedup or percentile claim. Earlier tool-to-World reply was approximately 629 s. Do not compare it directly with input-to-Host final.

## Earlier measurements

Each row uses Q/<series>/timing-<run>.json. Both columns are seconds. Setup spans execution handler entry through World stream readiness.

| Run | Series | Host tool call to World reply | Setup |
|---|---|---:|---:|
| 54 | caller-authority-20261202 | 517.04 | 371.22 |
| 55 | caller-authority-20261202 | 375.17 | 245.90 |
| 56 | account-policy-20261202 | 257.48 | 140.77 |
| 58 | host-dispatch-20261202 | 214.04 | 148.22 |
| 63 | world-service-dispatch-20261202 | 173.73 | 107.51 |
| 67 | world-policy-refresh-20261202 | 122.72 | 78.36 |
| 69 | selection-closing-read-20261202 | 83.74 | 51.63 |
| 70 | same-action-checks-20261202 | 75.90 | 45.04 |
| 72 | authority-cost-host-result-20261202 | 138.94 | 95.44 |
| 79 | waiting-host-gateway-20261202 | 80.71 | 49.41 |

Run 72 belongs to the waiting-Host series. Host supervision and repeated inspection compete for the same root lock. Ending a Host turn may change this cost. Measure it directly.

## Recent waiting-Host measurements

| Run and series | Setup | Ready input to World reply | Ready input to Host final |
|---|---:|---:|---:|
| 91 directory-check-cost-dec02 | 55.05 | 92.11 | 100.30 |
| 92 shared-parent-cost-dec02 | 43.10 | 77.34 | 85.73 |
| 93 parent-capture-cost-dec02 | 41.05 | 75.14 | 81.50 |
| 94 read-volume-dec02 | 42.58 | 75.28 | 82.77 |
| 95 read-coalesce-dec02 | 43.23 | 76.10 | 84.65 |

Start95 took 104.01 s including warmup. Ready input to tool was 10.253 s, including 2.593 s from upstream send to native tool. Tool to service entry took 9.328 s, setup 43.230 s, then 13.290 s to World reply. World model send to answer took 2.23 s within that interval. Host final followed 8.55 s later. World marker verified, exit 0, settled. Host saw terminal tool output, but its final lacked the marker and did not match the exact expected status string. Never label this time to usable Host answer.

Primary files under Q/read-coalesce-dec02 are timing-95.json, host-result-95.json, breakdown-95.json, triggers-95.json and read-comparison.json. Q/live-95.jsonl records selection and restoration. Use filtered fields only.

- Setup included 285 World acquisitions (232 selection, 45 accepted snapshots, eight others) plus 161 Host (81 explicit, 80 supervision). World held the lock 25.77 s and waited 16.66 s. Do not sum overlapping Host and World durations. Service CPU 42.94 s and zero sampled storage bytes support a CPU and cached-work investigation.
- Runs 94 and 95 traced logical reads. Coalescing dropped reads from 5.27 to 4.64 GB, including root JSON from 3.84 to 3.68 GB and typed objects from 1.35 to 0.88 GB. No observed latency gain. Earlier sharing of parent listings looks promising but needs separate qualification. Overlay cost has not been shown to dominate.
- Start95 checks included formatting, diff check, release build, 143 focused passes and an overlapping store suite with 97 passes and one ignored privileged ownership case. Probe guard tests passed 19. These do not qualify the cumulative delta for release.

## Why history matters

Q/history-scope-dec02/findings.json records a settled, read-only release probe with 40 samples per stage. In host_session_authority/facade.rs, validate_v3_schema_and_exact_history_with_reader reconstructs every session before store_schema.rs validates global relationships. The store had 86 sessions and 602 indexed objects. Global history read 258 objects versus three for one selected chain.

| Median ms | Full | Selected only | Recheck previously authenticated inputs |
|---|---:|---:|---:|
| Plain | 14.63 | 0.15 | 3.39 |
| Guarded | 30.91 | 1.60 | 16.97 |

Selected-only accepted both a missing unrelated journal entry at unchanged revision and an unreadable unrelated history object. Full validation rejected both. The tempting 18–19 s estimate is unsafe. The enclosing live guards were never replaced.

After lifecycle evidence, inspect one repeated validation inside the same lock, starting with the Host run/gateway path. Modeled gross saving across 328 plain and 235 guarded repeats is 6.96 s. Counts are inferred, ordered input construction was excluded and live savings remain unknown. Compare both implementations at the second check in an existing harness. Preserve all input dependencies, uniqueness, lineage, ordering, key and inventory integrity, absence checks, physical identity, revocation, refusal priority and closing checks on failure. Mutations end reuse. Preserve distinct effect boundaries. Only then compare fresh A/B and B/A runs, including replacement cost, lock wait, Host-usable answer and settlement. Avoid claiming latency gains from fewer reads alone.
