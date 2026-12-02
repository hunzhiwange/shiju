"""Exercise Codex's fixed Linux install, CLI-local gateway and Responses candidate."""

from concurrent.futures import ThreadPoolExecutor
import hashlib
from http.server import BaseHTTPRequestHandler
import json
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from acp_skill_mount_codex import responses_wire, verify_engine
from verify_acp_approval import GatewayError
from verify_acp_integration import owned_session_pids, platform_process, require, text_updates
from verify_acp_linux_backend import ROOT, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

ASSETS = ROOT / "patches/acp-model-source/codex"
CONTRACTS = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"
MODEL = "acp-fixture-codex"
ARGS = ["cli", "--shiju-model-source"]
INIT = {"protocolVersion": 1, "clientCapabilities": {}}
REVISION = "codex-2.5.0-linux-cli-v1"
INSTALL = "/desktop/acp-install/codex"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def check_sources(context, query, session):
    options = get(context, "session_model", "/acp-model-source/codex")
    sources = options["model_source_capabilities"]
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in sources)
    context.check("session_model", {
        "source": "session_model", "status": "unsupported", "reason": "unsupported_cli",
    } in sources)
    route = f"/session/{session}/acp-model-source" + query
    selection = {"agent": "codex", "selection": {"source": "session_model",
                                                  "model": "fixture/" + MODEL}}
    try:
        get(context, "session_model", route, selection, method="PUT")
    except GatewayError as error:
        context.rejection("session_model", error.status == 400 and
                          "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection("session_model", False)
    readback = get(context, "session_model", f"/session/{session}/acp-options" + query)
    context.check("session_model", not readback["connected"] and not readback.get("selected_model"))
    native = get(context, "cli_local", route, {"agent": "codex", "selection": {"source": "cli_local"}},
                 method="PUT")
    context.check("cli_local", native.get("selected_model") == {"source": "cli_local"})


def stream_events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject_turn(context, phase, query, body, fixture, reason):
    before = fixture.received
    request = dict(body, messages=[{"role": "user", "content": "Never dispatch this fixture turn."}])
    try:
        events = stream_events(context.request(phase, "/chat/stream" + query, request))
    except GatewayError as error:
        rejected = error.status == 400 and reason in str(error)
    else:
        rejected = (any(event["type"] == "chat.error" and reason in str(event.get("error"))
                        for event in events)
                    and all(event["type"] != "chat.done" for event in events))
    context.rejection(phase, rejected and fixture.received == before)


def check_mount_gates(context, query, body, fixture):
    phase = "mounts"
    token, audit = context.root / "mcp-token", context.root / "mcp-audit"
    token.write_text(secrets.token_hex(24))
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")["name"]
    with context.mcp_server("stdio", token, audit) as server:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [server]}))
        for kind, name, reason in (
            ("skills", skill, "no verified Linux skill directory mount"),
            ("mcp", server["name"], "no verified Linux session MCP launch"),
        ):
            defaults = {key: {"mode": "fixed", "value": [name] if key == kind else []}
                        for key in ("skills", "mcp")}
            context.request(phase, "/global/config", {"agents": {"acp-codex": {"defaults": defaults}}},
                            method="PATCH")
            session = get(context, phase, "/session" + query, {"title": "Codex mount gate"})["id"]
            reject_turn(context, phase, query, dict(body, session_id=session), fixture, reason)
            context.check(phase, not audit.exists())


def verify_artifact(context, runtime, entry, contract, manifest):
    phase = "installation"
    target = manifest["targets"][context.architecture + "-unknown-linux-gnu"]
    modules = runtime / "node_modules"
    wrapper = modules / contract["engine"] / "bin/codex.js"
    platform = modules / target["package"]
    engine = platform / target["vendor"] / "bin/codex"
    artifacts = {entry: manifest["bridge_sha256"], wrapper: manifest["wrapper_sha256"]}
    artifacts.update({platform / name: digest for name, digest in target["files"].items()})
    for path, digest in artifacts.items():
        context.check(phase, path.resolve(strict=True) == path and sha256(path) == digest)
    verify_elf(engine, context.architecture)
    verify_engine(entry, contract, context.env, expected_wrapper=wrapper,
                  platform_package=(target["package"], platform / "package.json"))
    return engine


