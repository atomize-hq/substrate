"""Loopback Responses double. Only the native client runs the managed MCP tools."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import sys
import time
import uuid


def respond(items):
    users = [json.dumps(item) for item in items if item.get("role") == "user"]
    last = users[-1]
    if "CHILD_FIRST" in last or "CHILD_AGAIN" in last:
        # The caller sends no marker in either child prompt. Read the original
        # source user message, never the previous assistant's echo.
        assert "MEMENTO" not in last
        marker, = re.findall("MEMENTO[a-f0-9]{32}", str(users[:-1]))
        if "CHILD_FIRST" in last and sys.argv[1] in ("delay", "interrupt"):
            Path("held").touch(exist_ok=False)
            deadline = time.monotonic() + 45
            while not Path("release").exists():
                assert time.monotonic() < deadline
                time.sleep(0.02)
        answer = marker
    elif "TASK_" in last:
        prompt, = re.findall(r"TASK_(?:ONE|TWO|THREE|EXTRA)", last)
        Path(prompt).touch(exist_ok=False)
        deadline = time.monotonic() + 60
        while not Path("release-tasks").exists():
            assert time.monotonic() < deadline
            time.sleep(0.02)
        answer = "TASK_FINISHED"
    elif "SOURCE_AGAIN" in last:
        assert "CHILD_FIRST" not in str(users) and "CHILD_AGAIN" not in str(users)
        answer = "SEPARATE_SOURCE"
    elif "PROPOSE_ONCE" in last:
        if Path("await-park").exists() and not Path("release").exists():
            Path("held").touch(exist_ok=False)
            deadline = time.monotonic() + 55
            while not Path("release").exists():
                assert time.monotonic() < deadline
                time.sleep(0.02)
        seen = {x.get("call_id") for x in items if x.get("type") == "function_call_output"}
        for verb in ("request", "recommend"):
            call_id = "call_" + verb
            if call_id not in seen:
                tool = verb + "_self_fork"
                args = dict(reason="parallel review", goal=tool, context_handoff_summary="check fixtures")
                return dict(type="function_call", namespace="mcp__substrate_worker",
                            name=tool, call_id=call_id, arguments=json.dumps(args))
        answer = "PROPOSALS_SUBMITTED"
    else:
        assert "MEMENTO" in last
        answer = "READY"
    return dict(type="message", id="msg_" + uuid.uuid4().hex, role="assistant",
                status="completed", content=[dict(type="output_text", text=answer, annotations=[])])


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/v1/responses"
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if sys.argv[1]=="fail" and "CHILD_FIRST" in str(body["input"]):
            self.send_error(400, "fixture terminal failure before checked native completion")
            return
        item = respond(body["input"])
        rid = "resp_" + uuid.uuid4().hex
        usage = dict(input_tokens=1, output_tokens=1, total_tokens=2)
        events = [
            dict(type="response.created", response=dict(
                id=rid, object="response", status="in_progress", output=[])),
            dict(type="response.output_item.done", output_index=0, item=item),
            dict(type="response.completed", response=dict(
                id=rid, object="response", status="completed", output=[item], usage=usage)),
        ]
        raw = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)


with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
    print(server.server_port, flush=True)
    server.serve_forever()
