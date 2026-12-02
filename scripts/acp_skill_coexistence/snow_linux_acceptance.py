"""Check Snow's fixed Linux runtime, native gateway path and gated MCP candidate."""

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
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import make_skill, model_server

from . import snow, snow_linux

AGENT = "snow"
PROFILE = "acp-snow"
INSTALL = "/desktop/acp-install/snow"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}


def get(context, phase, route, body=None, method=None):
    return json.loads(context.request(phase, route, body, method=method))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, body, reason, method=None):
    try:
        rows = events(context.request(phase, route, body, method=method))
    except GatewayError as error:
        denied = error.status == 400 and reason in str(error)
    else:
        denied = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                  and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, denied)


def install(context):
    phase = "installation"
    pin = json.loads((ROOT / "patches/acp-model-source/snow/linux.json").read_text())
    helper = pin["ripgrep"][context.architecture]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / snow_linux.REVISION
    command = runtime / "node_modules/.bin/snow"
    entry = runtime / "node_modules/snow-ai/bundle/cli.mjs"
    context.check(phase, get(context, phase, INSTALL)["supported"] is True
                  and not runtime.exists() and get(context, phase, INSTALLED)[AGENT] is False)
    if not all(shutil.which(tool, path=context.env["PATH"]) for tool in ("node", "npm", "python3")):
        return None, "runtime_unavailable"
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, "artifact_unavailable"
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(command) and spec["args"] == ["--acp"]
                      and command.resolve(strict=True) == entry
                      and get(context, phase, INSTALLED)[AGENT] is True)
    helper_binary = runtime / "node_modules" / helper["package"] / "bin/rg"
    verify_elf(helper_binary, context.architecture)
    context.effect(phase, sha256(entry) == pin["patched"] and sha256(helper_binary) == helper["sha256"]
                   and sha256(entry.with_name("shiju-mcp.mjs")) == pin["projection_sha256"])

    projection = entry.with_name("shiju-mcp.mjs")
    original = projection.read_bytes()
    try:
        projection.write_bytes(original + b"\n")
        context.rejection(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == ""
                          and get(context, phase, INSTALLED)[AGENT] is False)
    finally:
        projection.write_bytes(original)
    context.check(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(command))
    return command, None


def configure(context, skills=(), mcp=()):
    defaults = {kind: {"mode": "fixed", "value": names} for kind, names in (("skills", skills), ("mcp", mcp))}
    context.request("launch", "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT}, "defaults": defaults}},
    }, method="PATCH")


def session(context, phase, query, *, grant=False):
    sid = get(context, phase, "/session" + query, {"title": "Snow Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{sid}/full-access" + query, True, "PUT") is True)
    return sid


def body(context, sid, prompt, *, grant=True):
    return {"session_id": sid, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": grant},
            "messages": [{"role": "user", "content": prompt}]}