def install(context, contract, manifest):
    phase = "installation"
    if not get(context, phase, INSTALL)["supported"]:
        return None, "gateway_route_unavailable"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / REVISION
    command = runtime / "codex-acp"
    entry = runtime / "node_modules" / contract["package"] / contract["bin"]
    context.check(phase, not runtime.exists())
    target = manifest["targets"][context.architecture + "-unknown-linux-gnu"]
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not receipt.get("success") or not runtime.is_dir():
            return None, "artifact_unavailable"
        spec = get(context, phase, DEFAULTS)["codex"]
        context.check(phase, spec["command"] == str(command) and spec["args"] == [])
        context.check(phase, get(context, phase, INSTALLED)["codex"] is True)
        lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
        for package, version, integrity in (
            (contract["package"], contract["version"], contract["integrity"]),
            (contract["engine"], manifest["engine_version"], manifest["wrapper_integrity"]),
            (target["package"], target["version"], target["integrity"]),
        ):
            metadata = lock["node_modules/" + package]
            context.check(phase, (metadata["version"], metadata["integrity"]) == (version, integrity))
        engine = verify_artifact(context, runtime, entry, contract, manifest)
        context.effect(phase, command.resolve(strict=True) == command)
    saved = engine.with_name("codex-saved")
    engine.rename(saved)
    try:
        engine.symlink_to(saved.name)
        rejected = get(context, phase, DEFAULTS).get("codex", {})
        context.rejection(phase, rejected.get("command") != str(command)
                          and get(context, phase, INSTALLED)["codex"] is False)
    finally:
        engine.unlink(missing_ok=True)
        saved.rename(engine)
    restored = get(context, phase, DEFAULTS)["codex"]
    context.effect(phase, restored == spec and get(context, phase, INSTALLED)["codex"] is True)
    return (spec, entry, engine), None


