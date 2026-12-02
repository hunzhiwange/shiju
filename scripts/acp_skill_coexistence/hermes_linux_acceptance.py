"""Use the official Linux gateway installer and keep managed Hermes probes separate."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shlex
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from acp_mount_integration import rpc as mcp_rpc
from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import AGENT_PROFILE, make_skill, model_server

from . import hermes

AGENT = "hermes"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
MANIFEST = ROOT / "patches/acp-model-source/hermes/linux.json"
PROJECTION = "/shiju-vtcode-mcp/coexistence"
PASSED = {"status": "passed"}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context, manifest):
    phase = "installation"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / manifest["revision"]
    entry = runtime / manifest["entry"]
    context.check(phase, not runtime.exists())
    if not get(context, phase, INSTALL)["supported"]:
        return None, "gateway_route_unavailable"
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not receipt.get("success"):
            return None, "artifact_unavailable"
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == manifest["args"])

    base = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"
    files = json.loads(base.read_text())[AGENT]["files"]
    overlay = json.loads(MANIFEST.with_name(manifest["mcp_overlay"]).read_text())
    context.check(phase, sha256(MANIFEST.with_name(overlay["patch"])) == overlay["patch_sha256"])
    for name, hashes in overlay["files"].items():
        context.check(phase, files[name] == hashes["original_sha256"])
        files[name] = hashes["patched_sha256"]
    site = runtime / f"lib/python{manifest['python']}/site-packages"
    for name, digest in files.items():
        candidate = site / name
        context.check(phase, candidate.resolve(strict=True) == candidate and sha256(candidate) == digest)
    launcher = MANIFEST.with_name("linux-entry.sh")
    context.check(phase, sha256(entry) == sha256(launcher))
    python = (runtime / "bin/python").resolve(strict=True)
    verify_elf(python, context.architecture)
    version = subprocess.run([str(entry), "acp", "--version"], env=context.env,
                             capture_output=True, timeout=20, check=True, text=True).stdout
    context.check(phase, manifest["hermes"]["version"] in version.split()
                  or ("v" + manifest["hermes"]["version"]) in version.split())
    original = entry.read_bytes()
    try:
        entry.write_bytes(original + b"# damaged fixture\n")
        context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"])
    finally:
        entry.write_bytes(original)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    print(json.dumps({"architecture": context.architecture, "target": manifest["targets"][context.architecture],
                      "revision": manifest["revision"], "version": manifest["hermes"]["version"],
                      "launcher_sha256": sha256(entry), "python_sha256": sha256(python), "files": files,
                      "wheels": {key: manifest[key]["sha256"] for key in ("hermes", "mcp", "acp_sdk")}}))
    return entry, None


def configure(context, phase, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {AGENT_PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                                  "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                               "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Hermes Linux acceptance"})["id"]


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


class TextProbe:
    def __init__(self, previous=None, *, hold=False):
        self.previous = previous
        self.hold = hold
        self.started, self.release = Event(), Event()
        self.prompt = "Private Hermes turn " + secrets.token_hex(12)
        self.reply = "HERMES_ACK_" + secrets.token_hex(12)
        self.requests = self.total_requests = 0
        self.failure = None

    def response(self, body):
        self.total_requests += 1
        messages = body["messages"]
        if not any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                   for row in messages):
            return {"role": "assistant", "content": "Ready"}, "stop"
        require(body["model"] == hermes.MODEL, "unexpected Hermes model")
        if self.previous:
            require(any(row["role"] == "assistant" and self.previous in json.dumps(row["content"])
                        for row in messages), "Hermes did not include the preceding reply")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(25), "Hermes cancellation did not release the fixture")
        return {"role": "assistant", "content": self.reply}, "stop"


def request_body(context, session, prompt, *, full_access=True):
    return {"session_id": session, "agent": AGENT_PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": full_access, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": prompt}]}


def turn(context, phase, query, session, server, previous=None, *, cancel=False):
    probe = server.probe = TextProbe(previous, hold=cancel)
    body = request_body(context, session, probe.prompt)
    route = "/chat/stream" + query
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            flow = pool.submit(context.request, phase, route, body,
                               extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
                rows = events(flow.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1
                       and all(row["type"] != "chat.done" for row in rows))
    else:
        rows = events(context.request(phase, route, body))
        text = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, text.count(probe.reply) == 1
                       and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return probe.reply


def check_sources(context, query, session):
    capabilities = get(context, "session_model", f"/acp-model-source/{AGENT}")["model_source_capabilities"]
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)
    context.check("session_model", {"source": "session_model", "status": "unsupported",
                                    "reason": "unsupported_cli"} in capabilities)
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request("session_model", route, {"agent": AGENT, "selection": {
            "source": "session_model"}}, method="PUT")
    except GatewayError as error:
        context.rejection("session_model", error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection("session_model", False)
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": {
        "source": "cli_local"}}, method="PUT")
    context.check("cli_local", selected["selected_model"] == {"source": "cli_local"})


def rejected_turn(context, phase, query, server, detail, *, full_access=True):
    probe = server.probe = TextProbe()
    session = new_session(context, phase, query)
    body = request_body(context, session, probe.prompt, full_access=full_access)
    try:
        rows = events(context.request(phase, "/chat/stream" + query, body))
    except GatewayError as error:
        rejected = error.status == 400 and detail in str(error)
    else:
        rejected = (any(row["type"] == "chat.error" and detail in str(row.get("error")) for row in rows)
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, rejected and probe.total_requests == 0)


def configure_home(home, server):
    home.mkdir(mode=0o700, exist_ok=True)
    base = f"http://127.0.0.1:{server.server_port}"
    model = {"provider": "custom", "base_url": base + "/v1", "api_key": server.key,
             "api_mode": "chat_completions", "default": hermes.MODEL, "context_length": 100000}
    config = home / "config.yaml"
    config.write_text(json.dumps({"model": model, "approvals": {"mode": "manual"},
                                  "terminal": {"backend": "local"}}))
    config.chmod(0o600)
    (home / ".env").touch(mode=0o600)
    return base


class CandidateHandler(hermes.Handler):
    def do_POST(self):
        if self.path != PROJECTION:
            super().do_POST()
            return
        try:
            require(self.headers.get("Authorization") == "Bearer " + self.server.projection_key,
                    "Hermes projection credential mismatch")
            length = int(self.headers["Content-Length"])
            require(0 < length < 100_000, "invalid Hermes projection request size")
            message = json.loads(self.rfile.read(length))
            require(message["method"] in ("initialize", "notifications/initialized", "tools/list", "tools/call"),
                    "unexpected Hermes projection method")
            if message["method"] == "tools/call":
                identifier = message["params"]["_meta"]["shijuCallId"]
                require(identifier == self.server.probe.calls["mcp"] == self.server.approved,
                        "Hermes projection lacked matching one-time approval")
                self.server.approved = None
            result = mcp_rpc(message, self.server.attachment, self.server.audit, "http")
        except (AssertionError, KeyError, TypeError, ValueError) as error:
            self.server.probe.failure = str(error)
            self.send_error(403)
            return
        data = json.dumps(result).encode() if result else b""
        self.send_response(200 if result else 202)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.send_error(405)


class CandidateProbe(hermes.Probe):
    def __init__(self, fixtures, mounted, rejected, workspace):
        super().__init__(fixtures, mounted, rejected, observe_stdio=False)
        self.marker = secrets.token_hex(20)
        self.write_path = workspace / "write-fixture.txt"
        self.terminal_path = workspace / "terminal-fixture"
        self.terminal_path.mkdir()
        (self.terminal_path / "marker").touch()
        self.command = "/bin/rm -rf -- " + shlex.quote(str(self.terminal_path))

    def response(self, body):
        message, stop = super().response(body)
        if message.get("content") != "COEXISTENCE_DONE":
            return message, stop
        messages = body["messages"]
        tools = {row["function"]["name"]: row["function"] for row in body["tools"]}
        for step, name, args in (
            ("write", "write_file", {"path": str(self.write_path), "content": self.marker}),
            ("read", "read_file", {"path": str(self.write_path)}),
            ("terminal", "terminal", {"command": self.command}),
        ):
            if step not in self.calls:
                return self.call(tools, step, name, args)
            content = self.result(messages, step, self.marker if step == "read" else None)
            if step == "terminal" and self.rejected:
                require(any(word in content.lower() for word in ("denied", "reject")),
                        "terminal refusal did not reach the model")
        return message, stop


def candidate(context, entry):
    # Direct ACP observations are diagnostic. They do not pass gateway mount or approval phases.
    root = context.root / "hermes-candidate"
    root.mkdir(mode=0o700)
    attachment, audit = root / "mcp-value", root / "mcp-audit"
    attachment.write_text(secrets.token_hex(24))
    with model_server(CandidateHandler, secrets.token_hex(24)) as server:
        server.projection_key = secrets.token_hex(32)
        server.attachment, server.audit = attachment, audit
        for name in ("empty", "mounted", "denied"):
            mounted, denied = name != "empty", name == "denied"
            private = root / name
            work, home, view = (private / folder for folder in ("work", "home", "view"))
            for folder in (work, home, view):
                folder.mkdir(mode=0o700, parents=True)
            native = work / hermes.NATIVE_DIR
            skills = {"native": make_skill(native, "native"),
                      "selected": make_skill(private / "source", "selected"),
                      "unselected": make_skill(private / "source", "unselected")}
            (home / "skills").symlink_to(native, target_is_directory=True)
            if mounted:
                selected = skills["selected"]
                (view / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
            reference = secrets.token_hex(32)
            history = private / reference
            history.mkdir(mode=0o700)
            base = configure_home(home, server)
            env = dict(context.env, HOME=str(home), HERMES_HOME=str(home), HERMES_HOME_MODE="0700",
                       SHIJU_HERMES_HISTORY=str(history), CUSTOM_BASE_URL=base + "/v1",
                       SHIJU_HERMES_SKILL_ROOT=str(view) if mounted else "",
                       VW_ACP_LAUNCH_REFERENCE="vw-session-model:" + reference)
            probe = server.probe = CandidateProbe({"skills": skills, "mcp": attachment.read_text()},
                                                   mounted, denied, work)
            server.approved = None
            projection = {"name": "coexistence", "type": "http", "url": base + PROJECTION,
                          "headers": [{"name": "Authorization",
                                       "value": "Bearer " + server.projection_key}]}
            params = {"cwd": str(work), "mcpServers": [projection] if mounted else []}
            hello = {"protocolVersion": 1, "clientCapabilities": {}}
            command = [str(entry), "acp", "--session-model-binding"]
            before = audit.read_text().splitlines() if audit.exists() else []
            decisions = []
            prompt = "Use the isolated fixture tools. " + secrets.token_hex(12)
            with platform_process(command, work, env, private / "acp.log") as peer:
                info, _ = peer.call("initialize", hello)
                context.check("launch", info["protocolVersion"] == 1
                              and info["agentCapabilities"]["loadSession"] is True)
                session = peer.call("session/new", params)[0]["sessionId"]

                def authorize(frame):
                    if frame.get("method") != "session/request_permission":
                        return
                    request = frame["params"]
                    call = request["toolCall"]
                    require(request["sessionId"] == session, "foreign Hermes approval session")
                    if call.get("title") == hermes.MCP_TOOL:
                        require(call["toolCallId"] == probe.calls["mcp"] and call.get("rawInput") == {},
                                "Hermes MCP approval lost the model call identity")
                        kind = "mcp"
                        if not denied:
                            server.approved = call["toolCallId"]
                    elif call.get("kind") == "execute":
                        require(probe.calls.get("terminal")
                                and call.get("rawInput", {}).get("command") == probe.command
                                and probe.terminal_path.is_dir(),
                                "unexpected Hermes terminal approval")
                        kind = "terminal"
                    else:
                        require(call.get("kind") == "edit" and probe.calls.get("write"),
                                "unexpected Hermes permission request")
                        kind = "write"
                    require(kind not in decisions, "duplicate Hermes approval")
                    decisions.append(kind)
                    option = "reject_once" if denied and kind != "write" else "allow_once"
                    option_id, = [row["optionId"] for row in request["options"] if row["kind"] == option]
                    peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": {
                        "outcome": {"outcome": "selected", "optionId": option_id},
                    }}) + "\n")
                    peer.child.stdin.flush()

                result, updates = peer.call("session/prompt", {"sessionId": session, "prompt": [
                    {"type": "text", "text": prompt},
                ]}, on_frame=authorize)
                context.check("mounts", result["stopReason"] == "end_turn"
                              and "COEXISTENCE_DONE" in "".join(text_updates(updates))
                              and probe.failure is None and probe.requests > len(probe.completed))
            context.check("approval", probe.write_path.read_text() == probe.marker
                          and probe.terminal_path.exists() == denied
                          and decisions.count("terminal") == 1
                          and decisions.count("mcp") == int(mounted) and server.approved is None)
            after = audit.read_text().splitlines() if audit.exists() else []
            context.check("approval", after == before + (["http"] if mounted and not denied else []))
            context.check("mounts", {"selected", "selected_read"}.issubset(probe.completed)
                          if mounted else probe.unmounted_rejected)
            context.check("recovery", (history / "state.db").is_file())
            if not mounted:
                with platform_process(command, work, env, private / "restore.log") as peer:
                    peer.call("initialize", hello)
                    _, replay = peer.call("session/load", {**params, "sessionId": session})
                    context.check("recovery", "COEXISTENCE_DONE" in "".join(text_updates(replay))
                                  and prompt in json.dumps(replay))
            print(json.dumps({"candidate": name, "model_requests": probe.requests,
                              "terminal_approvals": int(not denied), "terminal_denials": int(denied),
                              "mcp_approvals": int(mounted and not denied),
                              "mcp_denials": int(mounted and denied), "mcp_calls": len(after) - len(before)}))


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    if any(not shutil.which(tool, path=context.env["PATH"]) for tool in ("python3", "patch")):
        result["installation"]["reason"] = "runtime_unavailable"
        return result
    manifest = json.loads(MANIFEST.read_text())
    entry, blocker = install(context, manifest)
    if blocker:
        result["installation"]["reason"] = blocker
        return result
    result["installation"] = PASSED
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(hermes.Handler, secrets.token_hex(24)) as server:
        configure_home(context.home / ".hermes", server)
        configure(context, "launch")
        session = new_session(context, "launch", query)
        check_sources(context, query, session)
        rejected_turn(context, "approval", query, server,
                      "hermes approval mode cannot constrain native tools", full_access=False)
        previous = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT
                       and summary.get("full_access") is True
                       and get(context, "launch", DEFAULTS)[AGENT]["command"] == str(entry))
        result["launch"] = PASSED
        result["cli_local"] = {**PASSED, "upstream": "loopback"}
        previous = turn(context, "continuation", query, session, server, previous)
        result["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, cancel=True)
        previous = turn(context, "cancellation", query, session, server, previous)
        result["cancellation"] = PASSED
        context.start_gateway()
        turn(context, "recovery", query, session, server, previous)
        result["recovery"] = PASSED

        phase = "mounts"
        attachment, audit = context.root / "gateway-mcp-value", context.root / "gateway-mcp-audit"
        attachment.write_text(secrets.token_hex(24))
        selected = make_skill(context.workspace / ".shiju-harness/skills", "selected")
        with context.mcp_server("stdio", attachment, audit) as mcp:
            config = context.workspace / ".vwacprc.json"
            config.write_text(json.dumps({"mcpServers": [mcp]}))
            try:
                configure(context, phase, skills=[selected["name"]])
                rejected_turn(context, phase, query, server, "no verified Linux skill directory mount")
                configure(context, phase, mcp=[mcp["name"]])
                rejected_turn(context, phase, query, server, "no verified Linux session MCP launch")
                context.check(phase, not audit.exists())
            finally:
                config.unlink()
                configure(context, phase)
    candidate(context, entry)
    context.check("cleanup", not get(context, "cleanup", "/permission" + query))
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = PASSED
    return result
