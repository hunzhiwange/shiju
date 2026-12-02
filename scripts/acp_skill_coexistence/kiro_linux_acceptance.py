"""Observe the fixed Kiro Linux entry and keep direct candidate evidence separate."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from types import SimpleNamespace
from urllib.parse import urlencode

from acp_model_source_kiro_fixture import KiroFixtureMixin
from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import kiro

AGENT = "kiro"
PROFILE = "acp-kiro"
INSTALL = "/desktop/acp-install/kiro"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context, manifest):
    phase = "installation"
    if not shutil.which("python3", path=context.env["PATH"]):
        return None, "runtime_unavailable"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["revision"]
    entry = runtime / manifest["bin"]
    context.check(phase, not runtime.exists())
    if not get(context, phase, INSTALL)["supported"]:
        return None, "gateway_route_unavailable"
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, "artifact_unavailable"
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == manifest["managed_args"])
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)

    target = manifest["targets"][context.architecture]
    paths = {entry: manifest["launcher_sha256"],
             runtime / manifest["native_entry"]: target["native_sha256"],
             runtime / manifest["node_entry"]: target["node_sha256"],
             runtime / manifest["server_entry"]: manifest["server_sha256"]}
    for path, digest in paths.items():
        context.check(phase, path.resolve(strict=True) == path and sha256(path) == digest)
    for name in ("native_entry", "node_entry"):
        verify_elf(runtime / manifest[name], context.architecture)
    version = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                             capture_output=True, timeout=20)
    context.effect(phase, version.returncode == 0
                   and version.stdout.strip() == ("kiro-cli " + manifest["version"]).encode())

    # Damage only the isolated fixture installation and restore it before launch.
    server = runtime / manifest["server_entry"]
    size = server.stat().st_size
    try:
        with server.open("ab") as stream:
            stream.write(b"\n")
        context.rejection(phase, get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry)
                          and not get(context, phase, INSTALLED)[AGENT])
    finally:
        with server.open("r+b") as stream:
            stream.truncate(size)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, None


class Handler(KiroFixtureMixin, kiro.Handler):
    def reply(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        if not self.headers.get("x-amz-target"):
            return super().do_POST()
        try:
            length = int(self.headers["Content-Length"])
            require(0 < length <= 100_000, "invalid Kiro control request size")
            probe = self.server.probe
            if isinstance(probe, NativeProbe):
                probe.control_requests += 1
            self.model_fixture = SimpleNamespace(kiro_controls=True, key=self.server.key,
                                                 models=[kiro.MODEL])
            self.kiro_control(json.loads(self.rfile.read(length)))
        except (AssertionError, KeyError, TypeError, ValueError):
            self.server.probe.failure = "Kiro control plane rejected fixture request"
            self.send_error(422)


class NativeProbe:
    def __init__(self, prompts=(), hold=False):
        self.prompts = prompts
        self.hold = hold
        self.reply = "KIRO_LINUX_" + secrets.token_hex(16)
        self.failure = None
        self.requests = 0
        self.responses_requests = 0
        self.control_requests = 0
        self.started = Event()
        self.release = Event()

    def response(self, body):
        self.responses_requests += 1
        require(body["model"] == kiro.MODEL, "unexpected Kiro model")
        if body.get("stream") and body.get("tools"):
            history = json.dumps(body["input"])
            require(all(prompt in history for prompt in self.prompts), "Kiro lost native history")
            self.requests += 1
            self.started.set()
            if self.hold:
                require(self.release.wait(35), "Kiro cancellation did not release the fixture")
            return {"content": self.reply}
        return {"content": "Fixture session"}


def native_environment(env, home, runtime, server):
    (home / "settings").mkdir(mode=0o700, parents=True)
    runtime.mkdir(mode=0o700)
    (home / "settings/cli.json").write_text(json.dumps({
        "chat.defaultModel": kiro.MODEL, "acp.agentEngine": "v3", "telemetry.enabled": False,
        "codeWhisperer.shareCodeWhispererContentWithAWS": False, "chat.enableAutoAgentUpgrade": False,
    }))
    endpoint = f"http://127.0.0.1:{server.server_port}"
    return dict(env, KIRO_HOME=str(home), KIRO_RUNTIME_DIR=str(runtime),
                KIRO_KAS_ENDPOINT=endpoint, KIRO_KAS_CONTROL_PLANE_ENDPOINT=endpoint,
                KIRO_KAS_REGION="us-east-1", KIRO_API_KEY=server.key, KIRO_NO_AUTO_UPDATE="1")


def configure(context, phase, **mounts):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {kind: {"mode": "fixed", "value": mounts.get(kind, [])}
                                          for kind in ("skills", "mcp")}}},
    }, method="PATCH")


def new_session(context, phase, query, grant=True):
    session = get(context, phase, "/session" + query, {"title": "Kiro Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                                 True, method="PUT") is True)
    return session


def chat(context, session, prompt, grant=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": grant},
            "messages": [{"role": "user", "content": prompt}]}


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, body, reason, *, method=None):
    try:
        received = events(context.request(phase, route, body, method=method))
    except GatewayError as error:
        denied = error.status == 400 and reason in str(error)
    else:
        denied = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                      for row in received) and all(row["type"] != "chat.done" for row in received))
    context.rejection(phase, denied)


def check_gates(context, query, server):
    probe = server.probe = NativeProbe()
    capabilities = get(context, "session_model", "/acp-model-source/kiro")["model_source_capabilities"]
    context.check("session_model", {"source": "cli_local", "status": "supported"} in capabilities
                  and {"source": "session_model", "status": "unsupported",
                       "reason": "unsupported_cli"} in capabilities)
    session = new_session(context, "session_model", query, grant=False)
    reject(context, "session_model", f"/session/{session}/acp-model-source" + query,
           {"agent": AGENT, "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", method="PUT")
    route = "/chat/stream" + query
    reject(context, "approval", route, chat(context, session, "Restricted native tools", grant=False),
           "requires a current full access grant for native tools")

    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    attachment, audit = context.root / "kiro-gate-value", context.root / "kiro-gate-audit"
    attachment.write_text(secrets.token_hex(24))
    with kiro.mcp_server(context.workspace, attachment, audit) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure(context, "mounts", **{kind: [name]})
                session = new_session(context, "mounts", query)
                reject(context, "mounts", route, chat(context, session, "Mount gate"), reason)
        finally:
            config.unlink()
            configure(context, "mounts")
    context.check("mounts", not audit.exists() and probe.responses_requests == probe.control_requests == 0
                  and probe.failure is None)


def turn(context, phase, query, session, server, history=(), *, cancel=False):
    prompt = "Kiro Linux turn " + secrets.token_hex(16)
    probe = server.probe = NativeProbe([*history, prompt], hold=cancel)
    route, body = "/chat/stream" + query, chat(context, session, prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as executor:
            call = executor.submit(context.request, phase, route, body,
                                   extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
                frames = events(call.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) == 1
                       and all(row["type"] != "chat.done" for row in frames))
    else:
        frames = events(context.request(phase, route, body))
        answer = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in answer and sum(row["type"] == "chat.done" for row in frames) == 1
                       and all(row["type"] != "chat.error" for row in frames))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return prompt


def serve_candidate(peer, frame, session, probe, decisions):
    if "id" not in frame:
        return
    method, params = frame["method"], frame["params"]
    require(params["sessionId"] == session, "unexpected Kiro client session")
    if method == "session/request_permission":
        tool = params["toolCall"]
        metadata = {"title": tool.get("title"), "arguments": tool.get("rawInput")}
        skill = probe.approves_skill(metadata)
        is_mcp = probe.approves(metadata)
        require(skill or is_mcp, "unexpected Kiro permission request")
        require("mcp" not in decisions if is_mcp else skill not in decisions,
                "duplicate Kiro approval")
        decisions.append("mcp" if is_mcp else skill)
        option = "reject_once" if is_mcp and probe.rejected else "allow_once"
        option_id, = [row["optionId"] for row in params["options"] if row["kind"] == option]
        result = {"outcome": {"outcome": "selected", "optionId": option_id}}
    else:
        require(method == "fs/read_text_file", "unexpected Kiro client request")
        step, args, _ = probe.pending
        path = Path(params["path"])
        require(step in ("native_read", "selected_read") and path == Path(args["path"]),
                "Kiro read differed from the fixture request")
        expected = probe.fixtures["skills"][step.removesuffix("_read")]["path"] / "references/value.txt"
        require(path.resolve(strict=True) == expected, "Kiro read escaped the selected fixture")
        result = {"content": path.read_text()}
    peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": result}) + "\n")
    peer.child.stdin.flush()


def candidate(context, entry, manifest, server):
    # Direct ACP checks exercise the native overlay without enabling gateway capabilities.
    root = context.root / "kiro-candidate"
    root.mkdir(mode=0o700)
    workspace = root / "work"
    workspace.mkdir(mode=0o700)
    fixtures = {"skills": {"native": make_skill(workspace / kiro.NATIVE_DIR, "native"),
                           "selected": make_skill(root / "external", "selected"),
                           "unselected": make_skill(root / "external", "unselected")},
                "mcp": secrets.token_hex(24)}
    selected = fixtures["skills"]["selected"]
    view = root / "shiju-session-skills-kiro" / "skills"
    view.mkdir(parents=True, mode=0o700)
    (view / selected["name"]).symlink_to(selected["path"])
    attachment, audit = root / "mcp-value", root / "mcp-audit"
    attachment.write_text(fixtures["mcp"])
    env = native_environment(context.env, root / "home", root / "runtime", server)
    env["VW_ACP_LAUNCH_REFERENCE"] = "vw-session-model:" + secrets.token_hex(32)
    hello = {"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": True}}}
    command = [str(entry), *manifest["managed_args"]]

    with kiro.mcp_server(workspace, attachment, audit) as mcp:
        session = None
        for mode in ("new", "load", "unmounted"):
            mounted = mode != "unmounted"
            rejected = mode == "load"
            env["SHIJU_KIRO_SKILL_ROOT"] = str(view) if mounted else ""
            server.probe = probe = kiro.Probe(fixtures, mounted, rejected)
            decisions = []
            params = {"cwd": str(workspace), "mcpServers": [mcp] if mounted else [],
                      "_meta": {"kiro": {"policyPreset": ["allow-all"] if mode == "new" else []}}}
            with platform_process(command, workspace, env, root / (mode + ".log")) as peer:
                info, _ = peer.call("initialize", hello)
                context.check("mounts", info["protocolVersion"] == 1
                              and info["agentCapabilities"]["loadSession"] is True)
                if rejected:
                    _, replay = peer.call("session/load", {**params, "sessionId": session})
                    context.check("mounts", "COEXISTENCE_DONE" in "".join(text_updates(replay)))
                else:
                    session = peer.call("session/new", params)[0]["sessionId"]
                outcome, updates = peer.call("session/prompt", {"sessionId": session, "prompt": [
                    {"type": "text", "text": "Check the isolated fixture resources. " + secrets.token_hex(12)},
                ]}, on_frame=lambda frame: serve_candidate(peer, frame, session, probe, decisions))
                context.check("mounts", outcome["stopReason"] == "end_turn" and probe.failure is None
                              and "COEXISTENCE_DONE" in "".join(text_updates(updates))
                              and "native_read" in probe.completed
                              and ("selected_read" in probe.completed) == mounted)
            observed = audit.read_text().splitlines() if audit.exists() else []
            # Approval on new produces one real call. The same call boundary on reload
            # must honor a fresh denial without executing a second MCP call.
            context.check("approval", decisions.count("mcp") == int(mounted)
                          and ("mcp" in probe.completed) == mounted and observed == ["stdio"])


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    manifest = json.loads((kiro.PATCH_DIR / "linux.json").read_text())
    entry, blocker = install(context, manifest)
    if blocker:
        result["installation"]["reason"] = blocker
        return result
    result["installation"] = PASSED

    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(Handler, secrets.token_hex(24)) as server:
        env = native_environment(context.env, context.home / ".kiro", context.root / "kiro-native", server)
        context.env.update({key: env[key] for key in env.keys() - context.env.keys()})
        context.start_gateway()
        configure(context, "launch")
        check_gates(context, query, server)
        session = new_session(context, "launch", query)
        first = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT
                       and summary["agent_binding"]["agent"] == PROFILE and summary["full_access"] is True
                       and get(context, "launch", DEFAULTS)[AGENT]["command"] == str(entry))
        result["launch"] = PASSED
        result["cli_local"] = {**PASSED, "upstream": "loopback"}
        second = turn(context, "continuation", query, session, server, [first])
        result["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, [first, second], cancel=True)
        last = turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = PASSED
        context.start_gateway()
        turn(context, "recovery", query, session, server, [first, second, last])
        result["recovery"] = PASSED
        context.check("approval", get(context, "approval", f"/session/{session}/full-access" + query,
                                      False, method="PUT") is False)
        server.probe = probe = NativeProbe()
        reject(context, "approval", "/chat/stream" + query,
               chat(context, session, "After revocation", grant=False),
               "requires a current full access grant for native tools")
        context.check("approval", probe.responses_requests == probe.control_requests == 0
                      and probe.failure is None)
        candidate(context, entry, manifest, server)
        context.check("cleanup", not get(context, "cleanup", "/permission" + query))
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        result["cleanup"] = PASSED
    return result
