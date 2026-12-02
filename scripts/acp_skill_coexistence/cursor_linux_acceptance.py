"""Check the formal Cursor installer and exercise the isolated managed candidate."""

import json
from pathlib import Path
import secrets
import subprocess
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, text_updates
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import cursor

AGENT = "cursor"
PROFILE = "acp-cursor"
INSTALL = "/desktop/acp-install/cursor"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context, contract):
    phase = "installation"
    top = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    runtime = top / f"cursor-{cursor.VERSION}-linux-{context.architecture}-native"
    entry = runtime / contract["bin"]
    context.check(phase, not runtime.exists() and not get(context, phase, INSTALLED)[AGENT])
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    files = dict(contract["files"])
    del files["dist-package/session-model.cjs"]
    files.update({"dist-package/" + name: digest for name, digest in contract["original"].items()})
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt.get("success") is not True:
            return None
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ["acp"])
        cursor.verify_linux_files(runtime, files)
        verify_elf(runtime / "dist-package/node", context.architecture)
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)

    # Tampering with a module must invalidate discovery even when the launcher is intact.
    module = runtime / "dist-package/6136.index.js"
    contents = module.read_bytes()
    try:
        module.write_bytes(b"corrupted Cursor module")
        context.rejection(phase, not get(context, phase, INSTALLED)[AGENT]
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
    finally:
        module.write_bytes(contents)
    context.check(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    version = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0 and version.stdout.strip() == cursor.VERSION.encode())
    return runtime


def check_gateway_gates(context, query, mcp, audit):
    session = get(context, "launch", "/session" + query, {"title": "Cursor Linux native"})["id"]
    phase = "session_model"
    sources = get(context, phase, "/acp-model-source/cursor")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in sources)
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    native = {"source": "cli_local"}
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": native}, method="PUT")
    context.check("cli_local", selected["selected_model"] == native)
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": "cursor-fixture/" + cursor.MODEL,
        }}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    options = get(context, phase, f"/session/{session}/acp-options" + query)
    context.check(phase, options["selected_model"] == native and options["connected"] is False)
    body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": False, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": "Check the isolated Cursor fixture."}]}
    reject_turn(context, "approval", query, body, "requires a current full access grant for native tools")

    (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [mcp]}))
    context.request("mounts", "/global/config", {"agents": {PROFILE: {"defaults": {
        "mcp": {"mode": "fixed", "value": [mcp["name"]]},
    }}}}, method="PATCH")
    body["session_id"] = get(context, "mounts", "/session" + query, {"title": "Cursor Linux MCP gate"})["id"]
    reject_turn(context, "mounts", query, body, "no verified Linux session MCP launch")
    context.check("mounts", not audit.exists())


def reject_turn(context, phase, query, body, reason):
    try:
        stream = context.request(phase, "/chat/stream" + query, body)
    except GatewayError as error:
        rejected = error.status == 400 and reason in str(error)
    else:
        events = [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]
        rejected = (any(frame["type"] == "chat.error" and reason in str(frame.get("error"))
                        for frame in events) and all(frame["type"] != "chat.done" for frame in events))
    context.rejection(phase, rejected)


class CandidateProbe(cursor.Probe):
    def __init__(self, fixtures, mounted, rejected, prompt, previous):
        super().__init__(fixtures, mounted, rejected)
        self.prompt = prompt
        self.previous = previous
        self.tool_names = set()

    def response(self, body):
        if not self.requests:
            messages = body["messages"]
            envelope = json.dumps(messages)
            if self.prompt not in envelope:
                raise AssertionError("Cursor model request lost the current prompt")
            self.tool_names = {tool["function"]["name"] for tool in body["tools"]}
            for turn in self.previous:
                if turn.prompt not in envelope or turn.tool_names != self.tool_names:
                    raise AssertionError("Cursor model request lost history or changed the tool catalog")
                previous_id = turn.completed["mcp"]
                outcomes = [json.loads(message["content"]) for message in messages
                            if message["role"] == "tool" and message["tool_call_id"] == previous_id]
                expected = "rejected" if turn.rejected else "success"
                if len(outcomes) != 1 or expected not in outcomes[0]:
                    raise AssertionError("Cursor model request lost the earlier MCP outcome")
        return super().response(body)


