"""Check the official Amp install and closed gateway gates, then probe its candidate worker."""
import json
from pathlib import Path
import secrets
import shutil
import threading
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import owned_session_pids, platform_process, require, text_updates
from verify_acp_skill_coexistence import model_server

from . import amp_acp, correlated_result

AGENT = "amp-acp"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
REPLY = "AMP_LINUX_FIXTURE_REPLY"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context):
    phase = "installation"
    contract = json.loads((amp_acp.PATCHES / "linux-runtime.json").read_text())
    context.check(phase, f"{context.architecture}-unknown-linux-gnu" in contract["targets"])
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    destination = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / contract["revision"]
    context.check(phase, not destination.exists())
    context.check(phase, get(context, phase, INSTALLED)[AGENT] is False)
    entry = contract["archives"][AGENT]["entry"]

    for _ in range(2):
        get(context, phase, INSTALL, method="POST")
        spec, artifact = amp_acp.installed_runtime(destination, context.env, entry,
                                                  contract["revision"], contract["files"], linux=True)
        default = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, Path(default["command"]).resolve(strict=True)
                       == Path(spec["command"]).resolve(strict=True)
                       and default["args"] == spec["args"]
                       and get(context, phase, INSTALLED)[AGENT] is True)

    # Corrupt only the private installation, then restore the exact verified bytes.
    bridge = destination / "node_modules/amp-acp/dist/shiju-local.mjs"
    original = bridge.read_bytes()
    try:
        bridge.write_bytes(original + b"\n")
        fallback = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, fallback["command"] != spec["command"]
                       and get(context, phase, INSTALLED)[AGENT] is False)
    finally:
        bridge.write_bytes(original)
    context.check(phase, get(context, phase, INSTALLED)[AGENT] is True)
    print(json.dumps({"artifact": artifact, "archive_integrity": {
        name: item["integrity"] for name, item in contract["archives"].items()}}))
    return Path(spec["command"]).resolve(strict=True)


def check_gateway_gates(context):
    query = "?" + urlencode({"directory": str(context.workspace)})
    session = get(context, "launch", "/session" + query, {"title": "Amp Linux readiness"})
    route = f"/session/{session['id']}/acp-model-source" + query
    for source in ("cli_local", "session_model"):
        options = get(context, source, "/acp-model-source/" + AGENT)
        capability = [row for row in options["model_source_capabilities"] if row["source"] == source]
        context.check(source, capability == [{
            "source": source, "status": "unsupported", "reason": "unsupported_cli",
        }])
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "coexistence-fixture/" + amp_acp.MODEL
        try:
            context.request(source, route, {"agent": AGENT, "selection": selection}, method="PUT")
        except GatewayError as error:
            context.rejection(source, error.status == 400 and
                              "no verified entry point for the selected model source" in str(error))
        else:
            context.rejection(source, False)
        readback = get(context, source, f"/session/{session['id']}/acp-options" + query)
        context.check(source, readback["connected"] is False and not readback.get("selected_model"))


