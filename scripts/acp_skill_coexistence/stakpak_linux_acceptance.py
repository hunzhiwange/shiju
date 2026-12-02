"""Exercise the fixed Stakpak CLI and the production Linux gateway gates."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import correlated_result, stakpak

AGENT = "stakpak"
PROFILE = "acp-stakpak"
INSTALL = "/desktop/acp-install/stakpak"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PATCHES = stakpak.ROOT / "patches/acp-model-source/stakpak"


def read(context, phase, route, body=None, method=None):
    return json.loads(context.request(phase, route, body, method))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, reason, body, method=None):
    try:
        stream = context.request(phase, route, body, method)
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        rows = events(stream)
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                        for row in rows) and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def install(context, runtime):
    phase = "installation"
    contract = json.loads((PATCHES / "linux-cli.json").read_text())
    target = contract["targets"][context.architecture]
    entry = runtime / contract["directory"] / contract["entry"]
    context.check(phase, contract["version"] == stakpak.VERSION
                  and read(context, phase, INSTALL)["supported"] is True
                  and read(context, phase, INSTALLED)[AGENT] is False and not entry.exists())
    if not Path("/usr/bin/curl").is_file() or not shutil.which("python3", path=context.env["PATH"]):
        return None, {"status": "blocked", "reason": "runtime_unavailable"}
    for _ in range(2):
        if not read(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, {"status": "blocked", "reason": "artifact_unavailable"}
        spec = read(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == contract["args"]
                       and read(context, phase, INSTALLED)[AGENT] is True)
    verify_elf(entry, context.architecture)
    context.check(phase, not entry.is_symlink() and sha256(entry) == target["executable_sha256"])

    # Alter one byte past the ELF header and restore the exact bytes after the gate check.
    with entry.open("r+b") as stream:
        stream.seek(-1, 2)
        original = stream.read(1)
        try:
            stream.seek(-1, 2)
            stream.write(bytes([original[0] ^ 1]))
            stream.flush()
            context.rejection(phase, not read(context, phase, DEFAULTS)[AGENT]["command"]
                              and read(context, phase, INSTALLED)[AGENT] is False)
        finally:
            stream.seek(-1, 2)
            stream.write(original)
    context.effect(phase, sha256(entry) == target["executable_sha256"]
                   and read(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, {"status": "passed"}


class Model:
    def __init__(self, history=(), *, hold=False, resource=None):
        self.prompt = "Stakpak fixture " + secrets.token_hex(16)
        self.reply = "STAKPAK_REPLY_" + secrets.token_hex(16)
        self.history = history
        self.hold = hold
        self.resource = resource
        self.tool = stakpak.Probe({}, False, False) if resource is not None else None
        self.started = Event()
        self.release = Event()
        self.requests = 0
        self.matched = 0
        self.history_preserved = False
        self.failure = None

    def response(self, body):
        self.requests += 1
        users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
        if self.prompt not in users:
            return {"content": "Stakpak fixture session"}, "stop"
        require(body["model"] == stakpak.MODEL and body.get("stream") is True,
                "Stakpak used a different native model or transport")
        assistant = json.dumps([row["content"] for row in body["messages"] if row["role"] == "assistant"])
        self.history_preserved = all(prompt in users and reply in assistant
                                     for prompt, reply in self.history)
        self.matched += 1
        if self.tool is not None:
            path, expected = self.resource
            if self.tool.pending is None:
                tools = {item["function"]["name"]: item["function"] for item in body["tools"]}
                return self.tool.call(tools, "native_read", stakpak.VIEW_TOOL, {"path": str(path)})
            call_id = self.tool.pending[3]
            results = [dict(row, tool_use_id=row["tool_call_id"])
                       for row in body["messages"] if row["role"] == "tool"]
            require(expected in str(correlated_result(results, call_id)["content"]),
                    "Stakpak did not return the read result on the original model call ID")
        return {"content": self.reply}, "stop"


class Handler(stakpak.Handler):
    def chunk(self, model, delta, finish):
        probe = self.server.probe
        if probe.hold and delta.get("content") == probe.reply:
            super().chunk(model, delta, finish)
            self.wfile.flush()
            probe.started.set()
            probe.release.wait(40)
        else:
            super().chunk(model, delta, finish)


def configure(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def grant(context, phase, query, sid, allowed):
    result = read(context, phase, f"/session/{sid}/full-access" + query, allowed, "PUT")
    context.check(phase, result is allowed)


def new_session(context, phase, query, allowed=False):
    sid = read(context, phase, "/session" + query, {"title": "Stakpak Linux acceptance"})["id"]
    if allowed:
        grant(context, phase, query, sid, True)
    return sid


def chat(context, sid, prompt, allowed=True):
    return {"session_id": sid, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": allowed},
            "messages": [{"role": "user", "content": prompt}]}


def overlay_gate(context, query, runtime, entry, prompt):
    phase = "launch"
    overlay = json.loads((PATCHES / "linux-managed-overlay.json").read_text())
    for key in ("source_patch", "bridge_patch"):
        patch = overlay[key]
        context.check(phase, sha256(PATCHES / patch["file"]) == patch["sha256"])
    context.check(phase, overlay["version"] == stakpak.VERSION
                  and sha256(PATCHES / "mcp.py") == overlay["bridge_patch"]["input_sha256"])

    # Any attempted execution leaves a marker, even if ACP initialization fails.
    launcher = runtime / stakpak.REVISION / "stakpak"
    launcher.parent.mkdir(mode=0o700)
    marker = context.root / "overlay-executed"
    launcher.write_text(f'#!/bin/sh\ntouch "{marker}"\nexit 1\n')
    launcher.chmod(0o700)
    route = "/global/config"
    for command in (launcher, context.root / "overlay-alias"):
        if command != launcher:
            command.symlink_to(launcher)
        try:
            context.request(phase, route, {"acp": {AGENT: {"command": str(command), "args": ["acp"]}}},
                            method="PATCH")
            context.rejection(phase, read(context, phase, INSTALLED)[AGENT] is False)
            sid = new_session(context, phase, query, allowed=True)
            reject(context, phase, "/chat/stream" + query,
                   "Stakpak Linux managed overlays have no reviewed launch entry",
                   chat(context, sid, prompt))
            context.check(phase, not marker.exists())
        finally:
            context.request(phase, route, {"acp": {AGENT: {"command": str(entry), "args": ["acp"]}}},
                            method="PATCH")
    context.effect(phase, read(context, phase, INSTALLED)[AGENT] is True and not marker.exists())


def check_gates(context, query, server):
    phase = "session_model"
    probe = server.probe = Model()
    caps = read(context, phase, f"/acp-model-source/{AGENT}")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in caps)
    context.rejection(phase, {"source": "session_model", "status": "unsupported",
                              "reason": "unsupported_cli"} in caps)
    sid = new_session(context, phase, query, allowed=True)
    reject(context, phase, f"/session/{sid}/acp-model-source" + query,
           "no verified entry point for the selected model source",
           {"agent": AGENT, "selection": {"source": "session_model",
                                          "model": f"fixture/{stakpak.MODEL}"}}, "PUT")
    grant(context, "approval", query, sid, False)
    context.start_gateway()
    reject(context, "approval", "/chat/stream" + query,
           "requires a current full access grant for native tools",
           chat(context, sid, probe.prompt, allowed=False))

    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    value, audit = context.root / "mcp-value", context.root / "mcp-audit"
    value.write_text(secrets.token_hex(24))
    config = context.workspace / ".vwacprc.json"
    with context.mcp_server("stdio", value, audit) as mcp:
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure(context, "mounts", **{kind: [name]})
                sid = new_session(context, "mounts", query, allowed=True)
                reject(context, "mounts", "/chat/stream" + query, reason,
                       chat(context, sid, probe.prompt))
        finally:
            config.unlink()
            configure(context, "mounts")
    context.check("approval", not audit.exists() and probe.requests == 0 and probe.failure is None
                  and read(context, "approval", "/permission" + query) == [])


def running_entries(entry):
    for process in Path("/proc").iterdir():
        if process.name.isdecimal():
            try:
                if (process / "exe").readlink() == entry:
                    yield int(process.name)
            except (FileNotFoundError, PermissionError, ProcessLookupError):
                continue


def turn(context, phase, query, sid, server, history=(), *, cancel=False, resource=None):
    probe = server.probe = Model(history, hold=cancel, resource=resource)
    route, body = "/chat/stream" + query, chat(context, sid, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                receipt = read(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, "POST")
                context.check(phase, receipt["cancelled"] is True)
                rows = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1
                       and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, route, body))
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in answer and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, probe.matched == (2 if resource is not None else 1) and probe.failure is None)
    if phase != "recovery":
        context.check(phase, probe.history_preserved)
    return probe


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    entry, result["installation"] = install(context, runtime)
    if entry is None:
        return result

    query = "?" + urlencode({"directory": str(context.workspace)})
    configure(context, "launch")
    with model_server(Handler, secrets.token_hex(24)) as server:
        server.probe = Model()
        stakpak.configure_loopback(context.home, server, [stakpak.VIEW_TOOL])
        with platform_process([str(entry), "acp"], context.workspace, context.env,
                              context.root / "stakpak-native.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1
                          and hello["agentInfo"]["version"] == stakpak.VERSION)
        overlay_gate(context, query, runtime, entry, server.probe.prompt)
        context.check("launch", server.probe.requests == 0 and not list(running_entries(entry)))
        check_gates(context, query, server)

        sid = new_session(context, "launch", query, allowed=True)
        resource = context.workspace / "read-fixture.txt"
        value = secrets.token_hex(24)
        resource.write_text(value)
        first = turn(context, "cli_local", query, sid, server, resource=(resource, value))
        options = read(context, "cli_local", f"/session/{sid}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        binding = read(context, "launch", f"/session/{sid}/ui/summary" + query)
        context.effect("launch", binding["agent_binding"]["acp_agent"] == AGENT
                       and binding["agent_binding"]["agent"] == PROFILE and binding["full_access"] is True)
        result["launch"] = {"status": "passed"}

        history = [(first.prompt, first.reply)]
        second = turn(context, "continuation", query, sid, server, history)
        history.append((second.prompt, second.reply))
        result["continuation"] = {"status": "passed"}
        turn(context, "cancellation", query, sid, server, history, cancel=True)
        last = turn(context, "cancellation", query, sid, server, history)
        history.append((last.prompt, last.reply))
        result["cancellation"] = {"status": "passed"}

        context.close_gateway()
        context.check("recovery", not list(running_entries(entry)))
        context.start_gateway()
        context.check("recovery", read(context, "recovery", DEFAULTS)[AGENT]["command"] == str(entry))
        probe = turn(context, "recovery", query, sid, server, history)
        if probe.history_preserved:
            result["recovery"] = {"status": "passed"}
        grant(context, "approval", query, sid, False)
        probe = server.probe = Model()
        reject(context, "approval", "/chat/stream" + query,
               "requires a current full access grant for native tools", chat(context, sid, probe.prompt))
        context.check("approval", probe.requests == 0 and resource.read_text() == value)

    context.check("cleanup", read(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not list(running_entries(entry)))
    result["cleanup"] = {"status": "passed"}
    return result
