"""Check Grok's fixed Linux installer, CLI-local gateway and isolated projection candidate."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from time import monotonic
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import make_skill, model_server

from . import grok

AGENT = "grok"
PROFILE = "acp-grok"
ASSETS = ROOT / "patches/acp-model-source/grok"
INSTALL = "/desktop/acp-install/grok"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
INITIALIZE = {"protocolVersion": 1, "clientCapabilities": {}}
PASSED = {"status": "passed"}


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def rejected(context, phase, route, body, reason, *, method=None):
    try:
        stream = context.request(phase, route, body, method=method)
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        rows = events(stream)
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                        for row in rows) and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    manifest = json.loads((ASSETS / "linux-artifacts.json").read_text())
    target = manifest["targets"][context.architecture]
    entry = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
             / manifest["directory"] / manifest["bin"])
    supported = get(context, phase, INSTALL)["supported"]
    context.check(phase, supported is True and not entry.exists()
                  and not get(context, phase, INSTALLED)[AGENT])
    path = context.env["PATH"]
    if not all(shutil.which(name, path=path) for name in ("/usr/bin/python3", "/usr/bin/curl", "node")):
        return None, blocked("runtime_unavailable")
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == manifest["args"])
        verify_elf(entry, context.architecture)
        context.effect(phase, sha256(entry) == target["sha256"]
                       and get(context, phase, INSTALLED)[AGENT] is True)
    # Replace one byte and restore it without holding the binary in memory.
    with entry.open("r+b") as binary:
        original = binary.read(1)
        try:
            binary.seek(0)
            binary.write(b"\x00")
            binary.flush()
            context.rejection(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == "")
            context.rejection(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is False)
        finally:
            binary.seek(0)
            binary.write(original)
    context.check(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    version = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                             capture_output=True, timeout=15, check=True).stdout
    context.check(phase, manifest["reported_version"].encode() in version)
    return spec, PASSED


def write_config(path, server, key, skill_root=None):
    model = f"""
model = "{grok.MODEL}"
base_url = "http://127.0.0.1:{server.server_port}/v1"
env_key = "{key}"
api_backend = "chat_completions"
"""
    config = "".join(f"[model.{json.dumps(name)}]\n{model}" for name in ("fixture", "grok-4.6", "grok-4.5"))
    config += """
