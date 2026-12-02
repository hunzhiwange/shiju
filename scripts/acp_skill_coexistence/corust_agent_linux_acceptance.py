"""Exercise the fixed native Corust release and its production Linux gates."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import shutil
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require
from verify_acp_linux_backend import sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import interactive_turn, make_skill, model_server

from . import corust_agent as corust

AGENT = "corust-agent"
PROFILE = "acp-corust-agent"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
MANIFEST = ROOT / "patches/acp-model-source/corust-agent/linux-x64.json"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def request_json(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def rejected(context, phase, route, body, message, *, method=None, stream=False):
    try:
        response = context.request(phase, route, body, method=method)
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and message in str(error))
    else:
        frames = events(response) if stream else []
        context.rejection(phase, any(frame["type"] == "chat.error"
                                    and message in str(frame.get("error")) for frame in frames)
                          and all(frame["type"] != "chat.done" for frame in frames))


def new_session(context, phase, query):
    return request_json(context, phase, "/session" + query, {"title": "Corust Linux acceptance"})["id"]


def check_sources(context, query, session):
    phase = "session_model"
    sources = request_json(context, phase, "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check(phase, {"source": "session_model", "status": "unsupported",
                          "reason": "unsupported_cli"} in sources)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    rejected(context, phase, route, {"agent": AGENT, "selection": {"source": phase}},
             "no verified entry point for the selected model source", method="PUT")
    selected = request_json(context, "cli_local", route,
                            {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", selected["selected_model"] == {"source": "cli_local"})


def install(context):
    phase = "installation"
    manifest = json.loads(MANIFEST.read_text())
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    entry = runtime / f"{AGENT}-{manifest['version']}-linux-x64-native" / manifest["bin"]
    context.check(phase, not entry.exists())
    instructions = request_json(context, phase, INSTALL)
    if context.architecture == "aarch64":
        context.check(phase, instructions["supported"] is False)
        rejected(context, phase, INSTALL + "?report=true", {}, "暂无受审 ACP 托管制品", method="POST")
        context.check(phase, not entry.exists())
        return None, blocked("artifact_unavailable")

    context.check(phase, manifest["target"] == f"{context.architecture}-unknown-linux-gnu")
    context.check(phase, instructions["supported"] is True)
    libc = os.confstr("CS_GNU_LIBC_VERSION").split()[1]
    if (tuple(map(int, libc.split("."))) < tuple(map(int, manifest["minimum_glibc"].split(".")))
            or any(shutil.which(program, path=context.env["PATH"]) is None
                   for program in ("curl", "python3"))):
        return None, blocked("runtime_unavailable")
    for _ in range(2):
        receipt = request_json(context, phase, INSTALL + "?report=true", method="POST")
        if receipt["success"] is not True:
            context.check(phase, not entry.exists())
            return None, blocked("artifact_unavailable")
        spec = request_json(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry)
                      and spec.get("args", []) == [] and not spec.get("env"))
        context.check(phase, entry.resolve(strict=True) == entry)
        verify_elf(entry, context.architecture)
        context.effect(phase, sha256(entry) == manifest["files"][entry.name])

    # Put back the original inode even if the gateway incorrectly accepts the tampered entry.
    original = entry.with_name(entry.name + ".fixture-original")
    entry.rename(original)
    try:
        entry.write_bytes(b"invalid Corust executable")
        entry.chmod(0o700)
        context.rejection(phase, not request_json(context, phase, DEFAULTS)[AGENT]["command"])
    finally:
        original.replace(entry)
    return entry, {"status": "passed"}


class NativeHandler(corust.Handler):
    CHAT_PATH = "/v1/onerouter/chat/completions"

    def do_GET(self):
        if (self.path != "/v1/onerouter/models"
                or self.headers.get("Authorization") != "Bearer " + self.server.key):
            self.send_error(403)
            return
        model = {"id": corust.MODEL, "internal_id": corust.MODEL, "display_name": corust.MODEL}
        body = json.dumps({"provider": "onerouter", "models": [model]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class NativeProbe(corust.Probe):
    def __init__(self, *, previous=None, paused=False, path=None, denied=False):
        super().__init__({}, mounted=False, rejected=denied)
        self.prompt = "Corust fixture " + secrets.token_hex(16)
        self.reply = "CORUST_ACK_" + secrets.token_hex(16)
        self.previous = previous
        self.paused = paused
        self.path = path
        self.started = Event()
        self.release = Event()

    def response(self, body):
        require(body.get("model") == corust.MODEL and body.get("stream") is True,
                "unexpected Corust native model request")
        messages = body["messages"]
        require(any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                    for row in messages), "missing Corust fixture prompt")
        if self.previous:
            require(any(row["role"] == "assistant" and self.previous in json.dumps(row["content"])
                        for row in messages), "missing Corust conversation history")
        self.requests += 1
        self.started.set()
        if self.paused:
            self.release.wait(20)
        if self.path is not None:
            if self.pending is None:
                tools = {row["function"]["name"]: row["function"] for row in body["tools"]}
                return self.read(tools, "native_read", self.path)
            _, call_id, _ = self.pending
            results = [row for row in messages if row.get("role") == "tool"
                       and row.get("tool_call_id") == call_id]
            require(len(results) == 1, "missing correlated Corust native read result")
            contains_marker = self.path.read_text() in json.dumps(results[0]["content"])
            require(contains_marker != self.rejected, "unexpected Corust native read result")
            self.completed["native_read"] = call_id
        return {"content": self.reply}, "stop"


def native_environment(context, server):
    state = context.home / "corust-fixture"
    config = state / "config"
    config.mkdir(parents=True, mode=0o700)
    state.chmod(0o700)
    url = f"http://127.0.0.1:{server.server_port}"
    base = {
        "version": corust.VERSION, "llm": {"model": corust.MODEL, "max_tokens": 4096},
        "gateway": {"url": url, "timeout_secs": 30}, "tools": {"max_file_size": 1048576},
        "log": {"log_dir": str(state / "logs"), "log_level": "off", "display_in_frontend": False},
        "rag_config": {"url": url + "/"}, "evaluation": {}, "scenario": "general",
        "prompts": {}, "code_quality_mode": "restrict",
    }
    (config / "base.yaml").write_text(json.dumps(base))
    (config / "workspace-settings.yaml").write_text(json.dumps({
        "workspace_models": {str(context.workspace): corust.MODEL},
    }))
    context.env.update(CORUST_HOME=str(state), CORUST_API_KEY=server.key, NO_PROXY="127.0.0.1,localhost")


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def verify_turn(context, phase, stream, probe):
    frames = events(stream)
    reply = "".join(frame["delta"] for frame in frames if frame["type"] == "chat.delta")
    context.check(phase, probe.requests > 0 and probe.failure is None)
    context.effect(phase, probe.reply in reply and sum(frame["type"] == "chat.done" for frame in frames) == 1
                   and all(frame["type"] != "chat.error" for frame in frames))


def turn(context, phase, query, body, server, previous=None, *, cancel=False):
    probe = server.probe = NativeProbe(previous=previous, paused=cancel)
    request = {**body, "messages": [{"role": "user", "content": probe.prompt}]}
    route = "/chat/stream" + query
    if not cancel:
        verify_turn(context, phase, context.request(phase, route, request), probe)
        return probe.reply

    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        future = pool.submit(context.request, phase, route, request,
                             extra_headers={"X-VW-Stream-Request-ID": request_id})
        try:
            context.check(phase, probe.started.wait(15))
            receipt = request_json(context, phase, f"/chat/stream/{request_id}/stop" + query, {},
                                   method="POST")
            context.check(phase, receipt["cancelled"] is True)
            frames = events(future.result(timeout=15))
        finally:
            probe.release.set()
    context.effect(phase, sum(frame["type"] == "chat.error" and frame.get("error") == "cancelled"
                              for frame in frames) == 1
                   and all(frame["type"] != "chat.done" for frame in frames))


def configure_profile(context, phase, **selected):
    defaults = {kind: {"mode": "fixed", "value": selected.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def check_mount_gates(context, query, body, server):
    phase = "mounts"
    marker = context.root / "mcp-marker"
    marker.write_text(secrets.token_hex(16))
    audit = context.root / "mcp-audit"
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    with context.mcp_server("stdio", marker, audit) as mcp:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [mcp]}))
        for kind, name, message in (
            ("skills", skill["name"], "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            configure_profile(context, phase, **{kind: [name]})
            probe = server.probe = NativeProbe()
            request = {**body, "session_id": new_session(context, phase, query),
                       "messages": [{"role": "user", "content": probe.prompt}]}
            rejected(context, phase, "/chat/stream" + query, request, message, stream=True)
            context.check(phase, probe.requests == 0 and probe.failure is None and not audit.exists())


def check_approval(context, query, body, server):
    phase = "approval"
    path = context.workspace / "corust-read.txt"
    path.write_text(secrets.token_hex(24))
    for denied in (False, True):
        probe = server.probe = NativeProbe(path=path, denied=denied)
        request = {**body, "session_id": new_session(context, phase, query),
                   "messages": [{"role": "user", "content": probe.prompt}]}
        stream, unexpected, decisions, _ = interactive_turn(
            context.gateway_url, query, request, probe, False,
            native_read_decision="reject" if denied else None,
        )
        expected = "native_read:reject" if denied else "native_read"
        context.check(phase, not unexpected and decisions == [expected]
                      and "native_read" in probe.completed)
        verify_turn(context, phase, stream, probe)
        if denied:
            context.rejection(phase, True)


def run(context):
    results = {phase: blocked("capability_unverified") for phase in (
        "installation", "launch", "cli_local", "session_model", "continuation",
        "cancellation", "recovery", "mounts", "approval", "cleanup",
    )}
    results["session_model"] = blocked("source_unverified")
    query = "?" + urlencode({"directory": str(context.workspace)})
    session = new_session(context, "launch", query)
    check_sources(context, query, session)
    entry, results["installation"] = install(context)
    if entry is None:
        results["launch"] = blocked(results["installation"]["reason"])
        results["cli_local"] = blocked(results["installation"]["reason"])
        context.request("cleanup", f"/session/{session}" + query)
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        results["cleanup"] = {"status": "passed"}
        return results

    with model_server(NativeHandler, secrets.token_hex(24)) as server:
        server.probe = NativeProbe()
        native_environment(context, server)
        with platform_process([str(entry)], context.workspace, context.env,
                              context.root / "corust-native.log") as peer:
            initialized, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", initialized["protocolVersion"] == 1)
            created, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
            context.check("launch", bool(created["sessionId"]))

        context.start_gateway()
        spec = request_json(context, "launch", DEFAULTS)[AGENT]
        context.check("launch", spec["command"] == str(entry)
                      and spec.get("args", []) == [] and not spec.get("env"))
        configure_profile(context, "launch")
        body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)}}
        previous = turn(context, "cli_local", query, body, server)
        options = request_json(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        results["cli_local"] = {"status": "passed", "upstream": "loopback"}

        binding = request_json(context, "launch", f"/session/{session}/ui/summary" + query)["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT)
        results["launch"] = {"status": "passed"}

        previous = turn(context, "continuation", query, body, server, previous)
        results["continuation"] = {"status": "passed"}
        turn(context, "cancellation", query, body, server, previous, cancel=True)
        previous = turn(context, "cancellation", query, body, server, previous)
        results["cancellation"] = {"status": "passed"}

        context.start_gateway()
        turn(context, "recovery", query, body, server, previous)
        results["recovery"] = {"status": "passed"}
        check_mount_gates(context, query, body, server)
        configure_profile(context, "approval")
        (context.workspace / ".vwacprc.json").unlink()
        check_approval(context, query, body, server)
        results["approval"] = {"status": "passed"}

        context.check("cleanup", request_json(context, "cleanup", "/permission" + query) == [])
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        results["cleanup"] = {"status": "passed"}
    return results
