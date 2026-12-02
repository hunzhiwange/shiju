"""Check AutoHand's fixed native install and CLI-local sessions through the Linux gateway."""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import require
from verify_acp_skill_coexistence import interactive_turn, make_skill, model_server

from . import autohand

MANIFEST = (autohand.REPOSITORY / "patches/acp-model-source/autohand/linux-artifact.json")


def json_request(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def assert_turn(context, phase, query, body, probe, expected):
    stream, approvals, skill_approvals, _ = interactive_turn(
        context.gateway_url, query, body, probe, False,
    )
    events = stream_events(stream)
    types = [event["type"] for event in events]
    answer = "".join(event["delta"] for event in events if event["type"] == "chat.delta")
    options = json_request(context, phase, f"/session/{body['session_id']}/acp-options" + query)
    context.check(phase, options["acp_model_source"] == "cli_local")
    context.check(phase, options["selected_model"] == {"source": "cli_local"})
    context.effect(phase, types.count("chat.done") == 1 and "chat.error" not in types
                   and expected in answer and not probe.failure
                   and not approvals and not skill_approvals)


def stream_events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


class FollowupProbe(autohand.Probe):
    def __init__(self, fixtures, prompt, previous, expected):
        super().__init__(fixtures, mounted=False, rejected=False)
        self.prompt = prompt
        self.previous = previous
        self.expected = expected

    def response(self, body):
        if not any(message["role"] == "user" and self.prompt in json.dumps(message["content"])
                   for message in body["messages"]):
            return {"content": "No work required"}, "stop"
        require(body["model"] == autohand.MODEL and body.get("stream") is True,
                "unexpected AutoHand continuation request")
        require(any(message["role"] == "assistant" and self.previous in json.dumps(message["content"])
                    for message in body["messages"]), "AutoHand lost its previous assistant turn")
        return {"content": self.expected}, "stop"


class CancelProbe(autohand.Probe):
    def __init__(self, fixtures, prompt):
        super().__init__(fixtures, mounted=False, rejected=False)
        self.prompt = prompt
        self.started = Event()
        self.done = Event()

    def response(self, body):
        if not any(message["role"] == "user" and self.prompt in json.dumps(message["content"])
                   for message in body["messages"]):
            return {"content": "No work required"}, "stop"
        if body["model"] != autohand.MODEL or body.get("stream") is not True:
            raise AssertionError("unexpected AutoHand cancellation request")
        self.started.set()
        self.done.wait(20)
        return {"content": "CANCELLED_TURN_MUST_NOT_FINISH"}, "stop"


def assert_cancelled(context, model, fixtures, query, body):
    phase = "cancellation"
    prompt = "Hold the fixture model request " + secrets.token_hex(12)
    probe = model.probe = CancelProbe(fixtures, prompt)
    request_id = secrets.token_hex(16)
    cancelled_body = {**body, "messages": [{"role": "user", "content": prompt}]}
    with ThreadPoolExecutor(max_workers=1) as pool:
        turn = pool.submit(context.request, phase, "/chat/stream" + query, cancelled_body,
                           extra_headers={"X-VW-Stream-Request-ID": request_id})
        try:
            context.check(phase, probe.started.wait(15))
            receipt = json_request(context, phase, f"/chat/stream/{request_id}/stop" + query,
                                   {}, method="POST")
            context.check(phase, receipt["cancelled"] is True)
            stream = turn.result(timeout=15)
        finally:
            probe.done.set()
    events = stream_events(stream)
    context.effect(phase, sum(event["type"] == "chat.error" and event.get("error") == "cancelled"
                              for event in events) == 1
                   and not any(event["type"] == "chat.done" for event in events))


def assert_mcp_gate(context, query, body):
    phase = "approval"
    token_file = context.root / "mcp-token"
    token_file.write_text(secrets.token_hex(24))
    audit = context.root / "mcp-audit"
    with context.mcp_server(autohand.TRANSPORT, token_file, audit) as server:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [server]}))
        context.request(phase, "/global/config", {"agents": {body["agent"]: {"defaults": {
            "mcp": {"mode": "fixed", "value": [server["name"]]},
        }}}}, method="PATCH")
        session = json_request(context, phase, "/session" + query, {"title": "AutoHand MCP gate"})["id"]
        probe_body = {**body, "session_id": session,
                      "messages": [{"role": "user", "content": autohand.PROMPT}]}
        try:
            stream = context.request(phase, "/chat/stream" + query, probe_body)
        except GatewayError as error:
            rejected = error.status == 400 and "no verified Linux session MCP launch" in str(error)
        else:
            events = stream_events(stream)
            rejected = (any(event["type"] == "chat.error"
                            and "no verified Linux session MCP launch" in str(event.get("error"))
                            for event in events)
                        and not any(event["type"] == "chat.done" for event in events))
        context.rejection(phase, rejected and not audit.exists())


