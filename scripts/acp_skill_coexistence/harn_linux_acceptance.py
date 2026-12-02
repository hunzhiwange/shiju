"""Check gateway gates and exercise a fixed GNU Linux Harn candidate in private."""

import json
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
import time
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import owned_session_pids, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import PROVIDER, make_skill, model_server

from . import harn, harn_linux

AGENT = "harn"
INSTALL = "/desktop/acp-install/harn"
CANDIDATE = "harn-runtime"
MODEL_ID = f"{PROVIDER}/{harn.MODEL}"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def read(context, phase, path, *args, **kwargs):
    return json.loads(context.request(phase, path, *args, **kwargs))


def reject_gateway(context, phase, path, detail, *args, **kwargs):
    try:
        context.request(phase, path, *args, **kwargs)
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and detail in str(error))
    else:
        context.rejection(phase, False)


def check_gateway(context):
    instructions = read(context, "installation", INSTALL)
    context.check("installation", instructions["supported"] is False and instructions["commands"] == [])
    reject_gateway(context, "installation", INSTALL, "此 Linux 架构暂无受审 ACP 托管制品", method="POST")
    defaults = read(context, "launch", "/global/config/acp/defaults")[AGENT]
    context.check("launch", defaults["command"] in ("", "harn")
                  and defaults["args"] == (["serve", "acp", "--session-environment", "isolated"]
                                           if defaults["command"] else []))
    context.check("launch", read(context, "launch", "/global/config/acp/installed")[AGENT] is False)

    query = "?" + urlencode({"directory": str(context.workspace)})
    session = read(context, "launch", "/session" + query, {"title": "Harn Linux acceptance"})["id"]
    route = f"/session/{session}"
    for source in ("cli_local", "session_model"):
        capabilities = read(context, source, "/acp-model-source/" + AGENT)["model_source_capabilities"]
        expected = {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
        context.check(source, [item for item in capabilities if item["source"] == source] == [expected])
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = MODEL_ID
        reject_gateway(context, source, route + "/acp-model-source" + query,
                       "no verified entry point for the selected model source",
                       {"agent": AGENT, "selection": selection}, method="PUT")
        options = read(context, source, route + "/acp-options" + query)
        context.check(source, options["connected"] is False and not options.get("selected_model"))
    return query


class StreamProbe:
    def __init__(self, previous=None, *, cancel=False):
        self.reply = "HARN_REPLY_" + secrets.token_hex(16)
        self.previous = previous
        self.cancel = cancel
        self.started = Event()
        self.release = Event()
        self.requests = 0
        self.failure = None

    def response(self, body):
        require(body["model"] == harn.MODEL and body.get("stream") is True, "unexpected Harn model")
        if self.previous:
            require(any(row["role"] == "assistant" and self.previous in json.dumps(row["content"])
                        for row in body["messages"]), "Harn lost assistant history")
        self.requests += 1
        self.started.set()
        if self.cancel:
            require(self.release.wait(25), "Harn cancelled prompt did not finish")
        return {"content": self.reply}, "stop"


def reject_acp(context, phase, peer, method, params, message):
    try:
        peer.call(method, params)
    except AssertionError as error:
        context.rejection(phase, message in str(error))
    else:
        context.rejection(phase, False)


class Candidate:
    def __init__(self, context, entry, server, token):
        self.context = context
        self.entry = entry
        self.server = server
        self.workspace = context.workspace
        self.params = {"cwd": str(self.workspace), "mcpServers": []}
        self.allowed_reads = set()
        self.decisions = []
        self.writes = 0
        self.session = None
        self.profile = context.root / "harn-profile"
        self.profile.mkdir(mode=0o700)
        self.state = self.profile / "state"
        self.state.mkdir(mode=0o700)
        self.skill_root = self.profile / "skill-roots"
        self.selected = self.profile / "approved-view"
        pipeline = self.profile / "agent.harn"
        shutil.copyfile(entry.with_name("agent.harn"), pipeline)
        config = self.profile / "providers.toml"
        config.write_text(f'default_provider = "{PROVIDER}"\n[providers."{PROVIDER}"]\n'
                          f'base_url = "http://127.0.0.1:{server.server_port}/v1"\n'
                          'chat_endpoint = "/chat/completions"\nauth_style = "bearer"\n'
                          'auth_env = "SHIJU_HARN_RELAY_TOKEN"\n')
        self.env = dict(context.env, SHIJU_HARN_WORKSPACE=str(self.workspace),
                        SHIJU_HARN_PIPELINE=str(pipeline), HARN_PROVIDERS_CONFIG=str(config),
                        SHIJU_HARN_RELAY_TOKEN=token, NO_PROXY="127.0.0.1")
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME",
                    "HARN_SESSION_STORE_ROOT", "HARN_STATE_DIR"):
            self.env[key] = str(self.state)

    def launch(self, name, *, skills=False, selected=False):
        env = dict(self.env)
        if skills:
            if self.skill_root.exists():
                shutil.rmtree(self.skill_root)
            self.skill_root.mkdir(mode=0o700)
            env["SHIJU_HARN_SKILL_ROOT"] = str(self.skill_root)
            if selected:
                shutil.copytree(self.selected, self.skill_root / "selected")
                env["SHIJU_HARN_SELECTED_VIEW"] = str(self.selected)
        return platform_process([str(self.entry)], self.context.root, env,
                                self.profile / f"{name}.log")

    def initialize(self, peer):
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {
            "fs": {"readTextFile": True, "writeTextFile": True},
        }})
        caps = hello["agentCapabilities"]
        self.context.check("launch", hello["protocolVersion"] == 1 and caps["loadSession"] is True)
        self.context.check("cli_local", hello.get("authMethods", []) == [])
        self.context.check("mounts", not any(caps.get("mcpCapabilities", {}).values()))
        engine_argv = []
        for pid in owned_session_pids(peer.child.pid) - {peer.child.pid}:
            try:
                argv = Path(f"/proc/{pid}/cmdline").read_bytes().rstrip(b"\0").split(b"\0")
            except (FileNotFoundError, ProcessLookupError):
                continue
            if argv[0] == str(self.entry.with_name("harn-native")).encode():
                engine_argv.append(argv)
        self.context.check("launch", len(engine_argv) == 1
                           and engine_argv[0][1:5] == [b"serve", b"acp",
                                                      b"--session-environment", b"isolated"])

    def select_model(self, peer):
        peer.call("session/set_config_option", {"sessionId": self.session, "configId": "model",
                                               "value": MODEL_ID})

    def new_session(self, peer):
        self.session = peer.call("session/new", self.params)[0]["sessionId"]
        self.select_model(peer)

    def prompt(self, peer, probe, phase, *, cancel=False):
        self.server.probe = probe
        self.decisions, self.writes = [], 0

        def host(frame):
            if "method" not in frame or "id" not in frame:
                return
            method, params = frame["method"], frame["params"]
            require(params["sessionId"] == self.session, "Harn host call escaped its session")
            reply = {"jsonrpc": "2.0", "id": frame["id"]}
            if method == "fs/read_text_file":
                path = Path(params["path"]).resolve(strict=True)
                require(path in self.allowed_reads, "Harn read outside selected fixture paths")
                reply["result"] = {"content": path.read_text()}
            elif isinstance(probe, harn_linux.WriteProbe) and method == "session/request_permission":
                tool = params["toolCall"]
                require(tool["title"] == "Harn write_file" and tool["rawInput"] == probe.arguments
                        and tool["toolCallId"] == probe.pending[1], "unexpected Harn approval")
                decision = "reject_once" if probe.rejected else "allow_once"
                self.decisions.append(decision)
                reply["result"] = {"outcome": {"outcome": "selected", "optionId": decision}}
            elif isinstance(probe, harn_linux.WriteProbe) and method == "fs/write_text_file":
                require(self.decisions == ["allow_once"] and params["path"] == probe.arguments["path"]
                        and params["content"] == probe.arguments["content"], "Harn write lacked approval")
                Path(params["path"]).write_text(params["content"])
                self.writes += 1
                reply["result"] = {}
            else:
                raise AssertionError("unexpected Harn host method")
            peer.child.stdin.write(json.dumps(reply) + "\n")
            peer.child.stdin.flush()

        if cancel:
            # Coordinate directly with the authenticated upstream request, after the prompt starts.
            request_id = peer.send("session/prompt", self.prompt_params())
            try:
                self.context.check(phase, probe.started.wait(15))
                peer.send("session/cancel", {"sessionId": self.session}, notification=True)
                frame = self.wait_terminal(peer, request_id)
                self.context.check(phase, frame.get("result", {}).get("stopReason") == "cancelled")
            finally:
                probe.release.set()
        else:
            result, updates = peer.call("session/prompt", self.prompt_params(), on_frame=host)
            reply = getattr(probe, "reply", None)
            self.context.check(phase, result["stopReason"] == "end_turn"
                               and (reply is None or reply in "".join(text_updates(updates))))
        self.context.check(phase, probe.failure is None and probe.requests > 0)

    def prompt_params(self):
        return {"sessionId": self.session, "prompt": [{"type": "text", "text": "Use the fixture."}]}

    @staticmethod
    def wait_terminal(peer, request_id):
        deadline = time.monotonic() + 15
        while True:
            frame = peer.frames.get(timeout=max(0, deadline - time.monotonic()))
            require("eof" not in frame and "invalid_stdout" not in frame, "invalid Harn ACP stream")
            if frame.get("id") == request_id and "method" not in frame:
                return frame
            require(time.monotonic() < deadline, "Harn cancellation timed out")


