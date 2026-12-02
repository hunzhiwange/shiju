"""Exercise the fixed Goose CLI through the gateway and the patched candidate over ACP."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import stat
import subprocess
from threading import Event
from urllib.parse import urlencode
from urllib.request import Request

from verify_acp_approval import GatewayError, HTTP
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import goose

AGENT = "goose"
PROFILE = "acp-goose"
INSTALL = "/desktop/acp-install/goose"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
HELLO = {"protocolVersion": 1, "clientCapabilities": {}}
UNSUPPORTED_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"


def get(context, phase, path, *args, **kwargs):
    return json.loads(context.request(phase, path, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def install(context):
    phase = "installation"
    patches = goose.ROOT / "patches/acp-model-source/goose"
    manifest = json.loads((patches / "linux-artifacts.json").read_text())
    version = manifest["version"]
    arch = context.architecture
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    entry = runtime / f"goose-{version}-linux-{arch}-native" / "goose"
    context.check(phase, not entry.exists() and not get(context, phase, INSTALLED)[AGENT])
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    # The shared request helper has a 60-second timeout for ordinary calls.
    # Give the official installer route its full bounded download window.
    request = Request(context.gateway_url + INSTALL + "?report=true", method="POST", headers={
        "X-Platform-ID": "10000", "X-Company-ID": "100000000",
    })
    with HTTP.open(request, timeout=310) as response:
        if json.load(response).get("success") is not True:
            return None
    context.check(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is True)
    spec = get(context, phase, DEFAULTS)[AGENT]
    context.check(phase, spec["command"] == str(entry) and spec["args"] == ["acp"])
    context.check(phase, entry.stat().st_mode & 0o777 == 0o700)
    verify_elf(entry, arch)
    expected = manifest["targets"][arch]["executable_sha256"]
    context.check(phase, sha256(entry) == expected)
    report = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                            stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    context.effect(phase, report.returncode == 0 and report.stdout.strip().decode() == version[1:])

    mode = stat.S_IMODE(entry.stat().st_mode)
    try:
        entry.chmod(mode | 0o020)
        context.rejection(phase, not get(context, phase, INSTALLED)[AGENT]
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
    finally:
        entry.chmod(mode)
    context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    return spec


def model_env(context, server, name):
    state = context.root / name
    state.mkdir(mode=0o700)
    endpoint = f"http://127.0.0.1:{server.server_port}"
    return {"GOOSE_PATH_ROOT": str(state), "GOOSE_MODE": "approve", "GOOSE_PROVIDER": "openai",
            "GOOSE_MODEL": goose.MODEL, "GOOSE_DISABLE_KEYRING": "true",
            "GOOSE_DISABLE_SESSION_NAMING": "true", "GOOSE_ADDITIONAL_CONFIG_FILES": "",
            "OPENAI_HOST": endpoint, "OPENAI_BASE_PATH": "v1/chat/completions",
            "OPENAI_API_KEY": server.key}


def configure(context, phase, spec, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace), "acp": {AGENT: spec},
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                          "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Goose Linux acceptance"})["id"]


def body(context, session, prompt):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": False, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": prompt}]}


class NativeProbe:
    def __init__(self, history, *, hold=False):
        self.history = history
        self.reply = "GOOSE_NATIVE_" + secrets.token_hex(16)
        self.failure = None
        self.requests = 0
        self.started = Event()
        self.release = Event()
        self.hold = hold

    def response(self, request):
        require(request["model"] == goose.MODEL, "unexpected Goose native model")
        if request.get("stream"):
            users = [json.dumps(row["content"]) for row in request["messages"] if row["role"] == "user"]
            require(all(any(prompt in user for user in users) for prompt in self.history),
                    "Goose streamed model request lost user history")
            self.requests += 1
            if self.hold:
                self.started.set()
                require(self.release.wait(25), "Goose cancellation did not release the fixture")
        return {"content": self.reply}, "stop"


def gateway_turn(context, phase, query, session, server, history=(), *, cancel=False):
    prompt = "Goose turn " + secrets.token_hex(12)
    probe = server.probe = NativeProbe([*history, prompt], hold=cancel)
    route = "/chat/stream" + query
    request_body = body(context, session, prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, request_body,
                                 extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {},
                              method="POST")
                context.check(phase, receipt["cancelled"] is True)
                frames = events(future.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) == 1
                       and all(row["type"] != "chat.done" for row in frames))
    else:
        frames = events(context.request(phase, route, request_body))
        delta = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in delta
                       and sum(row["type"] == "chat.done" for row in frames) == 1
                       and all(row["type"] != "chat.error" for row in frames))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return prompt


def check_sources(context, query, session):
    phase = "session_model"
    native = {"source": "cli_local"}
    capabilities = get(context, phase, "/acp-model-source/goose")["model_source_capabilities"]
    context.check("cli_local", {**native, "status": "supported"} in capabilities)
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": "goose-fixture/" + goose.MODEL,
        }}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and UNSUPPORTED_MODEL_SOURCE in str(error))
    else:
        context.rejection(phase, False)
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": native}, method="PUT")
    context.check("cli_local", selected["selected_model"] == native)


def check_mount_gates(context, query, spec, server, fixtures, mcp, audit):
    phase = "mounts"
    config = context.workspace / ".vwacprc.json"
    config.write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        for selection, name, reason in (
            ("skills", fixtures["skills"]["selected"]["name"], "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            configure(context, phase, spec, **{selection: [name]})
            session = new_session(context, phase, query)
            probe = server.probe = NativeProbe([])
            try:
                frames = events(context.request(phase, "/chat/stream" + query,
                                                body(context, session, "Try the selected fixture.")))
            except GatewayError as error:
                rejected = error.status == 400 and reason in str(error)
            else:
                rejected = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                                for row in frames)
                            and all(row["type"] != "chat.done" for row in frames))
            context.rejection(phase, rejected and probe.requests == 0 and not audit.exists())
    finally:
        config.unlink()
        configure(context, phase, spec)


class CandidateProbe(goose.Probe):
    def __init__(self, fixtures, mounted, rejected, prompt, previous):
        super().__init__(fixtures, mounted, rejected)
        self.prompt = prompt
        self.previous = previous

    def response(self, body):
        if not self.requests:
            users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
            require(self.prompt in users and (self.previous is None or self.previous.prompt in users),
                    "Goose candidate lost prompt history")
        return super().response(body)


def candidate_turn(context, peer, server, session, fixtures, *, mounted, rejected=False, previous=None):
    phase = "approval"
    prompt = "Goose candidate turn " + secrets.token_hex(12)
    probe = server.probe = CandidateProbe(fixtures, mounted, rejected, prompt, previous)
    approvals = []

    def on_frame(frame):
        if frame.get("method") != "session/request_permission":
            return
        params = frame["params"]
        tool = params["toolCall"]
        metadata = {"title": tool["title"], "arguments": tool.get("rawInput")}
        step = "mcp" if probe.approves(metadata) else probe.approves_skill(metadata)
        call_id = probe.tree_call_id if step == "tree" else probe.calls.get(step)
        options = {option["kind"]: option["optionId"] for option in params["options"]}
        context.check(phase, params["sessionId"] == session and step is not None
                      and step not in approvals and tool["toolCallId"] == call_id
                      and set(options) == {"allow_once", "reject_once"})
        approvals.append(step)
        decision = "reject_once" if step == "mcp" and rejected else "allow_once"
        reply = {"jsonrpc": "2.0", "id": frame["id"], "result": {
            "outcome": {"outcome": "selected", "optionId": options[decision]},
        }}
        peer.child.stdin.write(json.dumps(reply) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {"sessionId": session,
                               "prompt": [{"type": "text", "text": prompt}]}, on_frame)
    expected = probe.expected_skill_approvals() + (["mcp"] if mounted else [])
    context.effect(phase, probe.failure is None and approvals == expected
                   and set(probe.completed) == set(expected) - {"tree"}
                   and result["stopReason"] == "end_turn"
                   and "COEXISTENCE_DONE" in "".join(text_updates(frames)))
    return probe


def candidate(context, entry, server, fixtures, mcp, audit):
    phase = "session_model"
    target = f"{context.architecture}-unknown-linux-gnu"
    identity = goose.artifact_identity(entry, target)
    verify_elf(entry, context.architecture)
    command = [str(entry), "acp", "--shiju-model-source"]
    reference = secrets.token_hex(32)
    view = context.root / "goose-selected-skills"
    view.mkdir(mode=0o700)
    skill = fixtures["skills"]["selected"]
    (view / skill["name"]).symlink_to(skill["path"], target_is_directory=True)
    env = dict(context.env, SHIJU_GOOSE_MODEL_LOCK=goose.MODEL,
               SHIJU_GOOSE_SKILL_ROOT=str(view),
               VW_ACP_LAUNCH_REFERENCE="vw-session-model:" + reference)
    initial = dict(env, **model_env(context, server, "candidate-config-a"))
    params = {"cwd": str(context.workspace), "mcpServers": [mcp]}
    with platform_process(command, context.workspace, initial, context.root / "goose-initial.log") as peer:
        hello, _ = peer.call("initialize", HELLO)
        context.check(phase, hello["protocolVersion"] == 1
                      and hello["agentCapabilities"]["loadSession"] is True
                      and hello["agentInfo"]["name"] == AGENT
                      and hello["agentInfo"]["version"] == identity["version"].removeprefix("v"))
        created, _ = peer.call("session/new", params)
        session = created["sessionId"]
        first = candidate_turn(context, peer, server, session, fixtures, mounted=True)
        context.effect("approval", audit.read_text().splitlines() == ["stdio"])

    history = Path(env["TMPDIR"]) / f"shiju-goose-state-{os.geteuid()}" / reference
    context.check("recovery", history.is_dir() and stat.S_IMODE(history.stat().st_mode) == 0o700)
    reopened = dict(env, **model_env(context, server, "candidate-config-b"))
    with platform_process(command, context.workspace, reopened, context.root / "goose-reopened.log") as peer:
        peer.call("initialize", HELLO)
        load = dict(params, sessionId=session)
        other = context.root / "different-workspace"
        other.mkdir(mode=0o700)
        try:
            peer.call("session/load", dict(load, cwd=str(other)))
        except AssertionError as error:
            context.rejection("recovery", "original session working directory" in str(error))
        else:
            context.rejection("recovery", False)
        peer.call("session/load", load)
        denied = candidate_turn(context, peer, server, session, fixtures, mounted=True, rejected=True,
                                previous=first)
        context.effect("approval", audit.read_text().splitlines() == ["stdio"])

    reopened["SHIJU_GOOSE_SKILL_ROOT"] = ""
    with platform_process(command, context.workspace, reopened, context.root / "goose-revoked.log") as peer:
        peer.call("initialize", HELLO)
        peer.call("session/load", dict(params, sessionId=session, mcpServers=[]))
        candidate_turn(context, peer, server, session, fixtures, mounted=False, previous=denied)
        context.effect("mounts", audit.read_text().splitlines() == ["stdio"])


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    spec = install(context)
    if spec is None:
        result["installation"]["reason"] = "artifact_unavailable"
        return result
    result["installation"] = {"status": "passed"}
    query = "?" + urlencode({"directory": str(context.workspace)})

    selected = context.workspace / ".shiju-harness/skills"
    fixtures = {"skills": {
        "native": make_skill(context.workspace / goose.NATIVE_DIR, "native"),
        "selected": make_skill(selected, "selected"),
        "unselected": make_skill(selected, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    attachment, audit = context.root / "mcp-attachment", context.root / "mcp-audit"
    attachment.write_text(fixtures["mcp"])
    with model_server(goose.Handler, secrets.token_hex(24)) as server:
        spec["env"] = model_env(context, server, "native-config")
        configure(context, "launch", spec)
        session = new_session(context, "launch", query)
        check_sources(context, query, session)
        first = gateway_turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        binding = get(context, "launch", f"/session/{session}/ui/summary" + query)["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT)
        result["launch"] = {"status": "passed"}
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        second = gateway_turn(context, "continuation", query, session, server, [first])
        result["continuation"] = {"status": "passed"}
        gateway_turn(context, "cancellation", query, session, server, cancel=True)
        last = gateway_turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = {"status": "passed"}
        context.start_gateway()
        gateway_turn(context, "recovery", query, session, server, [first, second, last])
        result["recovery"] = {"status": "passed"}

        with context.mcp_server("stdio", attachment, audit) as mcp:
            check_mount_gates(context, query, spec, server, fixtures, mcp, audit)
            entry = (goose.ROOT / "target/acp-linux-evidence" / context.architecture
                     / "goose-candidate/runtime/goose")
            if entry.exists():
                candidate(context, entry, server, fixtures, mcp, audit)
    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