def run(context):
    blocked = {"status": "blocked", "reason": "capability_unverified"}
    result = {phase: blocked.copy() for phase in (
        "installation", "launch", "cli_local", "session_model", "continuation",
        "cancellation", "recovery", "mounts", "approval", "cleanup",
    )}
    node = shutil.which("node", path=context.env["PATH"])
    if node is None or shutil.which("npm", path=context.env["PATH"]) is None:
        result["installation"]["reason"] = "runtime_unavailable"
        return result
    version = subprocess.run([node, "--version"], env=context.env, stdin=subprocess.DEVNULL,
                             capture_output=True, text=True, timeout=15)
    major = version.stdout.strip().removeprefix("v").partition(".")[0]
    if version.returncode != 0 or not major.isdecimal() or int(major) < 22:
        result["installation"]["reason"] = "runtime_unavailable"
        return result

    install = "/desktop/acp-install/autohand"
    runtime = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
               / f"autohand-0.9.11-linux-{context.architecture}-native-v1")
    entry = runtime / "node_modules/.bin/autohand"
    package = runtime / "node_modules/autohand-cli"
    artifact = json.loads(MANIFEST.read_text())["autohand"]
    context.check("installation", not runtime.exists())
    context.check("installation", json_request(context, "installation", install)["supported"])
    for _ in range(2):
        receipt = json_request(context, "installation", install + "?report=true", method="POST")
        if receipt["success"] is not True:
            result["installation"]["reason"] = "artifact_unavailable"
            return result
        metadata = json.loads((package / "package.json").read_text())
        context.check("installation", (metadata["name"], metadata["version"])
                      == (artifact["package"], artifact["version"]))
        context.check("installation", entry.resolve(strict=True) == package / artifact["bin"])
        context.check("installation", hashlib.sha256(
            (runtime / "package-lock.json").read_bytes()).hexdigest() == artifact["lock_sha256"])
        for name, digest in artifact["files"].items():
            context.check("installation", hashlib.sha256(
                (package / name).read_bytes()).hexdigest() == digest)
        spec = json_request(context, "installation", "/global/config/acp/defaults")["autohand"]
        context.effect("installation", Path(spec["command"]) == entry and spec["args"] == ["--acp"])

    # A corrupt owned runtime must not trigger implicit npm fallback.
    boundary = package / "dist/shiju-linux-mcp-boundary.mjs"
    original = boundary.read_bytes()
    try:
        boundary.write_bytes(b"invalid fixture boundary")
        rejected = json_request(context, "installation", "/global/config/acp/defaults")["autohand"]
        context.rejection("installation", rejected["command"] == "" and rejected["args"] == [])
    finally:
        boundary.write_bytes(original)
    version = subprocess.run([str(entry), "--version"], env=context.env, cwd=context.workspace,
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15)
    context.check("installation", version.returncode == 0 and version.stdout.strip() == autohand.VERSION)
    result["installation"] = {"status": "passed"}

    agent = "acp-autohand"
    query = "?" + urlencode({"directory": str(context.workspace)})
    fixtures = {"skills": {
        "native": make_skill(context.workspace / autohand.NATIVE_DIR, "native"),
    }, "mcp": secrets.token_hex(24)}
    key = secrets.token_hex(24)
    with model_server(autohand.Handler, key) as model:
        native = context.home / "autohand"
        native.mkdir(mode=0o700)
        config = native / "config.json"
        config.touch(mode=0o600)
        config.write_text(json.dumps({"provider": "openai", "openai": {
            "authMode": "api-key", "apiKey": key, "model": autohand.MODEL,
            "baseUrl": f"http://127.0.0.1:{model.server_port}{autohand.API_PATH}",
        }, "telemetry": {"enabled": False}}))
        spec["args"] = autohand.DIRECT_ARGS
        spec.setdefault("env", {}).update(AUTOHAND_HOME=str(native), AUTOHAND_CONFIG=str(config))
        context.request("launch", "/global/config", {
            "workspace_dir": str(context.workspace),
            "acp": {"autohand": spec},
            "agents": {agent: {"enabled": True, "defaults": {
                "skills": {"mode": "fixed", "value": []},
                "mcp": {"mode": "fixed", "value": []},
            }}},
        }, method="PATCH")
        session = json_request(context, "launch", "/session" + query, {"title": "AutoHand fixture"})["id"]
        source_route = f"/session/{session}/acp-model-source" + query
        options = json_request(context, "session_model", "/acp-model-source/autohand")
        capabilities = options["model_source_capabilities"]
        context.check("session_model", {"source": "cli_local", "status": "supported"} in capabilities)
        context.check("session_model", any(
            row["source"] == "session_model" and row["status"] == "unsupported"
            for row in capabilities
        ))
        try:
            context.request("session_model", source_route,
                            {"agent": "autohand", "selection": {"source": "session_model"}},
                            method="PUT")
        except GatewayError as error:
            context.rejection("session_model", error.status == 400 and
                              "no verified entry point for the selected model source" in str(error))
        else:
            context.rejection("session_model", False)
        result["session_model"]["reason"] = "source_unverified"

        native_options = json_request(context, "cli_local", source_route,
                                      {"agent": "autohand", "selection": {"source": "cli_local"}},
                                      method="PUT")
        context.check("cli_local", native_options["selected_model"] == {"source": "cli_local"})
        body = {"session_id": session, "agent": agent, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)}}

        previous = "COEXISTENCE_DONE"
        probe = model.probe = autohand.Probe(fixtures, mounted=False, rejected=False)
        assert_turn(context, "cli_local", query, {
            **body, "messages": [{"role": "user", "content": autohand.PROMPT}],
        }, probe, previous)
        context.check("cli_local", probe.completed.keys() == {"native", "native_read"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}

        for phase in ("continuation", "recovery"):
            if phase == "recovery":
                assert_cancelled(context, model, fixtures, query, body)
                result["cancellation"] = {"status": "passed"}
                context.start_gateway()
            prompt = "Continue the fixture conversation " + secrets.token_hex(12)
            reply = "AUTOHAND_FIXTURE_" + secrets.token_hex(12)
            probe = model.probe = FollowupProbe(fixtures, prompt, previous, reply)
            assert_turn(context, phase, query, {
                **body, "messages": [{"role": "user", "content": prompt}],
            }, probe, reply)
            previous = reply
            result[phase] = {"status": "passed"}

        summary = json_request(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary.get("agent_binding", {}).get("acp_agent") == "autohand")
        result["launch"] = {"status": "passed"}
        assert_mcp_gate(context, query, body)
        pending = json_request(context, "cleanup", "/permission" + query)
        context.check("cleanup", all(row["session_id"] != session for row in pending))
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        result["cleanup"] = {"status": "passed"}
    return result