def candidate_turn(context, phase, peer, server, session, fixtures, *, decision=None, previous=()):
    prompt = "Cursor acceptance " + secrets.token_hex(12)
    probe = server.probe = CandidateProbe(fixtures, decision is not None, decision == "reject",
                                         prompt, previous)
    decisions = []

    def on_frame(frame):
        if frame.get("method") != "session/request_permission":
            return
        params = frame["params"]
        call = params["toolCall"]
        context.check(phase, decision is not None and params["sessionId"] == session
                      and probe.approves(call | {"arguments": call.get("rawInput")}))
        options = {item["kind"]: item["optionId"] for item in params["options"]}
        context.check(phase, set(options) == {"allow_once", "reject_once"} and not decisions)
        decisions.append(decision)
        if decision == "cancel":
            peer.send("session/cancel", {"sessionId": session}, notification=True)
            outcome = {"outcome": "cancelled"}
        else:
            kind = "reject_once" if decision == "reject" else "allow_once"
            outcome = {"outcome": "selected", "optionId": options[kind]}
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"],
                                          "result": {"outcome": outcome}}) + "\n")
        peer.child.stdin.flush()

    params = {"sessionId": session, "prompt": [{"type": "text", "text": prompt}]}
    result, frames = peer.call("session/prompt", params, on_frame)
    context.check(phase, probe.failure is None and decisions == ([] if decision is None else [decision]))
    completed = {"native", "native_read"}
    if decision is not None:
        completed.update(("selected", "selected_read"))
        if decision != "cancel":
            completed.add("mcp")
    context.effect(phase, probe.completed.keys() == completed)
    if decision == "cancel":
        context.effect(phase, result["stopReason"] == "cancelled"
                       and "COEXISTENCE_DONE" not in "".join(text_updates(frames)))
    else:
        context.effect(phase, result["stopReason"] == "end_turn"
                       and "COEXISTENCE_DONE" in "".join(text_updates(frames)))
    return probe


def model_readback(context, phase, result):
    models = result["models"]
    selected = models["currentModelId"].split("::", 1)[0]
    available = {row["modelId"].split("::", 1)[0] for row in models["availableModels"]}
    context.check(phase, selected == cursor.MODEL and available == {cursor.MODEL})


def mode_id(result, frames):
    updates = [frame["params"]["update"] for frame in frames if frame.get("method") == "session/update"]
    return next((row["currentModeId"] for row in reversed(updates)
                 if row.get("sessionUpdate") == "current_mode_update"),
                result.get("modes", {}).get("currentModeId"))


