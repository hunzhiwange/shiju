"""Check Kilocode's pinned native route and probe gated mounts in a private ACP process."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import kilocode

INSTALL = "/desktop/acp-install/kilocode"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PROFILE = "acp-kilocode"
INITIALIZE = {"protocolVersion": 1, "clientCapabilities": {}}
ARGS = ["acp", "--pure"]


def get(context, phase, path, *args, **kwargs):
    return json.loads(context.request(phase, path, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, path, payload, reason, **kwargs):
    try:
        stream = context.request(phase, path, payload, **kwargs)
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        frames = events(stream)
        observed = (any(frame["type"] == "chat.error" and reason in str(frame.get("error"))
                        for frame in frames) and all(frame["type"] != "chat.done" for frame in frames))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    relative, artifact = kilocode.linux_artifact(context.architecture)
    entry = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / relative
    context.check(phase, not entry.exists() and get(context, phase, INSTALLED)["kilocode"] is False)
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    for repeat in (False, True):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not repeat and receipt.get("success") is not True:
            return None
        context.check(phase, receipt["success"] is True)
        spec = get(context, phase, DEFAULTS)["kilocode"]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ARGS)
        context.effect(phase, get(context, phase, INSTALLED)["kilocode"] is True)
    verify_elf(entry, context.architecture)
    context.check(phase, sha256(entry) == artifact["sha256"])
    version = subprocess.run([str(entry), "--version"], env=context.env,
                             capture_output=True, timeout=15, check=True)
    context.check(phase, version.stdout.strip().decode("ascii") == artifact["version"])

    saved = entry.with_name("kilocode-acceptance-original")
    entry.rename(saved)
    try:
        entry.write_bytes(b"corrupted entry")
        entry.chmod(0o700)
        context.rejection(phase, get(context, phase, INSTALLED)["kilocode"] is False)
        context.rejection(phase, not get(context, phase, INSTALL + "?report=true", method="POST")["success"])
    finally:
        saved.replace(entry)
    context.check(phase, get(context, phase, INSTALLED)["kilocode"] is True)
    print(json.dumps({"artifact": artifact}))
    return entry


def model_env(env, server, state, *, candidate=False):
    settings = {
        "enabled_providers": ["fixture"],
        "model": "fixture/" + kilocode.MODEL,
        "small_model": "fixture/" + kilocode.MODEL,
        "provider": {"fixture": {
            "name": "Linux acceptance fixture",
            "npm": "@ai-sdk/openai-compatible",
            "options": {"baseURL": f"http://127.0.0.1:{server.server_port}/v1",
                        "apiKey": "{env:KILOCODE_FIXTURE_KEY}"},
            "models": {kilocode.MODEL: {"name": "Fixture", "tool_call": True,
                        "limit": {"context": 100000, "output": 2048}}},
        }},
    }
    if candidate:
        settings["provider"]["fixture"]["models"][kilocode.MODEL].update(
            reasoning=True, variants={"high": {"reasoningEffort": "high"}},
        )
    result = dict(env, KILO_CONFIG_CONTENT=json.dumps(settings), KILOCODE_FIXTURE_KEY=server.key,
                  KILO_DISABLE_AUTOUPDATE="1", KILO_DISABLE_MODELS_FETCH="1")
    for kind in ("CONFIG", "DATA", "STATE", "CACHE"):
        directory = state / kind.lower()
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        result["XDG_" + kind + "_HOME"] = str(directory)
    return result


class Turn(kilocode.Probe):
    def __init__(self, fixtures, *, previous=None, pause=False, mounted=False, denied=False, effort=None):
        super().__init__(fixtures, mounted, denied)
        self.prompt = "Read the fixture resources. Turn " + secrets.token_hex(8)
        self.previous = previous
        self.pause = pause
        self.effort = effort
        self.started = Event()
        self.release = Event()

    def response(self, body):
        if body.get("tools") and not self.requests:
            prompts = [json.dumps(message["content"]) for message in body["messages"]
                       if message["role"] == "user"]
            require(any(self.prompt in prompt for prompt in prompts), "Wrong Kilocode prompt")
            if self.previous is not None:
                require(any(self.previous in prompt for prompt in prompts), "Kilocode lost prior prompt")
            if self.effort is not None:
                require(body.get("reasoning_effort") == self.effort, "Kilocode effort did not reach the model")
            self.started.set()
            if self.pause:
                self.release.wait(20)
                return {"content": "Cancelled fixture"}, "stop"
        return super().response(body)


def gateway_turn(context, phase, server, query, body, probe):
    server.probe = probe
    route = "/chat/stream" + query
    payload = {**body, "messages": [{"role": "user", "content": probe.prompt}]}
    if probe.pause:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, payload,
                                 extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query,
                              {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
            finally:
                probe.release.set()
            frames = events(future.result(timeout=15))
        context.effect(phase, any(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) and all(row["type"] != "chat.done" for row in frames))
        context.check(phase, probe.failure is None and not probe.calls)
    else:
        frames = events(context.request(phase, route, payload))
        answer = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
        context.effect(phase, "COEXISTENCE_DONE" in answer
                       and sum(row["type"] == "chat.done" for row in frames) == 1
                       and all(row["type"] != "chat.error" for row in frames)
                       and probe.failure is None and probe.completed.keys() == {"native", "native_read"})
    return probe.prompt


def configure(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "kilocode"},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Kilocode Linux acceptance"})["id"]


def grant(context, phase, query, session, allowed=True):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                             allowed, method="PUT") is allowed)


def gates(context, query, body, selected, mcp):
    session = body["session_id"]
    sources = get(context, "session_model", "/acp-model-source/kilocode")["model_source_capabilities"]
    context.check("session_model", {"source": "session_model", "status": "unsupported",
                                    "reason": "unsupported_cli"} in sources
                  and {"source": "cli_local", "status": "supported"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    reject(context, "session_model", route, {"agent": "kilocode", "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", method="PUT")
    local = get(context, "cli_local", route, {"agent": "kilocode", "selection": {"source": "cli_local"}},
                method="PUT")
    context.check("cli_local", local["selected_model"] == {"source": "cli_local"})

    sample = {**body, "messages": [{"role": "user", "content": "Verify the current access grant."}]}
    restricted = {**sample, "options": {**body["options"], "full_access": False}}
    reject(context, "approval", "/chat/stream" + query, restricted,
           "requires a current full access grant for native tools")
    config_path = context.workspace / ".vwacprc.json"
    config_path.write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        for kind, name, message in (
            ("skills", selected, "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            configure(context, "mounts", **{kind: [name]})
            sid = new_session(context, "mounts", query)
            grant(context, "mounts", query, sid)
            reject(context, "mounts", "/chat/stream" + query, {**sample, "session_id": sid}, message)
    finally:
        config_path.unlink()
        configure(context, "mounts")


def verify_candidate(context, entry, server, fixtures, mcp, audit):
    """Observe native ACP behavior separately from the gateway's restricted policy."""
    env = model_env(context.env, server, context.root / "candidate-state", candidate=True)
    projection = context.root / "candidate-view"
    projection.mkdir()
    selected = fixtures["skills"]["selected"]
    (projection / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
    env["SHIJU_KILO_SKILL_ROOT"] = str(projection)
    params = {"cwd": str(context.workspace), "mcpServers": [mcp]}
    with platform_process([str(entry), *ARGS], context.workspace, env,
                          context.root / "kilocode-native.log") as peer:
        hello, _ = peer.call("initialize", INITIALIZE)
        context.check("launch", hello["protocolVersion"] == 1)
        session, _ = peer.call("session/new", params)
        sid = session["sessionId"]
        modes = session.get("modes") or {}
        available = {mode["id"] for mode in modes.get("availableModes", [])}
        if {"plan", "build"} <= available:
            for mode in ("plan", "build"):
                peer.call("session/set_mode", {"sessionId": sid, "modeId": mode})
            # Mode changes carry no gateway grant and must not execute the MCP fixture.
            context.check("approval", not audit.exists())
        effort = next((option for option in session.get("configOptions") or []
                       if option.get("category") == "thought_level" and option.get("type") == "select"
                       and any(value.get("value") == "high" for value in option.get("options", []))), None)
        selected_effort = None
        if effort is not None:
            updated, _ = peer.call("session/set_config_option", {
                "sessionId": sid, "configId": effort["id"], "value": "high",
            })
            context.check("cli_local", any(
                option["id"] == effort["id"] and option.get("currentValue") == "high"
                for option in updated["configOptions"]
            ))
            selected_effort = "high"

        for decision in ("allow_once", "reject_once"):
            denied = decision == "reject_once"
            probe = server.probe = Turn(fixtures, mounted=True, denied=denied, effort=selected_effort)
            calls = []

            def approve(frame):
                if frame.get("method") != "session/request_permission":
                    return
                args = frame["params"]
                call = args["toolCall"]
                context.check("approval", args["sessionId"] == sid and not calls
                              and call["title"] == kilocode.MCP_TOOL and call["rawInput"] == {})
                options = {item["kind"]: item["optionId"] for item in args["options"]}
                calls.append(call["toolCallId"])
                peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"],
                    "result": {"outcome": {"outcome": "selected", "optionId": options[decision]}}}) + "\n")
                peer.child.stdin.flush()

            result, frames = peer.call("session/prompt", {"sessionId": sid, "prompt": [
                {"type": "text", "text": probe.prompt},
            ]}, approve)
            context.check("mounts", probe.failure is None and {"native", "native_read", "selected",
                                                               "selected_read"} <= probe.completed.keys())
            updates = [row["params"]["update"] for row in frames if row.get("method") == "session/update"]
            terminal = [row for row in updates if row.get("toolCallId") in calls
                        and row.get("status") in ("completed", "failed")]
            context.check("approval", len(calls) == 1 and len(terminal) == 1
                          and terminal[0]["status"] == ("failed" if denied else "completed"))
            if denied:
                context.rejection("approval", "mcp" in probe.completed
                                  or kilocode.MCP_REJECTION in json.dumps(terminal[0]))
            else:
                context.effect("mounts", result["stopReason"] == "end_turn"
                               and "COEXISTENCE_DONE" in "".join(text_updates(frames))
                               and "mcp" in probe.completed)
            context.check("approval", audit.read_text().splitlines() == ["stdio"])


