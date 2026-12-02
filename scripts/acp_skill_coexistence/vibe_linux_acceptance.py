"""Exercise installed Vibe through the gateway and the gated HTTP MCP candidate over ACP."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode
from urllib.request import Request

from verify_acp_approval import GatewayError, HTTP
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import vibe

AGENT = "vibe"
PROFILE = "acp-vibe"
INSTALL = "/desktop/acp-install/vibe"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
HELLO = {"protocolVersion": 1, "clientCapabilities": {}}
PASSED = {"status": "passed"}
BLOCKED = {"status": "blocked", "reason": "capability_unverified"}
KEY_ENV = "VW_VIBE_RELAY_TOKEN"


def get(context, phase, path, *args, **kwargs):
    return json.loads(context.request(phase, path, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def rejects(context, phase, route, payload, reason, *, method=None):
    try:
        rows = events(context.request(phase, route, payload, method))
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    assets = vibe.ROOT / "patches/acp-model-source/vibe"
    manifest = json.loads((assets / "linux.json").read_text())
    artifact = manifest["targets"][f"{context.architecture}-unknown-linux-gnu"]
    contract = json.loads((vibe.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json")
                          .read_text())["vibe"]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["revision"]
    entry = runtime / manifest["entry"]
    context.check(phase, get(context, phase, INSTALL)["supported"] is True
                  and not get(context, phase, INSTALLED)[AGENT] and not runtime.exists())
    if not all(shutil.which(program, path=context.env["PATH"])
               for program in ("python3", "patch", "bash", "curl")):
        return None, {"status": "blocked", "reason": "runtime_unavailable"}

    cold_install = Request(context.gateway_url + INSTALL + "?report=true", method="POST", headers={
        "X-Platform-ID": "10000", "X-Company-ID": "100000000",
    })
    # A cold install may have to fetch uv, Python and binary wheels.
    with HTTP.open(cold_install, timeout=300) as response:
        first_report = json.load(response)
    if not first_report["success"]:
        return None, {"status": "blocked", "reason": "artifact_unavailable"}
    spec = get(context, phase, DEFAULTS)[AGENT]
    context.effect(phase, spec["command"] == str(entry) and spec["args"] == []
                   and get(context, phase, INSTALLED)[AGENT] is True)
    context.check(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is True)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT] == spec
                   and get(context, phase, INSTALLED)[AGENT] is True)
    site = runtime / "lib/python3.12/site-packages"
    files = {**contract["files"], **artifact["files"],
             **{name: row["after"] for name, row in manifest["approval_files"].items()}}
    for name, digest in files.items():
        context.check(phase, sha256(site / name) == digest)
    verify_elf(site / "vibe/_bin/vibe-rs", context.architecture)
    verify_elf((runtime / "bin/python").resolve(strict=True), context.architecture)
    python = subprocess.run([str(runtime / "bin/python"), "-I", "--version"],
                            env=context.env, capture_output=True, timeout=10, check=True)
    context.check(phase, re.fullmatch(rb"Python 3\.12\.\d+", python.stdout.strip()) is not None)

    original = entry.read_bytes()
    context.check(phase, sha256(entry) == manifest["launcher_sha256"])
    try:
        entry.write_bytes(original + b"\n")
        context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
    finally:
        entry.write_bytes(original)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, PASSED


def model_settings(server):
    # Keep the same provider and model in Vibe's native and bound config. The
    # standalone candidate receives the private binding that Rust generates.
    route = f"""
name = "{vibe.MODEL}"
alias = "session-selected"
provider = "session-provider"
max_output_tokens = 1024
max_context_length = 100000
"""
    return f"""
active_model = "session-selected"
allowed_models = ["{vibe.MODEL}"]

[[providers]]
name = "session-provider"
api_base = "http://127.0.0.1:{server.server_port}/v1"
api_key_env_var = "{KEY_ENV}"
api_style = "openai"
backend = "generic"