def candidate(context, native, fixtures, mcp, audit):
    phase = "session_model"
    state = context.root / "candidate"
    state.mkdir(mode=0o700)
    env = dict(context.env, VIBEWINDOW_CONFIG_DIR=str(state))
    spec, _ = cursor.launch_linux(env, native=native)
    verify_elf(Path(spec["command"]).with_name("node"), context.architecture)
    key = secrets.token_hex(24)
    binding = state / "model.json"
    mount = state / "shiju-session-skills-candidate"
    fixtures["skills"]["selected"] = make_skill(mount, "selected")
    selection = dict(env, SHIJU_CURSOR_MODEL_CONFIG=str(binding),
                     CURSOR_CONFIG_DIR=str(state / "config"), CURSOR_DATA_DIR=str(state / "data"),
                     AGENT_CLI_CREDENTIAL_STORE="memory", CURSOR_AGENT_CLI_AUTHLESS_MODE="true",
                     SHIJU_ACP_CURSOR_SKILL_ROOT=str(mount))
    command = [spec["command"], *spec["args"], "--model", cursor.MODEL]
    initialize = {"protocolVersion": 1, "clientCapabilities": {}}
    with model_server(cursor.Handler, key) as server:
        binding.touch(mode=0o600)
        binding.write_text(json.dumps({"model": cursor.MODEL, "token": key, "outputLimit": 1024,
                                      "endpoint": f"http://127.0.0.1:{server.server_port}/"}))
        with platform_process(command, context.workspace, selection, state / "initial.log") as peer:
            hello, _ = peer.call("initialize", initialize)
            context.check(phase, hello["protocolVersion"] == 1)
            params = {"cwd": str(context.workspace), "mcpServers": [mcp]}
            new, _ = peer.call("session/new", params)
            session = new["sessionId"]
            model_readback(context, phase, new)
            peer.call("session/set_model", {"sessionId": session, "modelId": new["models"]["currentModelId"]})
            modes = {row["name"].casefold(): row["id"] for row in new["modes"]["availableModes"]}
            context.check(phase, {"agent", "plan", "ask"} <= modes.keys())
            context.check(phase, new["modes"]["currentModeId"] == modes["agent"])
            load = dict(params, sessionId=session)
            for name in ("plan", "ask", "agent"):
                _, updates = peer.call("session/set_mode", {"sessionId": session, "modeId": modes[name]})
                if mode_id({}, updates) is None:
                    current, updates = peer.call("session/load", load)
                else:
                    current = {}
                context.check(phase, mode_id(current, updates) == modes[name])
            first = candidate_turn(context, phase, peer, server, session, fixtures, decision="once")
            second = candidate_turn(context, "continuation", peer, server, session, fixtures,
                                    decision="reject", previous=(first,))
            candidate_turn(context, "cancellation", peer, server, session, fixtures, decision="cancel")
            context.check("approval", audit.read_text().splitlines() == ["stdio"])
        with platform_process(command, context.workspace, selection, state / "resumed.log") as peer:
            peer.call("initialize", initialize)
            restored, frames = peer.call("session/load", load)
            model_readback(context, "recovery", restored)
            context.check("recovery", mode_id(restored, frames) == modes["agent"])
            candidate_turn(context, "recovery", peer, server, session, fixtures,
                           decision="once", previous=(first, second))
        context.check("approval", audit.read_text().splitlines() == ["stdio", "stdio"])

        # A new candidate session with no mounts still exposes native reads and shell.
        unmounted = dict(selection)
        del unmounted["SHIJU_ACP_CURSOR_SKILL_ROOT"]
        with platform_process(command, context.workspace, unmounted, state / "unmounted.log") as peer:
            peer.call("initialize", initialize)
            new, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
            candidate_turn(context, "mounts", peer, server, new["sessionId"], fixtures)
        context.check("mounts", audit.read_text().splitlines() == ["stdio", "stdio"])


def run(context):
    result = {phase: blocked("capability_unverified") for phase in PHASES}
    result["cli_local"] = blocked("credential_unavailable")
    result["session_model"] = blocked("source_unverified")
    contract = cursor.linux_contract(context.architecture)
    runtime = install(context, contract)
    if runtime is None:
        result["installation"] = blocked("artifact_unavailable")
        return result
    result["installation"] = {"status": "passed"}

    query = "?" + urlencode({"directory": str(context.workspace)})
    context.request("launch", "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"mcp": {"mode": "fixed", "value": []},
                                          "skills": {"mode": "fixed", "value": []}}}},
    }, method="PATCH")
    spec = get(context, "launch", DEFAULTS)[AGENT]
    with platform_process([spec["command"], *spec["args"]], context.workspace, context.env,
                          context.root / "cursor-native.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check("launch", hello["protocolVersion"] == 1)
    result["launch"] = blocked("credential_unavailable")

    fixtures = {"skills": {
        "native": make_skill(context.workspace / cursor.NATIVE_DIR, "native"),
        "unselected": make_skill(context.root / "unselected-skills", "unselected"),
    }, "mcp": secrets.token_hex(24)}
    attachment = context.root / "attachment"
    attachment.write_text(fixtures["mcp"])
    gateway_audit = context.root / "gateway-mcp-audit"
    candidate_audit = context.root / "candidate-mcp-audit"
    with context.mcp_server("stdio", attachment, gateway_audit) as mcp:
        check_gateway_gates(context, query, mcp, gateway_audit)
        (context.workspace / ".vwacprc.json").unlink()
    with context.mcp_server("stdio", attachment, candidate_audit) as mcp:
        candidate(context, runtime, fixtures, mcp, candidate_audit)

    context.check("cleanup", not get(context, "cleanup", "/permission" + query))
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
