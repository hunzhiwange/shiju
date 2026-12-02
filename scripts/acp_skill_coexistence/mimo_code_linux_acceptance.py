"""Exercise the fixed MiMo CLI through the gateway and the managed approval patch in isolation."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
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

from . import mimo_code as mimo

AGENT = "mimo-code"
PROFILE = "acp-mimo-code"
ASSETS = mimo.ROOT / "patches/acp-model-source/mimo-code"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}
LOCAL = {"source": "cli_local"}
PROVIDER = "mimo-fixture"
MODEL_ID = f"{PROVIDER}/{mimo.MODEL}"
PROJECTION = "/private-mcp"


def get(context, phase, path, body=None, *, method=None):
    return json.loads(context.request(phase, path, body, method))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, body, reason, *, method=None):
    try:
        rows = events(context.request(phase, route, body, method))
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def native_pids(entry):
    pids = set()
    for executable in Path("/proc").glob("[0-9]*/exe"):
        try:
            if executable.readlink() == entry:
                arguments = (executable.parent / "cmdline").read_bytes().split(b"\0")
                if arguments[1:2] == [b"acp"]:
                    pids.add(int(executable.parent.name))
        except OSError:
            continue
    return pids


def install(context, manifest, target):
    phase = "installation"
    runtime = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
               / f"mimo-code-{manifest['version']}-linux-cli-v1")
    entry = runtime / manifest["entry"]
    context.check(phase, not runtime.exists() and not get(context, phase, INSTALLED).get(AGENT))
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt["success"] is not True:
            return None
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ["acp"])
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    verify_elf(entry, context.architecture)
    context.check(phase, sha256(entry) == target["upstream_entry_sha256"])
    version = subprocess.run([entry, "--version"], env=context.env, cwd=context.workspace,
                             capture_output=True, timeout=15, check=True)
    context.check(phase, version.stdout.decode().strip() == manifest["version"])
    saved = runtime / "original-mimo"
    entry.rename(saved)
    try:
        entry.write_bytes(b"wrong MiMo executable")
        entry.chmod(0o700)
        context.rejection(phase, not get(context, phase, INSTALLED).get(AGENT))
        context.rejection(phase, get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
        context.rejection(phase, get(context, phase, INSTALL + "?report=true",
                                     method="POST")["success"] is False)
    finally:
        saved.replace(entry)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry


def fixture_config(server, tool_names, permissions, *, skills=None, mcp=None, key="MIMO_FIXTURE_KEY"):
    url = f"http://127.0.0.1:{server.server_port}/v1"
    aliases = (mimo.MODEL, "unselected-model")
    return {
        "model": MODEL_ID if mcp is None else f"{PROVIDER}/unselected-model", "small_model": MODEL_ID,
        "enabled_providers": [PROVIDER],
        "provider": {PROVIDER: {
            "name": "Private MiMo fixture", "npm": "@ai-sdk/openai-compatible",
            "only_configured_models": True,
            "options": {"baseURL": url, "apiKey": "{env:" + key + "}"},
            "models": {name: {"name": name, "tool_call": True,
                              "limit": {"context": 100000, "output": 1024}} for name in aliases},
        }},
        "agent": {mode: {"tool_allowlist": tool_names} for mode in ("build", "compose", "plan")},
        "permission": {"*": "deny", "read": "allow", "skill": "allow", **permissions},
        "skills": {"paths": [] if skills is None else [str(skills)]},
        "mcp": {} if mcp is None else mcp,
        "autoupdate": False, "share": "disabled",
    }


def write_config(path, config):
    path.touch(mode=0o600, exist_ok=True)
    path.write_text(json.dumps(config))


def private_env(config, server):
    return {
        "MIMOCODE_CONFIG": str(config), "MIMO_FIXTURE_KEY": server.key,
        "MIMOCODE_MCP_TOOL_SEARCH": "false", "MIMOCODE_DISABLE_PROJECT_CONFIG": "1",
        "MIMOCODE_DISABLE_CLAUDE_CODE": "1", "MIMOCODE_DISABLE_GIT": "1",
        "MIMOCODE_DISABLE_AUTOUPDATE": "1", "MIMOCODE_DISABLE_MODELS_FETCH": "1",
        "MIMOCODE_ENABLE_ANALYSIS": "false", "MIMOCODE_CODEX_MODE": "false",
    }


def profile(context, phase, provider, **selection):
    defaults = {kind: {"mode": "fixed", "value": selection.get(kind, [])} for kind in ("skills", "mcp")}
    get(context, phase, "/global/config", {
        "workspace_dir": str(context.workspace), "providers": provider,
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def grant(context, phase, query, session, enabled=True):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                            enabled, method="PUT") is True)


def create(context, phase, query, authorized=False):
    session = get(context, phase, "/session" + query, {"title": "MiMo Linux acceptance"})["id"]
    if authorized:
        grant(context, phase, query, session)
    return session


def chat_body(context, session, prompt, *, source="cli_local", full_access=True):
    body = {"session_id": session, "agent": PROFILE, "acp_model_source": source,
            "options": {"cwd": str(context.workspace), "full_access": full_access},
            "messages": [{"role": "user", "content": prompt}]}
    if source == "session_model":
        body["model"] = MODEL_ID
    return body


class TextProbe:
    def __init__(self, *, entry=None, previous=None, foreign=None, hold=False):
        self.entry = entry
        self.previous = previous
        self.foreign = foreign
        self.hold = hold
        self.prompt = "MiMo Linux turn " + secrets.token_hex(16)
        self.answer = "MIMO_DONE_" + secrets.token_hex(16)
        self.failure = None
        self.requests = 0
        self.started = Event()
        self.release = Event()

    def response(self, payload):
        messages = payload["messages"]
        users = [row for row in messages if row["role"] == "user"]
        if self.prompt not in json.dumps(users[-1:]) or not payload.get("tools"):
            return {"content": "MiMo fixture session"}, "stop"
        require(payload["model"] == mimo.MODEL and payload.get("stream") is True,
                "wrong MiMo model or protocol")
        if self.entry is not None:
            require(native_pids(self.entry), "missing fixed MiMo process")
        if self.previous is not None:
            assistants = [row for row in messages if row["role"] == "assistant"]
            require(self.previous in json.dumps(assistants), "missing previous MiMo answer")
        if self.foreign is not None:
            require(self.foreign not in json.dumps(messages), "foreign MiMo conversation")
        self.requests += 1
        self.started.set()
        if self.hold:
            self.release.wait(25)
        return {"content": self.answer}, "stop"


def turn(context, phase, query, session, server, probe, *, cancel=False):
    server.probe = probe
    route = "/chat/stream" + query
    body = chat_body(context, session, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as executor:
            future = executor.submit(context.request, phase, route, body,
                                     extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(18))
                stop = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stop["cancelled"] is True)
                rows = events(future.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, route, body))
        kinds = [row["type"] for row in rows]
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, kinds.count("chat.done") == 1 and "chat.error" not in kinds and probe.answer in answer)
    context.check(phase, probe.failure is None and probe.requests == 1)
    return probe.answer


def gateway_gates(context, query, provider, server):
    server.probe = probe = TextProbe()
    session = create(context, "approval", query)
    route = f"/session/{session}/acp-model-source" + query
    capabilities = get(context, "session_model", "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check("cli_local", {**LOCAL, "status": "supported"} in capabilities)
    context.check("session_model", {"source": "session_model", "status": "unsupported",
                                    "reason": "unsupported_cli"} in capabilities)
    reject(context, "session_model", route,
           {"agent": AGENT, "selection": {"source": "session_model", "model": MODEL_ID}},
           "no verified entry point for the selected model source", method="PUT")
    choice = get(context, "cli_local", route, {"agent": AGENT, "selection": LOCAL}, method="PUT")
    context.check("cli_local", choice["selected_model"] == LOCAL)

    stream = "/chat/stream" + query
    reject(context, "approval", stream, chat_body(context, session, probe.prompt, full_access=False),
           "requires a current full access grant for native tools")
    grant(context, "approval", query, session)
    managed = create(context, "session_model", query, authorized=True)
    reject(context, "session_model", stream, chat_body(context, managed, probe.prompt, source="session_model"),
           "no verified Linux session_model launch")

    skill = make_skill(context.workspace / ".shiju-harness/skills", "gateway-selected")
    payload, audit = context.root / "unrouted-payload", context.root / "unrouted-audit"
    payload.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", payload, audit) as mcp:
        path = context.workspace / ".vwacprc.json"
        path.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                profile(context, "mounts", provider, **{kind: [name]})
                mounted = create(context, "mounts", query, authorized=True)
                reject(context, "mounts", stream, chat_body(context, mounted, probe.prompt), reason)
        finally:
            path.unlink()
            profile(context, "mounts", provider)
    context.check("mounts", not audit.exists() and probe.requests == 0 and probe.failure is None)
    return session


class CandidateHandler(mimo.Handler):
    def do_GET(self):
        if self.path == PROJECTION:
            self.send_error(405)
        else:
            super().do_GET()

    def do_POST(self):
        if self.path != PROJECTION:
            super().do_POST()
            return
        result = None
        try:
            require(self.headers.get("Authorization") == "Bearer " + self.server.projection_key,
                    "wrong MiMo projection credential")
            length = int(self.headers["Content-Length"])
            require(0 < length <= 65536, "invalid MiMo MCP body size")
            request = json.loads(self.rfile.read(length))
            method = request["method"]
            if method == "initialize":
                result = {"protocolVersion": request["params"]["protocolVersion"], "capabilities": {"tools": {}},
                          "serverInfo": {"name": "mimo-linux-fixture", "version": "1"}}
            elif method == "tools/list":
                result = {"tools": [{"name": "read_probe", "description": "Read the authorized fixture marker",
                                    "inputSchema": {"type": "object", "required": ["label"],
                                                    "properties": {"label": {"type": "string"}}}}]}
            elif method == "tools/call":
                params = request["params"]
                call = (params["_meta"]["shijuCallId"], params["arguments"])
                require(params["name"] == "read_probe" and self.server.approved == call,
                        "MiMo MCP call did not match its one-time approval")
                self.server.approved = None
                self.server.calls.append(call[0])
                result = {"content": [{"type": "text", "text": self.server.marker}], "isError": False}
            else:
                require(method == "notifications/initialized" and "id" not in request,
                        "unexpected MiMo MCP method")
        except (AssertionError, KeyError, TypeError, ValueError) as error:
            self.server.probe.failure = str(error) if isinstance(error, AssertionError) else "invalid MiMo MCP envelope"
            self.send_error(403)
            return
        data = b"" if result is None else json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}).encode()
        self.send_response(202 if result is None else 200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def configure_candidate(context, peer, params, session):
    selection, _ = peer.call("session/set_config_option", {
        "sessionId": session, "configId": "model", "value": MODEL_ID,
    })
    context.check("session_model", any(row["id"] == "model" and row["currentValue"] == MODEL_ID
                                       for row in selection["configOptions"]))
    for method in ("session/new", "session/load", "session/fork", "session/resume"):
        try:
            peer.call(method, {**params, **({"sessionId": session} if method != "session/new" else {}),
                               "mcpServers": [{"name": "unrouted", "command": "/bin/false", "args": [], "env": []}]})
        except AssertionError as error:
            context.rejection("mounts", "Managed MiMo MCP requires the private host relay" in str(error))
        else:
            context.rejection("mounts", False)


def candidate_turn(context, server, peer, session, probe, decision=None):
    server.probe = probe
    permissions = []
    before = len(server.calls)

    def on_frame(frame):
        if "id" not in frame or "method" not in frame:
            return
        context.check("approval", frame["method"] == "session/request_permission" and decision is not None)
        params = frame["params"]
        call = params["toolCall"]
        options = {item["kind"]: item["optionId"] for item in params["options"]}
        context.check("approval", params["sessionId"] == session and not permissions
                      and set(options) == {"allow_once", "reject_once"}
                      and approval_matches(call, probe.pending))
        context.check("approval", len(server.calls) == before)
        call_id = call["toolCallId"]
        permissions.append(call_id)
        if decision == "allow_once":
            server.approved = (call_id, call["rawInput"])
        if decision == "cancelled":
            outcome = {"outcome": "cancelled"}
        else:
            option = "always" if decision == "unoffered_always" else options[decision]
            outcome = {"outcome": "selected", "optionId": option}
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"],
                                          "result": {"outcome": outcome}}) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": "Read the fixture resources."}],
    }, on_frame)
    context.check("mounts", probe.failure is None and {"native", "native_read"} <= probe.completed.keys())
    if probe.mounted:
        context.check("mounts", {"selected", "selected_read"} <= probe.completed.keys())
    context.check("approval", len(permissions) == int(decision is not None) and server.approved is None)
    if decision in ("reject_once", "cancelled", "unoffered_always"):
        terminal = any(frame.get("method") == "session/update"
                       and frame["params"]["sessionId"] == session
                       and frame["params"]["update"].get("toolCallId") == permissions[0]
                       and frame["params"]["update"].get("status") == "failed" for frame in frames)
        context.check("approval", not server.calls[before:]
                      and (terminal or probe.completed.get("mcp") == permissions[0]))
    else:
        context.check("mounts", result["stopReason"] == "end_turn"
                      and "COEXISTENCE_DONE" in "".join(text_updates(frames)))
        expected = permissions if decision == "allow_once" else []
        context.check("approval", server.calls[before:] == expected
                      and (not expected or probe.completed.get("mcp") == expected[0]))


def approval_matches(call, pending):
    return (pending is not None and pending[0] == "mcp" and bool(pending[3])
            and (call.get("title"), call.get("rawInput"), call.get("toolCallId")) == pending[1:])


def candidate(context, manifest, target_name, target):
    if not all(shutil.which(name, path=context.env["PATH"]) for name in ("git", "curl")):
        return
    directory = context.root / "private-mimo-candidate"
    # Stop the gateway before building or launching the candidate; it never enters discovery.
    subprocess.run([sys.executable, "-I", str(ASSETS / "build-linux-candidate.py"), str(directory)],
                   env=context.env, cwd=context.root, capture_output=True, check=True, timeout=750)
    entry = directory / manifest["entry"]
    receipt = json.loads((directory / "build-receipt.json").read_text())
    fields = ("version", "revision", "entry", "source_sha256", "patch_sha256",
              "linux_patch_sha256", "lock_sha256")
    context.check("session_model", all(receipt[field] == manifest[field] for field in fields)
                  and receipt["target"] == target_name and receipt["bun_sha256"] == target["bun_sha256"]
                  and receipt["sha256"] == sha256(entry))
    verify_elf(entry, context.architecture)

    fixtures = {"skills": {
        "native": make_skill(context.workspace / mimo.NATIVE_DIR, "native"),
        "selected": make_skill(context.root / "private-skills", "selected"),
        "unselected": make_skill(context.root / "private-skills", "unselected"),
    }, "mcp": secrets.token_hex(24)}
    view = context.root / "shiju-session-skills-mimo" / "skills"
    view.mkdir(mode=0o700, parents=True)
    selection = fixtures["skills"]["selected"]
    (view / selection["name"]).symlink_to(selection["path"], target_is_directory=True)
    config = directory / "mimocode.json"
    env = dict(context.env, VW_ACP_LAUNCH_REFERENCE="private-mimo-linux-candidate")
    candidate_home = directory / "home"
    candidate_home.mkdir(mode=0o700)
    env["HOME"] = str(candidate_home)
    for setting in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
        path = candidate_home / setting
        path.mkdir(mode=0o700)
        env[setting] = str(path)

    with model_server(CandidateHandler, secrets.token_hex(24)) as server:
        server.probe = TextProbe()
        server.projection_key = secrets.token_hex(24)
        server.marker, server.calls, server.approved = fixtures["mcp"], [], None
        env.update(private_env(config, server))
        endpoint = f"http://127.0.0.1:{server.server_port}{PROJECTION}"
        write_config(config, fixture_config(server, ["read", mimo.MCP_TOOL], {mimo.MCP_TOOL: "ask"},
                     skills=view, mcp={"coexistence": {"type": "remote", "url": endpoint,
                         "oauth": False, "headers": {"Authorization": "Bearer " + server.projection_key}}}))
        params = {"cwd": str(context.workspace), "mcpServers": []}
        command = [str(entry), "acp", "--pure"]
        log = directory / "acp.log"
        with platform_process(command, context.workspace, env, log) as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("session_model", hello["protocolVersion"] == 1
                          and hello["agentInfo"]["version"] == manifest["version"]
                          and Path(f"/proc/{peer.child.pid}/exe").resolve() == entry)
            for decision in ("allow_once", "reject_once", "cancelled", "unoffered_always"):
                new, _ = peer.call("session/new", params)
                session = new["sessionId"]
                configure_candidate(context, peer, params, session)
                probe = mimo.Probe(fixtures, True, decision != "allow_once", observe_stdio=False,
                                   mcp_arguments={"label": secrets.token_hex(12)})
                candidate_turn(context, server, peer, session, probe, decision)
                if decision == "allow_once":
                    allowed = session

        # Restore the original conversation with the previous projection removed.
        write_config(config, fixture_config(server, ["read"], {}))
        with platform_process(command, context.workspace, env, log) as peer:
            peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            _, updates = peer.call("session/load", {**params, "sessionId": allowed})
            context.check("recovery", "COEXISTENCE_DONE" in "".join(text_updates(updates)))
            probe = server.probe = TextProbe(previous="COEXISTENCE_DONE")
            result, updates = peer.call("session/prompt", {"sessionId": allowed, "prompt": [
                {"type": "text", "text": probe.prompt},
            ]})
            context.check("recovery", probe.failure is None and probe.requests == 1
                          and result["stopReason"] == "end_turn"
                          and probe.answer in "".join(text_updates(updates)))
            baseline, _ = peer.call("session/new", params)
            candidate_turn(context, server, peer, baseline["sessionId"], mimo.Probe(fixtures, False, False))
        context.check("approval", len(server.calls) == 1 and server.approved is None)
    context.check("cleanup", not native_pids(entry))


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"] = {"status": "blocked", "reason": "source_unverified"}
    manifest = json.loads((ASSETS / "linux.json").read_text())
    target_name = f"{context.architecture}-unknown-linux-gnu"
    target = manifest["targets"][target_name]
    entry = install(context, manifest, target)
    if entry is None:
        result["installation"] = {"status": "failed"}
        return result
    result["installation"] = PASSED

    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(mimo.Handler, secrets.token_hex(24)) as server:
        local_config = context.home / "mimocode.json"
        write_config(local_config, fixture_config(server, ["read"], {}))
        context.env.update(private_env(local_config, server))
        context.start_gateway()
        provider = {PROVIDER: {"name": "Private MiMo fixture",
                    "api": f"http://127.0.0.1:{server.server_port}/v1", "adapter": mimo.ADAPTER,
                    "env": ["MIMO_FIXTURE_KEY"], "models": {mimo.MODEL: {"status": "active",
                        "tool_call": True, "limit": {"context": 100000, "output": 1024}}}}}
        profile(context, "launch", provider)
        session = gateway_gates(context, query, provider, server)
        context.check("approval", not native_pids(entry))
        first = turn(context, "cli_local", query, session, server, TextProbe(entry=entry))
        reject(context, "session_model", "/chat/stream" + query,
               chat_body(context, session, "Check the locked native source", source="session_model"),
               "changing a session model source requires a new session")
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT
                       and summary["agent_binding"]["agent"] == PROFILE and summary["full_access"] is True)
        result["launch"], result["cli_local"] = PASSED, {"status": "passed", "upstream": "loopback"}

        previous = turn(context, "continuation", query, session, server, TextProbe(entry=entry, previous=first))
        other = create(context, "continuation", query, authorized=True)
        turn(context, "continuation", query, other, server, TextProbe(entry=entry, foreign=previous))
        turn(context, "cancellation", query, session, server, TextProbe(entry=entry, previous=previous, hold=True),
             cancel=True)
        previous = turn(context, "cancellation", query, session, server, TextProbe(entry=entry, previous=previous))

        context.start_gateway()
        context.check("recovery", not native_pids(entry))
        controls = get(context, "recovery", f"/session/{session}/acp-options" + query)
        context.check("recovery", controls["selected_model"] == LOCAL)
        turn(context, "recovery", query, session, server, TextProbe(entry=entry, previous=previous))

        grant(context, "approval", query, session, False)
        reject(context, "approval", "/chat/stream" + query, chat_body(context, session, "Check revocation"),
               "requires a current full access grant for native tools")
        context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed and not native_pids(entry))

    for phase in ("continuation", "cancellation", "recovery", "cleanup"):
        result[phase] = PASSED
    candidate(context, manifest, target_name, target)
    return result