class CandidateProbe:
    def __init__(self, token, state, workspace):
        self.token = token
        self.state = state
        self.workspace = workspace
        self.failure = None
        self.peer = None
        self.history = None
        self.streams = 0
        self.worker_seen = False
        self.action = None
        self.cancel = None
        self.release = threading.Event()

    def response(self, body):
        require(body["model"] == amp_acp.MODEL, "candidate used the wrong model")
        if not body.get("stream"):
            return {"content": "Fixture session"}
        self.streams += 1
        self.check_worker()
        if self.history:
            require(self.history in json.dumps(body["messages"]), "long history missing from model request")
        if self.cancel:
            self.peer.send("session/cancel", {"sessionId": self.cancel}, notification=True)
            require(self.release.wait(15), "cancel did not stop the held prompt")
            return {"content": REPLY}
        if self.action:
            call_id, args, denied = self.action
            latest = body["messages"][-1]["content"]
            results = [block for block in latest if block["type"] == "tool_result"
                       and block.get("tool_use_id") == call_id] if isinstance(latest, list) else []
            if not results:
                require(any(tool["name"] == "create_file" for tool in body["tools"]),
                        "candidate did not advertise its host write tool")
                return {"tool_calls": [{"id": call_id, "function": {
                    "name": "create_file", "arguments": json.dumps(args),
                }}]}
            correlated_result(results, call_id, "Amp host tool rejected" if denied else "File written by host",
                              rejected=denied)
        return {"content": REPLY}

    def check_worker(self):
        adapter_pid = self.peer.child.pid
        require(self.token.encode() not in Path(f"/proc/{adapter_pid}/cmdline").read_bytes(),
                "relay credential exposed in adapter arguments")
        for pid in owned_session_pids(adapter_pid) - {adapter_pid}:
            try:
                argv = Path(f"/proc/{pid}/cmdline").read_bytes()
                if b"/@sourcegraph/amp/dist/main.js\0" not in argv:
                    continue
                env = Path(f"/proc/{pid}/environ").read_bytes()
            except FileNotFoundError:
                continue
            require(self.token.encode() not in argv + env and b"SHIJU_AMP_RELAY_TOKEN=" not in env,
                    "relay credential leaked to the worker")
            require(f"HOME={self.state}".encode() in env.split(b"\0"), "worker home is not private")
            self.worker_seen = True

    def approval(self, session, frame):
        if "method" not in frame or "id" not in frame:
            return
        call_id, args, denied = self.action
        method, params = frame["method"], frame["params"]
        require(params["sessionId"] == session, "candidate approval escaped its session")
        if method == "session/request_permission":
            tool = params["toolCall"]
            require(tool["toolCallId"] == call_id and tool["title"] == "create_file"
                    and tool["rawInput"] == args, "invalid candidate approval request")
            self.decisions.append(denied)
            result = {"outcome": {"outcome": "selected", "optionId": "reject_once" if denied else "allow_once"}}
        else:
            require(method == "fs/write_text_file" and self.decisions == [False]
                    and params["path"] == args["path"] and params["content"] == args["content"],
                    "unexpected candidate write")
            Path(args["path"]).write_text(args["content"])
            self.writes += 1
            result = {}
        self.peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], "result": result}) + "\n")
        self.peer.child.stdin.flush()


def prompt(probe, session, text, *, cancelled=False):
    before = probe.streams
    result, updates = probe.peer.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": text}],
    }, on_frame=(lambda frame: probe.approval(session, frame)) if probe.action else None)
    require(probe.failure is None and probe.streams > before, "candidate did not reach the model")
    require(result["stopReason"] == ("cancelled" if cancelled else "end_turn"), "unexpected prompt terminal")
    if not cancelled:
        require(REPLY in "".join(text_updates(updates)), "candidate did not stream its reply")


def reject(peer, method, params, message):
    try:
        peer.call(method, params)
    except AssertionError as error:
        require(message in str(error), "unexpected ACP rejection")
    else:
        raise AssertionError("candidate accepted an unsupported request")


