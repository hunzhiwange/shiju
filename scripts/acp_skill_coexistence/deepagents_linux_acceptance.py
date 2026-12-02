"""Check the production DeepAgents v5 route and exercise the private Linux v6 candidate."""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
from threading import Event
from urllib.parse import urlencode

from acp_mount_integration import rpc as fixture_mcp_rpc
from verify_acp_approval import GatewayError
from verify_acp_integration import owned_session_pids, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import deepagents

AGENT = "deepagents"
PROFILE = "acp-deepagents"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PROJECTION = "/shiju-vtcode-mcp/coexistence"
DONE = "COEXISTENCE_DONE"
WORKSPACE_READ_ERROR = "Host file operation failed or was denied"


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def install(context, managed, node_version):
    phase = "installation"
    version = managed["version"]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    destination = runtime / f"{AGENT}-{version}-model-source-v5"
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    context.check(phase, not destination.exists() and get(context, phase, INSTALLED)[AGENT] is False)
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt.get("success") is not True:
            return None
        spec, artifact = deepagents.installed_runtime(destination, managed, managed["files"], 5)
        installed_lock = sha256(destination / "package-lock.json")
        context.check(phase, installed_lock == sha256(deepagents.MANAGED / "deepagents-lock.json"))
        defaults = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, defaults["command"] == spec["command"] and defaults.get("args", []) == []
                       and get(context, phase, INSTALLED)[AGENT] is True)

    guard = destination / "node_modules/deepagents-acp/dist/shiju-guard.mjs"
    original = guard.read_bytes()
    try:
        guard.write_bytes(original + b"\n")
        context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"]
                          and get(context, phase, INSTALLED)[AGENT] is False)
    finally:
        guard.write_bytes(original)
    context.check(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is True)
    context.check(phase, get(context, phase, INSTALLED)[AGENT] is True)
    print(json.dumps({"node_version": node_version, "artifact": artifact, "lock_sha256": installed_lock}))
    return destination, spec


def configure(context, phase, spec, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "acp": {AGENT: spec},
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                          "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "DeepAgents Linux acceptance"})["id"]


def check_sources(context, query, session):
    phase = "session_model"
    capabilities = get(context, phase, f"/acp-model-source/{AGENT}")["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    native = {"source": "cli_local"}
    context.check("cli_local", {**native, "status": "supported"} in capabilities)
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": f"deepagents-fixture/{deepagents.MODEL}",
        }}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    options = get(context, phase, f"/session/{session}/acp-options" + query)
    context.check(phase, options["connected"] is False and not options.get("selected_model"))
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": native}, method="PUT")
    context.check("cli_local", selected["selected_model"] == native)


def request_body(context, session, prompt):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": False, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": prompt}]}


class NativeProbe:
    def __init__(self, prompts, *, hold=None):
        self.prompts = prompts
        self.reply = "DEEPAGENTS_NATIVE_" + secrets.token_hex(16)
        self.streams = 0
        self.failure = None
        self.hold = hold

    def response(self, body):
        require(body.get("model") == deepagents.MODEL, "unexpected DeepAgents native model")
        if body.get("stream"):
            users = [json.dumps(row["content"]) for row in body["messages"] if row["role"] == "user"]
            require(all(any(prompt in user for user in users) for prompt in self.prompts),
                    "DeepAgents native history missing from the streamed model request")
            self.streams += 1
            if self.hold:
                started, release = self.hold
                started.set()
                require(release.wait(25), "DeepAgents gateway cancellation did not release the fixture")
        return {"content": self.reply}, "stop"


def gateway_turn(context, phase, query, body, probe):
    frames = events(context.request(phase, "/chat/stream" + query, body))
    text = "".join(frame["delta"] for frame in frames if frame["type"] == "chat.delta")
    context.effect(phase, probe.streams > 0 and probe.failure is None and probe.reply in text
                   and sum(frame["type"] == "chat.done" for frame in frames) == 1
                   and all(frame["type"] != "chat.error" for frame in frames))