class ResponsesHandler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_GET(self):
        if (self.path not in ("/v1/models", "/v1/responses/models")
                or self.headers.get("Authorization") != "Bearer " + self.server.key):
            self.server.failed = True
            self.send_error(400)
            return
        body = json.dumps({"object": "list", "data": [{"id": MODEL, "object": "model"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        fixture = self.server
        fixture.received += 1
        held = False
        try:
            require(self.path == "/v1/responses", "unexpected Responses path")
            require(self.headers.get("Authorization") == "Bearer " + fixture.key,
                    "unexpected relay credential")
            length = int(self.headers["Content-Length"])
            require(0 < length <= 2_000_000, "invalid Responses fixture payload size")
            body = json.loads(self.rfile.read(length))
            require(body.get("model") == MODEL, "Codex escaped its Responses model binding")
            inputs = body.get("input", [])
            auxiliary = body.get("text", {}).get("format", {}).get("schema")
            if not auxiliary:
                require(body.get("stream") is True, "Codex turn did not request a stream")
                fixture.requests.append(json.dumps(inputs))
                if fixture.engine is not None:
                    pids = live_engine_pids(fixture.engine, fixture.key)
                    require(pids, "model request did not come from the reviewed engine")
                    fixture.engine_pids.update(pids)
                held = matches_cancel_turn(inputs, fixture.cancel_marker)
                if held:
                    fixture.cancel_seen.set()
                    require(fixture.release.wait(20), "cancellation fixture did not release")
            answer = (json.dumps({name: "Codex fixture" for name in auxiliary["properties"]})
                      if auxiliary else fixture.answer)
            response, stream = responses_wire({"content": answer}, MODEL)
            stream_response = body.get("stream") is True
            payload = stream if stream_response else json.dumps(response).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream" if stream_response else "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
        except (BrokenPipeError, ConnectionResetError):
            if not held:
                fixture.failed = True
        except (AssertionError, ValueError, KeyError):
            fixture.failed = True
            self.send_error(400)


def matches_cancel_turn(inputs, marker):
    latest_user = next((item for item in reversed(inputs) if item.get("role") == "user"), {})
    return bool(marker and marker in json.dumps(latest_user.get("content", [])))


def reset_fixture(fixture, *, engine=None):
    fixture.received, fixture.requests, fixture.failed = 0, [], False
    fixture.engine, fixture.engine_pids = engine, set()
    fixture.answer, fixture.cancel_marker = "CODEX_AUXILIARY_REPLY", None
    fixture.cancel_seen, fixture.release = Event(), Event()


def config_for(server, home, history, env):
    provider = "shiju_session_" + hashlib.sha256(server.key.encode()).hexdigest()
    routing = {"name": "Loopback fixture", "base_url": f"http://127.0.0.1:{server.server_port}/v1",
               "wire_api": "responses", "env_key": "SHIJU_CODEX_RELAY_TOKEN",
               "requires_openai_auth": False, "request_max_retries": 0, "stream_max_retries": 0}
    config = {"model": MODEL, "review_model": MODEL, "model_context_window": 200000,
              "model_provider": provider, "web_search": "disabled",
              "model_providers": {provider: routing}}
    return dict(env, CODEX_HOME=str(home), SHIJU_CODEX_HISTORY_HOME=str(history),
                SHIJU_CODEX_RELAY_TOKEN=server.key, SHIJU_CODEX_MODEL_LOCK=MODEL,
                CODEX_CONFIG=json.dumps(config), MODEL_PROVIDER=provider,
                CODEX_PATH="", APP_SERVER_LOGS="", NODE_OPTIONS="", NODE_PATH="")


def verify_process_engine(peer, engine, token):
    return bool(live_engine_pids(engine, token, owned_session_pids(peer.child.pid) - {peer.child.pid}))


def live_engine_pids(engine, token, pids=None):
    if pids is None:
        pids = (int(path.name) for path in Path("/proc").iterdir() if path.name.isdecimal())
    matching = set()
    credential = token.encode()
    for pid in pids:
        process = Path(f"/proc/{pid}")
        try:
            if (process / "exe").readlink() != engine:
                continue
            argv = (process / "cmdline").read_bytes().split(b"\0")
            environment = (process / "environ").read_bytes().split(b"\0")
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
        if (b"app-server" in argv and b"SHIJU_CODEX_RELAY_TOKEN=" + credential in environment
                and all(credential not in value for value in argv)):
            matching.add(pid)
    return matching


def prompt(peer, session, text):
    return peer.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": text}],
    })


def check_turn(context, phase, peer, fixture, session, previous=None):
    marker = "CODEX_PROMPT_" + secrets.token_hex(12)
    fixture.answer = "CODEX_REPLY_" + secrets.token_hex(12)
    before = len(fixture.requests)
    result, updates = prompt(peer, session, marker)
    context.check(phase, result["stopReason"] == "end_turn"
                  and fixture.answer in "".join(text_updates(updates)) and not fixture.failed)
    context.check(phase, any(marker in request and (previous is None or previous in request)
                             for request in fixture.requests[before:]))
    return fixture.answer


def check_cancel(context, peer, fixture, session):
    fixture.cancel_marker = "CODEX_CANCEL_" + secrets.token_hex(12)
    with ThreadPoolExecutor(max_workers=1) as pool:
        turn = pool.submit(prompt, peer, session, fixture.cancel_marker)
        try:
            context.check("cancellation", fixture.cancel_seen.wait(12))
            peer.send("session/cancel", {"sessionId": session}, notification=True)
            result, _ = turn.result(timeout=12)
            context.check("cancellation", result["stopReason"] == "cancelled")
        finally:
            fixture.release.set()
    fixture.cancel_marker = None


def check_launch_rejections(context, entry, engine, env):
    node = shutil.which("node", path=env["PATH"])
    missing_token = env.copy()
    missing_token.pop("SHIJU_CODEX_RELAY_TOKEN")
    frames = "\n".join(json.dumps(frame) for frame in (
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": INIT},
        {"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {
            "cwd": str(context.workspace), "mcpServers": [],
        }},
    )) + "\n"
    for args, environment, diagnostic in (
        (ARGS, missing_token, "Managed Codex relay credential unavailable"),
        (ARGS + ["--unexpected-codex-argument"], env, "--shiju-model-source"),
        (ARGS, dict(env, CODEX_PATH=str(engine)), "Unsupported managed Codex Linux engine"),
    ):
        result = subprocess.run([node, str(entry), *args], env=environment, cwd=context.workspace,
                                input=frames, capture_output=True, text=True, timeout=15)
        context.check("session_model", diagnostic in result.stderr + result.stdout
                      and '"sessionId":' not in result.stdout)


def probe_candidate(context, entry, engine, manifest):
    home, history = context.root / "codex-home", context.root / "codex-history"
    for directory in (home, history):
        directory.mkdir(mode=0o700)
    params = {"cwd": str(context.workspace), "mcpServers": []}
    key = secrets.token_hex(24)
    with model_server(ResponsesHandler, key) as fixture:
        reset_fixture(fixture)
        env = config_for(fixture, home, history, context.env)
        check_launch_rejections(context, entry, engine, env)
        context.check("session_model", not fixture.requests and not fixture.failed)

        with platform_process([str(entry), *ARGS], context.workspace, env,
                              context.root / "codex-initial.log") as peer:
            hello, _ = peer.call("initialize", INIT)
            context.check("launch", hello["protocolVersion"] == 1 and
                          hello["agentInfo"]["version"] == manifest["bridge_version"] and
                          hello["agentCapabilities"]["loadSession"] is True)
            session = peer.call("session/new", params)[0]["sessionId"]
            previous = check_turn(context, "session_model", peer, fixture, session)
            context.check("launch", verify_process_engine(peer, engine, key))
            check_turn(context, "continuation", peer, fixture, session, previous)
            check_cancel(context, peer, fixture, session)
            previous = check_turn(context, "cancellation", peer, fixture, session, previous)
        context.check("cleanup", not owned_session_pids(peer.child.pid))

        # A fresh bridge and a new credential preserve only the owned history.
        restored_home = context.root / "codex-restored-home"
        restored_home.mkdir(mode=0o700)
        fixture.key = secrets.token_hex(24)
        env = config_for(fixture, restored_home, history, context.env)
        with platform_process([str(entry), *ARGS], context.workspace, env,
                              context.root / "codex-restored.log") as peer:
            peer.call("initialize", INIT)
            peer.call("session/load", dict(params, sessionId=session))
            check_turn(context, "recovery", peer, fixture, session, previous)
            context.check("recovery", verify_process_engine(peer, engine, fixture.key))
        context.check("cleanup", not owned_session_pids(peer.child.pid) and not fixture.failed)
        stored = [path for path in history.rglob("*.jsonl") if path.is_file()]
        context.check("recovery", bool(stored) and all(
            not any(token.encode() in path.read_bytes() for token in (key, fixture.key))
            for path in stored
        ))


def gateway_turn(context, phase, query, body, fixture, previous=None, *, cancel=False):
    marker = "CODEX_PROMPT_" + secrets.token_hex(12)
    fixture.answer = "CODEX_REPLY_" + secrets.token_hex(12)
    before = len(fixture.requests)
    request = dict(body, messages=[{"role": "user", "content": marker}])
    route = "/chat/stream" + query
    if cancel:
        request_id = secrets.token_hex(16)
        fixture.cancel_marker = marker
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, request,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, fixture.cancel_seen.wait(15))
                stop = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stop["cancelled"] is True)
                events = stream_events(pending.result(timeout=15))
            finally:
                fixture.release.set()
                fixture.cancel_marker = None
        context.effect(phase, sum(event["type"] == "chat.error" and event.get("error") == "cancelled"
                                  for event in events) == 1
                       and all(event["type"] != "chat.done" for event in events))
    else:
        events = stream_events(context.request(phase, route, request))
        text = "".join(event["delta"] for event in events if event["type"] == "chat.delta")
        context.effect(phase, fixture.answer in text
                       and sum(event["type"] == "chat.done" for event in events) == 1
                       and all(event["type"] != "chat.error" for event in events))
    context.check(phase, not fixture.failed and any(
        marker in item and (previous is None or previous in item) for item in fixture.requests[before:]
    ))
    return fixture.answer


