"""Exercise the fixed Copilot CLI through the Linux production gateway."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import secrets
import shutil
from threading import Event
from types import SimpleNamespace
from urllib.parse import urlencode

from acp_approval_model import CONTENTS, matches_workspace_edit, tool_inputs
from verify_acp_approval import GatewayError
from verify_acp_integration import ROOT, platform_process, require
from verify_acp_linux_backend import verify_elf
from verify_acp_model_source import isolated_environment
from verify_acp_skill_coexistence import interactive_turn, model_server

from . import copilot

AGENT = "copilot"
PROFILE = "copilot-linux-fixture"
PROVIDER = "copilot-client-fixture"
CLIENT_MODEL = PROVIDER + "/client-selected"
INSTALL = "/desktop/acp-install/copilot"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
ARGS = ["--acp", "--stdio", "--no-auto-update"]


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context):
    phase = "installation"
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    context.check(phase, get(context, phase, INSTALLED)[AGENT] is False)
    if any(shutil.which(program, path=context.env["PATH"]) is None
           for program in ("node", "npm", "python3")):
        return None

    # A second request must rediscover the same verified installation.
    manifest = json.loads((ROOT / "patches/acp-model-source/copilot/linux-artifacts.json").read_text())
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["revision"]
    for _ in range(2):
        get(context, phase, INSTALL, method="POST")
        entry, sea, artifact = copilot.verify_linux_install(runtime, context.architecture)
        verify_elf(sea, context.architecture)
        for name in artifact["sha256"]:
            if name.endswith(("/copilot-runtime", "/rg", "/tgrep")):
                verify_elf(runtime / "node_modules/@github/copilot" / name, context.architecture)
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, Path(spec["command"]) == entry and spec["args"] == ARGS
                       and get(context, phase, INSTALLED)[AGENT] is True)

    launcher = entry.resolve(strict=True)
    contents = launcher.read_bytes()
    try:
        launcher.write_bytes(contents + b"\n")
        context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
    finally:
        launcher.write_bytes(contents)
    context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    print(json.dumps({"artifact": artifact}))
    return spec


class Handler(copilot.Handler):
    def do_POST(self):
        self.server.received.set()
        super().do_POST()


class TurnProbe(copilot.Probe):
    def __init__(self, workspace, previous=None, *, edit=None, rejected=False):
        super().__init__({}, mounted=False, rejected=rejected)
        self.workspace = workspace
        self.previous = previous
        self.edit = edit
        self.prompt = "Copilot fixture " + secrets.token_hex(12)
        self.reply = "COPILOT_LINUX_REPLY_" + secrets.token_hex(12)
        self.started = Event()
        self.release = None

    def response(self, body):
        require(body["model"] == copilot.MODEL, "unexpected Copilot native model")
        messages = body["messages"]
        users = [message["content"] for message in messages if message["role"] == "user"]
        if self.prompt not in json.dumps(users):
            return {"content": "Fixture helper response"}, "stop"
        require(body.get("stream") is True, "Copilot turn did not request streaming")
        require(copilot.MCP_FUNCTION not in json.dumps(body.get("tools", [])),
                "Copilot exposed an unselected gateway MCP tool")
        if self.previous:
            require(any(message["role"] == "assistant"
                        and self.previous in json.dumps(message["content"]) for message in messages),
                    "Copilot lost the previous assistant turn")
        self.requests += 1
        self.started.set()
        if self.release is not None:
            self.release.wait(25)
        if self.edit is not None:
            if "edit" not in self.calls:
                offered = body.get("tools", [])
                operation = tool_inputs(offered, self.edit, self.workspace,
                                        self.workspace / "unused", backend=AGENT)
                require(operation is not None, "Copilot native edit tool missing")
                tools = {item["function"]["name"]: item["function"] for item in offered}
                return self.call(tools, "edit", *operation)
            result = self.result(messages, "edit")
            if self.rejected:
                require(re.search(r"reject|denied|cancel", result, re.I) is not None,
                        "Copilot tool result did not report refusal")
        return {"content": self.reply}, "stop"

    def approves(self, metadata):
        return self.edit is not None and matches_workspace_edit(
            metadata.get("arguments"), self.workspace,
        )


def configure(context, spec, native, managed):
    releases = json.loads((ROOT / "docs/shiju/acp-model-source/cli-versions.json").read_text())
    release = next(row for row in releases["entries"] if row["key"] == AGENT)
    fixture = SimpleNamespace(url=f"http://127.0.0.1:{native.server_port}",
                              key=native.key, models=[copilot.MODEL])
    env = isolated_environment(release, context.root / "native-state", fixture, "cli-local")
    env.update(COPILOT_OFFLINE="true", COPILOT_AUTO_UPDATE="false")
    context.request("launch", "/global/config", {
        "workspace_dir": str(context.workspace),
        "acp": {AGENT: dict(spec, env=env)},
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": []},
                                          "mcp": {"mode": "fixed", "value": []}}}},
        "providers": {PROVIDER: {"name": "Private client model fixture", "adapter": copilot.ADAPTER,
                                 "api": f"http://127.0.0.1:{managed.server_port}/v1",
                                 "env": ["SHIJU_COPILOT_FIXTURE_KEY"],
                                 "models": {"client-selected": {
                                     "status": "active", "tool_call": True, "temperature": True,
                                 }}}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Copilot Linux fixture"})["id"]


def verify_source_gate(context, query, sid):
    phase = "session_model"
    capabilities = get(context, phase, "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)
    route = f"/session/{sid}/acp-model-source" + query
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": CLIENT_MODEL,
        }}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and
                          "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    native = get(context, "cli_local", route,
                 {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", native.get("selected_model") == {"source": "cli_local"})


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def message(body, probe):
    return dict(body, messages=[{"role": "user", "content": probe.prompt}])


def check_turn(context, phase, query, body, native, probe):
    native.probe = probe
    stream, approvals, skill_approvals, _ = interactive_turn(
        context.gateway_url, query, message(body, probe), probe, probe.rejected,
    )
    rows = events(stream)
    answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
    options = get(context, phase, f"/session/{body['session_id']}/acp-options" + query)
    context.check(phase, options.get("acp_model_source") == "cli_local"
                  and options.get("selected_model") == {"source": "cli_local"})
    context.effect(phase, probe.requests > 0 and probe.failure is None and probe.reply in answer
                   and sum(row["type"] == "chat.done" for row in rows) == 1
                   and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, not skill_approvals)
    return approvals


def expect_prompt_rejection(context, phase, query, body, reason):
    try:
        stream = context.request(phase, "/chat/stream" + query, body)
    except GatewayError as error:
        return error.status == 400 and reason in str(error)
    rows = events(stream)
    return (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
            and all(row["type"] != "chat.done" for row in rows))


def check_cancel(context, query, body, native, previous):
    phase = "cancellation"
    probe = native.probe = TurnProbe(context.workspace, previous)
    probe.release = Event()
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        future = pool.submit(context.request, phase, "/chat/stream" + query, message(body, probe),
                             extra_headers={"X-VW-Stream-Request-ID": request_id})
        try:
            context.check(phase, probe.started.wait(20))
            stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
            context.check(phase, stopped["cancelled"] is True)
            rows = events(future.result(timeout=20))
        finally:
            probe.release.set()
    context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                              for row in rows) == 1
                   and all(row["type"] != "chat.done" for row in rows))
    probe = TurnProbe(context.workspace, previous)
    context.check(phase, not check_turn(context, phase, query, body, native, probe))
    return probe.reply


def check_approval(context, query, body, native):
    phase = "approval"
    note = context.workspace / "note.txt"
    for edit, rejected in ((0, False), (1, True)):
        probe = TurnProbe(context.workspace, edit=edit, rejected=rejected)
        decisions = check_turn(context, phase, query, body, native, probe)
        context.check(phase, probe.completed == probe.calls and set(probe.completed) == {"edit"})
        context.check(phase, decisions == ["reject" if rejected else "once"])
        context.effect(phase, note.read_text() == CONTENTS[0])

    native.received.clear()
    forbidden = message(dict(body, options=dict(body["options"], acp_permission_mode="deny-all")),
                        TurnProbe(context.workspace, edit=1))
    context.rejection(phase, expect_prompt_rejection(
        context, phase, query, forbidden, "Host deny forbids native tool execution",
    ) and not native.received.is_set() and note.read_text() == CONTENTS[0])
    context.check(phase, not get(context, phase, "/permission" + query))


def check_mcp_gate(context, query, body, native):
    phase = "mounts"
    payload = context.root / "mcp-fixture.txt"
    payload.write_text(secrets.token_hex(16))
    audit = context.root / "mcp-audit"
    for transport in ("stdio", copilot.TRANSPORT):
        with context.mcp_server(transport, payload, audit) as server:
            (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [server]}))
            context.request(phase, "/global/config", {"agents": {PROFILE: {"defaults": {
                "mcp": {"mode": "fixed", "value": [server["name"]]},
            }}}}, method="PATCH")
            sid = new_session(context, phase, query)
            native.received.clear()
            attempt = message(dict(body, session_id=sid), TurnProbe(context.workspace))
            context.rejection(phase, expect_prompt_rejection(
                context, phase, query, attempt, "no verified Linux session MCP launch",
            ) and not native.received.is_set() and not audit.exists())


def run(context):
    phases = ("installation", "launch", "cli_local", "session_model", "continuation",
              "cancellation", "recovery", "mounts", "approval", "cleanup")
    results = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in phases}
    results["session_model"]["reason"] = "source_unverified"
    spec = install(context)
    if spec is None:
        results["installation"]["reason"] = "runtime_unavailable"
        return results
    results["installation"] = {"status": "passed"}

    # Record the real adapter's unauthenticated ACP contract separately from BYOK.
    with platform_process([spec["command"], *ARGS], context.workspace, context.env,
                          context.root / "copilot-handshake.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check("launch", hello["protocolVersion"] == 1)
        print(json.dumps({"login": "not_attempted", "advertised_methods": len(hello["authMethods"])}))

    native_key, managed_key = secrets.token_urlsafe(32), secrets.token_urlsafe(32)
    context.env["SHIJU_COPILOT_FIXTURE_KEY"] = managed_key
    context.start_gateway()
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(Handler, native_key) as native, model_server(Handler, managed_key) as managed:
        native.received, managed.received = Event(), Event()
        managed.probe = TurnProbe(context.workspace)
        configure(context, spec, native, managed)
        sid = new_session(context, "launch", query)
        verify_source_gate(context, query, sid)
        body = {"session_id": sid, "agent": PROFILE, "acp_model_source": "cli_local",
                "model": CLIENT_MODEL, "options": {"full_access": False, "cwd": str(context.workspace)}}

        probe = TurnProbe(context.workspace)
        context.check("cli_local", not check_turn(context, "cli_local", query, body, native, probe))
        summary = get(context, "launch", f"/session/{sid}/ui/summary" + query)
        context.effect("launch", (summary.get("agent_binding") or {}).get("acp_agent") == AGENT)
        results.update(launch={"status": "passed"}, cli_local={"status": "passed", "upstream": "loopback"})

        probe = TurnProbe(context.workspace, probe.reply)
        context.check("continuation", not check_turn(context, "continuation", query, body, native, probe))
        results["continuation"] = {"status": "passed"}
        previous = check_cancel(context, query, body, native, probe.reply)
        results["cancellation"] = {"status": "passed"}
        context.start_gateway()
        probe = TurnProbe(context.workspace, previous)
        context.check("recovery", not check_turn(context, "recovery", query, body, native, probe))
        results["recovery"] = {"status": "passed"}

        check_approval(context, query, body, native)
        results["approval"] = {"status": "passed"}
        check_mcp_gate(context, query, body, native)
        context.check("cli_local", not managed.received.is_set())
        context.check("cleanup", not get(context, "cleanup", "/permission" + query))
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        results["cleanup"] = {"status": "passed"}
    return results
