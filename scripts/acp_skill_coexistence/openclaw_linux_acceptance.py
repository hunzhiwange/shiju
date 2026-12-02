"""Probe the fixed Linux ACP entry and keep direct Gateway diagnostics separate."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import subprocess
from threading import Event
import time
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import owned_session_pids, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256
from verify_acp_skill_coexistence import make_skill, model_server

from . import openclaw

AGENT = "openclaw"
PROFILE = "acp-openclaw"
PROVIDER = "openclaw-fixture"
LOCAL_MODEL = "openclaw-fixture-local"
MANIFEST = openclaw.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"
LINUX = openclaw.ROOT / "patches/acp-model-source/openclaw/linux.json"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}
LOCAL = {"source": "cli_local"}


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
        observed = (sum(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows) == 1
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    contract = json.loads(MANIFEST.read_text())[AGENT]
    linux = json.loads(LINUX.read_text())
    target = linux["targets"][f"{context.architecture}-unknown-linux-gnu"]
    runtime = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
               / f"openclaw-{openclaw.VERSION}-linux-cli-v1")
    package = runtime / "node_modules/openclaw"
    entry = runtime / "node_modules/.bin/openclaw"
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    context.check(phase, not runtime.exists() and not get(context, phase, INSTALLED).get(AGENT))
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ["acp"])
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    context.check(phase, entry.resolve(strict=True) == package / contract["bin"])
    context.check(phase, contract["version"] == openclaw.VERSION
                  and all(sha256(package / name) == digest for name, digest in contract["files"].items()))
    context.check(phase, len(openclaw.verify_linux_native(runtime, target)) == 3)
    for command, version in (("node", "v" + linux["node_version"]),
                             (str(entry), f"OpenClaw {openclaw.VERSION} (7dc3350)")):
        completed = subprocess.run([command, "--version"], env=context.env, cwd=context.workspace,
                                   capture_output=True, text=True, timeout=15, check=True)
        context.check(phase, completed.stdout.strip() == version)

    # Corrupt a reviewed native addon without launching it, and verify discovery fails closed.
    name, spec = next(iter(target["native_packages"].items()))
    artifact = runtime / "node_modules" / name / next(iter(spec["files"]))
    saved = runtime / "original-native-addon"
    artifact.rename(saved)
    try:
        artifact.write_bytes(b"wrong native artifact")
        context.rejection(phase, not get(context, phase, INSTALLED).get(AGENT))
        context.rejection(phase, get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
        context.rejection(phase, get(context, phase, INSTALL + "?report=true",
                                     method="POST")["success"] is False)
    finally:
        saved.replace(artifact)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry)
                   and get(context, phase, INSTALLED)[AGENT] is True)
    return entry


def model_endpoint(server):
    return f"http://127.0.0.1:{server.server_port}/v1"


def native_settings(workspace, server, port, model, *, mcp=None, candidate=False):
    settings = {
        "gateway": {"mode": "local", "bind": "loopback", "port": port,
                    "auth": {"mode": "token", "token": "${VW_OPENCLAW_GATEWAY_TOKEN}"},
                    "controlUi": {"enabled": False}},
        "discovery": {"mdns": {"mode": "off"}},
        "browser": {"enabled": False}, "plugins": {"enabled": False},
        "agents": {"defaults": {"workspace": str(workspace), "skipBootstrap": True,
                                "heartbeat": {"every": "0m"},
                                "model": {"primary": f"fixture/{model}", "fallbacks": []}}},
        "models": {"mode": "replace", "providers": {"fixture": {
            "baseUrl": model_endpoint(server), "apiKey": "${VW_OPENCLAW_RELAY_TOKEN}",
            "api": "openai-completions",
            "models": [{"id": model, "name": "Fixture", "contextWindow": 100000,
                        "maxTokens": 1024, "reasoning": False, "input": ["text"]}],
        }}},
    }
    if candidate:
        allowed = ["read"]
        if mcp is not None:
            allowed.append(openclaw.MCP_TOOL)
            settings["mcp"] = {"servers": {mcp["name"]: {
                "transport": "stdio", "command": mcp["command"], "args": mcp["args"],
            }}}
        settings["tools"] = {"allow": allowed, "toolSearch": False, "fs": {"workspaceOnly": True}}
    return settings


def tcp_sockets(port, *, listening):
    sockets = {}
    for protocol in ("tcp", "tcp6"):
        for row in Path(f"/proc/net/{protocol}").read_text().splitlines()[1:]:
            _, local, remote, status, *fields = row.split()
            address, encoded_port = (local if listening else remote).split(":")
            if status == ("0A" if listening else "01") and int(encoded_port, 16) == port:
                sockets[fields[5]] = (protocol, address)
    return sockets


def process_sockets(pid):
    sockets = set()
    try:
        for fd in Path(f"/proc/{pid}/fd").iterdir():
            try:
                link = os.readlink(fd)
            except FileNotFoundError:
                continue
            if link.startswith("socket:["):
                sockets.add(link[8:-1])
    except (FileNotFoundError, PermissionError, ProcessLookupError):
        pass
    return sockets


def bridge_pids(port, gateway_pid):
    connections = tcp_sockets(port, listening=False)
    if not connections:
        return set()
    gateway_pids = owned_session_pids(gateway_pid)
    return {int(process.name) for process in Path("/proc").glob("[0-9]*")
            if int(process.name) not in gateway_pids
            and not process_sockets(process.name).isdisjoint(connections)}


@contextmanager
def owned_gateway(context, phase, entry, workspace, state, server, model, *, mcp=None, view=None):
    state.mkdir(mode=0o700, exist_ok=True)
    config = state / "openclaw.json"
    token = secrets.token_hex(24)
    token_file = state / "gateway-token"
    token_file.touch(mode=0o600)
    token_file.write_text(token)
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    candidate = view is not None
    config.touch(mode=0o600)
    config.write_text(json.dumps(native_settings(workspace, server, port, model, mcp=mcp,
                                                 candidate=candidate)))
    env = dict(context.env, OPENCLAW_STATE_DIR=str(state), OPENCLAW_CONFIG_PATH=str(config),
               OPENCLAW_SKIP_CHANNELS="1", OPENCLAW_SKIP_CANVAS_HOST="1",
               VW_OPENCLAW_GATEWAY_TOKEN=token, VW_OPENCLAW_RELAY_TOKEN=server.key)
    if candidate:
        env.update(SHIJU_OPENCLAW_SKILL_ROOT=str(view) if view else "",
                   SHIJU_OPENCLAW_NATIVE_SKILL_WORKSPACE=str(workspace))
    with (state / "gateway.log").open("wb") as log:
        child = subprocess.Popen([str(entry), "gateway", "run", "--port", str(port),
                                  "--bind", "loopback"], cwd=workspace, env=env,
                                 stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
        try:
            deadline = time.monotonic() + 30
            while True:
                require(child.poll() is None, "OpenClaw Gateway exited before readiness")
                listeners = tcp_sockets(port, listening=True)
                pids = owned_session_pids(child.pid)
                sockets = set().union(*(process_sockets(pid) for pid in pids))
                if listeners and sockets.issuperset(listeners):
                    break
                require(time.monotonic() < deadline, "OpenClaw Gateway listener did not become ready")
                time.sleep(0.1)
            loopback = {("tcp", "0100007F"), ("tcp6", "00000000000000000000000001000000")}
            bindings = set(listeners.values())
            context.check(phase, ("tcp", "0100007F") in bindings and bindings <= loopback)
            yield env, port, token_file, child.pid
        finally:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait()
            deadline = time.monotonic() + 5
            while (owned_session_pids(child.pid) or tcp_sockets(port, listening=True)) and time.monotonic() < deadline:
                time.sleep(0.05)
            context.check("cleanup", not owned_session_pids(child.pid) and not tcp_sockets(port, listening=True))


def profile(context, phase, server, **choices):
    defaults = {kind: {"mode": "fixed", "value": choices.get(kind, [])} for kind in ("skills", "mcp")}
    get(context, phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
        "providers": {PROVIDER: {"name": "Private OpenClaw fixture", "api": model_endpoint(server),
            "adapter": openclaw.ADAPTER, "env": ["OPENCLAW_ACCEPTANCE_KEY"],
            "models": {openclaw.MODEL: {"status": "active", "temperature": True, "tool_call": True,
                                      "limit": {"context": 100000, "output": 1024}}}}},
    }, method="PATCH")


def create(context, phase, query, *, authorized=False):
    session = get(context, phase, "/session" + query, {"title": "OpenClaw Linux acceptance"})["id"]
    if authorized:
        grant(context, phase, query, session)
    return session


def grant(context, phase, query, session, enabled=True):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                             enabled, method="PUT") is enabled)


def body(context, session, prompt, *, authorized=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": authorized},
            "messages": [{"role": "user", "content": prompt}]}


class NativeTurn(openclaw.Probe):
    def __init__(self, fixtures, *, previous=None, foreign=None, hold=False):
        super().__init__(fixtures, False, False, restricted=False, model=LOCAL_MODEL)
        self.prompt = "Read the OpenClaw fixture. Turn " + secrets.token_hex(12)
        self.previous = previous
        self.foreign = foreign
        self.hold = hold
        self.started = Event()
        self.release = Event()

    def response(self, payload):
        require(payload["model"] == self.model, "unexpected native OpenClaw model")
        if payload.get("tools") and not self.requests:
            messages = json.dumps([row["content"] for row in payload["messages"] if row["role"] == "user"])
            require(self.prompt in messages, "wrong native OpenClaw turn")
            if self.previous is not None:
                require(self.previous in messages, "OpenClaw did not restore earlier conversation")
            if self.foreign is not None:
                require(self.foreign not in messages, "OpenClaw loaded a different session's history")
            self.started.set()
            if self.hold:
                self.release.wait(25)
                return {"content": "Cancelled model fixture"}, "stop"
        return super().response(payload)


def turn(context, phase, server, query, session, probe, *, observe_bridge=None):
    server.probe = probe
    payload = body(context, session, probe.prompt)
    route = "/chat/stream" + query
    if probe.hold:
        rid = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, payload,
                                 extra_headers={"X-VW-Stream-Request-ID": rid})
            try:
                context.check(phase, probe.started.wait(25))
                if observe_bridge is not None:
                    observe_bridge()
                stopped = get(context, phase, f"/chat/stream/{rid}/stop" + query, {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
            finally:
                probe.release.set()
            rows = events(future.result(timeout=25))
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
        context.check(phase, probe.failure is None and not probe.completed)
    else:
        rows = events(context.request(phase, route, payload))
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, "COEXISTENCE_DONE" in answer
                       and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
        context.check(phase, probe.failure is None and probe.completed.keys() == {"native", "native_read"})
    return probe.prompt


def gateway_gates(context, query, server, mcp, fixtures, audit):
    server.probe = probe = NativeTurn(fixtures)
    session = create(context, "launch", query)
    route = f"/session/{session}/acp-model-source" + query
    capabilities = get(context, "session_model", "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check("cli_local", {**LOCAL, "status": "supported"} in capabilities)
    context.check("session_model", {"source": "session_model", "status": "unsupported",
                                    "reason": "unsupported_cli"} in capabilities)
    model = f"{PROVIDER}/{openclaw.MODEL}"
    reject(context, "session_model", route, {"agent": AGENT, "selection": {
        "source": "session_model", "model": model}}, "no verified entry point for the selected model source",
        method="PUT")
    context.check("cli_local", get(context, "cli_local", route, {
        "agent": AGENT, "selection": LOCAL}, method="PUT")["selected_model"] == LOCAL)
    stream = "/chat/stream" + query
    reject(context, "approval", stream, body(context, session, probe.prompt, authorized=False),
           "requires a current full access grant for native tools")
    grant(context, "launch", query, session)
    reject(context, "session_model", stream, {**body(context, session, probe.prompt),
           "acp_model_source": "session_model", "model": model}, "no verified Linux session_model launch")

    config = context.workspace / ".vwacprc.json"
    config.write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        for kind, name, reason in (
            ("skills", fixtures["skills"]["selected"]["name"], "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            profile(context, "mounts", server, **{kind: [name]})
            mounted = create(context, "mounts", query, authorized=True)
            reject(context, "mounts", stream, body(context, mounted, probe.prompt), reason)
    finally:
        config.unlink()
        profile(context, "mounts", server)
    context.check("mounts", not probe.started.is_set() and not audit.exists())
    return session


def direct_candidate(context, entry, server, mcp, marker, audit):
    """Use the reviewed artifact with explicit selection. This diagnostics path is not published."""
    workspace = context.root / "candidate-workspace"
    fixtures = {"skills": {
        "native": make_skill(workspace / "skills", "native"),
        "selected": make_skill(context.root / "candidate-skills", "selected"),
        "unselected": make_skill(context.root / "candidate-skills", "unselected"),
    }, "mcp": marker}
    view = context.root / "shiju-session-skills-openclaw" / "skills"
    view.mkdir(mode=0o700, parents=True)
    selected = fixtures["skills"]["selected"]
    (view / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
    boundary = context.root / "candidate-outside"
    value = secrets.token_hex(24)
    boundary.write_text(value)
    fixtures["read_boundary"] = {"path": boundary, "value": value}
    phase = "mounts"
    for label, mounted in (("empty", False), ("selected", True), ("removed", False)):
        with owned_gateway(context, phase, entry, workspace, context.root / f"candidate-{label}",
                           server, openclaw.MODEL, mcp=mcp if mounted else None,
                           view=view if mounted else "") as (env, port, token_file, gateway_pid):
            command = [str(entry), "acp", "--url", f"ws://127.0.0.1:{port}",
                       "--token-file", str(token_file), "--no-prefix-cwd"]
            with platform_process(command, workspace, env, context.root / f"bridge-{label}.log") as peer:
                hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
                context.check("launch", hello["protocolVersion"] == 1
                              and gateway_pid != os.getsid(peer.child.pid))
                params = {"cwd": str(workspace), "mcpServers": []}
                session, _ = peer.call("session/new", params)
                server.probe = probe = openclaw.Probe(fixtures, mounted, False)
                result, frames = peer.call("session/prompt", {"sessionId": session["sessionId"],
                    "prompt": [{"type": "text", "text": "Inspect the read-only fixture resources."}]})
                context.check(phase, probe.failure is None and result["stopReason"] == "end_turn"
                              and "COEXISTENCE_DONE" in "".join(text_updates(frames)))
                expected = {"native", "native_read", "outside_read_denied"}
                if mounted:
                    expected.update(("selected", "selected_read", "mcp"))
                context.check(phase, probe.completed.keys() == expected)
                context.check("approval", not any(frame.get("method") == "session/request_permission"
                                                   for frame in frames))
        calls = audit.read_text().splitlines() if audit.exists() else []
        context.check("approval", calls == ([] if label == "empty" else ["stdio"]))
        deadline = time.monotonic() + 5
        while any_mcp_process(marker_path=mcp["args"][-2]) and time.monotonic() < deadline:
            time.sleep(0.05)
        context.check("cleanup", not any_mcp_process(marker_path=mcp["args"][-2]))


def any_mcp_process(marker_path):
    marker = os.fsencode(marker_path)
    for command in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            if marker in command.read_bytes().split(b"\0"):
                return True
        except OSError:
            continue
    return False


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    entry = install(context)
    if entry is None:
        result["installation"]["reason"] = "artifact_unavailable"
        return result
    result["installation"] = PASSED

    fixtures = {"skills": {
        "native": make_skill(context.workspace / "skills", "native"),
        "selected": make_skill(context.workspace / ".shiju-harness/skills", "selected"),
        "unselected": make_skill(context.workspace / ".shiju-harness/skills", "unselected"),
    }, "mcp": secrets.token_hex(24)}
    attachment, audit = context.root / "mcp-value", context.root / "mcp-audit"
    attachment.write_text(fixtures["mcp"])
    query = "?" + urlencode({"directory": str(context.workspace)})
    native_state = context.root / "native-state"

    with model_server(openclaw.Handler, secrets.token_hex(24)) as server, \
            context.mcp_server("stdio", attachment, audit) as mcp:
        server.probe = NativeTurn(fixtures)
        with owned_gateway(context, "launch", entry, context.workspace, native_state, server,
                           LOCAL_MODEL) as (env, port, _, gateway_pid):
            # Both the installed default and its native Gateway are real supplier processes.
            context.env.update(env, OPENCLAW_ACCEPTANCE_KEY=server.key)
            context.start_gateway()
            profile(context, "launch", server)
            session = gateway_gates(context, query, server, mcp, fixtures, audit)
            first = turn(context, "cli_local", server, query, session, NativeTurn(fixtures))
            summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
            context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT
                           and summary["agent_binding"]["agent"] == PROFILE
                           and summary["full_access"] is True)
            result["launch"], result["cli_local"] = PASSED, {"status": "passed", "upstream": "loopback"}

            prior = turn(context, "continuation", server, query, session, NativeTurn(fixtures, previous=first))
            other = create(context, "continuation", query, authorized=True)
            turn(context, "continuation", server, query, other, NativeTurn(fixtures, foreign=prior))
            observed_bridges = set()

            def observe_bridge():
                observed_bridges.update(bridge_pids(port, gateway_pid))
                context.check("cancellation", bool(observed_bridges))

            turn(context, "cancellation", server, query, session, NativeTurn(fixtures, previous=prior, hold=True),
                 observe_bridge=observe_bridge)
            prior = turn(context, "cancellation", server, query, session, NativeTurn(fixtures, previous=prior))
            context.close_gateway()
            context.check("recovery", not bridge_pids(port, gateway_pid))
            context.check("recovery", not any(Path(f"/proc/{pid}").exists() for pid in observed_bridges))

        with owned_gateway(context, "recovery", entry, context.workspace, native_state, server,
                           LOCAL_MODEL) as (env, port, _, gateway_pid):
            context.env.update(env)
            context.start_gateway()
            selected = get(context, "recovery", f"/session/{session}/acp-options" + query)["selected_model"]
            context.check("recovery", selected == LOCAL)
            turn(context, "recovery", server, query, session, NativeTurn(fixtures, previous=prior))

            grant(context, "approval", query, session, False)
            server.probe = revoked = NativeTurn(fixtures)
            reject(context, "approval", "/chat/stream" + query, body(context, session, revoked.prompt),
                   "requires a current full access grant for native tools")
            context.check("approval", not audit.exists() and not revoked.started.is_set())
            context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
            context.close_gateway()
            context.check("cleanup", not bridge_pids(port, gateway_pid))
        direct_candidate(context, entry, server, mcp, fixtures["mcp"], audit)
        context.effect("cleanup", not context.cleanup_failed and not any_mcp_process(attachment))

    for phase in ("continuation", "cancellation", "recovery", "cleanup"):
        result[phase] = PASSED
    return result
