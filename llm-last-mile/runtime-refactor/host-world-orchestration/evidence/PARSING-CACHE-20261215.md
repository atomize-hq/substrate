# Linux V3 parsing cache · 2026-12-15

## What changed

The baseline is the local cache-free commit `65b00775216ef9c0d7c20709c5e46d514b6238b0`. The only production change is in the V3 decoder in `store_schema.rs`. Each Linux thread can retain one canonical input and its unexpanded typed parse. The input must be at most 128 KiB with schema version 3 and a 32-byte seal. The retained allocation also includes the decoded structure, so the input limit does not bound total process memory.

An exact byte match returns a deep copy. A different V3 input evicts the entry before parsing, including when parsing fails. Unavailable or borrowed thread-local storage falls back to strict parsing. Other schema versions and other platforms retain the uncached path. Neither keys nor validation results are cached. The reader still opens the current source, verifies its MAC, checks ownership and physical custody, and applies the existing release and recovery rules.

## Incremental SSD comparison

Both release builds used the same private instrumentation and synthetic peers. The only difference between arms was the two-file parsing patch, including its regression tests. Each condition ran twice with fresh authority and process trees, reversing build order on the second CPU lane. All 24 runs verified the executable identities, both prompts, Worker continuity, World generation, history, rejection controls and service shutdown. Storage and scratch space were on the same Linux ext4 SSD in isolated network and mount namespaces. Native markers place an upper bound on consumption. Setup settlement was measured separately.

| Interval | Faster pairs | Median saving | Median percentage saved |
| --- | ---: | ---: | ---: |
| Through mandatory bootstrap | 10/12 | 115 ms | 7.2% |
| Through first Worker input | 11/12 | 204 ms | 6.5% |
| Second Continue | 7/12 | 121 ms | 8.2% |
| Setup settlement | 7/12 | 20 ms | 5.9% |

The table below gives median paired savings in milliseconds within each condition. Negative values mean the cached build was slower. Each row contains two pairs, so individual condition results are descriptive.

| Condition | Bootstrap | First input | Second Continue | Settlement |
| --- | ---: | ---: | ---: | ---: |
| Detached, 1 Resume | +98 | +173 | +39 | +50 |
| Detached, 4 Resumes | +147 | +167 | +4 | -91 |
| Stop, 1 Resume | +123 | +223 | +118 | +68 |
| Stop, 4 Resumes | -52 | -70 | -26 | +156 |
| Stop, 2 charged Workers | +168 | +330 | +154 | -34 |
| Stop, 3 charged Workers | +148 | +311 | +194 | +43 |

The most consistent improvement was time to first input. Second Continue varied, and the pending Stop with four Resumes regressed at the median through first input. These timings cover synthetic Worker delivery. They do not measure model latency.

## Local verification

The Linux x86-64 gate used Rust 1.89.0, locked offline dependencies and the same isolated fixture profiles as the [cache-free landing](CACHE-FREE-LANDING-20261215.md). The test source manifest has SHA-256 `76a8db4606fe3656954b34b3bfed628ed0c88288b9a6a35a6a375a499ad9c876`.

- Formatting, workspace Clippy with warnings denied, all-target checks, workspace build, documentation, 163 doctests, the telemetry library and CLI version passed.
- The profiled Cargo workspace run covered 184 targets and all 4,998 entries. It passed 4,895 tests with no failures, including 84 authenticated scenarios and 35 dedicated Host fixture tests. The other entries were 16 benchmarks in test mode, 84 declared ignores and the same three protected deferrals as the baseline.
- New tests cover changed and malformed bytes, deep-copy isolation, thread boundaries, unavailable mutable access, oversized and unsealed inputs, fresh key and owner checks, and rejection of a symlink in place of the root. All four injected sync errors during policy and supervisor publication and recovery produced the expected refusals.

This is a local landing. Hosted CI, native cross-platform checks, installed-service qualification and live provider calls remain outside this run.