def probe_gateway(context, result, spec, engine):
    home = context.root / "codex-cli-home"
    home.mkdir(mode=0o700)
    with model_server(ResponsesHandler, secrets.token_hex(24)) as fixture:
        reset_fixture(fixture, engine=engine)
        (home / "config.toml").write_text(f'''model = "{MODEL}"
model_provider = "fixture"
web_search = "disabled"
model_context_window = 200000
[model_providers.fixture]
name = "Loopback fixture"
base_url = "http://127.0.0.1:{fixture.server_port}/v1"
wire_api = "responses"
env_key = "SHIJU_CODEX_RELAY_TOKEN"
requires_openai_auth = false
request_max_retries = 0
stream_max_retries = 0
''')
        context.env.update(CODEX_HOME=str(home), SHIJU_CODEX_RELAY_TOKEN=fixture.key,
                           INITIAL_AGENT_MODE="workspace-write",
                           CODEX_PATH=str(context.root / "unexpected-engine"))
        context.start_gateway()
        context.check("launch", get(context, "launch", DEFAULTS)["codex"] == spec)
        context.request("launch", "/global/config", {
            "workspace_dir": str(context.workspace),
            "agents": {"acp-codex": {"enabled": True, "defaults": {
                "skills": {"mode": "fixed", "value": []},
                "mcp": {"mode": "fixed", "value": []},
            }}},
        }, method="PATCH")
        query = "?" + urlencode({"directory": str(context.workspace)})
        session = get(context, "launch", "/session" + query, {"title": "Codex CLI-local fixture"})["id"]
        check_sources(context, query, session)
        access = f"/session/{session}/full-access" + query
        context.check("launch", get(context, "launch", access, True, method="PUT") is True)
        body = {"session_id": session, "agent": "acp-codex", "acp_model_source": "cli_local",
                "options": {"full_access": True, "cwd": str(context.workspace)}}
        previous = gateway_turn(context, "cli_local", query, body, fixture)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary.get("agent_binding", {}).get("acp_agent") == "codex"
                       and summary.get("full_access") is True and bool(fixture.engine_pids))
        result["launch"] = {"status": "passed"}
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}

        previous = gateway_turn(context, "continuation", query, body, fixture, previous)
        result["continuation"] = {"status": "passed"}
        gateway_turn(context, "cancellation", query, body, fixture, previous, cancel=True)
        previous = gateway_turn(context, "cancellation", query, body, fixture, previous)
        result["cancellation"] = {"status": "passed"}
        context.start_gateway()
        context.check("recovery", not live_engine_pids(engine, fixture.key))
        gateway_turn(context, "recovery", query, body, fixture, previous)
        result["recovery"] = {"status": "passed"}

        context.check("approval", get(context, "approval", access, False, method="PUT") is False)
        restricted = dict(body, options=dict(body["options"], full_access=False))
        reject_turn(context, "approval", query, restricted, fixture, "Cannot revoke native write access")
        check_mount_gates(context, query, restricted, fixture)
        pending = get(context, "cleanup", "/permission" + query)
        context.check("cleanup", all(row["session_id"] != session for row in pending))
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed and not live_engine_pids(engine, fixture.key))
        result["cleanup"] = {"status": "passed"}


def run(context):
    reasons = dict(installation="gateway_route_unavailable", launch="gateway_route_unavailable",
                   cli_local="credential_unavailable", session_model="source_unverified",
                   continuation="capability_unverified", cancellation="capability_unverified",
                   recovery="capability_unverified", mounts="capability_unverified",
                   approval="capability_unverified", cleanup="capability_unverified")
    result = {phase: {"status": "blocked", "reason": reason} for phase, reason in reasons.items()}
    for program in ("node", "npm", "patch", "python3"):
        if not shutil.which(program, path=context.env["PATH"]):
            result["installation"]["reason"] = "runtime_unavailable"
            return result
    contract = json.loads(CONTRACTS.read_text())["codex"]
    manifest = json.loads((ASSETS / "linux-engine.json").read_text())
    installed, reason = install(context, contract, manifest)
    if installed is None:
        result["installation"]["reason"] = reason
        return result
    spec, entry, engine = installed
    result["installation"] = {"status": "passed"}
    probe_gateway(context, result, spec, engine)
    probe_candidate(context, entry, engine, manifest)
    return result
