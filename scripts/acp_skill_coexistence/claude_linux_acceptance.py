"""Exercise pinned Claude ACP on the Linux gateway and check closed capability gates."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from types import SimpleNamespace
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import ROOT, platform_process, require, text_updates
from verify_acp_model_source import isolated_environment
from verify_acp_skill_coexistence import interactive_turn, make_skill, model_server

from . import claude

AGENT = "claude"
PROFILE = "claude-linux-fixture"
PROVIDER = "claude-managed-fixture"
PATCH = ROOT / "patches/acp-model-source/claude/apply-model-only.py"


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def install_fixture(context, *, effort):
    phase = "installation"
    prefix = context.root / ("effort" if effort else "legacy")
    npm = shutil.which("npm", path=context.env["PATH"])
    if npm is None or shutil.which("node", path=context.env["PATH"]) is None:
        return None, "runtime_unavailable"
    # Explicit native GNU package for 0.31.0. Omit optional engines so 0.26.0
    # uses cli.js and 0.31.0 cannot pick up a higher-priority musl package.
    result = subprocess.run(
        [npm, "install", "--prefix", str(prefix), "--ignore-scripts", "--omit=optional",
         "--no-audit", "--no-fund", "--registry=https://registry.npmjs.org",
         *claude.linux_pins(context.architecture, effort)],
        cwd=context.workspace, env=context.env, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120,
    )
    if result.returncode:
        return None, "artifact_unavailable"
    modules = prefix / "node_modules"
    entry = modules / ".bin/claude-agent-acp"
    engine = claude.linux_identity(entry, modules, context.architecture, context.env, effort=effort)
    context.check(phase, entry.is_absolute())
    return (entry, engine), None


class FixtureHandler(claude.Handler):
    def do_POST(self):
        self.server.received.set()
        super().do_POST()

    def authorized(self):
        supplied = self.headers.get_all("x-api-key", [])
        bearer = self.headers.get_all("Authorization", [])
        return (bool(supplied or bearer)
                and all(key == self.server.key for key in supplied)
                and all(value == "Bearer " + self.server.key for value in bearer))


class TextProbe:
    def __init__(self, prompt, previous=None, *, model_only=False):
        self.prompt = prompt
        self.previous = previous
        self.reply = "CLAUDE_LINUX_REPLY_" + secrets.token_hex(12)
        self.model_only = model_only
        self.failure = None
        self.requests = 0
        self.started = Event()
        self.hold = None

    def response(self, body):
        require(body["model"] == claude.MODEL, "unexpected Claude model")
        messages = body["messages"]
        user_content = [message["content"] for message in messages if message["role"] == "user"]
        if self.prompt not in json.dumps(user_content):
            return {"content": "No work required"}
        require(body.get("stream") is True, "Claude did not request streaming")
        if self.previous:
            require(any(message["role"] == "assistant" and self.previous in json.dumps(message["content"])
                        for message in messages), "Claude lost the previous assistant turn")
        if self.model_only:
            require(not body.get("tools"), "model-only Claude exposed tools")
        self.requests += 1
        self.started.set()
        if self.hold is not None:
            self.hold.wait(30)
        return {"content": self.reply}

    def approves(self, _metadata):
        return False


def configure_gateway(context, entry, native, managed):
    phase = "installation"
    discovery = get(context, phase, "/global/config/acp/defaults")[AGENT]
    context.effect(phase, discovery["args"] == []
                   and Path(discovery["command"]).resolve(strict=True) == entry.resolve(strict=True)
                   and get(context, phase, "/global/config/acp/installed")[AGENT] is True)
    manifest = json.loads((ROOT / "docs/shiju/acp-model-source/cli-versions.json").read_text())
    release = next(entry for entry in manifest["entries"] if entry["key"] == AGENT)
    fixture = SimpleNamespace(url=f"http://127.0.0.1:{native.server_port}",
                              key=native.key, models=[claude.MODEL])
    discovery["env"] = isolated_environment(release, context.root / "native-state", fixture, "cli-local")
    context.request("launch", "/global/config", {
        "workspace_dir": str(context.workspace),
        "acp": {AGENT: discovery},
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": []},
                                          "mcp": {"mode": "fixed", "value": []}}}},
        "providers": {PROVIDER: {"name": "Private Claude fixture",
                                 "api": f"http://127.0.0.1:{managed.server_port}/v1",
                                 "adapter": claude.ADAPTER, "env": ["SHIJU_CLAUDE_FIXTURE_KEY"],
                                 "models": {claude.MODEL: {"status": "active", "tool_call": True,
                                                           "temperature": True}}}},
    }, method="PATCH")


def source_gate(context, query, session):
    phase = "session_model"
    capabilities = get(context, phase, "/acp-model-source/claude")["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": f"{PROVIDER}/{claude.MODEL}"}}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and
                          "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    native = get(context, "cli_local", route,
                 {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", native.get("selected_model") == {"source": "cli_local"})


def messages(body, prompt):
    return dict(body, messages=[{"role": "user", "content": prompt}])


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def turn(context, phase, query, body, probe, expected):
    stream, approvals, skill_approvals, _ = interactive_turn(
        context.gateway_url, query, body, probe, False,
    )
    rows = events(stream)
    answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
    options = get(context, phase, f"/session/{body['session_id']}/acp-options" + query)
    context.check(phase, options.get("acp_model_source") == "cli_local"
                  and options.get("selected_model") == {"source": "cli_local"})
    context.effect(phase, expected in answer and not probe.failure and probe.requests > 0
                   and not approvals and not skill_approvals
                   and sum(row["type"] == "chat.done" for row in rows) == 1
                   and all(row["type"] != "chat.error" for row in rows))


def cancel(context, server, query, body):
    phase = "cancellation"
    prompt = "Hold " + secrets.token_hex(12)
    probe = server.probe = TextProbe(prompt)
    probe.hold = Event()
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        future = pool.submit(context.request, phase, "/chat/stream" + query, messages(body, prompt),
                             extra_headers={"X-VW-Stream-Request-ID": request_id})
        try:
            context.check(phase, probe.started.wait(20))
            stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
            context.check(phase, stopped["cancelled"] is True)
            rows = events(future.result(timeout=20))
        finally:
            probe.hold.set()
    context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                              for row in rows) == 1
                   and all(row["type"] != "chat.done" for row in rows))


def mount_gate(context, query, body, model):
    phase = "mounts"
    token = context.root / "mcp-token"
    token.write_text(secrets.token_hex(24))
    audit = context.root / "mcp-audit"
    with context.mcp_server("stdio", token, audit) as server:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [server]}))
        context.request(phase, "/global/config", {"agents": {PROFILE: {"defaults": {
            "mcp": {"mode": "fixed", "value": [server["name"]]},
        }}}}, method="PATCH")
        session = get(context, phase, "/session" + query, {"title": "Claude MCP gate"})["id"]
        model.received.clear()
        attempt = messages(dict(body, session_id=session), "Check the selected MCP fixture.")
        reason = "no verified Linux session MCP launch"
        try:
            stream = context.request(phase, "/chat/stream" + query, attempt)
        except GatewayError as error:
            rejected = error.status == 400 and reason in str(error)
        else:
            rows = events(stream)
            rejected = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                        and all(row["type"] != "chat.done" for row in rows))
        context.rejection(phase, rejected and not audit.exists() and not model.received.is_set())


def candidate(context, entry, engine, server):
    """Exercise the model-only patch in the disposable npm tree after the gateway stops."""
    import runpy
    from verify_acp_linux_backend import sha256

    package = entry.resolve(strict=True).parents[1]
    runpy.run_path(str(PATCH))["apply"](package)
    context.check("session_model", sha256(package / "dist/acp-agent.js")
                  == "d6865914e917cf4c166b062078b2af2c21ac3f06bd8c6e7a0bb0982cd19eaa19")
    context.check("session_model", sha256(package / "dist/model-only.mjs")
                  == "fb4d6c47d3be3219d8321e1b1a70a798b899f82328d5fb829169ca69ab00882d")
    state = context.root / "model-only-state"
    state.mkdir(mode=0o700)
    settings = state / "settings.json"
    with settings.open("x", opener=lambda name, flags: os.open(name, flags, 0o600)) as file:
        file.write("{}")
    env = dict(context.env, VW_ACP_CLAUDE_NATIVE_MESSAGES="1", VW_ACP_CLAUDE_SETTINGS=str(settings),
               CLAUDE_CODE_EXECUTABLE=str(engine), ANTHROPIC_MODEL=claude.MODEL,
               ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}",
               ANTHROPIC_AUTH_TOKEN=server.key)
    env.pop("SHIJU_CLAUDE_FIXTURE_KEY", None)
    with platform_process([str(entry)], context.workspace, env, context.root / "candidate.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check("session_model", hello["protocolVersion"] == 1 and not hello["authMethods"]
                      and not hello.get("agentCapabilities", {}).get("loadSession"))
        session, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
        previous = None
        for _ in range(2):
            prompt = "Answer " + secrets.token_hex(12)
            probe = server.probe = TextProbe(prompt, previous, model_only=True)
            result, updates = peer.call("session/prompt", {
                "sessionId": session["sessionId"], "prompt": [{"type": "text", "text": prompt}],
            })
            context.check("session_model", result["stopReason"] == "end_turn"
                          and probe.reply in "".join(text_updates(updates))
                          and not probe.failure and probe.requests > 0)
            previous = probe.reply
        peer.call("session/close", {"sessionId": session["sessionId"]})


def run(context):
    results = {phase: blocked("capability_unverified") for phase in (
        "installation", "launch", "continuation", "cancellation", "recovery", "mounts", "approval", "cleanup",
    )}
    results.update(cli_local=blocked("source_unverified"), session_model=blocked("source_unverified"))
    # Prove initial absence before following the official npm discovery path.
    context.check("installation", get(context, "installation", "/global/config/acp/installed")[AGENT] is False)
    legacy, reason = install_fixture(context, effort=False)
    if legacy is None:
        results["installation"] = blocked(reason)
        return results
    effort, effort_reason = install_fixture(context, effort=True)
    entry, engine = legacy
    context.env["PATH"] = str(entry.parent) + os.pathsep + context.env["PATH"]
    native_key, managed_key = secrets.token_urlsafe(32), secrets.token_urlsafe(32)
    context.env["SHIJU_CLAUDE_FIXTURE_KEY"] = managed_key
    context.start_gateway()
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(FixtureHandler, native_key) as native, model_server(FixtureHandler, managed_key) as managed:
        native.received, managed.received = Event(), Event()
        managed.probe = TextProbe("managed route must remain closed")
        configure_gateway(context, entry, native, managed)
        session = get(context, "launch", "/session" + query, {"title": "Claude Linux fixture"})["id"]
        source_gate(context, query, session)
        body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)}}
        fixtures = {"skills": {"native": make_skill(context.workspace / claude.NATIVE_DIR, "native")},
                    "mcp": secrets.token_hex(24)}
        probe = native.probe = claude.Probe(fixtures, mounted=False, rejected=False)
        turn(context, "cli_local", query, messages(body, "Run the native fixture skill."),
             probe, "COEXISTENCE_DONE")
        context.check("cli_local", probe.completed.keys() == {"native", "native_read"})
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", (summary.get("agent_binding") or {}).get("acp_agent") == AGENT)
        results.update(launch={"status": "passed"}, cli_local={"status": "passed", "upstream": "loopback"})
        prompt = "Continue " + secrets.token_hex(12)
        native.probe = TextProbe(prompt, "COEXISTENCE_DONE")
        previous = native.probe.reply
        turn(context, "continuation", query, messages(body, prompt), native.probe, previous)
        results["continuation"] = {"status": "passed"}
        cancel(context, native, query, body)
        prompt = "Continue after cancellation " + secrets.token_hex(12)
        native.probe = TextProbe(prompt, previous)
        previous = native.probe.reply
        turn(context, "cancellation", query, messages(body, prompt), native.probe, previous)
        results["cancellation"] = {"status": "passed"}
        context.start_gateway()
        prompt = "Continue after restart " + secrets.token_hex(12)
        native.probe = TextProbe(prompt, previous)
        turn(context, "recovery", query, messages(body, prompt), native.probe, native.probe.reply)
        results["recovery"] = {"status": "passed"}
        mount_gate(context, query, body, native)
        context.check("cli_local", not managed.received.is_set())
        # Confirm the managed key was unused before using it in the separate candidate.
        pending = get(context, "cleanup", "/permission" + query)
        context.check("cleanup", not pending)
        context.close_gateway()
        native.received.clear()
        candidate(context, entry, engine, managed)
        context.check("session_model", managed.received.is_set() and not native.received.is_set())
        context.effect("cleanup", not context.cleanup_failed)
    results["cleanup"] = {"status": "passed"}
    results["installation"] = {"status": "passed"} if effort else blocked(effort_reason)
    return results