def lifecycle(candidate):
    context = candidate.context
    audit = context.root / "mcp-started"
    mcp = {"name": "unapproved", "command": "/usr/bin/touch", "args": [str(audit)], "env": []}
    blocked_params = dict(candidate.params, mcpServers=[mcp])
    with candidate.launch("initial") as peer:
        candidate.initialize(peer)
        reject_acp(context, "session_model", peer, "session/new",
                   dict(candidate.params, environmentPolicy={"kind": "inherit"}),
                   "Could not configure explicit Harn MCP tools or session environment")
        reject_acp(context, "mounts", peer, "session/new", blocked_params,
                   "Harn Linux MCP requires a reviewed stdio sandbox")
        candidate.new_session(peer)
        first = StreamProbe()
        candidate.prompt(peer, first, "session_model")
        second = StreamProbe(first.reply)
        candidate.prompt(peer, second, "continuation")
    context.effect("cleanup", not owned_session_pids(peer.child.pid))

    with candidate.launch("restored") as peer:
        candidate.initialize(peer)
        load = dict(candidate.params, sessionId=candidate.session)
        reject_acp(context, "mounts", peer, "session/load",
                   dict(blocked_params, sessionId=candidate.session),
                   "Harn Linux MCP requires a reviewed stdio sandbox")
        context.check("mounts", not audit.exists())
        _, updates = peer.call("session/load", load)
        context.check("recovery", second.reply in "".join(text_updates(updates)))
        restored = StreamProbe(second.reply)
        candidate.prompt(peer, restored, "recovery")
        candidate.prompt(peer, StreamProbe(restored.reply, cancel=True), "cancellation", cancel=True)
        candidate.prompt(peer, StreamProbe(restored.reply), "cancellation")
        for rejected in (False, True):
            path = context.workspace / ("denied.txt" if rejected else "approved.txt")
            probe = harn_linux.WriteProbe({}, path, rejected)
            candidate.prompt(peer, probe, "approval")
            decision = "reject_once" if rejected else "allow_once"
            context.check("approval", probe.requests == 2 and candidate.decisions == [decision]
                          and candidate.writes == int(not rejected))
            context.check("approval", not path.exists() if rejected
                          else path.read_text() == probe.arguments["content"])
    context.effect("cleanup", not owned_session_pids(peer.child.pid))


