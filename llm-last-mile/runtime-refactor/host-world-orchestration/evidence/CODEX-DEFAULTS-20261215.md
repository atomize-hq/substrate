# Managed Codex launch defaults · 2026-12-15

Ordinary Linux gateway-managed sessions disable Codex metrics export and native
plugins. The [Host builder](../../../../crates/shell/src/execution/prompt_fulfillment.rs)
passes `otel.metrics_exporter = "none"` and `features.plugins = false` on Start and
Resume. The [World service](../../../../crates/world-service/src/member_runtime.rs)
writes the same values when preparing each Codex worker process, including retained
turns. These defaults leave the stock binary, personal Codex home, Claude launches,
Substrate telemetry and the separately versioned protected E3 projection unchanged.

## Why both settings

In Linux trials with stock Codex 0.156.1 the native metrics flush delayed process
exit after Codex recorded completion. With only metrics export disabled, one
session still exceeded its World retirement deadline while Git descendants lingered.
Disabling native plugins also avoids the startup sync of the curated plugin catalog.
Substrate still waits for process exit, stream completion and terminal evidence.

Two private sessions through the ordinary REPL and gateway exercised both settings
with `gpt-6.1-terra` and the separate Host cleanup changes. All 20 real model turns
completed. The Host used its toolbox and two retained workers completed six
continuations, including shell execution and a Python review. Median time from the
local Codex completion record to Host confirmation was 91 ms across ten follow-ups.
The corresponding median to a checked worker result was 385 ms across six continuations.
The REPLs exited in 289 and 340 ms with terminal Hosts and retired Worlds.
These measurements describe the combined trials. They do not isolate the effect
of each setting or establish a cleanup deadline.

## When a workflow needs plugins

[Selective plugin management](../../../../docs/BACKLOG.md#deferred--selective-native-codex-plugins)
is deferred. In an isolated 0.156.1 test with two local skill plugins, disabling
the subsystem hid both. Enabling the subsystem with both packages individually
disabled let a launch select either, both or neither. Reapplying the selection
on Resume preserved the chosen skill in the model request. Installation enabled
each package by default, so enabling the subsystem alone could expose more than
the intended set.

With the subsystem on, Codex attempted curated Git sync even when both packages
were disabled. Restricting marketplace sources to the local catalog prevented
observed sync attempts. Source restrictions alone do not select individual plugins
or govern their own network access. These selection tests used a local response
fixture. Plugin-provided external tools and authenticated integrations remain untested.
