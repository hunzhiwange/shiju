"""Exercise the fixed iFlow v4 installation through the production Linux gateway."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require
from verify_acp_linux_backend import PHASES, sha256, verify_elf
import verify_acp_linux_model_mounts as model_mounts
from verify_acp_skill_coexistence import (
    AGENT_PROFILE, IFLOW_NATIVE_PHASES, PROVIDER, model_server, run as coexistence,
)

from . import iflow

AGENT = "iflow"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
SOURCES = "/acp-model-source/" + AGENT
MODEL_ID = f"{PROVIDER}/{iflow.MODEL}"
LOCAL_MODEL = "acp-fixture-primary"
PASSED = {"status": "passed"}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def supported(context, phase, source):
    return {"source": source, "status": "supported"} in get(
        context, phase, SOURCES)["model_source_capabilities"]


def install(context, node):
    phase = "installation"
    manifest = iflow.linux_manifest()
    runtime_root = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    runtime = runtime_root / manifest["revision"]
    expected = {"command": str(runtime / "node_modules/.bin/iflow"), "args": ["--experimental-acp"]}
    legacy = runtime_root / "iflow-0.5.19-model-source-v2"
    legacy.mkdir(parents=True)
    sentinel = legacy / "preserve"
    sentinel.touch()
    context.rejection(phase, not supported(context, phase, "session_model"))
    if not get(context, phase, INSTALL)["supported"]:
        return None, "gateway_route_unavailable"
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not receipt.get("success"):
            return None, "artifact_unavailable"
        found = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, all(found[key] == expected[key] for key in expected))
        context.check(phase, sentinel.is_file())

    spec, artifact = iflow.verify_linux_runtime(context.env, runtime, manifest)
    context.check(phase, spec == expected)
    context.rejection(phase, not supported(context, phase, "session_model"))
    engine = runtime / "node_modules" / manifest["package"] / "bundle/iflow.js"
    original = engine.read_bytes()
    try:
        engine.write_bytes(b"invalid iFlow artifact")
        context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"])
    finally:
        engine.write_bytes(original)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == spec["command"])
    node_version = subprocess.run([str(node), "--version"], env=context.env, capture_output=True,
                                  text=True, check=True, timeout=15).stdout.strip()
    print(json.dumps({"artifact": artifact, "node": node_version, "node_sha256": sha256(node)}))
    return (runtime, spec), None


class TextProbe:
    def __init__(self, model, previous=None, *, foreign=None, hold=False):
        self.model = model
        self.prompt = "iFlow fixture " + secrets.token_hex(16)
        self.reply = "IFLOW_ACK_" + secrets.token_hex(16)
        self.previous = previous
        self.foreign = foreign
        self.hold = hold
        self.requests = 0
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        messages = body["messages"]
        tools = {item["function"]["name"] for item in body.get("tools", [])}
        if "read_file" not in tools or not any(
            row["role"] == "user" and self.prompt in iflow.message_text(row["content"]) for row in messages
        ):
            # Gateway-generated titles share the managed provider.
            return {"content": "iFlow fixture"}, "stop"
        require(body["model"] == self.model and body.get("stream") is True,
                "unexpected iFlow model or non-streaming request")
        history = [iflow.message_text(row["content"]) for row in messages if row["role"] == "assistant"]
        if self.previous:
            require(any(self.previous in row for row in history), "missing iFlow continuation history")
        if self.foreign:
            require(self.foreign not in json.dumps(messages), "iFlow history crossed sessions")
        self.requests += 1
        self.started.set()
        if self.hold:
            self.release.wait(25)
        return {"content": self.reply}, "stop"


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def turn(context, phase, query, body, server, model, previous=None, *, foreign=None, cancel=False):
    probe = server.probe = TextProbe(model, previous, foreign=foreign, hold=cancel)
    body = {**body, "messages": [{"role": "user", "content": probe.prompt}]}
    path = "/chat/stream" + query
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, path, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                reply = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, reply["cancelled"] is True)
                rows = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, path, body))
        kinds = [row["type"] for row in rows]
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, kinds.count("chat.done") == 1 and "chat.error" not in kinds
                       and probe.reply in answer)
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return probe.reply


def check_selection(context, phase, options, source):
    selected = {"source": source}
    if source == "session_model":
        selected.update(model=MODEL_ID, provider_id=PROVIDER)
    context.check(phase, options["acp_model_source"] == source and options["selected_model"] == selected)


def reject_selection(context, phase, path, selection, reason):
    try:
        get(context, phase, path, {"agent": AGENT, "selection": selection}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and reason in str(error))
    else:
        context.rejection(phase, False)


def lifecycle(context, query, source, server):
    model = LOCAL_MODEL if source == "cli_local" else iflow.MODEL
    session = get(context, source, "/session" + query, {"title": "iFlow Linux acceptance"})["id"]
    route = f"/session/{session}"
    selection_path = route + "/acp-model-source" + query
    body = {"session_id": session, "agent": AGENT_PROFILE, "acp_model_source": source,
            "options": {"cwd": str(context.workspace), "full_access": False}}
    if source == "session_model":
        # Exercise the existing explicit v4 request path and the distinct public selection gate.
        context.rejection(source, not supported(context, source, source))
        reject_selection(context, source, selection_path,
                         {"source": source, "model": MODEL_ID}, "no verified entry point")
        body["model"] = MODEL_ID
    else:
        context.check(source, supported(context, source, source))
    previous = turn(context, source, query, body, server, model)
    options = get(context, source, route + "/acp-options" + query)
    check_selection(context, source, options, source)
    summary = get(context, "launch", route + "/ui/summary" + query)
    binding = summary["agent_binding"]
    context.effect("launch", binding["agent"] == AGENT_PROFILE and binding["acp_agent"] == AGENT
                   and summary["full_access"] is False)
    other_source = "session_model" if source == "cli_local" else "cli_local"
    other_selection = {"source": other_source}
    if other_source == "session_model":
        other_selection["model"] = MODEL_ID
    reject_selection(context, source, selection_path, other_selection, "requires a new session")

    previous = turn(context, "continuation", query, body, server, model, previous)
    other = get(context, "continuation", "/session" + query, {"title": "Independent iFlow turn"})["id"]
    turn(context, "continuation", query, {**body, "session_id": other}, server, model, foreign=previous)
    turn(context, "cancellation", query, body, server, model, previous, cancel=True)
    previous = turn(context, "cancellation", query, body, server, model, previous)
    context.start_gateway()
    check_selection(context, "recovery", get(context, "recovery", route + "/acp-options" + query), source)
    turn(context, "recovery", query, body, server, model, previous)


@contextmanager
def fixture_runtime(runtime):
    key = "IFLOW_COEXISTENCE_RUNTIME"
    previous = os.environ.get(key)
    os.environ[key] = str(runtime)
    try:
        yield
    finally:
        if previous is None:
            os.environ.pop(key, None)
        else:
            os.environ[key] = previous


def verify_mounts_and_approval(context, query, runtime):
    binary = context.gateway_bin
    with fixture_runtime(runtime):
        defaults = get(context, "mounts", DEFAULTS)
        context.check("mounts", defaults[AGENT]["command"] == str(runtime / "node_modules/.bin/iflow"))
        approvals = iflow.verify_skill_restore(binary)
        context.effect("mounts", approvals == [
            ("mounted", ("native", "native_read", "selected", "selected_read")),
            ("removed", ("native", "native_read")),
            ("restored", ("native", "native_read")),
        ])
        session_report = {"turns": []}
        model_mounts.run(AGENT, binary, session_report, session_mount=True)
        mounted, removed = session_report["turns"]
        context.effect("mounts", mounted["session"] == removed["session"]
                       and mounted["mcp_approval"] == ["once"] and removed["mcp_approval"] == []
                       and removed["mount_revision"] == mounted["mount_revision"] + 1)
        both_report = {"turns": []}
        model_mounts.run(AGENT, binary, both_report, both_sources=True)
        both, project_only = both_report["turns"]
        context.effect("mounts", both["executions"] == {"project": 1, "session": 1}
                       and project_only["executions"] == {"project": 1, "session": 0}
                       and both_report["removed_approval_replay_status"] == 404)
        revocation_report = {"turns": []}
        model_mounts.run(AGENT, binary, revocation_report, in_flight=True)
        inflight, revoked = revocation_report["turns"]
        context.effect("mounts", inflight["stdio_reaped"] is True and revoked["relay_requests"] == []
                       and revocation_report["removed_approval_replay_status"] == 404)
        report = {"turns": []}
        coexistence(AGENT, binary, report, phases=IFLOW_NATIVE_PHASES)
        expected = [
            ("baseline", "native_read", 1, 0),
            ("native-rejected", "native_read:reject", 1, 0),
            ("native-cancelled", "native_read:cancel", 0, 1),
        ]
        context.check("approval", len(report["turns"]) == len(expected))
        for row, (phase, decision, done, errors) in zip(report["turns"], expected):
            context.effect("approval", row["phase"] == phase and row["skill_approvals"] == ["native", decision]
                           and (row["done"], row["errors"], row["mcp_calls"]) == (done, errors, 0))
    context.check("approval", get(context, "approval", "/permission" + query) == [])


def run(context):
    results = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    node = shutil.which("node", path=context.env["PATH"])
    if node is None:
        results["installation"]["reason"] = "runtime_unavailable"
        return results
    node = Path(node).resolve(strict=True)
    verify_elf(node, context.architecture)
    installed, reason = install(context, node)
    if installed is None:
        results["installation"]["reason"] = reason
        return results
    runtime, spec = installed
    results["installation"] = PASSED

    query = "?" + urlencode({"directory": str(context.workspace)})
    local_key, managed_key = secrets.token_hex(24), secrets.token_hex(24)
    context.env["ACP_COEXISTENCE_KEY"] = managed_key
    with model_server(iflow.Handler, local_key) as local, model_server(iflow.Handler, managed_key) as managed:
        local.probe = TextProbe(LOCAL_MODEL)
        managed.probe = TextProbe(iflow.MODEL)
        native = context.home / ".iflow"
        native.mkdir(mode=0o700, exist_ok=True)
        settings = native / "settings.json"
        settings.write_text(json.dumps({
            "apiKey": local_key, "baseUrl": f"http://127.0.0.1:{local.server_port}/v1",
            "modelName": LOCAL_MODEL, "selectedAuthType": "openai-compatible",
            "disableAutoUpdate": True, "usageStatisticsEnabled": False,
        }))
        settings.chmod(0o600)
        with platform_process([spec["command"], *spec["args"]], context.workspace, context.env,
                              context.root / "iflow-native.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1
                          and hello["agentCapabilities"]["loadSession"] is True)

        context.start_gateway()
        context.request("launch", "/global/config", {
            "workspace_dir": str(context.workspace),
            "agents": {AGENT_PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                "defaults": {"skills": {"mode": "fixed", "value": []},
                             "mcp": {"mode": "fixed", "value": []}}}},
            "providers": {PROVIDER: {
                "api": f"http://127.0.0.1:{managed.server_port}{iflow.API_PATH}", "adapter": iflow.ADAPTER,
                "env": ["ACP_COEXISTENCE_KEY"], "models": {iflow.MODEL: {
                    "status": "active", "temperature": True, "tool_call": True,
                    "limit": {"context": 100000, "output": 1024},
                }},
            }},
        }, method="PATCH")
        for source, server in (("cli_local", local), ("session_model", managed)):
            lifecycle(context, query, source, server)
            results[source] = {"status": "passed", "upstream": "loopback"}
        verify_mounts_and_approval(context, query, runtime)
        context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)

    for phase in ("launch", "continuation", "cancellation", "recovery", "mounts", "approval", "cleanup"):
        results[phase] = PASSED
    return results