def skills(candidate):
    workspace = candidate.workspace
    source = workspace / ".shiju-harness/skills"
    fixtures = {"skills": {
        "native": make_skill(workspace / harn.NATIVE_DIR, "native"),
        "selected": make_skill(source, "selected"),
        "unselected": make_skill(source, "unselected"),
    }, "mcp": secrets.token_hex(24)}
    harn.prepare_workspace(workspace)
    selected_path = fixtures["skills"]["selected"]["path"]
    shutil.copytree(selected_path, candidate.selected / selected_path.name)
    for label, selected in (("baseline", False), ("selected", True), ("removed", False)):
        visible = {"native", "selected"} if selected else {"native"}
        candidate.allowed_reads = {
            (fixtures["skills"]["native"]["path"] / "references/value.txt").resolve(),
        }
        if selected:
            candidate.allowed_reads.add(candidate.selected / selected_path.name / "references/value.txt")
        with candidate.launch(label, skills=True, selected=selected) as peer:
            candidate.initialize(peer)
            candidate.new_session(peer)
            probe = harn.Probe(fixtures, False, False, selected=selected)
            candidate.prompt(peer, probe, "mounts")
            expected = visible | {name + "_read" for name in visible}
            candidate.context.check("mounts", probe.completed.keys() == expected
                                    and probe.requests == len(expected) + 1
                                    and not candidate.decisions and not candidate.writes)
            if selected:
                path = candidate.skill_root / "selected" / selected_path.name / "references/value.txt"
                probe = harn_linux.WriteProbe({}, path, True)
                candidate.prompt(peer, probe, "mounts")
                candidate.context.check("mounts", path.read_text() == fixtures["skills"]["selected"]["attachment"]
                                        and not candidate.decisions and not candidate.writes)
        candidate.context.effect("cleanup", not owned_session_pids(peer.child.pid))


def run(context):
    outcomes = {phase: blocked("capability_unverified") for phase in PHASES}
    outcomes.update(installation=blocked("artifact_unavailable"),
                    cli_local=blocked("source_unverified"), session_model=blocked("source_unverified"))
    query = check_gateway(context)
    source = ROOT / "target/acp-linux-evidence" / context.architecture / CANDIDATE
    if source.exists() or source.is_symlink():
        entry = harn_linux.staged_runtime(context.env, source, context.root / CANDIDATE)
        engine = entry.with_name("harn-native")
        verify_elf(engine, context.architecture)
        version = subprocess.run([str(engine), "--version"], cwd=context.workspace,
                                 env=context.env, capture_output=True, check=True, timeout=15)
        context.check("installation", version.stdout.strip() == f"harn {harn.VERSION}".encode())
        token = secrets.token_urlsafe(32)
        with model_server(harn.Handler, token) as model:
            candidate = Candidate(context, entry, model, token)
            lifecycle(candidate)
            skills(candidate)
    context.check("cleanup", read(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    outcomes["cleanup"] = {"status": "passed"}
    # Candidate assertions cannot certify an installation or turn through the gateway.
    return outcomes
