"""Check Poolside's pinned native ACP and the Linux managed gates through ShiJu."""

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
from verify_acp_linux_backend import AcceptanceError, PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import poolside

AGENT = "poolside"
PROFILE = "acp-poolside"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}


def get(context, phase, path, body=None, *, method=None):
    return json.loads(context.request(phase, path, body, method))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def rejects(context, phase, route, body, reason, *, method=None):
    try:
        stream = context.request(phase, route, body, method)
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        rows = events(stream)
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    release, artifact = poolside.linux_artifact(context.architecture)
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    entry = runtime / f"poolside-{release['version']}-linux-cli-v1" / "pool"
    context.check(phase, get(context, phase, INSTALL)["supported"] is True
                  and not entry.exists() and get(context, phase, INSTALLED)[AGENT] is False)
    if not (Path("/usr/bin/curl").is_file() and shutil.which("python3", path=context.env["PATH"])):
        return None, {"status": "blocked", "reason": "runtime_unavailable"}

    for _ in range(2):
        report = get(context, phase, INSTALL + "?report=true", method="POST")
        if not report["success"]:
            return None, {"status": "blocked", "reason": "artifact_unavailable"}
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == ["acp"]
                       and not spec.get("env") and get(context, phase, INSTALLED)[AGENT] is True)
    try:
        verify_elf(entry, context.architecture)
    except AcceptanceError:
        context.check(phase, False)
    context.check(phase, sha256(entry) == artifact["native_sha256"])
    version = subprocess.run([str(entry), "--version"], env=context.env, cwd=context.workspace,
                             capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0 and version.stdout.strip() == release["version"].encode())
    context.check(phase, not (runtime / release["runtime_dir"]).exists())
    # Keep the executable otherwise valid so detection needs a digest check.
    with entry.open("r+b") as binary:
        binary.seek(-1, os.SEEK_END)
        original = binary.read(1)
        try:
            binary.seek(-1, os.SEEK_END)
            binary.write(bytes([original[0] ^ 1]))
            binary.flush()
            context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False)
        finally:
            binary.seek(-1, os.SEEK_END)
            binary.write(original)
    context.effect(phase, sha256(entry) == artifact["native_sha256"]
                   and get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry)
                   and get(context, phase, INSTALLED)[AGENT] is True)
    return entry, PASSED


def running_entries(entry):
    pids = set()
    for process in Path("/proc").iterdir():
        if not process.name.isdecimal():
            continue
        try:
            executable = (process / "exe").readlink()
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
        if executable == entry:
            pids.add(int(process.name))
    return pids


def configure_profile(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query, *, grant=False):
    session = get(context, phase, "/session" + query, {"title": "Poolside Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                                 True, method="PUT") is True)
    return session


def chat(context, session, prompt, *, full_access=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": full_access},
            "messages": [{"role": "user", "content": prompt}]}


class NativeModel:
    def __init__(self, history=(), *, hold=False):
        self.prompt = "Poolside Linux fixture " + secrets.token_hex(16)
        self.reply = "POOLSIDE_NATIVE_" + secrets.token_hex(16)
        self.history = history
        self.hold = hold
        self.requests = 0
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
        if self.prompt not in users:
            return {"content": "Poolside fixture session"}, "stop"
        require(body["model"] == poolside.MODEL and body.get("stream") is True,
                "unexpected Poolside native model transport")
        require(all(prompt in users for prompt in self.history), "missing Poolside conversation history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(40), "Poolside cancellation did not release the fixture")
        return {"content": self.reply}, "stop"


def check_gates(context, query, probe):
    phase = "session_model"
    capabilities = get(context, phase, f"/acp-model-source/{AGENT}")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in capabilities)
    context.rejection(phase, {"source": "session_model", "status": "unsupported",
                              "reason": "unsupported_cli"} in capabilities)
    session = new_session(context, phase, query)
    rejects(context, phase, f"/session/{session}/acp-model-source" + query,
            {"agent": AGENT, "selection": {"source": "session_model"}},
            "no verified entry point for the selected model source", method="PUT")

    stream = "/chat/stream" + query
    rejects(context, "approval", stream, chat(context, session, probe.prompt, full_access=False),
            "requires a current full access grant for native tools")
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    attachment, audit = context.root / "mcp-value", context.root / "mcp-audit"
    attachment.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", attachment, audit) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            configure_profile(context, "mounts", skills=[skill["name"]])
            session = new_session(context, "mounts", query, grant=True)
            rejects(context, "mounts", stream, chat(context, session, probe.prompt),
                    "no verified Linux skill directory mount")

            configure_profile(context, "mounts", mcp=[mcp["name"]])
            session = new_session(context, "mounts", query, grant=True)
            rejects(context, "mounts", stream, chat(context, session, probe.prompt),
                    "no verified Linux session MCP launch")
        finally:
            config.unlink()
            configure_profile(context, "mounts")
    context.check("approval", not audit.exists() and probe.requests == 0 and probe.failure is None
                  and get(context, "approval", "/permission" + query) == [])


def turn(context, phase, query, session, server, history=(), *, cancel_entry=None):
    probe = server.probe = NativeModel(history, hold=cancel_entry is not None)
    route, body = "/chat/stream" + query, chat(context, session, probe.prompt)
    if cancel_entry is not None:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                context.check("launch", bool(running_entries(cancel_entry)))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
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
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return probe.prompt


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    entry, result["installation"] = install(context)
    if entry is None:
        return result
    query = "?" + urlencode({"directory": str(context.workspace)})
    configure_profile(context, "launch")

    with model_server(poolside.Handler, secrets.token_hex(24)) as server:
        server.probe = NativeModel()
        # Native account fixture only. No user credentials or Docker daemon are supplied.
        context.env.update(POOLSIDE_STANDALONE_BASE_URL=f"http://127.0.0.1:{server.server_port}",
                           POOLSIDE_STANDALONE_MODEL=poolside.MODEL, POOLSIDE_API_KEY=server.key,
                           DOCKER_HOST=f"unix://{context.root / 'disabled-docker.sock'}",
                           NO_PROXY="127.0.0.1")
        context.start_gateway()
        spec = get(context, "launch", DEFAULTS)[AGENT]
        context.check("launch", spec["command"] == str(entry) and spec["args"] == ["acp"])
        check_gates(context, query, server.probe)

        with platform_process([spec["command"], *spec["args"]], context.workspace,
                              context.env, context.root / "pool-acp.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1)
        session = new_session(context, "launch", query, grant=True)
        first = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT
                       and summary["full_access"] is True)
        result["launch"] = PASSED

        second = turn(context, "continuation", query, session, server, [first])
        result["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, [first, second], cancel_entry=entry)
        last = turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = PASSED

        context.close_gateway()
        context.check("recovery", not running_entries(entry))
        context.start_gateway()
        context.check("recovery", get(context, "recovery", DEFAULTS)[AGENT]["command"] == str(entry))
        turn(context, "recovery", query, session, server, [first, second, last])
        result["recovery"] = PASSED

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not running_entries(entry))
    result["cleanup"] = PASSED
    return result
