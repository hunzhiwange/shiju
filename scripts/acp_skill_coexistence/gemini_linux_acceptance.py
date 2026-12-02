"""Exercise the fixed production CLI-local route and the private Gemini Linux candidate."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import secrets
import shutil
import subprocess
from threading import Event
from time import monotonic
from types import SimpleNamespace
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import ROOT, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import isolated_environment
from verify_acp_skill_coexistence import make_skill, model_server

from . import gemini

AGENT = "gemini"
PROFILE = "acp-gemini-linux"
INSTALL = "/desktop/acp-install/gemini"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context):
    phase = "installation"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / gemini.LINUX_REVISION
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    context.check(phase, not runtime.exists() and get(context, phase, INSTALLED)[AGENT] is False)
    paths = {name: shutil.which(name, path=context.env["PATH"])
             for name in ("node", "npm", "patch", "python3")}
    if not all(paths.values()):
        return None, "runtime_unavailable"
    node = Path(paths["node"]).resolve(strict=True)
    verify_elf(node, context.architecture)
    node_version = subprocess.check_output([str(node), "--version"], env=context.env,
                                           text=True, timeout=10).strip()
    version = re.fullmatch(r"v(\d+)\.\d+\.\d+", node_version)
    if not version or int(version[1]) < 22:
        return None, "runtime_unavailable"

    for _ in range(2):
        report = get(context, phase, INSTALL + "?report=true", method="POST")
        if report.get("success") is not True:
            return None, "artifact_unavailable"
        spec, artifact = gemini.installed_runtime(runtime, linux=True)
        current = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, current["command"] == spec["command"] and current["args"] == spec["args"]
                       and get(context, phase, INSTALLED)[AGENT] is True)

    entry = Path(spec["command"]).resolve(strict=True)
    original = entry.read_bytes()
    try:
        entry.write_bytes(original + b"\n")
        context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"]
                          and get(context, phase, INSTALLED)[AGENT] is False)
    finally:
        entry.write_bytes(original)
    context.check(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is True)
    context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    version = subprocess.check_output([spec["command"], "--version"], env=context.env,
                                      text=True, timeout=15).strip()
    context.check(phase, version == artifact["version"])
    print(json.dumps({"artifact": artifact, "node": node_version,
                      "lock_sha256": sha256(runtime / "package-lock.json")}))
    return spec, None


def native_env(context, server, scenario):
    releases = json.loads((ROOT / "docs/shiju/acp-model-source/cli-versions.json").read_text())
    release = next(entry for entry in releases["entries"] if entry["key"] == AGENT)
    fixture = SimpleNamespace(url=f"http://127.0.0.1:{server.server_port}",
                              key=server.key, models=[gemini.MODEL])
    state = context.root / scenario
    env = isolated_environment(release, state, fixture, "cli-local")
    settings_path = state / ".gemini/settings.json"
    settings = json.loads(settings_path.read_text())
    settings["security"]["folderTrust"] = {"enabled": True}
    settings_path.write_text(json.dumps(settings))
    gemini.prepare_trust(env, context.workspace)
    return env


def configure(context, phase, spec, env, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "acp": {AGENT: dict(spec, env=env)},
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                          "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Gemini Linux fixture"})["id"]


def check_sources(context, query, session):
    phase = "session_model"
    sources = get(context, phase, f"/acp-model-source/{AGENT}")["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"} in sources)
    native = {"source": "cli_local"}
    context.check("cli_local", {**native, "status": "supported"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": f"private-fixture/{gemini.MODEL}",
        }}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": native}, method="PUT")
    context.check("cli_local", selected["selected_model"] == native)


class TextProbe:
    def __init__(self, previous=None, hold=None):
        self.prompt = "Gemini fixture " + secrets.token_hex(12)
        self.reply = "GEMINI_REPLY_" + secrets.token_hex(12)
        self.previous = previous
        self.hold = hold
        self.requests = 0
        self.failure = None

    def response(self, body):
        messages = [(content["role"], part["text"]) for content in body["contents"]
                    for part in content["parts"] if "text" in part]
        if not any(role == "user" and self.prompt in text for role, text in messages):
            return {"content": "Fixture helper response"}
        if self.previous:
            require(any(role == "model" and self.previous in text for role, text in messages),
                    "Gemini's streamed request lost the preceding assistant turn")
        require(gemini.MCP_TOOL not in json.dumps(body.get("tools", [])),
                "unselected session MCP tool is visible")
        self.requests += 1
        if self.hold:
            started, release = self.hold
            started.set()
            require(release.wait(25), "Gemini cancellation did not release the upstream fixture")
        return {"content": self.reply}


def body(context, session, probe):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": False, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": probe.prompt}]}


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def turn(context, phase, query, session, server, previous=None):
    probe = server.probe = TextProbe(previous)
    rows = events(context.request(phase, "/chat/stream" + query, body(context, session, probe)))
    reply = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
    options = get(context, phase, f"/session/{session}/acp-options" + query)
    context.check(phase, options.get("selected_model") == {"source": "cli_local"}
                  and options.get("acp_model_source") == "cli_local")
    context.effect(phase, probe.requests > 0 and probe.failure is None and probe.reply in reply
                   and sum(row["type"] == "chat.done" for row in rows) == 1
                   and all(row["type"] != "chat.error" for row in rows))
    return probe.reply


def cancel(context, query, session, server, previous):
    phase = "cancellation"
    started, release = Event(), Event()
    probe = server.probe = TextProbe(previous, (started, release))
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(context.request, phase, "/chat/stream" + query, body(context, session, probe),
                              extra_headers={"X-VW-Stream-Request-ID": request_id})
        try:
            context.check(phase, started.wait(15))
            stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
            context.check(phase, stopped["cancelled"] is True)
            rows = events(pending.result(timeout=15))
        finally:
            release.set()
    context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                              for row in rows) == 1
                   and all(row["type"] != "chat.done" for row in rows))
    return turn(context, phase, query, session, server, previous)


def check_mount_gates(context, query, spec, env, server, fixture, mcp):
    phase = "mounts"
    (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [mcp]}))
    for selection, reason in (
        ({"skills": [fixture["skills"]["selected"]["name"]]}, "no verified Linux skill directory mount"),
        ({"mcp": [mcp["name"]]}, "no verified Linux session MCP launch"),
    ):
        configure(context, phase, spec, env, **selection)
        probe = server.probe = TextProbe()
        session = new_session(context, phase, query)
        try:
            rows = events(context.request(phase, "/chat/stream" + query, body(context, session, probe)))
        except GatewayError as error:
            rejected = error.status == 400 and reason in str(error)
        else:
            rejected = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                        and all(row["type"] != "chat.done" for row in rows))
        context.rejection(phase, rejected and probe.requests == 0 and not fixture["audit"].exists())


def initialize(context, peer):
    hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
    context.check("launch", hello["protocolVersion"] == 1 and isinstance(hello["authMethods"], list))
    return hello


def audit(fixture):
    return fixture["audit"].read_text().splitlines() if fixture["audit"].exists() else []


def candidate_turn(context, peer, session, server, fixture, *, mounted, rejected=False):
    probe = server.probe = gemini.Probe(fixture, mounted=mounted, rejected=rejected)
    notifications = {}
    before = audit(fixture)

    def permission(frame):
        if "id" not in frame or "method" not in frame:
            return
        params = frame["params"]
        require(frame["method"] == "session/request_permission" and params["sessionId"] == session,
                "unexpected Gemini host request")
        tool = params["toolCall"]
        step = probe.pending
        kind = "allow_once"
        if step == "mcp":
            require(params.get("_meta", {}).get("shiju.gemini/mcp-v4") == {
                "origin": "mounted", "server": "coexistence", "tool": "read_probe",
            } and tool.get("rawInput") == {}, "Gemini MCP permission identity differs from invocation")
            require(set(option["kind"] for option in params["options"]) == {"allow_once", "reject_once"},
                    "Gemini MCP offered a persistent approval")
            require(audit(fixture) == before, "Gemini invoked the MCP tool ahead of approval")
            if rejected:
                kind = "reject_once"
        else:
            require(step in ("native", "selected")
                    and params.get("_meta", {}).get("shiju.gemini/skill") == fixture["skills"][step]["name"],
                    "unexpected Gemini skill approval")
        require(step not in notifications and tool["toolCallId"], "duplicate Gemini tool permission")
        option, = [option["optionId"] for option in params["options"] if option["kind"] == kind]
        notifications[step] = (kind, tool["toolCallId"])
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": {
            "outcome": {"outcome": "selected", "optionId": option},
        }}) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {"sessionId": session, "prompt": [
        {"type": "text", "text": "Run the private skill and MCP fixtures."},
    ]}, on_frame=permission)
    expected = {"native", "native_read", "selected", "selected_read", "mcp"} if mounted else {
        "native", "native_read",
    }
    context.check("mounts", result["stopReason"] == "end_turn"
                  and "COEXISTENCE_DONE" in "".join(text_updates(frames))
                  and probe.failure is None and probe.completed.keys() == expected
                  and probe.requests > len(expected))
    context.check("mounts", set(notifications) == ({"native", "selected", "mcp"} if mounted else {"native"}))
    if mounted:
        kind, identifier = notifications["mcp"]
        updates = [frame["params"]["update"] for frame in frames if frame.get("method") == "session/update"]
        context.check("approval", kind == ("reject_once" if rejected else "allow_once")
                      and any(update.get("toolCallId") == identifier for update in updates)
                      and probe.completed["mcp"] == probe.calls["mcp"][0])
        if rejected:
            context.rejection("approval", audit(fixture) == before)
        else:
            context.effect("approval", audit(fixture) == before + ["stdio"])
    else:
        context.check("mounts", "mcp" not in notifications and audit(fixture) == before)


def restore(peer, params):
    # The client's checked call helper raises on JSON-RPC errors. Read this
    # response explicitly so only MethodNotFound permits the same-ID fallback.
    request = peer.send("session/resume", params)
    deadline = monotonic() + 15
    while True:
        remaining = deadline - monotonic()
        require(remaining > 0, "Gemini resume timed out")
        frame = peer.frames.get(timeout=remaining)
        require("eof" not in frame and "invalid_stdout" not in frame, "Gemini exited during resume")
        if frame.get("id") != request or "method" in frame:
            require("id" not in frame, "unexpected Gemini RPC during resume")
            continue
        if "error" in frame:
            require(frame["error"].get("code") == -32601, "Gemini resume failed")
            peer.call("session/load", params)
            return "session/load"
        require(isinstance(frame.get("result"), dict), "invalid Gemini resume result")
        return "session/resume"


def check_candidate(context, spec, server, env, fixture, mcp):
    view = context.root / "selected-skill-view"
    view.mkdir(mode=0o700)
    selected = fixture["skills"]["selected"]
    (view / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
    history = context.root / "candidate-history"
    history.mkdir(mode=0o700)
    env = dict(context.env, **env, SHIJU_GEMINI_HISTORY_ROOT=str(history))
    original = [spec["command"], *spec["args"], "--shiju-model-source"]
    params = {"cwd": str(context.workspace), "mcpServers": []}
    server.probe = TextProbe()
    with platform_process(original, context.workspace, env, context.root / "gemini-candidate.log") as peer:
        hello = initialize(context, peer)
        session, _ = peer.call("session/new", params)
        candidate_turn(context, peer, session["sessionId"], server, fixture, mounted=False)
        recovery = dict(params, sessionId=session["sessionId"])
    with platform_process(original, context.workspace, env, context.root / "gemini-recovery.log") as peer:
        initialize(context, peer)
        method = restore(peer, recovery)
        if method == "session/load":
            context.check("recovery", hello["agentCapabilities"]["loadSession"] is True)
        probe = server.probe = TextProbe("COEXISTENCE_DONE")
        result, frames = peer.call("session/prompt", {"sessionId": recovery["sessionId"], "prompt": [
            {"type": "text", "text": probe.prompt},
        ]})
        context.check("recovery", result["stopReason"] == "end_turn" and probe.requests > 0
                      and probe.failure is None and probe.reply in "".join(text_updates(frames)))
    mounted_env = dict(env, SHIJU_GEMINI_SKILL_ROOT=str(view))
    with platform_process(original, context.workspace, mounted_env, context.root / "gemini-mounts.log") as peer:
        initialize(context, peer)
        for rejected in (False, True):
            session, _ = peer.call("session/new", dict(params, mcpServers=[mcp]))
            candidate_turn(context, peer, session["sessionId"], server, fixture, mounted=True, rejected=rejected)
    print(json.dumps({"candidate_recovery": method, "supplier_login": "not_attempted",
                      "approved_tool_calls": len(audit(fixture))}))


def run(context):
    results = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    results["session_model"]["reason"] = "source_unverified"
    spec, reason = install(context)
    if spec is None:
        results["installation"]["reason"] = reason
        return results
    results["installation"] = {"status": "passed"}
    with platform_process([spec["command"], *spec["args"]], context.workspace, context.env,
                          context.root / "gemini-hello.log") as peer:
        initialize(context, peer)
    query = "?" + urlencode({"directory": str(context.workspace)})
    selected_root = context.workspace / ".shiju-harness/skills"
    fixture = {"skills": {
        "native": make_skill(context.workspace / gemini.NATIVE_DIR, "native"),
        "selected": make_skill(selected_root, "selected"),
        "unselected": make_skill(selected_root, "unselected"),
    }, "mcp": secrets.token_hex(24), "audit": context.root / "mcp-audit"}
    attachment = context.root / "mcp-payload"
    attachment.write_text(fixture["mcp"])
    with (model_server(gemini.Handler, secrets.token_hex(24)) as native,
          model_server(gemini.Handler, secrets.token_hex(24)) as candidate,
          context.mcp_server("stdio", attachment, fixture["audit"]) as mcp):
        env = native_env(context, native, "native")
        configure(context, "launch", spec, env)
        session = new_session(context, "launch", query)
        check_sources(context, query, session)
        previous = turn(context, "cli_local", query, session, native)
        binding = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", (binding.get("agent_binding") or {}).get("acp_agent") == AGENT)
        results.update(launch={"status": "passed"}, cli_local={"status": "passed", "upstream": "loopback"})
        previous = turn(context, "continuation", query, session, native, previous)
        results["continuation"] = {"status": "passed"}
        previous = cancel(context, query, session, native, previous)
        results["cancellation"] = {"status": "passed"}
        context.start_gateway()
        turn(context, "recovery", query, session, native, previous)
        results["recovery"] = {"status": "passed"}
        check_mount_gates(context, query, spec, env, native, fixture, mcp)
        check_candidate(context, spec, candidate, native_env(context, candidate, "candidate"),
                        fixture, mcp)
        context.check("cleanup", not get(context, "cleanup", "/permission" + query))
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        results["cleanup"] = {"status": "passed"}
    return results