[[models]]
{route}
[compaction_model]
{route}
[utility_models]
title = "session-selected"
smart_approve = "session-selected"
"""


def configure(context, phase, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                          "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Vibe Linux acceptance"})["id"]


def chat(context, session, prompt):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": False, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": prompt}]}


class NativeProbe:
    def __init__(self, history=(), *, hold=False):
        self.prompt = "Vibe fixture " + secrets.token_hex(16)
        self.reply = "VIBE_NATIVE_" + secrets.token_hex(16)
        self.history = history
        self.hold = hold
        self.failure = None
        self.requests = 0
        self.started = Event()
        self.release = Event()

    def response(self, body):
        require(body["model"] == vibe.MODEL, "unexpected Vibe native model")
        users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
        if not body.get("stream") or self.prompt not in users:
            return {"content": "Fixture resources"}, "stop"
        require(all(prompt in users for prompt in self.history), "missing Vibe history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(35), "cancelled Vibe request was not released")
        return {"content": self.reply}, "stop"


def gateway_turn(context, phase, query, session, server, history=(), *, cancel=False):
    probe = server.probe = NativeProbe(history, hold=cancel)
    route, body = "/chat/stream" + query, chat(context, session, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                rows = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1
                       and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, route, body))
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in answer and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return probe.prompt


def check_gates(context, query, fixtures, mcp, server):
    phase = "session_model"
    capabilities = get(context, phase, "/acp-model-source/vibe")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in capabilities)
    context.rejection(phase, {"source": "session_model", "status": "unsupported",
                              "reason": "unsupported_cli"} in capabilities)
    session = new_session(context, phase, query)
    rejects(context, phase, f"/session/{session}/acp-model-source" + query,
            {"agent": AGENT, "selection": {"source": phase, "model": "fixture/" + vibe.MODEL}},
            "no verified entry point for the selected model source", method="PUT")

    phase = "mounts"
    probe = server.probe = NativeProbe()
    config = context.workspace / ".vwacprc.json"
    config.write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        selected = fixtures["skills"]["selected"]["name"]
        for selection, reason in (
            ({"skills": [selected]}, "no verified Linux skill directory mount"),
            ({"mcp": [mcp["name"]]}, "no verified Linux session MCP launch"),
        ):
            configure(context, phase, **selection)
            session = new_session(context, phase, query)
            rejects(context, phase, "/chat/stream" + query, chat(context, session, probe.prompt), reason)
    finally:
        config.unlink()
        configure(context, phase)
    context.check(phase, probe.requests == 0 and probe.failure is None)


class CandidateProbe(vibe.Probe):
    def __init__(self, fixtures, prompt, *, mounted, rejected, previous):
        super().__init__(fixtures, mounted, rejected)
        self.prompt = prompt
        self.previous = previous

    def response(self, body):
        if not self.requests and body.get("tools"):
            users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
            require(self.prompt in users and (self.previous is None or self.previous in users),
                    "missing Vibe candidate conversation history")
        return super().response(body)


def candidate_turn(context, peer, server, session, fixtures, *, mounted, decision=None, previous=None):
    phase = "approval"
    prompt = "Vibe HTTP MCP fixture " + secrets.token_hex(12)
    probe = server.probe = CandidateProbe(fixtures, prompt, mounted=mounted,
                                        rejected=decision == "reject_once", previous=previous)
    approvals = {}

    def on_frame(frame):
        if frame.get("method") != "session/request_permission":
            return
        params = frame["params"]
        tool = params["toolCall"]
        metadata = {"title": tool["title"], "arguments": tool.get("rawInput")}
        kind = "mcp" if probe.approves(metadata) else probe.approves_skill(metadata)
        options = {option["kind"]: option["optionId"] for option in params["options"]}
        context.check(phase, params["sessionId"] == session and bool(tool["toolCallId"])
                      and kind in ("native_read", "mcp") and kind not in approvals
                      and set(options) == {"allow_once", "reject_once"})
        approvals[kind] = tool["toolCallId"]
        reply = decision if kind == "mcp" else "allow_once"
        if reply == "cancel":
            peer.send("session/cancel", {"sessionId": session}, notification=True)
            return
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": {
            "outcome": {"outcome": "selected", "optionId": options[reply]},
        }}) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {"sessionId": session,
                               "prompt": [{"type": "text", "text": prompt}]}, on_frame)
    expected = probe.expected_skill_approvals() + (["mcp"] if mounted else [])
    context.effect(phase, probe.failure is None and list(approvals) == expected)
    if decision == "cancel":
        context.effect("cancellation", result["stopReason"] == "cancelled" and "mcp" not in probe.completed)
    else:
        expected_calls = {"native", "native_read"}
        if mounted:
            expected_calls.update(("selected", "selected_read", "mcp"))
        # Probe.result requires the original model call IDs for all these results.
        context.effect(phase, result["stopReason"] == "end_turn"
                       and "COEXISTENCE_DONE" in "".join(text_updates(frames))
                       and set(probe.completed) == expected_calls)
        if mounted:
            updates = [frame["params"]["update"] for frame in frames
                       if frame.get("method") == "session/update"]
            context.effect(phase, any(update.get("toolCallId") == approvals["mcp"]
                                      and (update.get("_meta") or {}).get("tool_name") == vibe.MCP_FUNCTION
                                      for update in updates))


def selected_mode(session):
    mode = (session.get("modes") or {}).get("currentModeId")
    return mode or next((option.get("currentValue") for option in session.get("configOptions", [])
                         if option.get("id") == "mode"), None)


def candidate(context, entry, server, fixtures, mcp, audit):
    home = context.root / "vibe-candidate"
    home.mkdir(mode=0o700)
    (home / "config.toml").write_text("enable_telemetry = false\n")
    binding = home / "session-model.toml"
    binding.touch(mode=0o600)
    binding.write_text(model_settings(server))
    view = context.workspace / "shiju-session-skills-fixture" / "skills"
    view.mkdir(mode=0o700, parents=True)
    selected = fixtures["skills"]["selected"]
    (view / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
    command = [str(entry), "--session-model-config", str(binding)]
    env = dict(context.env, VIBE_HOME=str(home), SHIJU_VIBE_SKILL_ROOT=str(view),
               VW_ACP_LAUNCH_REFERENCE="vw-session-model:" + secrets.token_hex(32))
    params = {"cwd": str(context.workspace), "mcpServers": [mcp]}

    with platform_process(command, context.workspace, env, context.root / "vibe-candidate.log") as peer:
        peer.call("initialize", HELLO)
        for decision in ("allow_once", "reject_once", "cancel"):
            created, _ = peer.call("session/new", params)
            mode = selected_mode(created)
            context.check("approval", bool(mode) and mode != "auto-approve")
            candidate_turn(context, peer, server, created["sessionId"], fixtures,
                           mounted=True, decision=decision)
            context.effect("approval", audit.exists() and audit.read_text().splitlines() == ["http"])

        # Persist a turn with selected mounts but without activating them. The
        # next process must see both the previous prompt and the revoked view.
        created, _ = peer.call("session/new", params)
        session = created["sessionId"]
        mode = selected_mode(created)
        first = server.probe = NativeProbe()
        result, frames = peer.call("session/prompt", {"sessionId": session,
                                  "prompt": [{"type": "text", "text": first.prompt}]})
        context.check("recovery", result["stopReason"] == "end_turn" and first.requests > 0
                      and first.failure is None and first.reply in "".join(text_updates(frames)))

    env["SHIJU_VIBE_SKILL_ROOT"] = ""
    with platform_process(command, context.workspace, env, context.root / "vibe-revoked.log") as peer:
        peer.call("initialize", HELLO)
        loaded, _ = peer.call("session/load", dict(params, sessionId=session, mcpServers=[]))
        context.check("mounts", bool(mode) and selected_mode(loaded) == mode)
        candidate_turn(context, peer, server, session, fixtures, mounted=False, previous=first.prompt)
        context.effect("mounts", audit.read_text().splitlines() == ["http"])


def running_adapter(entry):
    python = str(entry.with_name("python")).encode()
    for process in Path("/proc").iterdir():
        if not process.name.isdecimal():
            continue
        try:
            argv = (process / "cmdline").read_bytes().split(b"\0")
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
        if argv[:1] == [python]:
            return True
    return False


def run(context):
    result = {phase: BLOCKED for phase in PHASES}
    result["session_model"] = {"status": "blocked", "reason": "source_unverified"}
    entry, result["installation"] = install(context)
    if entry is None:
        return result

    query = "?" + urlencode({"directory": str(context.workspace)})
    selected_parent = context.workspace / ".shiju-harness/skills"
    fixtures = {"skills": {
        "native": make_skill(context.workspace / vibe.NATIVE_DIR, "native"),
        "selected": make_skill(selected_parent, "selected"),
        "unselected": make_skill(selected_parent, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    vibe.prepare_workspace(context.workspace)
    attachment, audit = context.root / "mcp-value", context.root / "mcp-audit"
    attachment.write_text(fixtures["mcp"])

    with model_server(vibe.Handler, secrets.token_hex(24)) as server:
        home = context.root / "vibe-native"
        home.mkdir(mode=0o700)
        (home / "config.toml").write_text("enable_telemetry = false\n" + model_settings(server))
        context.env.update(VIBE_HOME=str(home), VIBE_TEST_DISABLE_KEYRING="1",
                           PYTHON_KEYRING_BACKEND="keyring.backends.null.Keyring",
                           VW_VIBE_RELAY_TOKEN=server.key)
        context.start_gateway()

        spec = get(context, "launch", DEFAULTS)[AGENT]
        context.check("launch", spec["command"] == str(entry) and spec["args"] == [])
        configure(context, "launch")
        with platform_process([str(entry)], context.workspace, context.env, context.root / "vibe-native.log") as peer:
            hello, _ = peer.call("initialize", HELLO)
            context.check("launch", hello["protocolVersion"] == 1
                          and hello["agentInfo"]["version"] == "3.0.4"
                          and hello["agentCapabilities"]["loadSession"] is True)

        with vibe.mcp_server(context.workspace, attachment, audit) as mcp:
            check_gates(context, query, fixtures, mcp, server)
            context.check("mounts", not audit.exists())
            session = new_session(context, "launch", query)
            first = gateway_turn(context, "cli_local", query, session, server)
            options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
            context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
            binding = get(context, "launch", f"/session/{session}/ui/summary" + query)["agent_binding"]
            context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT)
            result["launch"] = PASSED
            result["cli_local"] = {"status": "passed", "upstream": "loopback"}
            second = gateway_turn(context, "continuation", query, session, server, [first])
            result["continuation"] = PASSED
            gateway_turn(context, "cancellation", query, session, server, cancel=True)
            last = gateway_turn(context, "cancellation", query, session, server, [first, second])
            result["cancellation"] = PASSED
            context.close_gateway()
            context.check("recovery", not running_adapter(entry))
            context.start_gateway()
            context.check("recovery", get(context, "recovery", DEFAULTS)[AGENT]["command"] == str(entry))
            gateway_turn(context, "recovery", query, session, server, [first, second, last])
            result["recovery"] = PASSED

            # Direct ACP observations do not qualify as production mount or
            # approval evidence. Keep those report phases blocked.
            candidate(context, entry, server, fixtures, mcp, audit)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not running_adapter(entry))
    result["cleanup"] = PASSED
    return result