def check_gates(context, query):
    sid = session(context, "approval", query)
    source_route = f"/session/{sid}/acp-model-source" + query
    capabilities = get(context, "session_model", "/acp-model-source/snow")["model_source_capabilities"]
    context.rejection("session_model", {"source": "session_model", "status": "unsupported",
                                       "reason": "unsupported_cli"} in capabilities)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)
    reject(context, "session_model", source_route, {"agent": AGENT, "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", "PUT")
    selected = get(context, "cli_local", source_route, {"agent": AGENT, "selection": {"source": "cli_local"}}, "PUT")
    context.check("cli_local", selected["selected_model"] == {"source": "cli_local"})

    stream = "/chat/stream" + query
    reject(context, "approval", stream, body(context, sid, "Test Snow native access", grant=False),
           "requires a current full access grant for native tools")
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    attachment, audit = context.root / "gated-mcp-value", context.root / "gated-mcp-audit"
    attachment.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", attachment, audit) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            configure(context, skills=[skill["name"]])
            sid = session(context, "mounts", query, grant=True)
            reject(context, "mounts", stream, body(context, sid, "Test Snow skill gating"),
                   "no verified Linux skill directory mount")
            configure(context, mcp=[mcp["name"]])
            sid = session(context, "mounts", query, grant=True)
            reject(context, "mounts", stream, body(context, sid, "Test Snow MCP gating"),
                   "no verified Linux session MCP launch")
        finally:
            config.unlink()
            configure(context)
    context.check("mounts", not audit.exists())


class NativeProbe:
    def __init__(self, history=(), *, cancel=False):
        self.prompt = "Snow Linux fixture " + secrets.token_hex(16)
        self.answer = "SNOW_ACK_" + secrets.token_hex(16)
        self.history = history
        self.history_seen = False
        self.failure = None
        self.requests = 0
        self.cancel = cancel
        self.started = Event()
        self.release = Event()

    def response(self, payload):
        require(payload["model"] == snow.MODEL and payload.get("stream") is True, "wrong Snow model request")
        assistant = json.dumps([row["content"] for row in payload["messages"] if row["role"] == "assistant"])
        users = json.dumps([row["content"] for row in payload["messages"] if row["role"] == "user"])
        require(self.prompt in users, "Snow prompt did not reach the model")
        self.requests += 1
        self.history_seen = all(previous in assistant for previous in self.history)
        self.started.set()
        if self.cancel:
            require(self.release.wait(40), "Snow cancel fixture was not released")
        return {"content": self.answer}, "stop"


def turn(context, phase, query, sid, model, history=(), *, cancel=False):
    probe = model.probe = NativeProbe(history, cancel=cancel)
    route, payload = "/chat/stream" + query, body(context, sid, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, payload,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, "POST")
                context.check(phase, receipt["cancelled"] is True)
                rows = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, route, payload))
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, probe.answer in answer and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, probe.failure is None and probe.requests == 1)
    if phase != "recovery":
        context.check(phase, probe.history_seen)
    return probe


def running_adapter(command):
    expected = {os.fsencode(command), os.fsencode(command.resolve())}
    for path in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            arguments = path.read_bytes().split(b"\0")
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
        if b"--acp" in arguments and expected.intersection(arguments):
            return True
    return False


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    command, gap = install(context)
    if gap:
        result["installation"]["reason"] = gap
        return result
    result["installation"] = PASSED
    query = "?" + urlencode({"directory": str(context.workspace)})

    with model_server(snow.Handler, secrets.token_hex(24)) as model:
        private = context.root / "snow-native-config"
        private.mkdir(mode=0o700)
        snow_linux.write_config(private, model)
        context.env.update(SNOW_CONFIG_DIR=str(private), NO_PROXY="127.0.0.1")
        context.start_gateway()
        configure(context)
        model.probe = NativeProbe()
        check_gates(context, query)
        context.check("approval", model.probe.requests == 0 and model.probe.failure is None
                      and get(context, "approval", "/permission" + query) == [])
        context.check("launch", get(context, "launch", DEFAULTS)[AGENT]["command"] == str(command))
        with platform_process([str(command), "--acp"], context.workspace, context.env,
                              context.root / "snow-acp.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1 and hello["agentInfo"]["version"] == "0.9.14")

        sid = session(context, "launch", query, grant=True)
        first = turn(context, "cli_local", query, sid, model).answer
        binding = get(context, "launch", f"/session/{sid}/ui/summary" + query)["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT)
        result["launch"] = PASSED
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        second = turn(context, "continuation", query, sid, model, [first]).answer
        result["continuation"] = PASSED
        turn(context, "cancellation", query, sid, model, [first, second], cancel=True)
        last = turn(context, "cancellation", query, sid, model, [first, second]).answer
        result["cancellation"] = PASSED

        context.close_gateway()
        context.check("recovery", not running_adapter(command))
        context.start_gateway()
        context.check("recovery", get(context, "recovery", DEFAULTS)[AGENT]["command"] == str(command))
        if turn(context, "recovery", query, sid, model, [first, second, last]).history_seen:
            result["recovery"] = PASSED

    # The fixture checks the vendor-side boundary independently. It cannot
    # establish production gateway capability and leaves mounts/approval blocked.
    snow_linux.verify_projection(command, context.root, context.env)
    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not running_adapter(command))
    result["cleanup"] = PASSED
    return result