[models]
default = "fixture"
session_summary = "fixture"
prompt_suggestion = "fixture"
allowed_models = ["fixture"]
max_retries = 0
[subagents]
enabled = false
[cli]
use_leader = false
auto_update = false
"""
    if skill_root is not None:
        config += "\n[skills]\npaths = [" + json.dumps(str(skill_root)) + "]\n"
    path.touch(mode=0o600, exist_ok=False)
    path.write_text(config)


class ChatProbe:
    def __init__(self, previous=None, foreign=None, *, pause=False):
        self.prompt = "Grok fixture " + secrets.token_hex(12)
        self.answer = "GROK_ACK_" + secrets.token_hex(12)
        self.previous = previous
        self.foreign = foreign
        self.pause = pause
        self.started = Event()
        self.release = Event()
        self.requests = 0
        self.failure = None

    def response(self, body):
        require(body["model"] == grok.MODEL, "unexpected Grok model")
        messages = body["messages"]
        if not any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                   for row in messages):
            return {"content": "Grok fixture"}, "stop"
        require(body.get("stream") is True, "expected a streaming Grok model request")
        if self.previous:
            require(any(row["role"] == "assistant" and self.previous in json.dumps(row["content"])
                        for row in messages), "missing Grok continuation")
        if self.foreign:
            require(self.foreign not in json.dumps(messages), "Grok history crossed sessions")
        self.requests += 1
        self.started.set()
        if self.pause:
            self.release.wait(25)
        return {"content": self.answer}, "stop"


def chat(context, phase, query, session, server, previous=None, *, foreign=None, cancel=False):
    probe = server.probe = ChatProbe(previous, foreign, pause=cancel)
    route = "/chat/stream" + query
    body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": True},
            "messages": [{"role": "user", "content": probe.prompt}]}
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                stop = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stop["cancelled"] is True)
                rows = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, route, body))
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, probe.answer in answer and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, probe.failure is None and probe.requests == 1)
    return probe.answer


def profile(context, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request("launch", "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query, *, grant=False):
    session = get(context, phase, "/session" + query, {"title": "Grok Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                                 True, method="PUT") is True)
    return session


def gateway_gates(context, query, session, mcp, skill, audit):
    source_route = f"/session/{session}/acp-model-source" + query
    capabilities = get(context, "session_model", "/acp-model-source/grok")["model_source_capabilities"]
    context.check("session_model", {"source": "session_model", "status": "unsupported",
                                   "reason": "unsupported_cli"} in capabilities)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)
    rejected(context, "session_model", source_route, {"agent": AGENT, "selection": {"source": "session_model"}},
             "no verified entry point for the selected model source", method="PUT")
    selected = get(context, "cli_local", source_route, {"agent": AGENT, "selection": {"source": "cli_local"}},
                   method="PUT")
    context.check("cli_local", selected["selected_model"] == {"source": "cli_local"})
    body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": False},
            "messages": [{"role": "user", "content": "Grok gateway policy probe"}]}
    rejected(context, "approval", "/chat/stream" + query, body,
             "requires a current full access grant for native tools")
    configuration = context.workspace / ".vwacprc.json"
    configuration.write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        for kind, name, error in (
            ("skills", skill, "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            profile(context, **{kind: [name]})
            body["session_id"] = new_session(context, "mounts", query, grant=True)
            body["options"]["full_access"] = True
            rejected(context, "mounts", "/chat/stream" + query, body, error)
    finally:
        configuration.unlink()
        profile(context)
    context.check("mounts", not audit.exists())


def candidate_turn(context, peer, server, session, probe, decision=None):
    server.probe = probe
    decisions = []

    def on_frame(frame):
        if frame.get("method") != "session/request_permission":
            return
        params = frame["params"]
        call = params["toolCall"]
        matched = probe.approves(call | {"arguments": call.get("rawInput")})
        context.check("approval", params["sessionId"] == session and matched and not decisions and decision is not None)
        options = {row["kind"]: row["optionId"] for row in params["options"]}
        context.check("approval", decision in options)
        decisions.append(decision)
        result = {"outcome": {"outcome": "selected", "optionId": options[decision]}}
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": result}) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": "Read the fixture resources."}],
    }, on_frame)
    context.check("approval", probe.failure is None and decisions == ([] if decision is None else [decision]))
    if decision == "reject_once":
        call_id = probe.pending[1]
        denied = [frame["params"]["update"] for frame in frames if frame.get("method") == "session/update"
                  and frame["params"]["update"].get("toolCallId") == call_id
                  and frame["params"]["update"].get("status") == "failed"]
        context.rejection("approval", result["stopReason"] == "cancelled" and len(denied) == 1)
    else:
        context.effect("approval" if decision else "mounts", result["stopReason"] == "end_turn"
                       and "COEXISTENCE_DONE" in "".join(text_updates(frames)))


class NativeCatalogProbe(grok.Probe):
    def response(self, body):
        require(body["model"] == grok.MODEL, "unexpected native Grok model")
        tools = {item["function"]["name"]: item["function"] for item in body.get("tools", [])}
        if "read_file" not in tools:
            return {"content": "Fixture session"}, "stop"
        require("search_tool" in tools and "use_tool" in tools and "read_probe" not in tools,
                "native Grok discovery did not retain its dispatch tools")
        self.requests += 1
        if self.pending is None:
            delta, finish = self.call(tools, "mcp", "use_tool", {
                "tool_name": "coexistence__read_probe", "tool_input": {},
            })
            delta["content"] = "I will request the read-only fixture value."
            return delta, finish
        step, call_id = self.pending
        results = [row["content"] for row in body["messages"]
                   if row["role"] == "tool" and row["tool_call_id"] == call_id]
        require(len(results) == 1 and self.fixtures["mcp"] in str(results[0]),
                "native Grok dispatch lost its approved result")
        self.completed[step] = call_id
        return {"content": "COEXISTENCE_DONE"}, "stop"


def candidate(context, spec, fixtures, mcp, audit, remote):
    command = [spec["command"], *spec["args"]]
    home = context.root / "projection-account"
    home.mkdir(mode=0o700)
    selected = fixtures["skills"]["selected"]
    view = context.root / "shiju-session-skills-grok"
    view.mkdir(mode=0o700)
    (view / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
    launch = context.root / "projection-launch"
    launch.mkdir(mode=0o700)
    # Run the existing read-only fixture behind an environment assertion.
    credential_check = (
        "import os,runpy,sys; "
        "assert 'SHIJU_GROK_RELAY_KEY' not in os.environ; "
        "assert 'GROK_FIXTURE_ACCOUNT_KEY' not in os.environ; "
        "sys.argv = sys.argv[1:]; runpy.run_path(sys.argv[0], run_name='__main__')"
    )
    policy = {"shiju.grok.toolPolicy": {"allow": ["read_probe"]}}
    guarded = dict(mcp, args=["-c", credential_check, *mcp["args"]])
    scoped = dict(guarded, _meta=policy)
    remote = dict(remote, name="remote")
    with model_server(grok.Handler, secrets.token_hex(24)) as server:
        template = launch / "grok-model.toml"
        write_config(template, server, "SHIJU_GROK_RELAY_KEY", view)
        script = launch / "grok-projection.py"
        shutil.copyfile(ASSETS / "projection.py", script)
        env = dict(context.env, GROK_HOME=str(home), GROK_DEFAULT_MODEL="fixture",
                   SHIJU_GROK_RELAY_KEY=server.key)
        env.pop("GROK_FIXTURE_ACCOUNT_KEY", None)
        invocation = ["/usr/bin/python3", "-I", str(script), str(template), str(server.server_port), *command]
        with platform_process(invocation, context.workspace, env, launch / "candidate.log") as peer:
            hello, _ = peer.call("initialize", INITIALIZE)
            context.check("launch", hello["protocolVersion"] == 1 and hello["agentCapabilities"]["loadSession"] is True)
            base = {"cwd": str(context.workspace), "mcpServers": [scoped]}
            new, _ = peer.call("session/new", base)
            session = new["sessionId"]
            allow = grok.Probe(fixtures, True, False)
            candidate_turn(context, peer, server, session, allow, "allow_once")
            context.effect("approval", set(allow.completed) == {"native", "native_read", "selected",
                                                                 "selected_read", "mcp"}
                           and audit.read_text().splitlines() == ["stdio"])

            refused, _ = peer.call("session/new", base)
            deny = grok.Probe(fixtures, True, True)
            candidate_turn(context, peer, server, refused["sessionId"], deny, "reject_once")
            context.check("approval", audit.read_text().splitlines() == ["stdio"])

            peer.call("session/load", dict(base, sessionId=session, mcpServers=[]))
            # The selected skill root is a launch-time input. Revoking MCP alone
            # must keep skills readable but remove MCP discovery and execution.
            # Inspect the current tool definitions independently of earlier results.
            unmounted = RevokedCatalogProbe(fixtures, False, False)
            candidate_turn(context, peer, server, session, unmounted)
            context.effect("mounts", unmounted.requests > 0 and audit.read_text().splitlines() == ["stdio"])

            request_id = peer.send("session/new", dict(base, mcpServers=[scoped, remote]))
            deadline = monotonic() + 10
            while True:
                remaining = deadline - monotonic()
                context.check("mounts", remaining > 0)
                row = peer.frames.get(timeout=remaining)
                context.check("mounts", not row.get("eof") and "invalid_stdout" not in row)
                if row.get("id") == request_id and "method" not in row:
                    break
            context.rejection("mounts", row.get("error", {}).get("code") == -32602)

            mixed, _ = peer.call("session/new", dict(base, mcpServers=[guarded, remote]))
            native = NativeCatalogProbe(fixtures, False, False)
            candidate_turn(context, peer, server, mixed["sessionId"], native, "allow_once")
            context.effect("mounts", native.completed.keys() == {"mcp"}
                           and audit.read_text().splitlines() == ["stdio", "stdio"])


class RevokedCatalogProbe(grok.Probe):
    def response(self, body):
        require(body["model"] == grok.MODEL, "unexpected projected Grok model")
        tools = {item["function"]["name"] for item in body.get("tools", [])}
        if "read_file" not in tools:
            return {"content": "Fixture session"}, "stop"
        require(not tools.intersection({"search_tool", "use_tool", "read_probe"}),
                "revoked Grok tool is still advertised")
        self.requests += 1
        return {"content": "COEXISTENCE_DONE"}, "stop"


def owned_grok(entry):
    expected = os.fsencode(entry)
    for command in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            if command.read_bytes().split(b"\0")[0] == expected:
                return True
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
    return False


def run(context):
    result = {phase: blocked("capability_unverified") for phase in PHASES}
    result["session_model"] = blocked("source_unverified")
    spec, result["installation"] = install(context)
    if spec is None:
        return result
    query = "?" + urlencode({"directory": str(context.workspace)})
    home = context.home / "native-grok"
    home.mkdir(mode=0o700)
    selected_root = context.root / "skill-sources"
    fixtures = {"skills": {
        "native": make_skill(context.workspace / grok.NATIVE_DIR, "native"),
        "selected": make_skill(selected_root, "selected"),
        "unselected": make_skill(selected_root, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    grok.prepare_workspace(context.workspace)
    published = make_skill(context.workspace / ".shiju-harness/skills", "published")
    attachment = context.root / "mcp-value"
    attachment.write_text(fixtures["mcp"])
    audit = context.root / "mcp-audit"

    with model_server(grok.Handler, secrets.token_hex(24)) as server, \
         context.mcp_server("stdio", attachment, audit) as mcp:
        write_config(home / "config.toml", server, "GROK_FIXTURE_ACCOUNT_KEY")
        server.probe = ChatProbe()
        context.env.update(GROK_HOME=str(home), GROK_DEFAULT_MODEL="fixture", GROK_FIXTURE_ACCOUNT_KEY=server.key)
        context.start_gateway()
        profile(context)
        current = get(context, "launch", DEFAULTS)[AGENT]
        context.check("launch", current["command"] == spec["command"] and current["args"] == spec["args"])
        session = new_session(context, "launch", query)
        gateway_gates(context, query, session, mcp, published["name"], audit)
        context.check("approval", server.probe.requests == 0 and not server.probe.failure)
        access = f"/session/{session}/full-access" + query
        context.check("launch", get(context, "launch", access, True, method="PUT") is True)
        answer = chat(context, "cli_local", query, session, server)
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT and summary["full_access"] is True)
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        result["launch"] = PASSED

        answer = chat(context, "continuation", query, session, server, answer)
        other = new_session(context, "continuation", query, grant=True)
        chat(context, "continuation", query, other, server, foreign=answer)
        chat(context, "cancellation", query, session, server, answer, cancel=True)
        answer = chat(context, "cancellation", query, session, server, answer)

        context.start_gateway()
        context.check("recovery", not owned_grok(spec["command"]))
        options = get(context, "recovery", f"/session/{session}/acp-options" + query)
        context.check("recovery", options["selected_model"] == {"source": "cli_local"})
        chat(context, "recovery", query, session, server, answer)
        for phase in ("continuation", "cancellation", "recovery"):
            result[phase] = PASSED

        with context.mcp_server("sse", attachment, audit) as remote:
            candidate(context, spec, fixtures, mcp, audit, remote)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not owned_grok(spec["command"]))
    result["cleanup"] = PASSED
    return result
