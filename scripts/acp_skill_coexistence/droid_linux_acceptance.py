"""Check the fixed stock Droid through the gateway and probe the patch in private."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import make_skill, model_server

from . import droid

AGENT = "droid"
PROFILE = "acp-droid"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
INSTALL = "/desktop/acp-install/droid"
PATCHES = ROOT / "patches/acp-model-source/droid"
ARGS = ["exec", "--output-format", "acp"]
MODEL_ID = "custom:Session-Selected-0"


def get(context, phase, path, *args, **kwargs):
    return json.loads(context.request(phase, path, *args, **kwargs))


def install(context, manifest, target):
    phase = "installation"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    entry = runtime / manifest["native_revision"] / manifest["bin"]
    candidate = runtime / manifest["revision"] / manifest["bin"]
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    context.check(phase, not entry.exists() and get(context, phase, INSTALLED)[AGENT] is False)
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt.get("success") is not True:
            return None
        verify_elf(entry, context.architecture)
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == ARGS
                       and sha256(entry) == target["source_sha256"] and not candidate.exists()
                       and get(context, phase, INSTALLED)[AGENT] is True)
    # Replace the entry with another executable in the private installation, then restore it.
    saved = entry.with_name("saved-original")
    entry.rename(saved)
    try:
        entry.symlink_to(saved)
        context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"]
                          and get(context, phase, INSTALLED)[AGENT] is False)
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        context.rejection(phase, receipt.get("success") is False)
    finally:
        entry.unlink(missing_ok=True)
        saved.rename(entry)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    version = subprocess.check_output([str(entry), "--version"], env=context.env,
                                      cwd=context.workspace, text=True, timeout=15).strip()
    context.check(phase, version == manifest["version"])
    return entry


def factory_environment(env, home):
    return dict(env, HOME=str(home), FACTORY_HOME_OVERRIDE=str(home),
                FACTORY_AIRGAP_ENABLED="true", FACTORY_DISABLE_KEYRING="true",
                FACTORY_DISABLE_DYNAMIC_CONFIG="true", NO_PROXY="127.0.0.1,localhost")


def settings(server):
    return {
        "customModels": [{"model": droid.MODEL, "displayName": "Session Selected",
                          "provider": "generic-chat-completion-api", "apiKey": server.key,
                          "baseUrl": f"http://127.0.0.1:{server.server_port}/v1",
                          "maxOutputTokens": 1024}],
        "model": MODEL_ID, "specModel": MODEL_ID, "hooksDisabled": True,
        "cloudSessionSync": False, "ideAutoConnect": False,
    }


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "Droid Linux acceptance"})["id"]


def sources(context, query, session):
    phase = "session_model"
    capabilities = get(context, phase, f"/acp-model-source/{AGENT}")["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    local = {"source": "cli_local"}
    context.check("cli_local", {**local, "status": "supported"} in capabilities)
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {"source": phase}},
                        method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    options = get(context, "cli_local", route, {"agent": AGENT, "selection": local}, method="PUT")
    context.check("cli_local", options["selected_model"] == local)


class TextProbe:
    def __init__(self, previous=None, *, hold=False):
        self.prompt = "Reply to private Droid fixture " + secrets.token_hex(16)
        self.reply = "DROID_ACCEPTANCE_" + secrets.token_hex(16)
        self.previous = previous
        self.hold = hold
        self.started = Event()
        self.release = Event()
        self.total_requests = self.requests = 0
        self.failure = None

    def response(self, body):
        self.total_requests += 1
        messages = body["messages"]
        if not any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                   for row in messages):
            return {"content": "Ready"}, "stop"
        require(body["model"] == droid.MODEL and body.get("stream") is True,
                "unexpected Droid native model request")
        if self.previous:
            require(any(row["role"] == "assistant" and self.previous in json.dumps(row["content"])
                        for row in messages), "Droid did not send the preceding assistant reply")
        self.requests += 1
        self.started.set()
        if self.hold:
            self.release.wait(20)
        return {"content": self.reply}, "stop"


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def request_body(context, session, probe, *, full_access):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": full_access, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": probe.prompt}]}


def gateway_turn(context, phase, query, session, server, previous=None, *, cancel=False):
    probe = server.probe = TextProbe(previous, hold=cancel)
    body = request_body(context, session, probe, full_access=True)
    route = "/chat/stream" + query
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, body,
                                 extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {},
                              method="POST")
                context.check(phase, receipt["cancelled"] is True)
                frames = events(future.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(frame["type"] == "chat.error" and frame.get("error") == "cancelled"
                                  for frame in frames) == 1
                       and all(frame["type"] != "chat.done" for frame in frames))
    else:
        frames = events(context.request(phase, route, body))
        text = "".join(frame["delta"] for frame in frames if frame["type"] == "chat.delta")
        context.effect(phase, probe.reply in text
                       and sum(frame["type"] == "chat.done" for frame in frames) == 1
                       and all(frame["type"] != "chat.error" for frame in frames))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return probe.reply


def configure(context, phase, *, skills=(), mcp=()):
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": list(skills)},
                                          "mcp": {"mode": "fixed", "value": list(mcp)}}}},
    }, method="PATCH")


def rejected_turn(context, phase, query, server, detail, *, full_access):
    probe = server.probe = TextProbe()
    session = new_session(context, phase, query)
    body = request_body(context, session, probe, full_access=full_access)
    try:
        frames = events(context.request(phase, "/chat/stream" + query, body))
    except GatewayError as error:
        rejected = error.status == 400 and detail in str(error)
    else:
        rejected = (any(frame["type"] == "chat.error" and detail in str(frame.get("error"))
                        for frame in frames) and all(frame["type"] != "chat.done" for frame in frames))
    context.rejection(phase, rejected and probe.total_requests == 0)


def mount_gates(context, query, server):
    phase = "mounts"
    attachment, audit = context.root / "mount-marker", context.root / "mount-audit"
    attachment.write_text(secrets.token_hex(24))
    selected = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    config = context.workspace / ".vwacprc.json"
    with context.mcp_server("stdio", attachment, audit) as mcp:
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            configure(context, phase, skills=[selected["name"]])
            rejected_turn(context, phase, query, server,
                          "Droid selected skills require its restricted session-model launch",
                          full_access=True)
            configure(context, phase, mcp=[mcp["name"]])
            rejected_turn(context, phase, query, server, "no verified Linux session MCP launch",
                          full_access=True)
            context.check(phase, not audit.exists())
        finally:
            config.unlink()
            configure(context, phase)


def native_recovery(context, stock, server):
    phase = "recovery"
    command = [str(stock), *ARGS]
    params = {"cwd": str(context.workspace), "mcpServers": []}
    hello = {"protocolVersion": 1, "clientCapabilities": {}}

    def prompt(peer, session, previous=None):
        probe = server.probe = TextProbe(previous)
        result, frames = peer.call("session/prompt", {"sessionId": session, "prompt": [
            {"type": "text", "text": probe.prompt},
        ]})
        context.check(phase, result["stopReason"] == "end_turn" and probe.failure is None
                      and probe.requests > 0 and probe.reply in "".join(text_updates(frames)))
        return probe.reply

    with platform_process(command, context.workspace, context.env, context.root / "stock.log") as peer:
        info, _ = peer.call("initialize", hello)
        context.check(phase, info["protocolVersion"] == 1
                      and info["agentCapabilities"]["loadSession"] is True)
        session, _ = peer.call("session/new", params)
        session_id = session["sessionId"]
        previous = prompt(peer, session_id)
    with platform_process(command, context.workspace, context.env, context.root / "load.log") as peer:
        peer.call("initialize", hello)
        _, replay = peer.call("session/load", {**params, "sessionId": session_id})
        context.check(phase, previous in "".join(text_updates(replay)))
        prompt(peer, session_id, previous)


def candidate_probe(context, stock, target, server):
    # Exercise the candidate with disposable inputs. ACP results here do not establish host isolation.
    root = context.root / "droid-candidate"
    root.mkdir(mode=0o700)
    binary = root / "droid"
    subprocess.run([sys.executable, "-I", str(PATCHES / "apply.py"), str(stock), str(binary),
                    "--linux-arch", context.architecture], env=context.env,
                   capture_output=True, check=True, timeout=60)
    verify_elf(binary, context.architecture)
    context.check("approval", sha256(binary) == target["patched_sha256"])
    workspace = root / "project"
    workspace.mkdir()
    native = workspace / droid.NATIVE_DIR
    skill_sources = root / "sources"
    skills = {"native": make_skill(native, "native"), "selected": make_skill(skill_sources, "selected"),
              "unselected": make_skill(skill_sources, "unselected")}
    droid.prepare_workspace(workspace)
    home = root / "shiju-acp-launch-fixture"
    (home / ".factory").mkdir(parents=True, mode=0o700)
    view = root / "shiju-session-skills-fixture/skills"
    view.mkdir(parents=True)
    (view / skills["selected"]["name"]).symlink_to(skills["selected"]["path"])
    selection = home / droid.NATIVE_DIR
    model_settings = home / "settings.json"
    model_settings.write_text(json.dumps(settings(server)))
    model_settings.chmod(0o600)
    attachment = root / "attachment"
    value = secrets.token_hex(24)
    attachment.write_text(value)
    command = [str(binary), *ARGS, "--settings", str(model_settings),
               "--model", MODEL_ID, "--spec-model", MODEL_ID]
    env = factory_environment(context.env, home)
    for name, mounted, denied in (("empty", False, False), ("approved", True, False),
                                  ("denied", True, True), ("removed", False, False)):
        if mounted and not selection.is_symlink():
            selection.symlink_to(view)
        elif not mounted:
            selection.unlink(missing_ok=True)
        audit = root / (name + ".audit")
        probe = server.probe = droid.Probe({"skills": skills, "mcp": value}, mounted, denied,
                                           observe_stdio=False)
        with context.mcp_server("stdio", attachment, audit) as mcp, platform_process(
            command, workspace, env, root / (name + ".log"),
        ) as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("approval", hello["protocolVersion"] == 1)
            session, _ = peer.call("session/new", {"cwd": str(workspace),
                                                  "mcpServers": [mcp] if mounted else []})
            session_id = session["sessionId"]
            approvals = []

            def permission(frame):
                if "id" not in frame or "method" not in frame:
                    return
                params = frame["params"]
                tool = params["toolCall"]
                context.check("approval", frame["method"] == "session/request_permission"
                              and mounted and not approvals and params["sessionId"] == session_id
                              and probe.pending == ("mcp", droid.MCP_TOOL, {})
                              and tool["title"] == droid.MCP_TITLE and tool["rawInput"] == {}
                              and not audit.exists())
                kind = "reject_once" if denied else "allow_once"
                choices = [option["optionId"] for option in params["options"] if option["kind"] == kind]
                context.check("approval", len(choices) == 1)
                approvals.append(tool["toolCallId"])
                response = {"jsonrpc": "2.0", "id": frame["id"], "result": {
                    "outcome": {"outcome": "selected", "optionId": choices[0]},
                }}
                peer.child.stdin.write(json.dumps(response) + "\n")
                peer.child.stdin.flush()

            result, frames = peer.call("session/prompt", {"sessionId": session_id, "prompt": [
                {"type": "text", "text": "Read the private fixture resources."},
            ]}, on_frame=permission)
            expected = {"native", "native_read"}
            if mounted:
                expected |= {"selected", "selected_read", "mcp"}
            if denied:
                updates = [frame["params"]["update"] for frame in frames
                           if frame.get("method") == "session/update"]
                failures = [row for row in updates if row.get("toolCallId") in approvals
                            and row.get("status") == "failed"]
                context.rejection("approval", len(failures) == 1 and value not in json.dumps(failures))
                probe.completed["mcp"] = approvals[0]
            calls = audit.read_text().splitlines() if audit.exists() else []
            context.check("approval", result["stopReason"] == ("cancelled" if denied else "end_turn")
                          and probe.failure is None and set(probe.completed) == expected
                          and len(approvals) == int(mounted)
                          and calls == (["stdio"] if mounted and not denied else []))
            if mounted:
                context.check("approval", probe.completed["mcp"] == approvals[0])


def run(context):
    results = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    results["session_model"]["reason"] = "source_unverified"
    if not Path("/usr/bin/curl").is_file() or not shutil.which("python3", path=context.env["PATH"]):
        results["installation"]["reason"] = "runtime_unavailable"
        return results
    manifest = json.loads((PATCHES / "linux.json").read_text())
    target = manifest["targets"][context.architecture]
    stock = install(context, manifest, target)
    if stock is None:
        results["installation"]["reason"] = "artifact_unavailable"
        return results
    results["installation"] = {"status": "passed"}
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(droid.Handler, secrets.token_hex(24)) as server:
        server.probe = TextProbe()
        factory = context.home / ".factory"
        factory.mkdir(mode=0o700, exist_ok=True)
        config = factory / "settings.json"
        config.write_text(json.dumps(settings(server)))
        config.chmod(0o600)
        context.env.update(factory_environment(context.env, context.home))
        context.start_gateway()
        configure(context, "launch")
        session = new_session(context, "launch", query)
        sources(context, query, session)
        rejected_turn(context, "approval", query, server,
                      "droid approval mode cannot constrain native tools", full_access=False)
        previous = gateway_turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT
                       and summary.get("full_access") is True
                       and get(context, "launch", DEFAULTS)[AGENT]["command"] == str(stock))
        results["launch"] = {"status": "passed"}
        results["cli_local"] = {"status": "passed", "upstream": "loopback"}
        previous = gateway_turn(context, "continuation", query, session, server, previous)
        results["continuation"] = {"status": "passed"}
        gateway_turn(context, "cancellation", query, session, server, cancel=True)
        previous = gateway_turn(context, "cancellation", query, session, server, previous)
        results["cancellation"] = {"status": "passed"}
        context.start_gateway()
        gateway_turn(context, "recovery", query, session, server, previous)
        native_recovery(context, stock, server)
        results["recovery"] = {"status": "passed"}
        mount_gates(context, query, server)
        candidate_probe(context, stock, target, server)
        context.check("cleanup", not get(context, "cleanup", "/permission" + query))
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        results["cleanup"] = {"status": "passed"}
    return results