def cancel_gateway_turn(context, query, session, server):
    phase = "cancellation"
    started, release = Event(), Event()
    prompt = "Hold DeepAgents turn " + secrets.token_hex(12)
    probe = server.probe = NativeProbe([prompt], hold=(started, release))
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        flow = pool.submit(context.request, phase, "/chat/stream" + query,
                           request_body(context, session, prompt),
                           extra_headers={"X-VW-Stream-Request-ID": request_id})
        try:
            context.check(phase, started.wait(15))
            receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
            context.check(phase, receipt["cancelled"] is True)
            frames = events(flow.result(timeout=15))
        finally:
            release.set()
    context.effect(phase, probe.failure is None
                   and sum(frame["type"] == "chat.error" and frame.get("error") == "cancelled"
                           for frame in frames) == 1
                   and all(frame["type"] != "chat.done" for frame in frames))


def check_mount_gates(context, query, spec, server, fixtures):
    phase = "mounts"
    with context.mcp_server("stdio", fixtures["attachment"], fixtures["audit"]) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", fixtures["skills"]["selected"]["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure(context, phase, spec, **{kind: [name]})
                probe = server.probe = NativeProbe([])
                session = new_session(context, phase, query)
                body = request_body(context, session, "Try the selected mount.")
                try:
                    frames = events(context.request(phase, "/chat/stream" + query, body))
                except GatewayError as error:
                    rejected = error.status == 400 and reason in str(error)
                else:
                    rejected = (any(frame["type"] == "chat.error" and reason in str(frame.get("error"))
                                    for frame in frames)
                                and all(frame["type"] != "chat.done" for frame in frames))
                context.rejection(phase, rejected and probe.streams == 0 and not fixtures["audit"].exists())
        finally:
            config.unlink()
            configure(context, phase, spec)


class CandidateHandler(deepagents.Handler):
    def do_POST(self):
        if self.path != PROJECTION:
            super().do_POST()
            return
        try:
            require(self.headers.get("Authorization") == "Bearer " + self.server.projection_key,
                    "unexpected projection credential")
            size = int(self.headers["Content-Length"])
            require(0 < size < 65536, "invalid projection request size")
            message = json.loads(self.rfile.read(size))
            require(message["method"] in ("tools/list", "tools/call"), "unexpected projection method")
            if message["method"] == "tools/call":
                identifier = message["params"]["_meta"]["shiju.deepagents.toolCallId"]
                require(self.server.approved.pop(identifier, None) == message["params"]["arguments"],
                        "projection call lacked matching one-time approval")
            result = fixture_mcp_rpc(message, self.server.attachment, self.server.audit, "projection")
        except (AssertionError, KeyError, TypeError, ValueError) as error:
            self.server.probe.failure = str(error)
            self.send_error(403, "projection rejected")
            return
        body = json.dumps(result).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class CandidateProbe(deepagents.Probe):
    def __init__(self, fixtures, mounted, rejected=False, *, operation=None, fresh_session=True, hold=None):
        super().__init__(fixtures, mounted, rejected, fresh_session=fresh_session)
        self.operation = operation
        self.hold = hold

    def response(self, body):
        require(body.get("stream") is True, "candidate did not open a model stream")
        wire = json.dumps(body)
        hidden = self.fixtures["skills"]["unselected"]
        require(hidden["body"] not in wire and hidden["attachment"] not in wire
                and "private host refusal" not in wire, "candidate exposed private file content or host errors")
        message, finish = super().response(body)
        if self.hold:
            started, release = self.hold
            started.set()
            require(release.wait(25), "DeepAgents cancellation did not release the fixture")
        if finish == "stop" and self.operation:
            step, tool, args, expected = self.operation
            if step not in self.completed:
                tools = {row["function"]["name"]: row["function"] for row in body["tools"]}
                return self.call(tools, step, tool, args, expected)
        return message, finish


def reject(peer, method, params, reason):
    try:
        peer.call(method, params)
    except AssertionError as error:
        require(reason in str(error), "unexpected DeepAgents ACP rejection")
    else:
        raise AssertionError("DeepAgents accepted an unsupported selection")


