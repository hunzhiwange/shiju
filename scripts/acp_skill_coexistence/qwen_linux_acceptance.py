"""Verify the fixed Qwen native ACP route and its Linux capability gates."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
from threading import Event
import time
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import ROOT, platform_process, require
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import qwen

AGENT = "qwen"
PROFILE = "acp-qwen"
INSTALL = "/desktop/acp-install/qwen"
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
        observed = (any(row["type"] == "chat.error" and reason in str(row) for row in rows)
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    manifest = qwen.linux_manifest()
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["managed_revision"]
    entry = runtime / "qwen-acp.mjs"
    context.check(phase, get(context, phase, INSTALL)["supported"] is True and not runtime.exists())
    if not all(shutil.which(name, path=context.env["PATH"]) for name in ("python3", "node", "npm")):
        return None, {"status": "blocked", "reason": "runtime_unavailable"}
    node = subprocess.run(["node", "--version"], env=context.env, capture_output=True, timeout=10)
    version = re.fullmatch(rb"v(\d+)\.\d+\.\d+\s*", node.stdout)
    if node.returncode != 0 or version is None or int(version[1]) < 22:
        return None, {"status": "blocked", "reason": "runtime_unavailable"}
    for _ in range(2):
        report = get(context, phase, INSTALL + "?report=true", method="POST")
        if not report["success"]:
            return None, {"status": "blocked", "reason": "artifact_unavailable"}
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == manifest["args"]
                       and not spec.get("env") and get(context, phase, INSTALLED)[AGENT] is True)

    _, artifact = qwen.verify_package(runtime, linux_arch=context.architecture)
    package = runtime / "node_modules" / manifest["package"]
    for name in artifact["native_sha256"]:
        if not name.endswith(".so"):
            verify_elf(package / name, context.architecture)
    source = ROOT / "patches/acp-model-source/qwen/launch-linux.mjs"
    context.check(phase, entry.read_bytes() == source.read_bytes())
    chunk = package / next(iter(manifest["overlay_files"]))
    original_chunk = chunk.read_bytes()
    try:
        chunk.write_bytes(original_chunk + b"\n")
        context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False)
    finally:
        chunk.write_bytes(original_chunk)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry)
                   and get(context, phase, INSTALLED)[AGENT] is True)
    return entry, PASSED


def configure_profile(context, phase, *, skills=(), mcp=()):
    defaults = {key: {"mode": "fixed", "value": value}
                for key, value in (("skills", skills), ("mcp", mcp))}
    context.request(phase, "/global/config", {"workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}}}, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Qwen Linux acceptance"})["id"]


def chat(context, session, prompt):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": False},
            "messages": [{"role": "user", "content": prompt}]}


class NativeProbe(qwen.Probe):
    def __init__(self, history=(), *, hold=False, target=None, deny=False):
        super().__init__({}, mounted=False, rejected=False)
        self.prompt = "Qwen Linux fixture " + secrets.token_hex(16)
        self.reply = "QWEN_NATIVE_" + secrets.token_hex(16)
        self.history = history
        self.hold = hold
        self.target = target
        self.deny = deny
        self.content = secrets.token_hex(24)
        self.started = Event()
        self.release = Event()

    def response(self, body):
        require(body["model"] == qwen.MODEL, "unexpected Qwen native model")
        messages = body["messages"]
        tools = {tool["function"]["name"]: tool["function"] for tool in body.get("tools", [])}
        if not body.get("stream") and list(tools) == ["respond_in_schema"]:
            return self.classifier_response(tools, messages)
        users = json.dumps([message["content"] for message in messages if message["role"] == "user"])
        if not body.get("stream") or self.prompt not in users:
            return {"role": "assistant", "content": "Ready"}, "stop"
        require(all(prompt in users for prompt in self.history), "missing Qwen conversation history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(35), "cancelled model fixture was not released")
        if self.target is not None:
            if "write" not in self.calls:
                return self.call(tools, "write", "write_file",
                                 {"file_path": str(self.target), "content": self.content})
            result = self.result([row for row in messages if row["role"] == "tool"], "write").lower()
            if self.deny:
                require(any(word in result for word in ("blocked", "cancel", "denied", "reject")),
                        "hard denial was not returned to the model")
            else:
                require(self.target.read_text() == self.content, "approved write had no file effect")
        return {"role": "assistant", "content": self.reply}, "stop"


def check_gates(context, query, probe):
    phase = "session_model"
    capabilities = get(context, phase, "/acp-model-source/qwen")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in capabilities)
    context.rejection(phase, {"source": "session_model", "status": "unsupported",
                              "reason": "unsupported_cli"} in capabilities)
    session = new_session(context, phase, query)
    rejects(context, phase, f"/session/{session}/acp-model-source" + query,
            {"agent": AGENT, "selection": {"source": "session_model"}},
            "no verified entry point for the selected model source", method="PUT")

    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    attachment, audit = context.root / "mcp-value", context.root / "mcp-audit"
    attachment.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", attachment, audit) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for selection, reason in [
                ({"skills": [skill["name"]]}, "no verified Linux skill directory mount"),
                ({"mcp": [mcp["name"]]}, "no verified Linux session MCP launch"),
            ]:
                configure_profile(context, "mounts", **selection)
                session = new_session(context, "mounts", query)
                rejects(context, "mounts", "/chat/stream" + query,
                        chat(context, session, probe.prompt), reason)
        finally:
            config.unlink()
            configure_profile(context, "mounts")
    context.check("mounts", not audit.exists() and probe.requests == 0 and probe.failure is None)


def running_entry(entry):
    for process in Path("/proc").iterdir():
        if not process.name.isdecimal():
            continue
        try:
            argv = (process / "cmdline").read_bytes().split(b"\0")
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
        if str(entry).encode() in argv[1:2]:
            return True
    return False


def complete(context, phase, rows, probe):
    answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
    context.effect(phase, probe.reply in answer and sum(row["type"] == "chat.done" for row in rows) == 1
                   and all(row["type"] != "chat.error" for row in rows) and probe.failure is None)


def turn(context, phase, query, session, server, history=(), *, cancel_entry=None):
    probe = server.probe = NativeProbe(history, hold=cancel_entry is not None)
    path, body = "/chat/stream" + query, chat(context, session, probe.prompt)
    if cancel_entry is None:
        complete(context, phase, events(context.request(phase, path, body)), probe)
    else:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, path, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20) and running_entry(cancel_entry))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                rows = events(pending.result(timeout=15))
                context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                          for row in rows) == 1
                               and all(row["type"] != "chat.done" for row in rows))
            finally:
                probe.release.set()
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return probe.prompt


def matches_write(metadata, probe):
    if metadata.get("requested_channel") != "desktop-acp" or "write" not in probe.calls:
        return False
    arguments = metadata.get("arguments")
    if not arguments:
        return metadata.get("title") in {f"{prefix}: {probe.target.name}"
                                          for prefix in ("Confirm Write", "Writing to", "Write to")}
    return (isinstance(arguments, dict)
            and arguments.get("file_path") in (str(probe.target), probe.target.name)
            and arguments.get("content") == probe.content)


def write_turn(context, phase, query, session, server, history, *, deny=False):
    target = context.workspace / ("denied.txt" if deny else "approved.txt")
    probe = server.probe = NativeProbe(history, target=target, deny=deny)
    path, body = "/chat/stream" + query, chat(context, session, probe.prompt)
    if deny:
        body["options"].update(acp_permission_mode="deny-all", acp_non_interactive_permissions="deny")
        rows = events(context.request(phase, path, body))
        call_id = probe.calls.get("write")
        failed = any(row["type"] == "chat.tool" and row.get("call_id") == call_id
                     and row.get("kind") == "complete" and row.get("status") == "failed"
                     for row in rows)
        context.rejection(phase, call_id is not None and (failed or "write" in probe.completed)
                          and not target.exists() and probe.failure is None
                          and get(context, phase, "/permission" + query) == [])
        return probe.prompt

    decisions = []
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(context.request, phase, path, body)
        while not pending.done():
            for row in get(context, phase, "/permission" + query):
                if row["session_id"] != session:
                    continue
                decision = "once" if not decisions and matches_write(row["metadata"], probe) else "reject"
                reply = get(context, phase, f"/permission/{row['id']}/reply" + query, {"reply": decision})
                context.check(phase, reply is True)
                decisions.append(decision)
            time.sleep(0.05)
        rows = events(pending.result())
    complete(context, phase, rows, probe)
    context.effect(phase, decisions == ["once"] and "write" in probe.completed
                   and target.is_file() and target.read_text() == probe.content)
    return probe.prompt


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    entry, result["installation"] = install(context)
    if entry is None:
        return result
    query = "?" + urlencode({"directory": str(context.workspace)})
    configure_profile(context, "launch")

    with model_server(qwen.Handler, secrets.token_hex(24)) as server:
        server.probe = NativeProbe()
        home = context.home / ".qwen"
        home.mkdir(mode=0o700, exist_ok=True)
        recipe = json.loads((ROOT / "patches/acp-model-source/qwen/recipe.json").read_text())
        settings = recipe["cli-local"]["files"]["settings.json"]
        for key, value in {"key": server.key, "endpoint": f"http://127.0.0.1:{server.server_port}/v1",
                           "model": qwen.MODEL, "root": str(home)}.items():
            # Replace inside the recipe's JSON string values.
            settings = settings.replace("{{" + key + "}}", json.dumps(value)[1:-1])
        with (home / "settings.json").open("x", opener=lambda path, flags: os.open(path, flags, 0o600)) as file:
            file.write(settings)
        project = context.workspace / ".qwen"
        project.mkdir(mode=0o700)
        (project / "settings.json").write_text(json.dumps({"permissions": {"ask": ["write_file"]}}))
        context.env["QWEN_HOME"] = str(home)
        context.start_gateway()

        spec = get(context, "launch", DEFAULTS)[AGENT]
        context.check("launch", spec["command"] == str(entry) and spec["args"] == ["--acp"])
        check_gates(context, query, server.probe)
        with platform_process([spec["command"], *spec["args"]], context.workspace,
                              context.env, context.root / "qwen-acp.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1
                          and hello["agentInfo"]["name"] == "qwen-code"
                          and hello["agentInfo"]["version"] == "0.26.7"
                          and hello["agentCapabilities"]["loadSession"] is True)
        session = new_session(context, "launch", query)
        first = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT
                       and summary["full_access"] is False)
        result["launch"] = PASSED

        second = turn(context, "continuation", query, session, server, [first])
        result["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, [first, second], cancel_entry=entry)
        last = turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = PASSED
        approved = write_turn(context, "approval", query, session, server, [first, second, last])

        context.close_gateway()
        context.check("recovery", not running_entry(entry))
        context.start_gateway()
        context.check("recovery", get(context, "recovery", DEFAULTS)[AGENT]["command"] == str(entry))
        history = [first, second, last, approved]
        recovered = turn(context, "recovery", query, session, server, history)
        write_turn(context, "approval", query, session, server, [*history, recovered], deny=True)
        result["recovery"] = PASSED
        result["approval"] = PASSED

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not running_entry(entry))
    result["cleanup"] = PASSED
    return result
