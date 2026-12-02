"""Check the pinned DimCode install and CLI-local lifecycle through the Linux gateway."""

from concurrent.futures import ThreadPoolExecutor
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
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import make_skill, model_server

from . import dimcode

AGENT = "dimcode"
PROFILE = "acp-dimcode"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
MANIFEST = ROOT / "patches/acp-model-source/dimcode/linux-artifacts.json"
ARGS = ["acp"]


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def frames(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def rejected(context, phase, route, body, message, *, method=None):
    try:
        response = context.request(phase, route, body, method=method)
    except GatewayError as error:
        observed = error.status == 400 and message in str(error)
    else:
        events = frames(response)
        observed = (any(item["type"] == "chat.error" and message in str(item.get("error"))
                        for item in events)
                    and all(item["type"] != "chat.done" for item in events))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    manifest = json.loads(MANIFEST.read_text())
    target = manifest["targets"][context.architecture]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    executable = runtime / manifest["revision"] / manifest["bin"]
    context.check(phase, manifest["version"] == "0.5.28" and manifest["revision"] == dimcode.REVISION)
    context.check(phase, not executable.exists())
    cold_command = get(context, phase, DEFAULTS)[AGENT]["command"]
    # A system-provided dim may be discovered, but a cold launch must not invoke npx.
    context.check(phase, not cold_command or Path(cold_command).name == "dim")
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    if not os.access("/usr/bin/curl", os.X_OK) or not shutil.which("python3", path=context.env["PATH"]):
        return None, blocked("runtime_unavailable")

    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not receipt.get("success"):
            return None, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(executable) and spec["args"] == ARGS)
        context.check(phase, executable.resolve(strict=True) == executable)
        verify_elf(executable, context.architecture)
        context.effect(phase, sha256(executable) == target["managed_sha256"])
    version = subprocess.run([str(executable), "--version"], cwd=context.workspace, env=context.env,
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0
                  and version.stdout.strip() == f"dimcode {manifest['version']}".encode())

    original = executable.with_name("dim-original")
    executable.rename(original)
    try:
        executable.write_bytes(b"invalid DimCode fixture")
        executable.chmod(0o700)
        context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"])
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        context.rejection(phase, receipt["success"] is False)
    finally:
        original.replace(executable)
    spec = get(context, phase, DEFAULTS)[AGENT]
    context.check(phase, spec["command"] == str(executable) and spec["args"] == ARGS)
    return executable, {"status": "passed"}


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "DimCode Linux acceptance"})["id"]