def pids(entry):
    found = set()
    for process in Path("/proc").glob("[0-9]*/exe"):
        try:
            if os.readlink(process) == str(entry):
                found.add(process.parent.name)
        except OSError:
            continue
    return found


def mcp_running(attachment):
    expected = os.fsencode(attachment)
    for command in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            if expected in command.read_bytes().split(b"\0"):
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
    result["installation"] = {"status": "passed"}

    selected_root = context.root / "shiju-session-skills-kilocode" / "skills"
    fixtures = {"skills": {
        "native": make_skill(context.workspace / kilocode.NATIVE_DIR, "native"),
        "selected": make_skill(selected_root, "selected"),
        "unselected": make_skill(selected_root, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    selected = make_skill(context.workspace / ".shiju-harness/skills", "published")
    attachment, audit = context.root / "mcp-value", context.root / "mcp-audit"
    attachment.write_text(fixtures["mcp"])
    query = "?" + urlencode({"directory": str(context.workspace)})

    with model_server(kilocode.Handler, secrets.token_hex(24)) as server:
        with context.mcp_server("stdio", attachment, audit) as mcp:
            context.env.update(model_env(context.env, server, context.root / "local-state"))
            context.start_gateway()
            configure(context, "launch")
            sid = new_session(context, "launch", query)
            body = {"session_id": sid, "agent": PROFILE, "acp_model_source": "cli_local",
                    "options": {"full_access": True, "cwd": str(context.workspace)}}
            server.probe = negative = Turn(fixtures)
            gates(context, query, body, selected["name"], mcp)
            context.check("approval", not negative.started.is_set() and not audit.exists())
            grant(context, "launch", query, sid)
            prior = gateway_turn(context, "cli_local", server, query, body, Turn(fixtures))
            result["cli_local"] = {"status": "passed", "upstream": "loopback"}
            summary = get(context, "launch", f"/session/{sid}/ui/summary" + query)
            context.effect("launch", summary["agent_binding"]["acp_agent"] == "kilocode"
                           and summary["full_access"] is True)
            result["launch"] = {"status": "passed"}
            prior = gateway_turn(context, "continuation", server, query, body, Turn(fixtures, previous=prior))
            result["continuation"] = {"status": "passed"}
            gateway_turn(context, "cancellation", server, query, body,
                         Turn(fixtures, previous=prior, pause=True))
            prior = gateway_turn(context, "cancellation", server, query, body, Turn(fixtures, previous=prior))
            result["cancellation"] = {"status": "passed"}

            context.start_gateway()
            context.check("recovery", not pids(entry))
            options = get(context, "recovery", f"/session/{sid}/acp-options" + query)
            context.check("recovery", options["selected_model"] == {"source": "cli_local"})
            gateway_turn(context, "recovery", server, query, body, Turn(fixtures, previous=prior))
            result["recovery"] = {"status": "passed"}
            grant(context, "approval", query, sid, allowed=False)
            reject(context, "approval", "/chat/stream" + query,
                   {**body, "options": {**body["options"], "full_access": False},
                    "messages": [{"role": "user", "content": "Verify that access was revoked."}]},
                   "requires a current full access grant for native tools")
            verify_candidate(context, entry, server, fixtures, mcp, audit)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not pids(entry) and not mcp_running(attachment))
    result["cleanup"] = {"status": "passed"}
    return result