def direct_turn(context, phase, peer, session, server, probe, readable, *, host_file=True):
    server.probe = probe
    decisions, writes = Counter(), []
    allowed_files = {file: file.resolve(strict=True) for file in readable}

    def host(frame):
        if "method" not in frame or "id" not in frame:
            return
        method, params = frame["method"], frame["params"]
        require(params["sessionId"] == session, "DeepAgents host request escaped the session")
        response = {"jsonrpc": "2.0", "id": frame["id"]}
        if method == "session/request_permission":
            step, name, args, identifier, _ = probe.pending
            tool = params["toolCall"]
            require(tool["toolCallId"] == identifier and tool["rawInput"] == args,
                    "DeepAgents approval lost the original tool call")
            deny = step == "mcp" and probe.rejected
            if step == "mcp":
                require(tool["title"] == name, "unexpected projection approval name")
                if not deny:
                    server.approved[identifier] = args
            decisions[(step, deny)] += 1
            response["result"] = {"outcome": {"outcome": "selected",
                                             "optionId": "reject-once" if deny else "allow-once"}}
        elif method == "fs/read_text_file":
            path = Path(params["path"])
            if path in allowed_files and path.resolve() == allowed_files[path]:
                response["result"] = {"content": path.read_text()}
            else:
                response["error"] = {"code": -32000, "message": "private host refusal"}
        elif method == "fs/write_text_file":
            require(probe.pending[1] == "write_file" and params["path"] == probe.pending[2]["file_path"],
                    "unexpected DeepAgents host write")
            writes.append(params["path"])
            if host_file:
                require(Path(params["path"]).parent == context.workspace, "write escaped fixture workspace")
                Path(params["path"]).write_text(params["content"])
                response["result"] = {}
            else:
                response["error"] = {"code": -32000, "message": "private host refusal"}
        else:
            raise AssertionError("unexpected DeepAgents host RPC")
        peer.child.stdin.write(json.dumps(response) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": "Run fixture " + secrets.token_hex(10)}],
    }, on_frame=host)
    if probe.hold:
        context.check(phase, result["stopReason"] == "cancelled" and not decisions
                      and not writes and probe.failure is None)
        return decisions, writes, frames
    context.check(phase, result["stopReason"] == "end_turn" and DONE in "".join(text_updates(frames))
                  and probe.failure is None and probe.requests > len(probe.completed))
    return decisions, writes, frames


