"""Verify Codex's Linux production gate and exercise the pinned Responses candidate."""

from concurrent.futures import ThreadPoolExecutor
import hashlib
from http.server import BaseHTTPRequestHandler
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
from threading import Event
from urllib.parse import urlencode

from acp_skill_mount_codex import responses_wire, verify_engine
from verify_acp_approval import GatewayError
from verify_acp_integration import owned_session_pids, platform_process, require, text_updates
from verify_acp_linux_backend import ROOT, sha256, verify_elf
from verify_acp_skill_coexistence import model_server

ASSETS = ROOT / "patches/acp-model-source/codex"
CONTRACTS = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"
MODEL = "acp-fixture-codex"
ARGS = ["cli", "--shiju-model-source"]
INIT = {"protocolVersion": 1, "clientCapabilities": {}}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def check_gateway(context):
    query = "?" + urlencode({"directory": str(context.workspace)})
    session = get(context, "launch", "/session" + query, {"title": "Codex Linux acceptance"})["id"]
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
    get(context, "cleanup", f"/session/{session}" + query)


def check_mcp_gate(context):
    phase = "approval"
    query = "?" + urlencode({"directory": str(context.workspace)})
    token, audit = context.root / "mcp-token", context.root / "mcp-audit"
    token.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", token, audit) as server:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [server]}))
        context.request(phase, "/global/config", {"agents": {"acp-codex": {
            "enabled": True, "defaults": {"mcp": {"mode": "fixed", "value": [server["name"]]}},
        }}}, method="PATCH")
        session = get(context, phase, "/session" + query, {"title": "Codex MCP gate"})["id"]
        reason = "no verified Linux session MCP launch"
        try:
            stream = context.request(phase, "/chat/stream" + query, {
                "session_id": session, "agent": "acp-codex", "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)},
                "messages": [{"role": "user", "content": "Check the fixture service."}],
            })
        except GatewayError as error:
            rejected = error.status == 400 and reason in str(error)
        else:
            events = [json.loads(line[6:]) for line in stream.splitlines()
                      if line.startswith("data: {")]
            rejected = (any(event["type"] == "chat.error" and reason in str(event.get("error"))
                            for event in events)
                        and all(event["type"] != "chat.done" for event in events))
        context.rejection(phase, rejected and not audit.exists())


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


def install_candidate(context, contract, manifest):
    phase = "installation"
    # The shared installer has no Codex Linux hook yet. Probe its routes
    # without installing or launching the moving native fallback.
    route = "/desktop/acp-install/codex"
    get(context, phase, route)
    runtime = context.root / "codex-candidate"
    subprocess.run(
        [sys.executable, "-I",
         str(ASSETS / "install_linux.py"), str(runtime), str(ASSETS), str(CONTRACTS)],
        env=context.env, cwd=context.workspace, stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=150, check=True,
    )
    entry = runtime / "node_modules" / contract["package"] / contract["bin"]
    return entry, verify_artifact(context, runtime, entry, contract, manifest)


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
        try:
            require(self.path == "/v1/responses", "unexpected Responses path")
            require(self.headers.get("Authorization") == "Bearer " + fixture.key,
                    "unexpected relay credential")
            length = int(self.headers["Content-Length"])
            require(0 < length <= 2_000_000, "invalid Responses fixture payload size")
            body = json.loads(self.rfile.read(length))
            require(body.get("model") == MODEL and body.get("stream") is True,
                    "Codex escaped its Responses model binding")
            messages = json.dumps(body.get("input", []))
            auxiliary = body.get("text", {}).get("format", {}).get("schema")
            if not auxiliary:
                fixture.requests.append(messages)
            if not auxiliary and fixture.cancel_marker and fixture.cancel_marker in messages:
                fixture.cancel_seen.set()
                require(fixture.release.wait(20), "cancellation fixture did not release")
            answer = (json.dumps({name: "Codex fixture" for name in auxiliary["properties"]})
                      if auxiliary else fixture.answer)
            _, stream = responses_wire({"content": answer}, MODEL)
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Content-Length", str(len(stream)))
            self.end_headers()
            self.wfile.write(stream)
        except (BrokenPipeError, ConnectionResetError):
            if not fixture.cancel_seen.is_set():
                fixture.failed = True
        except (AssertionError, ValueError, KeyError):
            fixture.failed = True
            self.send_error(400)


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
    for pid in owned_session_pids(peer.child.pid) - {peer.child.pid}:
        process = Path(f"/proc/{pid}")
        try:
            if (process / "exe").readlink() != engine:
                continue
            argv = (process / "cmdline").read_bytes().split(b"\0")
            environment = (process / "environ").read_bytes().split(b"\0")
        except FileNotFoundError:
            continue
        if b"app-server" in argv:
            return (all(token.encode() not in value for value in argv)
                    and f"SHIJU_CODEX_RELAY_TOKEN={token}".encode() in environment)
    return False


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
        fixture.requests, fixture.failed, fixture.cancel_marker = [], False, None
        fixture.cancel_seen, fixture.release = Event(), Event()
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


def run(context):
    reasons = dict(installation="gateway_route_unavailable", launch="gateway_route_unavailable",
                   cli_local="credential_unavailable", session_model="source_unverified",
                   continuation="capability_unverified", cancellation="capability_unverified",
                   recovery="capability_unverified", mounts="capability_unverified",
                   approval="capability_unverified", cleanup="capability_unverified")
    result = {phase: {"status": "blocked", "reason": reason} for phase, reason in reasons.items()}
    check_gateway(context)
    check_mcp_gate(context)
    for program in ("node", "npm", "patch"):
        if not shutil.which(program, path=context.env["PATH"]):
            result["installation"]["reason"] = "runtime_unavailable"
            return result
    contract = json.loads(CONTRACTS.read_text())["codex"]
    manifest = json.loads((ASSETS / "linux-engine.json").read_text())
    entry, engine = install_candidate(context, contract, manifest)
    probe_candidate(context, entry, engine, manifest)
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
