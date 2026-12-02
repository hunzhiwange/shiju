"""Exercise the pinned Linux OpenCode entry through the production gateway."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import opencode

AGENT = "opencode"
PROFILE = "acp-opencode"
ARGS = ["acp"]
INSTALL = "/desktop/acp-install/opencode"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}


def get(context, phase, path, *args, **kwargs):
    return json.loads(context.request(phase, path, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, path, body, detail, **kwargs):
    try:
        response = context.request(phase, path, body, **kwargs)
    except GatewayError as error:
        denied = error.status == 400 and detail in str(error)
    else:
        frames = events(response)
        denied = (any(row["type"] == "chat.error" and detail in str(row.get("error")) for row in frames)
                  and all(row["type"] != "chat.done" for row in frames))
    context.rejection(phase, denied)


def install(context):
    phase = "installation"
    if not Path("/usr/bin/curl").is_file() or not shutil.which("python3", path=context.env["PATH"]):
        return None, "runtime_unavailable"
    manifest, target = opencode.linux_review(context.architecture)
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["revision"]
    entry = runtime / opencode.LINUX_ENTRY
    context.check(phase, not runtime.exists() and get(context, phase, INSTALLED)[AGENT] is False)
    if get(context, phase, INSTALL)["supported"] is not True:
        return None, "gateway_route_unavailable"

    route = INSTALL + "?report=true"
    if get(context, phase, route, method="POST")["success"] is not True:
        return None, "artifact_unavailable"
    discovered = get(context, phase, DEFAULTS)[AGENT]
    context.check(phase, discovered["command"] == str(entry) and discovered["args"] == ARGS)
    original = entry.stat()
    context.check(phase, get(context, phase, route, method="POST")["success"] is True)
    context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True
                   and entry.stat().st_ino == original.st_ino)
    verify_elf(entry, context.architecture)
    context.effect(phase, entry.resolve() == entry and sha256(entry) == target["patched_sha256"])
    version = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                             capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0 and version.stdout.strip() == manifest["version"].encode())

    # Append one byte while preserving the ELF header, then restore the private fixture.
    try:
        with entry.open("ab") as binary:
            binary.write(b"\n")
        context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False)
        context.rejection(phase, get(context, phase, route, method="POST")["success"] is False)
    finally:
        with entry.open("r+b") as binary:
            binary.truncate(original.st_size)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry)
                   and get(context, phase, INSTALLED)[AGENT] is True)
    return entry, None


def configure(context, phase, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                          "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def grant(context, phase, query, session, allowed=True):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                             allowed, method="PUT") is allowed)


def new_session(context, phase, query):
    session = get(context, phase, "/session" + query, {"title": "OpenCode Linux acceptance"})["id"]
    grant(context, phase, query, session)
    return session


def chat(context, session, prompt, *, full_access=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": full_access},
            "messages": [{"role": "user", "content": prompt}]}


def configure_native_model(context, server):
    model = "fixture/" + opencode.MODEL
    settings = {"enabled_providers": ["fixture"], "model": model, "small_model": model,
                "autoupdate": False, "share": "disabled", "plugin": [],
                "provider": {"fixture": {
                    "name": "OpenCode Linux fixture", "npm": "@ai-sdk/openai-compatible",
                    "options": {"baseURL": f"http://127.0.0.1:{server.server_port}/v1",
                                "apiKey": "{env:OPENCODE_FIXTURE_KEY}"},
                    "models": {opencode.MODEL: {
                        "name": "Fixture", "tool_call": True, "reasoning": True,
                        "reasoning_options": [],
                        "variants": {"default": {}, "high": {"reasoningEffort": "high"}},
                        "limit": {"context": 100000, "output": 2048},
                    }},
                }}}
    context.env.update(OPENCODE_CONFIG_CONTENT=json.dumps(settings), OPENCODE_FIXTURE_KEY=server.key,
                       OPENCODE_DISABLE_AUTOUPDATE="1", OPENCODE_DISABLE_MODELS_FETCH="1",
                       OPENCODE_TEST_HOME=str(context.home))
    # A valid executable override must not displace an installed reviewed built-in.
    context.env["OPENCODE_BIN"] = sys.executable


class TextProbe:
    def __init__(self, history=(), *, hold=False):
        self.prompt = "OpenCode Linux turn " + secrets.token_hex(16)
        self.reply = "OPENCODE_LINUX_" + secrets.token_hex(16)
        self.history = history
        self.hold = hold
        self.count = 0
        self.streams = 0
        self.failure = None
        self.efforts = []
        self.started = Event()
        self.release = Event()

    def response(self, body):
        self.count += 1
        require(body["model"] == opencode.MODEL, "unexpected native OpenCode model")
        messages = body["messages"]
        if not body.get("stream") or not any(
            row["role"] == "user" and self.prompt in json.dumps(row["content"]) for row in messages
        ):
            return {"content": "Fixture session"}, "stop"
        require(all(any(row["role"] == "assistant" and reply in json.dumps(row["content"])
                        for row in messages) for reply in self.history),
                "OpenCode did not send previous assistant replies")
        self.streams += 1
        self.efforts.append(body.get("reasoning_effort"))
        self.started.set()
        if self.hold:
            require(self.release.wait(35), "OpenCode cancellation did not release the fixture")
        return {"content": self.reply}, "stop"


def check_text(context, phase, frames, reply):
    answer = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
    context.effect(phase, reply in answer
                   and sum(row["type"] == "chat.done" for row in frames) == 1
                   and all(row["type"] != "chat.error" for row in frames))


def check_native_effort(context, entry, server):
    phase = "cli_local"
    env = dict(context.env, SHIJU_OPENCODE_SKILL_ROOT="", OPENCODE_PURE="1")
    with platform_process([str(entry), *ARGS], context.workspace, env,
                          context.root / "opencode-native.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check(phase, hello["protocolVersion"] == 1
                      and hello["agentCapabilities"]["loadSession"] is True)
        session, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
        session_id = session["sessionId"]
        for value in (None, "high"):
            if value:
                peer.call("session/set_config_option",
                          {"sessionId": session_id, "configId": "effort", "value": value})
            probe = server.probe = TextProbe()
            result, frames = peer.call("session/prompt", {"sessionId": session_id, "prompt": [
                {"type": "text", "text": probe.prompt},
            ]})
            context.check(phase, result["stopReason"] == "end_turn" and probe.failure is None
                          and probe.efforts == [value] and probe.reply in "".join(text_updates(frames)))


def turn(context, phase, query, session, server, history=(), *, cancel=False):
    probe = server.probe = TextProbe(history, hold=cancel)
    route, body = "/chat/stream" + query, chat(context, session, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
                frames = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) == 1
                       and all(row["type"] != "chat.done" for row in frames))
    else:
        check_text(context, phase, events(context.request(phase, route, body)), probe.reply)
    context.check(phase, probe.streams == 1 and probe.failure is None)
    return probe.reply


def check_gates(context, query, server, selected):
    probe = server.probe = TextProbe()
    phase = "session_model"
    capabilities = get(context, phase, "/acp-model-source/opencode")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in capabilities)
    context.rejection(phase, {"source": "session_model", "status": "unsupported",
                              "reason": "unsupported_cli"} in capabilities)
    session = new_session(context, phase, query)
    reject(context, phase, f"/session/{session}/acp-model-source" + query,
           {"agent": AGENT, "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", method="PUT")
    route = "/chat/stream" + query
    reject(context, "approval", route, chat(context, session, probe.prompt, full_access=False),
           "requires a current full access grant for native tools")

    attachment, audit = context.root / "mount-value", context.root / "mount-audit"
    attachment.write_text(secrets.token_hex(24))
    config_path = context.workspace / ".vwacprc.json"
    with context.mcp_server("stdio", attachment, audit) as mcp:
        config_path.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, detail in (
                ("skills", selected["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure(context, "mounts", **{kind: [name]})
                session = new_session(context, "mounts", query)
                reject(context, "mounts", route, chat(context, session, probe.prompt), detail)
        finally:
            config_path.unlink()
            configure(context, "mounts")
    context.check("mounts", not audit.exists() and probe.count == 0 and probe.failure is None)
    context.check("approval", get(context, "approval", "/permission" + query) == [])


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    entry, reason = install(context)
    if entry is None:
        result["installation"]["reason"] = reason
        return result
    result["installation"] = PASSED

    query = "?" + urlencode({"directory": str(context.workspace)})
    selected = context.workspace / ".shiju-harness/skills"
    skills = {"native": make_skill(context.workspace / opencode.NATIVE_DIR, "native"),
              "selected": make_skill(selected, "selected"),
              "unselected": make_skill(selected, "unselected")}
    with model_server(opencode.Handler, secrets.token_hex(24)) as server:
        configure_native_model(context, server)
        check_native_effort(context, entry, server)
        context.start_gateway()
        configure(context, "launch")
        check_gates(context, query, server, skills["selected"])

        session = new_session(context, "launch", query)
        first = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        binding = get(context, "launch", f"/session/{session}/ui/summary" + query)
        spec = get(context, "launch", DEFAULTS)[AGENT]
        context.effect("launch", binding["agent_binding"]["acp_agent"] == AGENT
                       and binding["full_access"] is True
                       and spec["command"] == str(entry) and spec["args"] == ARGS)
        result["launch"] = PASSED

        # Positive native tools with an empty projection. The fixture checks the
        # native Skill catalog and matches both tool results to their call IDs.
        native = server.probe = opencode.Probe({"skills": skills, "mcp": secrets.token_hex(24)},
                                              mounted=False, rejected=False)
        native_session = new_session(context, "mounts", query)
        frames = events(context.request("mounts", "/chat/stream" + query,
                                        chat(context, native_session, "Read the native fixture.")))
        check_text(context, "mounts", frames, "COEXISTENCE_DONE")
        context.check("mounts", native.failure is None and set(native.completed) == {"native", "native_read"})

        second = turn(context, "continuation", query, session, server, [first])
        result["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, [first, second], cancel=True)
        last = turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = PASSED

        grant(context, "recovery", query, session, False)
        context.start_gateway()
        probe = server.probe = TextProbe()
        body = chat(context, session, probe.prompt)
        del body["options"]["full_access"]
        reject(context, "recovery", "/chat/stream" + query, body,
               "requires a current full access grant for native tools")
        context.check("recovery", probe.count == 0 and probe.failure is None)
        grant(context, "recovery", query, session)
        turn(context, "recovery", query, session, server, [first, second, last])
        result["recovery"] = PASSED

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = PASSED
    return result
