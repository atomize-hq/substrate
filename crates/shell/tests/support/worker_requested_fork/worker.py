#!/usr/bin/python3 -B
"""Guest entry point. Retain the native CLI, app-server and explicit resume IDs."""
import json
import os
from pathlib import Path
import sys

native = "/bin-fixture/pinned/codex"
args = sys.argv[1:]
if args and args[0] in ("--version", "--help", "features", "-V", "-h"):
    os.execv(native, [native, *args])

kind = "fork" if "app-server" in args else "resume" if "resume" in args else "start"
with open("launch.jsonl", "a") as log:
    print(json.dumps({
        "kind": kind,
        "selector": args[args.index("resume") + 1] if kind == "resume" else None,
        "cgroup": Path("/proc/self/cgroup").read_text().strip(),
    }), file=log)

settings = [
    'model_provider="local-fixture"',
    'model_providers.local-fixture.name="local-fixture"',
    'model_providers.local-fixture.base_url="http://127.0.0.1:__PORT__/v1"',
    'model_providers.local-fixture.wire_api="responses"',
    'model_providers.local-fixture.requires_openai_auth=false',
    'model_providers.local-fixture.supports_websockets=false',
    'check_for_update_on_startup=false',
]
os.execv(native, [native, *[part for setting in settings for part in ("-c", setting)], *args])
