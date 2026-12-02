"""Exercise the fixed Qoder install, gateway gates, and isolated Linux candidate."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import qoder

INSTALL = "/desktop/acp-install/qoder"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PROFILE = "acp-qoder"
HELLO = {"protocolVersion": 1, "clientCapabilities": {}}


def get(context, phase, path, body=None, *, method=None):
    return json.loads(context.request(phase, path, body, method))


def reject(context, phase, path, body, reason, *, method=None):
    try:
        stream = context.request(phase, path, body, method)
    except GatewayError as error:
        rejected = error.status == 400 and reason in str(error)
    else:
        rows = [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]
        rejected = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                        for row in rows) and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, rejected)


def install(context, manifest):
    phase = "installation"
    if any(shutil.which(name, path=context.env["PATH"]) is None for name in ("node", "npm", "python3")):
        return None, "runtime_unavailable"
    if not get(context, phase, INSTALL)["supported"]:
        return None, "gateway_route_unavailable"
    target = manifest["ripgrep"][qoder.NPM_TARGETS[context.architecture]]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["revision"]
    modules = runtime / "node_modules"
    package = modules / manifest["package"]
    entry = package / manifest["bin"]
    context.check(phase, not runtime.exists())
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, "artifact_unavailable"
        spec = get(context, phase, DEFAULTS)["qoder"]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ["--acp"])
        context.effect(phase, get(context, phase, INSTALLED)["qoder"] is True)
    lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
    for package_contract in (manifest, target):
        row = lock["node_modules/" + package_contract["package"]]
        context.check(phase, row["version"] == qoder.VERSION
                      and row["integrity"] == package_contract["integrity"])
    helper = modules / target["package"] / "bin/rg"
    verify_elf(helper, context.architecture)
    for path, digest in [(package / name, digest) for name, digest in manifest["files"].items()] + [
        (helper, target["sha256"]),
    ]:
        context.check(phase, path.resolve(strict=True) == path and sha256(path) == digest)

    # Only corrupt this probe's installation, then restore it even on a failed assertion.
    size = helper.stat().st_size
    try:
        with helper.open("ab") as stream:
            stream.write(b"tampered")
        context.rejection(phase, not get(context, phase, INSTALLED).get("qoder", False))
        context.check(phase, not get(context, phase, DEFAULTS)["qoder"]["command"])
    finally:
        with helper.open("r+b") as stream:
            stream.truncate(size)
    context.effect(phase, get(context, phase, INSTALLED)["qoder"] is True)
    return [str(entry), "--acp"], None


def configure(context, **mounts):
    context.request("mounts", "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "qoder"},
                             "defaults": {kind: {"mode": "fixed", "value": mounts.get(kind, [])}
                                          for kind in ("skills", "mcp")}}},
    }, method="PATCH")


def check_gateway_gates(context, query):
    def session(phase):
        return get(context, phase, "/session" + query, {"title": "Qoder Linux acceptance"})["id"]

    def grant(phase, sid, allowed):
        route = f"/session/{sid}/full-access" + query
        context.check(phase, get(context, phase, route, allowed, method="PUT") is allowed)

    def chat(sid, allowed):
        return {"session_id": sid, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"cwd": str(context.workspace), "full_access": allowed},
                "messages": [{"role": "user", "content": "Check fixture gate"}]}

    phase = "session_model"
    sources = get(context, phase, "/acp-model-source/qoder")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in sources
                  and {"source": "session_model", "status": "unsupported",
                       "reason": "unsupported_cli"} in sources)
    configure(context)
    sid = session(phase)
    reject(context, phase, f"/session/{sid}/acp-model-source" + query,
           {"agent": "qoder", "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", method="PUT")

    grant("approval", sid, True)
    grant("approval", sid, False)
    context.start_gateway()
    route = "/chat/stream" + query
    reject(context, "approval", route, chat(sid, False),
           "requires a current full access grant for native tools")

    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    value, audit = context.root / "qoder-gate-value", context.root / "qoder-gate-audit"
    value.write_text(secrets.token_hex(24))
    config = context.workspace / ".vwacprc.json"
    with context.mcp_server("stdio", value, audit) as mcp:
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure(context, **{kind: [name]})
                sid = session("mounts")
                grant("mounts", sid, True)
                reject(context, "mounts", route, chat(sid, True), reason)
        finally:
            config.unlink()
            configure(context)
    context.check("approval", not audit.exists() and get(context, "approval", "/permission" + query) == [])


class Reply:
    def __init__(self, history, *, hold=False):
        self.history = history
        self.hold = hold
        self.started = Event()
        self.release = Event()
        self.failure = None
        self.text = "QODER_REPLY_" + secrets.token_hex(12)
        self.requests = 0

    def response(self, body):
        require(body["model"] == qoder.MODEL and body["stream"] is True, "incorrect Qoder model")
        self.requests += 1
        history = "\n".join(text for message in body["messages"] if message["role"] == "user"
                            for text in qoder.Probe.text_blocks(message))
        offsets = [history.find(prompt) for prompt in self.history]
        require(offsets == sorted(set(offsets)) and offsets[0] >= 0, "Qoder lost turn history")
        self.started.set()
        if self.hold:
            require(self.release.wait(25), "Qoder cancellation fixture was not released")
        return {"content": self.text}, "stop"


def call_prompt(peer, sid, prompt, on_frame=None):
    return peer.call("session/prompt", {"sessionId": sid, "prompt": [
        {"type": "text", "text": prompt},
    ]}, on_frame=on_frame)


def turn(context, peer, sid, server, phase, history=(), *, cancel=False):
    prompt = "Qoder turn " + secrets.token_hex(16)
    server.probe = probe = Reply([*history, prompt], hold=cancel)
    if cancel:
        with ThreadPoolExecutor(max_workers=1) as executor:
            pending = executor.submit(call_prompt, peer, sid, prompt)
            try:
                context.check(phase, probe.started.wait(15))
                peer.send("session/cancel", {"sessionId": sid}, notification=True)
                result, updates = pending.result(timeout=8)
            finally:
                probe.release.set()
        context.effect(phase, result["stopReason"] == "cancelled"
                       and probe.text not in "".join(text_updates(updates)))
    else:
        result, updates = call_prompt(peer, sid, prompt)
        context.effect(phase, result["stopReason"] == "end_turn"
                       and probe.text in "".join(text_updates(updates)))
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return prompt


def set_mode(context, peer, sid, mode, original_model):
    data, _ = peer.call("session/set_config_option", {"sessionId": sid, "configId": "mode", "value": mode})
    options = {option["id"]: option for option in data["configOptions"]}
    context.effect("approval", options["mode"]["currentValue"] == mode
                   and options.get("model") == original_model)


def check_tool_turns(context, peer, server, params, mcp, fixtures, audit, *, mounted):
    for denied in ((False, True) if mounted else (False,)):
        server.probe = probe = qoder.Probe(fixtures, mounted, denied)
        session, _ = peer.call("session/new", {**params, "mcpServers": [mcp] if mounted else []})
        sid = session["sessionId"]
        call_ids = []

        def respond(frame):
            if "id" not in frame:
                return
            call = frame["params"]["toolCall"]
            metadata = {"title": call["title"], "arguments": call.get("rawInput")}
            require(frame["method"] == "session/request_permission"
                    and frame["params"]["sessionId"] == sid, "unexpected Qoder client request")
            if probe.approves(metadata):
                call_id = probe.pending[2]
                require(call["toolCallId"] == call_id and not call_ids, "different MCP approval identity")
                call_ids.append(call_id)
                kind = "reject_once" if denied else "allow_once"
            else:
                require(probe.approves_skill(metadata), "unexpected Qoder tool approval")
                kind = "allow_once"
            option, = [row["optionId"] for row in frame["params"]["options"] if row["kind"] == kind]
            peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": {
                "outcome": {"outcome": "selected", "optionId": option},
            }}) + "\n")
            peer.child.stdin.flush()

        before = audit.read_text().splitlines() if audit.exists() else []
        result, updates = call_prompt(peer, sid, "Read isolated fixture resources", on_frame=respond)
        context.effect("mounts", result["stopReason"] == "end_turn"
                       and "COEXISTENCE_DONE" in "".join(text_updates(updates))
                       and probe.failure is None and "native_read" in probe.completed
                       and ("selected_read" in probe.completed) is mounted)
        after = audit.read_text().splitlines() if audit.exists() else []
        context.effect("approval", call_ids == ([probe.completed["mcp"]] if mounted else [])
                       and after == before + (["stdio"] if mounted and not denied else []))


def check_candidate(context, command):
    # This direct peer owns its loopback model and MCP. It gives no gateway enablement evidence.
    config = context.root / "qoder-candidate"
    config.mkdir(mode=0o700)
    binding = config / "model.json"
    key = secrets.token_hex(24)
    view = context.root / "shiju-session-skills-qoder" / "skills"
    view.mkdir(parents=True, mode=0o700)
    selected_root = context.workspace / ".shiju-harness/skills"
    fixtures = {"skills": {
        "native": make_skill(context.home / ".agents/skills", "native"),
        "selected": make_skill(selected_root, "selected"),
        "unselected": make_skill(selected_root, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    selected = fixtures["skills"]["selected"]
    (view / selected["name"]).symlink_to(selected["path"])
    attachment, audit = context.root / "qoder-value", context.root / "qoder-audit"
    attachment.write_text(fixtures["mcp"])
    env = dict(context.env, SHIJU_QODER_MODEL_CONFIG=str(binding),
               VW_ACP_LAUNCH_REFERENCE="vw-session-model:" + secrets.token_hex(32))
    args = [*command, "--config-dir", str(config), "--setting-sources", "user",
            "--model", "shiju/" + qoder.MODEL]
    params = {"cwd": str(context.workspace), "mcpServers": []}
    with model_server(qoder.Handler, key) as server, qoder.mcp_server(context.workspace, attachment, audit) as mcp:
        binding.touch(mode=0o600, exist_ok=False)
        endpoint = f"http://127.0.0.1:{server.server_port}"
        binding.write_text(json.dumps({"model": qoder.MODEL, "endpoint": endpoint, "token": key,
                                       "outputLimit": 1024, "contextLimit": 100000}))
        (config / "settings.json").write_text(json.dumps({"mcp": {"lazyLoad": False}}))
        with platform_process(args, context.workspace, env, context.root / "qoder-candidate-first.log") as peer:
            info, _ = peer.call("initialize", HELLO)
            context.effect("launch", info["protocolVersion"] == 1
                           and info["agentInfo"]["version"] == qoder.VERSION)
            context.check("recovery", info["agentCapabilities"]["loadSession"] is True)
            session, _ = peer.call("session/new", params)
            sid = session["sessionId"]
            options = {option["id"]: option for option in session["configOptions"]}
            context.check("approval", options["mode"]["currentValue"] == "default")
            set_mode(context, peer, sid, "yolo", options.get("model"))
            first = turn(context, peer, sid, server, "session_model")
            second = turn(context, peer, sid, server, "continuation", [first])
            turn(context, peer, sid, server, "cancellation", [first, second], cancel=True)
            last = turn(context, peer, sid, server, "cancellation", [first, second])

        with platform_process(args, context.workspace, env, context.root / "qoder-candidate-resume.log") as peer:
            peer.call("initialize", HELLO)
            _, replay = peer.call("session/load", {**params, "sessionId": sid})
            context.check("recovery", server.probe.text in "".join(text_updates(replay)))
            set_mode(context, peer, sid, "default", options.get("model"))
            turn(context, peer, sid, server, "recovery", [first, second, last])
            check_tool_turns(context, peer, server, params, mcp, fixtures, audit, mounted=False)

        (config / "skills").symlink_to(view)
        with platform_process(args, context.workspace, env, context.root / "qoder-candidate-tools.log") as peer:
            peer.call("initialize", HELLO)
            check_tool_turns(context, peer, server, params, mcp, fixtures, audit, mounted=True)


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    for phase in ("launch", "cli_local", "continuation", "cancellation", "recovery"):
        result[phase]["reason"] = "credential_unavailable"
    command, blocker = install(context, qoder.linux_manifest())
    if blocker:
        result["installation"]["reason"] = blocker
        return result
    result["installation"] = {"status": "passed"}
    query = "?" + urlencode({"directory": str(context.workspace)})
    check_gateway_gates(context, query)
    check_candidate(context, command)
    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