def probe_candidate(context, entry):
    """Use the verified artifact directly while the production model gate is closed."""
    state = context.root / "amp-candidate"
    state.mkdir(mode=0o700)
    token = secrets.token_urlsafe(32)
    probe = CandidateProbe(token, state, context.workspace)
    initialized = {"protocolVersion": 1, "clientCapabilities": {"fs": {"writeTextFile": True}}}
    params = {"cwd": str(context.workspace), "mcpServers": []}
    marker = "AMP_HISTORY_" + secrets.token_hex(32)
    with model_server(amp_acp.Handler, token) as server:
        server.probe = probe
        env = dict(context.env, AMP_ACP_STATE_DIR=str(state),
                   AMP_ACP_CONTEXT_WINDOW_SIZE="100000", SHIJU_AMP_BINDING=secrets.token_hex(32),
                   SHIJU_AMP_MODEL=amp_acp.MODEL, SHIJU_AMP_OUTPUT_LIMIT="1024", SHIJU_AMP_SKILL_VIEW="[]",
                   SHIJU_AMP_RELAY_URL=f"http://127.0.0.1:{server.server_port}/",
                   SHIJU_AMP_RELAY_TOKEN=token)

        def peer(label, environment=env):
            return platform_process([str(entry)], context.workspace, environment, state / f"{label}.log")

        no_credential = dict(env)
        no_credential.pop("SHIJU_AMP_RELAY_TOKEN")
        with peer("no-credential", no_credential) as adapter:
            adapter.call("initialize", initialized)
            reject(adapter, "session/new", params, "Amp requires a selected session model")
        context.check("session_model", probe.streams == 0)

        with peer("initial") as probe.peer:
            hello, _ = probe.peer.call("initialize", initialized)
            caps = hello["agentCapabilities"]
            context.check("launch", hello["protocolVersion"] == 1 and caps["loadSession"] is True)
            context.check("cli_local", hello["authMethods"] == [])
            context.check("mounts", not any(caps["mcpCapabilities"].values()))
            audit = context.root / "mcp-started"
            mcp = {"name": "unapproved", "command": "/usr/bin/touch", "args": [str(audit)], "env": []}
            reject(probe.peer, "session/new", dict(params, mcpServers=[mcp]),
                   "Amp Linux requires an isolated MCP transport")
            session = probe.peer.call("session/new", params)[0]["sessionId"]
            prompt(probe, session, marker + "\n" + ("long context for recovery\n" * 1400))
            probe.history = marker
            prompt(probe, session, "Continue the long thread.")
            thread_files = list((state / "threads").glob("*.json"))
            context.check("continuation", len(thread_files) == 1 and thread_files[0].stat().st_size > 32000
                          and thread_files[0].stat().st_mode & 0o777 == 0o600
                          and marker in thread_files[0].read_text()
                          and token not in thread_files[0].read_text())
            context.check("session_model", probe.worker_seen)
        context.check("cleanup", not owned_session_pids(probe.peer.child.pid))

        with peer("resumed") as probe.peer:
            probe.peer.call("initialize", initialized)
            load = dict(params, sessionId=session)
            reject(probe.peer, "session/load", dict(load, mcpServers=[mcp]),
                   "Amp Linux requires an isolated MCP transport")
            context.check("mounts", not audit.exists())
            _, updates = probe.peer.call("session/load", load)
            context.check("recovery", REPLY in "".join(text_updates(updates)))
            prompt(probe, session, "Continue after reload.")

            probe.cancel = session
            try:
                prompt(probe, session, "Hold this turn until cancelled.", cancelled=True)
            finally:
                probe.release.set()
                probe.cancel = None
            prompt(probe, session, "Continue after cancellation.")
            context.check("cancellation", probe.failure is None)

            for denied in (False, True):
                path = probe.workspace / ("denied.txt" if denied else "approved.txt")
                probe.action = ("toolu_" + secrets.token_hex(12), {
                    "path": str(path), "content": secrets.token_hex(16),
                }, denied)
                probe.decisions, probe.writes = [], 0
                streams = probe.streams
                prompt(probe, session, "Try the fixture write.")
                context.check("approval", probe.streams == streams + 2
                              and probe.decisions == [denied] and probe.writes == int(not denied))
                context.check("approval", not path.exists() if denied
                              else path.read_text() == probe.action[1]["content"])
                probe.action = None
            reject(probe.peer, "session/set_config_option", {
                "sessionId": session, "configId": "amp-mode", "value": "other",
            }, "Amp native options are unavailable")
        context.check("cleanup", not owned_session_pids(probe.peer.child.pid))
        context.check("cleanup", probe.failure is None)


def run(context):
    results = {phase: blocked("capability_unverified") for phase in (
        "installation", "launch", "continuation", "cancellation", "recovery", "mounts", "approval", "cleanup",
    )}
    results.update(cli_local=blocked("source_unverified"), session_model=blocked("source_unverified"))
    if shutil.which("node", path=context.env["PATH"]) is None:
        results["installation"] = blocked("runtime_unavailable")
        return results
    entry = install(context)
    results["installation"] = {"status": "passed"}
    check_gateway_gates(context)
    results["cli_local"] = {"status": "not_supported", "reason": "unsupported_by_version"}
    probe_candidate(context, entry)
    # The direct worker observations cannot certify the closed production routes.
    context.close_gateway()
    return results