def candidate(context, destination, managed, fixtures):
    linux = json.loads((deepagents.PATCHES / "linux-contract.json").read_text())
    context.check("installation", linux["version"] == managed["version"] and linux["revision"] == 6)
    runtime = context.root / "candidate"
    require(not runtime.exists(), "DeepAgents candidate must start in private storage")
    shutil.copytree(destination, runtime, symlinks=True)
    package = runtime / "node_modules/deepagents-acp"
    subprocess.run([sys.executable, "-I", str(deepagents.PATCHES / "apply-linux.py"), str(package)],
                   env=context.env, check=True, capture_output=True, timeout=30)
    spec, artifact = deepagents.installed_runtime(runtime, managed, linux["files"], linux["revision"])
    print(json.dumps({"candidate_artifact": artifact}))
    context.check("launch", spec["command"] != get(context, "launch", DEFAULTS)[AGENT]["command"])

    skills = fixtures["skills"]
    native, selected = (skills[kind]["path"] for kind in ("native", "selected"))
    view = context.root / "skill-view"
    view.mkdir(mode=0o700)
    mount = view / selected.name
    mount.symlink_to(selected, target_is_directory=True)
    descriptions = {"version": 1, "skills": [{"name": mount.name, "path": str(mount)}]}
    selected_meta = {"shiju.skillMounts": descriptions}
    readable = [root / item for root in (native, mount) for item in ("SKILL.md", "references/value.txt")]
    empty = {"cwd": str(context.workspace), "mcpServers": []}
    initialize = {"protocolVersion": 1, "clientCapabilities": {
        "fs": {"readTextFile": True, "writeTextFile": True},
    }}
    with model_server(CandidateHandler, secrets.token_hex(32)) as server:
        server.probe = CandidateProbe(fixtures, False)
        server.projection_key = secrets.token_hex(32)
        server.approved = {}
        server.attachment, server.audit = fixtures["attachment"], fixtures["audit"]
        base = f"http://127.0.0.1:{server.server_port}"
        env = dict(context.env, OPENAI_BASE_URL=base + "/v1", OPENAI_API_KEY=server.key,
                   LANGSMITH_TRACING="false", VW_ACP_LAUNCH_REFERENCE=secrets.token_hex(32))
        command = [spec["command"], "--model", f"openai:{deepagents.MODEL}", "--workspace", str(context.workspace)]
        projection = {"type": "http", "name": "coexistence", "url": base + PROJECTION,
                      "headers": [{"name": "Authorization", "value": "Bearer " + server.projection_key}]}
        mounted = {**empty, "_meta": selected_meta, "mcpServers": [projection]}
        wrong_projection = {**mounted, "mcpServers": [{**projection, "url": projection["url"] + "?override=1"}]}
        stdio = {**empty, "mcpServers": [{"type": "stdio", "name": "coexistence",
                                        "command": "/usr/bin/false", "args": [], "env": []}]}

        with platform_process(command, context.workspace, env, context.root / "candidate-mounted.log") as peer:
            hello, _ = peer.call("initialize", initialize)
            context.check("launch", hello["protocolVersion"] == 1
                          and hello["agentCapabilities"]["loadSession"] is True)
            reject(peer, "session/new", stdio, "Invalid DeepAgents host MCP selection")
            reject(peer, "session/new", wrong_projection, "Invalid DeepAgents host MCP selection")
            session = peer.call("session/new", mounted)[0]["sessionId"]
            probe = CandidateProbe(fixtures, True)
            decisions, _, frames = direct_turn(context, "approval", peer, session, server, probe, readable)
            completed = [row["params"]["update"] for row in frames if row.get("method") == "session/update"]
            context.check("approval", decisions[("mcp", False)] == 1 and not server.approved
                          and fixtures["audit"].read_text().splitlines() == ["projection"]
                          and any(row.get("toolCallId") == probe.completed["mcp"]
                                  and row.get("status") == "completed" for row in completed)
                          and {"selected", "selected_read", "native", "native_read"} <= probe.completed.keys())

            load = {**mounted, "sessionId": session}
            reject(peer, "session/load", {**load, "cwd": str(context.root)}, "workspace differs")
            reject(peer, "session/load", {**load, "_meta": {}}, "skill selection differs")
            reject(peer, "session/load", {**load, "mcpServers": []}, "MCP selection differs")
            reject(peer, "session/load", {**load, "mcpServers": [dict(projection, headers=[{
                "name": "Authorization", "value": "Bearer " + secrets.token_hex(32),
            }])]}, "MCP selection differs")
            _, replay = peer.call("session/load", load)
            context.check("recovery", DONE in "".join(text_updates(replay)))
            probe = CandidateProbe(fixtures, True, rejected=True, fresh_session=False)
            decisions, _, frames = direct_turn(context, "continuation", peer, session, server, probe, readable)
            updates = [row["params"]["update"] for row in frames if row.get("method") == "session/update"]
            context.rejection("approval", decisions[("mcp", True)] == 1 and not server.approved
                              and any(row.get("toolCallId") == probe.completed["mcp"]
                                      and row.get("status") == "failed" for row in updates)
                              and fixtures["audit"].read_text().splitlines() == ["projection"])
        context.check("cleanup", not owned_session_pids(peer.child.pid))

        with platform_process(command, context.workspace, env, context.root / "candidate-empty.log") as peer:
            peer.call("initialize", initialize)
            session = peer.call("session/new", empty)[0]["sessionId"]
            secret = skills["unselected"]["path"] / "references/value.txt"
            denied_read = ("unselected_read", "read_file", {"file_path": str(secret), "offset": 0, "limit": 100},
                           WORKSPACE_READ_ERROR)
            probe = CandidateProbe(fixtures, False, operation=denied_read)
            direct_turn(context, "mounts", peer, session, server, probe, readable[:2])
            context.rejection("mounts", "unselected_read" in probe.completed
                              and fixtures["audit"].read_text().splitlines() == ["projection"])
            started, release = Event(), Event()
            probe = CandidateProbe(fixtures, False, fresh_session=False, hold=(started, release))
            with ThreadPoolExecutor(max_workers=1) as pool:
                turn = pool.submit(direct_turn, context, "cancellation", peer, session, server,
                                   probe, readable[:2])
                try:
                    context.check("cancellation", started.wait(15))
                    peer.send("session/cancel", {"sessionId": session}, notification=True)
                    turn.result(timeout=15)
                finally:
                    release.set()
            direct_turn(context, "cancellation", peer, session, server,
                        CandidateProbe(fixtures, False, fresh_session=False), readable[:2])

            for allow in (False, True):
                file = context.workspace / ("approved.txt" if allow else "denied.txt")
                marker = secrets.token_hex(16)
                write = ("write", "write_file", {"file_path": str(file), "content": marker},
                         None if allow else WORKSPACE_READ_ERROR)
                probe = CandidateProbe(fixtures, False, operation=write, fresh_session=False)
                decisions, writes, _ = direct_turn(context, "approval", peer, session, server, probe,
                                                   readable[:2], host_file=allow)
                context.check("approval", decisions[("write", False)] == 1 and writes == [str(file)]
                              and (file.read_text() == marker if allow else not file.exists()))
        context.check("cleanup", not owned_session_pids(peer.child.pid))


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    path = context.env["PATH"]
    node = shutil.which("node", path=path)
    if node is None or any(shutil.which(tool, path=path) is None for tool in ("npm", "python3")):
        result["installation"]["reason"] = "runtime_unavailable"
        return result
    verify_elf(Path(node).resolve(strict=True), context.architecture)
    version = subprocess.run([node, "--version"], env=context.env, capture_output=True,
                             timeout=10, text=True)
    node_version = version.stdout.strip()
    major = node_version.removeprefix("v").partition(".")[0]
    if version.returncode != 0 or not major.isdecimal() or int(major) < 22:
        result["installation"]["reason"] = "runtime_unavailable"
        return result
    managed = json.loads((deepagents.MANAGED / "contracts.json").read_text())[AGENT]
    installed = install(context, managed, node_version)
    if installed is None:
        result["installation"]["reason"] = "artifact_unavailable"
        return result
    destination, spec = installed
    result["installation"] = {"status": "passed"}

    attachment = context.root / "mcp-attachment"
    attachment.write_text(secrets.token_hex(24))
    sources = context.workspace / ".shiju-harness/skills"
    fixtures = {"skills": {"native": make_skill(context.workspace / deepagents.NATIVE_DIR, "native"),
                           "selected": make_skill(sources, "selected"), "unselected": make_skill(sources, "unselected")},
                "mcp": attachment.read_text(), "attachment": attachment, "audit": context.root / "mcp-audit"}
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(deepagents.Handler, secrets.token_hex(32)) as server:
        native = {**spec, "args": ["--model", f"openai:{deepagents.MODEL}"],
                  "env": {"OPENAI_BASE_URL": f"http://127.0.0.1:{server.server_port}/v1",
                          "OPENAI_API_KEY": server.key, "LANGSMITH_TRACING": "false"}}
        configure(context, "launch", native)
        sid = new_session(context, "launch", query)
        check_sources(context, query, sid)
        first = "First DeepAgents turn " + secrets.token_hex(12)
        probe = server.probe = NativeProbe([first])
        gateway_turn(context, "cli_local", query, request_body(context, sid, first), probe)
        options = get(context, "cli_local", f"/session/{sid}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        binding = get(context, "launch", f"/session/{sid}/ui/summary" + query)["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT)
        result["launch"] = {"status": "passed"}
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        followup = "Follow-up DeepAgents turn " + secrets.token_hex(12)
        probe = server.probe = NativeProbe([first, followup])
        gateway_turn(context, "continuation", query, request_body(context, sid, followup), probe)
        result["continuation"] = {"status": "passed"}

        cancel_gateway_turn(context, query, sid, server)
        after_cancel = "Continue after cancellation " + secrets.token_hex(12)
        probe = server.probe = NativeProbe([first, after_cancel])
        gateway_turn(context, "cancellation", query, request_body(context, sid, after_cancel), probe)
        result["cancellation"] = {"status": "passed"}

        context.start_gateway()
        options = get(context, "recovery", f"/session/{sid}/acp-options" + query)
        context.check("recovery", options["selected_model"] == {"source": "cli_local"})
        resumed = "Continue after gateway restart " + secrets.token_hex(12)
        probe = server.probe = NativeProbe([first, after_cancel, resumed])
        gateway_turn(context, "recovery", query, request_body(context, sid, resumed), probe)
        result["recovery"] = {"status": "passed"}
        check_mount_gates(context, query, native, server, fixtures)

    candidate(context, destination, managed, fixtures)
    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