def check_sources(context, query, session):
    phase = "session_model"
    sources = get(context, phase, "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in sources)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    rejected(context, phase, route, {"agent": AGENT, "selection": {"source": phase}},
             "no verified entry point for the selected model source", method="PUT")
    result = get(context, "cli_local", route,
                 {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", result["selected_model"] == {"source": "cli_local"})


def configure_profile(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def native_environment(context, server):
    state = context.home / "dimcode-fixture"
    state.mkdir(mode=0o700)
    provider = "dimcode-loopback"
    selected = {"providerId": provider, "modelId": dimcode.MODEL}
    files = {
        "config.json": {"defaultProvider": provider, "defaultModel": dimcode.MODEL,
                        "subagentModel": selected, "assistantModel": selected,
                        "metadata": {"subagentDefaultMigratedV1": True}},
        "providers.json": {"providers": [{
            "providerId": provider, "enabled": True, "apiKey": server.key,
            "baseUrl": f"http://127.0.0.1:{server.server_port}/v1",
            "metadata": {"adapter": "openai-compatible", "activeModelId": dimcode.MODEL,
                         "models": [{"id": dimcode.MODEL}]},
        }]},
    }
    for name, value in files.items():
        with os.fdopen(os.open(state / name, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as f:
            json.dump(value, f)
    context.env["DIMCODE_HOME"] = str(state)


class Probe:
    def __init__(self, entry, *, previous=None, foreign=None, pause=False):
        self.entry = str(entry)
        self.previous = previous
        self.foreign = foreign
        self.pause = pause
        self.prompt = "DimCode fixture " + secrets.token_hex(16)
        self.reply = "DIMCODE_ACK_" + secrets.token_hex(16)
        self.failure = None
        self.requests = 0
        self.started = Event()
        self.release = Event()

    def response(self, body):
        require(body.get("model") == dimcode.MODEL and body.get("stream") is True,
                "unexpected DimCode native model request")
        messages = body["messages"]
        require(any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                    for row in messages), "missing DimCode fixture prompt")
        history = [json.dumps(row["content"]) for row in messages if row["role"] == "assistant"]
        if self.previous:
            require(any(self.previous in content for content in history), "missing DimCode history")
        if self.foreign:
            require(self.foreign not in json.dumps(messages), "DimCode session history leaked")
        require(self.entry in dimcode_executables(), "no pinned DimCode process at the model request")
        self.requests += 1
        self.started.set()
        if self.pause:
            self.release.wait(20)
        return {"content": self.reply}, "stop"


def dimcode_executables():
    entries = set()
    for path in Path("/proc").glob("[0-9]*/exe"):
        try:
            entry = os.readlink(path)
        except OSError:
            continue
        if dimcode.REVISION in Path(entry).parts:
            entries.add(entry)
    return entries


def turn(context, phase, query, body, server, entry, *, previous=None, foreign=None, cancel=False):
    probe = server.probe = Probe(entry, previous=previous, foreign=foreign, pause=cancel)
    request = {**body, "messages": [{"role": "user", "content": probe.prompt}]}
    route = "/chat/stream" + query
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, request,
                                 extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                events = frames(future.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in events) == 1
                       and all(row["type"] != "chat.done" for row in events))
    else:
        events = frames(context.request(phase, route, request))
        text = "".join(row["delta"] for row in events if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in text and sum(row["type"] == "chat.done" for row in events) == 1
                       and all(row["type"] != "chat.error" for row in events))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return probe.reply


def check_mount_gates(context, query, body, server, entry):
    phase = "mounts"
    marker = context.root / "dimcode-mcp-marker"
    marker.write_text(secrets.token_hex(24))
    audit = context.root / "dimcode-mcp-audit"
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    with dimcode.mcp_server(context.workspace, marker, audit) as mcp:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [mcp]}))
        for kind, name, message in (
            ("skills", skill["name"], "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            configure_profile(context, phase, **{kind: [name]})
            probe = server.probe = Probe(entry)
            rejected(context, phase, "/chat/stream" + query,
                     {**body, "session_id": new_session(context, phase, query),
                      "messages": [{"role": "user", "content": probe.prompt}]}, message)
            context.check(phase, probe.requests == 0 and probe.failure is None and not audit.exists())


def cleanup(context, query, entry):
    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed
                   and (entry is None or str(entry) not in dimcode_executables()))
    return {"status": "passed"}


def run(context):
    results = {phase: blocked("capability_unverified") for phase in PHASES}
    results["session_model"] = blocked("source_unverified")
    query = "?" + urlencode({"directory": str(context.workspace)})
    entry, results["installation"] = install(context)
    if entry is None:
        results["launch"] = blocked(results["installation"]["reason"])
        results["cleanup"] = cleanup(context, query, entry)
        return results

    with model_server(dimcode.Handler, secrets.token_hex(24)) as server:
        server.probe = Probe(entry)
        native_environment(context, server)
        with platform_process([str(entry), *ARGS], context.workspace, context.env,
                              context.root / "dimcode-native.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1)
            created, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
            context.check("launch", bool(created["sessionId"]))

        context.start_gateway()
        configure_profile(context, "launch")
        session = new_session(context, "launch", query)
        check_sources(context, query, session)
        body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)}}
        previous = turn(context, "cli_local", query, body, server, entry)
        results["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT
                       and summary["full_access"] is False)
        results["launch"] = {"status": "passed"}

        previous = turn(context, "continuation", query, body, server, entry, previous=previous)
        other = new_session(context, "continuation", query)
        turn(context, "continuation", query, {**body, "session_id": other}, server, entry, foreign=previous)
        results["continuation"] = {"status": "passed"}
        turn(context, "cancellation", query, body, server, entry, previous=previous, cancel=True)
        previous = turn(context, "cancellation", query, body, server, entry, previous=previous)
        results["cancellation"] = {"status": "passed"}

        context.start_gateway()
        options = get(context, "recovery", f"/session/{session}/acp-options" + query)
        context.check("recovery", options["selected_model"] == {"source": "cli_local"})
        turn(context, "recovery", query, body, server, entry, previous=previous)
        results["recovery"] = {"status": "passed"}
        check_mount_gates(context, query, body, server, entry)
        results["cleanup"] = cleanup(context, query, entry)
    return results
