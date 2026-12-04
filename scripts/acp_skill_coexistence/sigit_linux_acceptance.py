"""Exercise the gateway gates and an optional private siGit Linux candidate."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import secrets
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import loopback, owned_session_pids, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill

from . import correlated_result, sigit

AGENT = "sigit"
INSTALL = f"/desktop/acp-install/{AGENT}"
PROJECTION = "/shiju-vtcode-mcp/coexistence"
PATCHES = sigit.ROOT / "patches/acp-model-source/sigit"
SOURCES = ("cli_local", "session_model")
UNSUPPORTED_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"


def read(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def reject(context, phase, route, reason, body=None, method="POST"):
    try:
        context.request(phase, route, body, method)
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and reason in str(error))
    else:
        context.rejection(phase, False)


def check_gateway(context):
    instructions = read(context, "installation", INSTALL)
    context.check("installation", instructions["supported"] is False
                  and instructions["commands"] == [] and bool(instructions["unavailable_reason"]))
    reject(context, "installation", INSTALL, instructions["unavailable_reason"])
    spec = read(context, "launch", "/global/config/acp/defaults")[AGENT]
    context.check("launch", spec["command"] == "" and spec.get("args", []) == []
                  and spec.get("env", {}) == {}
                  and read(context, "launch", "/global/config/acp/installed")[AGENT] is False)
    query = "?" + urlencode({"directory": str(context.workspace)})
    # A titled session is no longer a draft in the public source-selection route.
    sid = read(context, "launch", "/session" + query, {})["id"]
    for source in SOURCES:
        caps = read(context, source, f"/acp-model-source/{AGENT}")["model_source_capabilities"]
        context.check(source, [entry for entry in caps if entry["source"] == source] == [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"},
        ])
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = f"coexistence-fixture/{sigit.MODEL}"
        reject(context, source, f"/session/{sid}/acp-model-source" + query,
               UNSUPPORTED_SOURCE,
               {"agent": AGENT, "selection": selection}, "PUT")
    return query


class Loopback(sigit.Handler):
    def do_POST(self):
        if self.path != PROJECTION:
            return super().do_POST()
        if self.headers.get("Authorization") != f"Bearer {self.server.mcp_key}":
            self.send_error(403)
            return
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        method, params = request["method"], request["params"]
        if method == "tools/list" and params == {}:
            self.server.discoveries += 1
            result = {"tools": [{"name": "read_probe", "description": "Read a fixture value",
                                 "inputSchema": {"type": "object", "properties": {}}}]}
        elif (method == "tools/call" and self.server.approved_id is not None and params == {
            "name": "read_probe", "arguments": {},
            "_meta": {"shiju.sigit.toolCallId": self.server.approved_id},
        }):
            self.server.calls.append(self.server.approved_id)
            self.server.approved_id = None
            result = {"content": [{"type": "text", "text": self.server.value}]}
        else:
            self.server.rejected_calls += 1
            self.send_error(403)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}).encode())


class StreamProbe:
    def __init__(self, previous=(), *, hold=False):
        self.reply = "SIGIT_REPLY_" + secrets.token_hex(16)
        self.previous = previous
        self.hold = hold
        self.started = Event()
        self.release = Event()
        self.requests = 0
        self.failure = None

    def response(self, body):
        require(body["model"] == sigit.MODEL and body.get("stream") is True, "unexpected siGit model request")
        history = json.dumps([row["content"] for row in body["messages"] if row["role"] == "assistant"])
        require(all(answer in history for answer in self.previous), "siGit lost assistant history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(20), "siGit cancellation fixture did not release")
        return {"content": self.reply}, "stop"


def stream_turn(context, peer, server, sid, phase, probe):
    server.probe = probe
    result, frames = peer.call("session/prompt", prompt(sid))
    context.check(phase, result["stopReason"] == "end_turn"
                  and probe.reply in "".join(text_updates(frames))
                  and probe.requests == 1 and probe.failure is None)


def prompt(sid):
    return {"sessionId": sid, "prompt": [{"type": "text", "text": "Inspect the fixture resources."}]}


def cancel(context, peer, server, sid, history):
    phase = "cancellation"
    probe = server.probe = StreamProbe(history, hold=True)
    with ThreadPoolExecutor(max_workers=1) as worker:
        pending = worker.submit(peer.call, "session/prompt", prompt(sid))
        try:
            context.check(phase, probe.started.wait(15))
            peer.send("session/cancel", {"sessionId": sid}, notification=True)
            result, _ = pending.result(timeout=10)
            context.check(phase, result["stopReason"] == "cancelled"
                          and probe.requests == 1 and probe.failure is None)
        finally:
            probe.release.set()
    stream_turn(context, peer, server, sid, phase, StreamProbe(history))


def skill_turn(context, peer, server, sid, fixtures, *, mounted=False, rejected=False,
               previous_turns=False):
    probe = server.probe = sigit.Probe(fixtures, mounted, rejected, previous_turns=previous_turns)
    decisions, reads = [], []
    prior_calls = len(server.calls)
    expected_kinds = ("native", "selected") if mounted else ("native",)
    paths = {fixtures["skills"][kind]["path"] / relative
             for kind in expected_kinds for relative in ("SKILL.md", "references/value.txt")}

    def host(frame):
        if "id" not in frame or "method" not in frame:
            return
        method, params = frame["method"], frame["params"]
        require(params["sessionId"] == sid, "siGit callback used the wrong session")
        step, _, arguments, call_id = probe.pending
        if method == "session/request_permission":
            tool = params["toolCall"]
            require(tool["toolCallId"] == call_id and tool["rawInput"] == arguments,
                    "siGit permission did not match the current call")
            decision = "reject_once" if step == "mcp" and rejected else "allow_once"
            if step == "mcp":
                require({option["optionId"] for option in params["options"]} ==
                        {"allow_once", "reject_once"}, "siGit offered reusable MCP approval")
                if not rejected:
                    server.approved_id = call_id
            decisions.append((step, decision))
            result = {"outcome": {"outcome": "selected", "optionId": decision}}
        elif method == "fs/read_text_file":
            path = Path(params["path"])
            require(path in paths and decisions and decisions[-1] == (step, "allow_once"),
                    "siGit read outside approved fixture paths")
            reads.append(path)
            result = {"content": path.read_text()}
        else:
            raise AssertionError("unexpected siGit host callback")
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": result}) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", prompt(sid), on_frame=host)
    expected = [step for kind in expected_kinds for step in (kind, kind + "_read")]
    if mounted:
        expected.append("mcp")
    context.check("mounts", result["stopReason"] == "end_turn"
                  and "COEXISTENCE_DONE" in "".join(text_updates(frames))
                  and probe.failure is None and probe.requests == len(expected) + 1
                  and list(probe.completed) == expected and set(reads) == paths
                  and len(reads) == len(paths))
    context.check("approval", decisions == [(step, "reject_once" if step == "mcp" and rejected
                                              else "allow_once") for step in expected])
    if mounted:
        call_id = probe.completed["mcp"]
        updates = [frame["params"]["update"] for frame in frames if frame.get("method") == "session/update"]
        terminal = [row["status"] for row in updates if row.get("toolCallId") == call_id
                    and row.get("status") in ("completed", "failed")]
        context.check("approval", server.calls[prior_calls:] == ([] if rejected else [call_id])
                      and server.approved_id is None and server.rejected_calls == 0
                      and terminal == ["failed" if rejected else "completed"])


class WriteProbe(sigit.Probe):
    def __init__(self, path):
        super().__init__({}, False, False)
        self.arguments = {"path": str(path), "content": secrets.token_hex(24)}

    def response(self, body):
        require(body["model"] == sigit.MODEL and body.get("stream") is True, "unexpected siGit model request")
        self.requests += 1
        if self.requests == 1:
            tools = {item["function"]["name"]: item["function"] for item in body["tools"]}
            return self.call(tools, "write", "create_file", self.arguments)
        results = [dict(row, tool_use_id=row["tool_call_id"])
                   for row in body["messages"] if row["role"] == "tool"]
        result = correlated_result(results, self.pending[3])
        require(re.search(r"host|reject|denied|failed", str(result["content"]), re.I),
                "siGit did not report the refused write")
        return {"content": "SIGIT_WRITE_DENIED"}, "stop"


def deny_selected_write(context, peer, server, sid, path):
    probe = server.probe = WriteProbe(path)
    decisions = []

    def host(frame):
        if "id" not in frame or "method" not in frame:
            return
        params = frame["params"]
        require(frame["method"] == "session/request_permission" and params["sessionId"] == sid
                and params["toolCall"]["toolCallId"] == probe.pending[3], "unexpected siGit write callback")
        decisions.append("reject_once")
        reply = {"jsonrpc": "2.0", "id": frame["id"], "result": {
            "outcome": {"outcome": "selected", "optionId": "reject_once"},
        }}
        peer.child.stdin.write(json.dumps(reply) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", prompt(sid), on_frame=host)
    context.check("approval", result["stopReason"] == "end_turn"
                  and "SIGIT_WRITE_DENIED" in "".join(text_updates(frames))
                  and decisions == ["reject_once"] and probe.requests == 2 and probe.failure is None)
    context.check("mounts", not path.exists())


def candidate_scenarios(context, root, manifest):
    private = context.root / "candidate-config"
    spec, receipt = sigit.launch(dict(context.env, VIBEWINDOW_CONFIG_DIR=str(private)), candidate=root)
    entry = Path(spec["command"])
    verify_elf(entry, context.architecture)
    context.check("installation", receipt["revision"] == manifest["revision"]
                  and spec["args"] == manifest["args"] and sha256(entry) == receipt["sha256"])

    workspace = context.workspace
    fixtures = {"skills": {
        "native": make_skill(workspace / sigit.NATIVE_DIR, "native"),
        "selected": make_skill(workspace / ".shiju-harness/skills", "selected"),
        "unselected": make_skill(workspace / ".shiju-harness/skills", "unselected"),
    }, "mcp": secrets.token_hex(24)}
    sigit.prepare_workspace(workspace)
    selected = fixtures["skills"]["selected"]["path"]
    attachment = selected / "references/value.txt"
    state = context.root / "candidate-state"
    state.mkdir(mode=0o700)
    view = context.root / "selected-view"
    view.mkdir(mode=0o700)
    link = view / selected.name
    link.symlink_to(selected, target_is_directory=True)

    with loopback(Loopback, key=secrets.token_hex(32), mcp_key=secrets.token_hex(32),
                  calls=[], discoveries=0, approved_id=None, rejected_calls=0,
                  value=fixtures["mcp"]) as server:
        endpoint = f"http://127.0.0.1:{server.server_port}"
        env = dict(context.env, SIGIT_MODEL=sigit.MODEL, SIGIT_CONFIG_DIR=str(state),
                   OPENAI_BASE_URL=endpoint + "/v1", OPENAI_API_KEY=server.key,
                   SIGIT_MCP="off", SIGIT_MANAGED_MCP_TOKEN=server.mcp_key,
                   VW_ACP_LAUNCH_REFERENCE="private-fixture", ONDE_DISABLE_PULSE="1")
        mcp = {"type": "http", "name": "coexistence", "url": endpoint + PROJECTION,
               "headers": [{"name": "Authorization", "value": "Bearer " + server.mcp_key}]}
        empty = {"cwd": str(workspace), "mcpServers": []}
        mounted = dict(empty, mcpServers=[mcp])
        command = [str(entry), *spec["args"]]

        def launch(label, selected_roots):
            return platform_process(command, workspace, dict(
                env, SIGIT_MANAGED_SKILL_DIRS=json.dumps(selected_roots),
            ), context.root / f"sigit-{label}.log")

        def initialize(peer):
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {
                "fs": {"readTextFile": True, "writeTextFile": False}, "terminal": False,
            }})
            context.check("launch", hello["protocolVersion"] == 1
                          and hello["agentInfo"]["version"] == sigit.VERSION
                          and hello["agentCapabilities"]["loadSession"] is True
                          and "fork" in hello["agentCapabilities"]["sessionCapabilities"]
                          and hello["agentCapabilities"]["mcpCapabilities"]["http"] is True)

        with launch("new", []) as peer:
            initialize(peer)
            invalid = {"name": "coexistence", "command": "/usr/bin/false", "args": [], "env": []}
            try:
                peer.call("session/new", dict(empty, mcpServers=[invalid]))
            except AssertionError as error:
                context.rejection("mounts", "accepts only host HTTP projections" in str(error))
            else:
                context.rejection("mounts", False)
            context.check("mounts", server.discoveries == 0)
            sid = peer.call("session/new", empty)[0]["sessionId"]
            first = StreamProbe()
            stream_turn(context, peer, server, sid, "session_model", first)
            second = StreamProbe([first.reply])
            stream_turn(context, peer, server, sid, "continuation", second)
            cancel(context, peer, server, sid, [first.reply, second.reply])
        context.check("cleanup", not owned_session_pids(peer.child.pid))

        with launch("load-selected", [[str(link), str(selected)]]) as peer:
            initialize(peer)
            _, replay = peer.call("session/load", dict(mounted, sessionId=sid))
            context.check("recovery", second.reply in "".join(text_updates(replay)))
            skill_turn(context, peer, server, sid, fixtures, mounted=True)
        context.check("cleanup", not owned_session_pids(peer.child.pid))

        with launch("removed", []) as peer:
            initialize(peer)
            before = server.discoveries
            fork, replay = peer.call("session/fork", dict(empty, sessionId=sid))
            fork_id = fork["sessionId"]
            context.check("recovery", fork_id != sid and second.reply in "".join(text_updates(replay)))
            skill_turn(context, peer, server, fork_id, fixtures, previous_turns=True)
            peer.call("session/load", dict(empty, sessionId=sid))
            skill_turn(context, peer, server, sid, fixtures, previous_turns=True)
            context.check("mounts", server.discoveries == before and len(server.calls) == 1)
        context.check("cleanup", not owned_session_pids(peer.child.pid))

        with launch("reject", [[str(link), str(selected)]]) as peer:
            initialize(peer)
            denied = peer.call("session/new", mounted)[0]["sessionId"]
            skill_turn(context, peer, server, denied, fixtures, mounted=True, rejected=True)
            deny_selected_write(context, peer, server, denied, selected / "fixture-write")
        context.check("cleanup", not owned_session_pids(peer.child.pid))
    context.check("mounts", attachment.read_text() == fixtures["skills"]["selected"]["attachment"])


def run(context):
    outcomes = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    outcomes["installation"]["reason"] = "artifact_unavailable"
    for source in SOURCES:
        outcomes[source]["reason"] = "source_unverified"
    query = check_gateway(context)

    manifest = json.loads((PATCHES / "linux.json").read_text())
    root = sigit.ROOT / "target/acp-linux-evidence" / context.architecture / manifest["revision"]
    if root.exists() or root.is_symlink():
        candidate_scenarios(context, root, manifest)

    context.check("cleanup", read(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    outcomes["cleanup"] = {"status": "passed"}
    return outcomes
