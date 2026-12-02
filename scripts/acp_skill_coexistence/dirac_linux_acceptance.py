"""Exercise the pinned Linux Dirac install and keep managed probes separate from live capabilities."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import dirac
from .dirac_linux import BIN, REVISION, RG, read_manifest, verify_installation

AGENT = "dirac"
PROFILE = "acp-dirac"
INSTALL = "/desktop/acp-install/dirac"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
INITIALIZE = {"protocolVersion": 1, "clientCapabilities": {}}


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
        frames = events(stream)
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                        for row in frames) and all(row["type"] != "chat.done" for row in frames))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    manifest = read_manifest()
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / REVISION
    entry = runtime / BIN
    context.check(phase, not runtime.exists() and not get(context, phase, INSTALLED)[AGENT])
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    if not all(shutil.which(name, path=context.env["PATH"]) for name in ("node", "npm", "python3")):
        return None, blocked("runtime_unavailable")
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt.get("success") is not True:
            return None, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ["--acp"])
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    artifact = verify_installation(runtime, manifest, context.architecture)
    verify_elf(runtime / RG, context.architecture)
    node = shutil.which("node", path=context.env["PATH"])
    version = subprocess.run([node, "--version"], cwd=context.workspace, env=context.env,
                             capture_output=True, timeout=10, check=True).stdout.decode().strip()
    print(json.dumps({"artifact": artifact, "node_version": version}))

    helper = runtime / RG
    original = helper.read_bytes()
    try:
        helper.write_bytes(b"invalid Dirac search helper")
        context.rejection(phase, not get(context, phase, INSTALLED)[AGENT]
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        context.rejection(phase, receipt["success"] is False)
    finally:
        helper.write_bytes(original)
    context.check(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, {"status": "passed"}


def configure_profile(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Dirac Linux acceptance"})["id"]


def grant_full_access(context, phase, query, session):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                             True, method="PUT") is True)


def dirac_pids(entry):
    result = set()
    for path in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            argv = path.read_bytes().split(b"\0")
        except OSError:
            continue
        if str(entry).encode() in argv and b"--acp" in argv:
            result.add(int(path.parent.name))
    return result


def model_environment(env, state, server):
    state.mkdir(mode=0o700)
    return dict(env, DIRAC_DIR=str(state), DIRAC_DATA_DIR=str(state), DIRAC_PROVIDER="openai",
                DIRAC_MODEL=dirac.MODEL, DIRAC_API_KEY=server.key,
                DIRAC_BASE_URL=f"http://127.0.0.1:{server.server_port}/v1")


class Probe(dirac.Probe):
    def __init__(self, fixtures, entry, *, mounted=False, denied=False, previous=None, pause=False):
        super().__init__(fixtures, mounted, denied)
        self.entry = entry
        self.prompt = "Dirac acceptance " + secrets.token_hex(16)
        self.previous = previous
        self.pause = pause
        self.started = Event()
        self.release = Event()

    def response(self, body):
        if body.get("tools") and self.requests == 0:
            messages = body["messages"]
            require(body.get("stream") is True, "Dirac did not request a streaming model")
            require(dirac_pids(self.entry), "fixed Dirac launcher absent at model request")
            require(any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                        for row in messages), "Dirac omitted the current prompt")
            if self.previous:
                require(any(row["role"] == "user" and self.previous in json.dumps(row["content"])
                            for row in messages), "Dirac omitted the prior prompt")
            self.started.set()
            if self.pause:
                self.release.wait(20)
        return super().response(body)


def check_turn(context, phase, probe, *, cancelled=False):
    expected = {"native", "native_read"}
    if probe.mounted:
        expected.update(("selected", "selected_read"))
        if not cancelled:
            expected.add("mcp")
    context.check(phase, probe.failure is None and probe.requests >= len(expected) + 1)
    context.effect(phase, probe.completed.keys() == expected)


def gateway_turn(context, phase, query, body, server, probe):
    server.probe = probe
    request = {**body, "messages": [{"role": "user", "content": probe.prompt}]}
    route = "/chat/stream" + query
    if probe.pause:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, request,
                                 extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                reply = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, reply["cancelled"] is True)
                frames = events(future.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) == 1
                       and all(row["type"] != "chat.done" for row in frames))
        context.check(phase, probe.failure is None and not probe.completed)
    else:
        frames = events(context.request(phase, route, request))
        answer = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
        context.effect(phase, "COEXISTENCE_DONE" in answer
                       and sum(row["type"] == "chat.done" for row in frames) == 1
                       and all(row["type"] != "chat.error" for row in frames))
        check_turn(context, phase, probe)
    return probe.prompt


def check_gateway_gates(context, query, body, mcp, selected, audit):
    session = body["session_id"]
    phase = "session_model"
    sources = get(context, phase, "/acp-model-source/dirac")["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in sources and {"source": "cli_local", "status": "supported"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    rejected(context, phase, route, {"agent": AGENT, "selection": {"source": phase}},
             "no verified entry point for the selected model source", method="PUT")
    selected_source = get(context, "cli_local", route,
                          {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", selected_source["selected_model"] == {"source": "cli_local"})

    sample = {**body, "messages": [{"role": "user", "content": "Check Dirac launch policy."}]}
    restricted = {**sample, "options": {**body["options"], "full_access": False}}
    rejected(context, "approval", "/chat/stream" + query, restricted,
             "requires a current full access grant for native tools")
    (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        for kind, name, reason in (
            ("skills", selected, "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            configure_profile(context, "mounts", **{kind: [name]})
            mounted = new_session(context, "mounts", query)
            grant_full_access(context, "mounts", query, mounted)
            pending = {**sample, "session_id": mounted}
            rejected(context, "mounts", "/chat/stream" + query, pending, reason)
            context.check("mounts", not audit.exists())
    finally:
        (context.workspace / ".vwacprc.json").unlink()
        configure_profile(context, "mounts")


def candidate_turn(context, phase, peer, sid, server, probe, decision=None):
    server.probe = probe
    calls = []

    def on_frame(frame):
        if frame.get("method") != "session/request_permission":
            return
        params = frame["params"]
        tool = params["toolCall"]
        context.check(phase, decision is not None and not calls and params["sessionId"] == sid
                      and tool["title"] == dirac.MCP_TOOL and tool["rawInput"] == {})
        options = {item["kind"]: item["optionId"] for item in params["options"]}
        context.check(phase, options.keys() == {"allow_once", "reject_once"})
        calls.append(tool["toolCallId"])
        if decision == "cancel":
            peer.send("session/cancel", {"sessionId": sid}, notification=True)
            outcome = {"outcome": "cancelled"}
        else:
            outcome = {"outcome": "selected", "optionId": options[decision]}
        response = {"jsonrpc": "2.0", "id": frame["id"], "result": {"outcome": outcome}}
        peer.child.stdin.write(json.dumps(response) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {"sessionId": sid, "prompt": [
        {"type": "text", "text": probe.prompt},
    ]}, on_frame)
    context.check(phase, len(calls) == int(decision is not None))
    cancelled = decision == "cancel"
    updates = [row["params"]["update"] for row in frames if row.get("method") == "session/update"]
    terminal = [row for row in updates if row.get("toolCallId") in calls
                and row.get("status") in ("completed", "failed")]
    if decision == "allow_once":
        context.effect(phase, len(terminal) == 1 and terminal[0]["status"] == "completed"
                       and probe.fixtures["mcp"] in terminal[0]["rawOutput"])
    elif decision == "reject_once":
        context.rejection(phase, len(terminal) == 1 and terminal[0]["status"] == "failed"
                          and "Permission denied by user" in terminal[0]["rawOutput"])
    else:
        context.check(phase, all(row["status"] != "completed" for row in terminal))
    answer = "".join(text_updates(frames))
    context.effect(phase, result["stopReason"] == ("cancelled" if cancelled else "end_turn")
                   and ("COEXISTENCE_DONE" in answer) == (not cancelled))
    check_turn(context, phase, probe, cancelled=cancelled)
    return probe.prompt


def check_restore_denied(context, peer, method, params):
    try:
        peer.call(method, params)
    except AssertionError as error:
        context.rejection("recovery", "Dirac mounts support only new sessions" in str(error))
    else:
        context.rejection("recovery", False)


def candidate(context, entry, fixtures, mcp, audit):
    state = context.root / "dirac-session-model"
    workspace = str(context.workspace)
    empty = {"cwd": workspace, "mcpServers": []}
    selected = fixtures["skills"]["selected"]
    mounted = {**empty, "mcpServers": [mcp], "_meta": {"shiju.skillMounts": {
        "version": 1, "skills": [{"name": selected["name"], "path": str(selected["path"])}],
    }}}
    with model_server(dirac.Handler, secrets.token_hex(24)) as server:
        env = model_environment(context.env, state, server)
        env["VW_ACP_LAUNCH_REFERENCE"] = "dirac-linux-acceptance"
        command = [str(entry), "--acp", "--config", str(state)]
        with platform_process(command, workspace, env, context.root / "dirac-candidate.log") as peer:
            hello, _ = peer.call("initialize", INITIALIZE)
            context.check("session_model", hello["protocolVersion"] == 1
                          and hello["agentCapabilities"]["loadSession"] is True)
            baseline = peer.call("session/new", empty)[0]["sessionId"]
            earlier = candidate_turn(context, "session_model", peer, baseline, server, Probe(fixtures, entry))
            sid = peer.call("session/new", mounted)[0]["sessionId"]
            first = candidate_turn(context, "approval", peer, sid, server,
                                   Probe(fixtures, entry, mounted=True), "allow_once")
            candidate_turn(context, "approval", peer, sid, server,
                           Probe(fixtures, entry, mounted=True, denied=True, previous=first), "reject_once")
            candidate_turn(context, "approval", peer, sid, server,
                           Probe(fixtures, entry, mounted=True), "cancel")
            context.check("approval", audit.read_text().splitlines() == ["stdio"])
            skill_only = peer.call("session/new", {**mounted, "mcpServers": []})[0]["sessionId"]

        with platform_process(command, workspace, env, context.root / "dirac-candidate-restart.log") as peer:
            peer.call("initialize", INITIALIZE)
            peer.call("session/load", {**empty, "sessionId": baseline})
            candidate_turn(context, "recovery", peer, baseline, server, Probe(fixtures, entry, previous=earlier))
            for previous in (sid, skill_only):
                for method in ("session/load", "session/resume", "session/fork"):
                    check_restore_denied(context, peer, method, {**empty, "sessionId": previous})
            current = peer.call("session/new", empty)[0]["sessionId"]
            context.check("mounts", current not in (sid, skill_only, baseline))
            candidate_turn(context, "mounts", peer, current, server, Probe(fixtures, entry))
        context.check("approval", audit.read_text().splitlines() == ["stdio"])


def run(context):
    result = {phase: blocked("capability_unverified") for phase in PHASES}
    result["session_model"] = blocked("source_unverified")
    entry, result["installation"] = install(context)
    if entry is None:
        return result

    query = "?" + urlencode({"directory": str(context.workspace)})
    dirac.prepare_workspace(context.workspace)
    selected = make_skill(context.root / "shiju-session-skills-dirac" / "skills", "selected")
    fixtures = {"skills": {
        "native": make_skill(context.workspace / dirac.NATIVE_DIR, "native"),
        "selected": selected,
        "unselected": make_skill(selected["path"].parent, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    # The workspace catalog and a direct ACP skill view use separate roots.
    published = make_skill(context.workspace / ".shiju-harness/skills", "published")
    attachment, audit = context.root / "dirac-mcp-value", context.root / "dirac-mcp-audit"
    attachment.write_text(fixtures["mcp"])

    with model_server(dirac.Handler, secrets.token_hex(24)) as server:
        context.env.update(model_environment(context.env, context.home / "dirac-local", server))
        context.start_gateway()
        configure_profile(context, "launch")
        session = new_session(context, "launch", query)
        body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"full_access": True, "cwd": str(context.workspace)}}
        server.probe = Probe(fixtures, entry)
        with context.mcp_server("stdio", attachment, audit) as mcp:
            check_gateway_gates(context, query, body, mcp, published["name"], audit)
        context.check("approval", server.probe.requests == 0 and server.probe.failure is None)
        grant_full_access(context, "launch", query, session)

        previous = gateway_turn(context, "cli_local", query, body, server, Probe(fixtures, entry))
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT
                       and summary["full_access"] is True)
        result["launch"] = {"status": "passed"}
        previous = gateway_turn(context, "continuation", query, body, server,
                                Probe(fixtures, entry, previous=previous))
        result["continuation"] = {"status": "passed"}
        gateway_turn(context, "cancellation", query, body, server,
                     Probe(fixtures, entry, previous=previous, pause=True))
        previous = gateway_turn(context, "cancellation", query, body, server,
                                Probe(fixtures, entry, previous=previous))
        result["cancellation"] = {"status": "passed"}

        context.start_gateway()
        context.check("recovery", not dirac_pids(entry))
        options = get(context, "recovery", f"/session/{session}/acp-options" + query)
        context.check("recovery", options["selected_model"] == {"source": "cli_local"})
        gateway_turn(context, "recovery", query, body, server, Probe(fixtures, entry, previous=previous))
        result["recovery"] = {"status": "passed"}

    with context.mcp_server("stdio", attachment, audit) as mcp:
        candidate(context, entry, fixtures, mcp, audit)
    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not dirac_pids(entry))
    result["cleanup"] = {"status": "passed"}
    return result
