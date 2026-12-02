"""Exercise the fixed CodeBuddy Linux artifact and its formal gateway boundaries."""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
import time
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import make_skill, model_server

from . import codebuddy

AGENT = "codebuddy"
PROFILE = "acp-codebuddy"
INSTALL = "/desktop/acp-install/" + AGENT
DEFAULTS = "/global/config/acp/defaults"
MANIFEST = ROOT / "patches/acp-model-source/codebuddy/linux-artifacts.json"
CONTRACTS = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def check_sources(context, query, session):
    phase = "session_model"
    sources = get(context, phase, "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in sources)
    context.check(phase, {"source": "session_model", "status": "unsupported",
                          "reason": "unsupported_cli"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    try:
        get(context, phase, route, {"agent": AGENT, "selection": {"source": phase}}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    options = get(context, "cli_local", route,
                  {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", options["selected_model"] == {"source": "cli_local"})


def verify_files(context, root, files, executables):
    for name, expected in files.items():
        path = root / name
        context.check("installation", path.resolve(strict=True) == path
                      and hashlib.sha256(path.read_bytes()).hexdigest() == expected)
    for name in executables:
        context.check("installation", os.access(root / name, os.X_OK))


def install(context):
    phase = "installation"
    if any(shutil.which(name, path=context.env["PATH"]) is None for name in ("node", "npm")):
        return None, blocked("runtime_unavailable")
    manifest = json.loads(MANIFEST.read_text())
    contract = json.loads(CONTRACTS.read_text())[AGENT]
    target = manifest["targets"][context.architecture]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / codebuddy.REVISION
    modules = runtime / "node_modules"
    package = modules / manifest["package"]
    entry = package / contract["bin"]
    context.check(phase, not runtime.exists())
    if not get(context, phase, INSTALL)["supported"]:
        return None, blocked("gateway_route_unavailable")
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not receipt.get("success") or not runtime.is_dir():
            return None, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, Path(spec["command"]).is_absolute()
                      and Path(spec["command"]).resolve(strict=True) == entry and spec["args"] == ["--acp"])
        lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
        dependencies = manifest["common_dependencies"] + target["dependencies"]
        for identity in [manifest, *dependencies]:
            actual = lock["node_modules/" + identity["package"]]
            context.check(phase, (actual["version"], actual["integrity"])
                          == (identity["version"], identity["integrity"]))
        verify_files(context, package, contract["files"], [contract["bin"]])
        verify_files(context, package, target["package_files"], target["package_executables"])
        for dep in dependencies:
            verify_files(context, modules / dep["package"], dep["files"], dep["executables"])
        context.effect(phase, True)
    # The managed route must fail closed even when the launcher itself still hashes correctly.
    helper = package / next(name for name in target["package_executables"] if name.endswith("/rg"))
    original = helper.read_bytes()
    try:
        helper.write_bytes(b"invalid CodeBuddy native helper")
        defaults = get(context, phase, DEFAULTS)
        spec = defaults.get(AGENT, {})
        context.rejection(phase, not spec.get("command"))
    finally:
        helper.write_bytes(original)
    spec = get(context, phase, DEFAULTS)[AGENT]
    context.effect(phase, Path(spec["command"]).resolve(strict=True) == entry)
    version = subprocess.run([str(entry), "--version"], env=context.env, cwd=context.workspace,
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15)
    context.check(phase, version.returncode == 0 and manifest["version"] in version.stdout.split())
    return spec, {"status": "passed"}


def check_native_controls(context, spec, env):
    # The gateway deliberately hides permission controls from the public option list.
    with platform_process([spec["command"], *spec["args"]], context.workspace, env,
                          context.root / "codebuddy-native.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check("launch", hello["protocolVersion"] == 1)
        session, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})

        def read_mode(response, expected):
            mode = next(option for option in response["configOptions"] if option["id"] == "mode")
            context.check("approval", mode["currentValue"] == expected)

        read_mode(session, "default")
        for mode in ("plan", "default"):
            result, _ = peer.call("session/set_config_option", {
                "sessionId": session["sessionId"], "configId": "mode", "value": mode,
            })
            read_mode(result, mode)


class ModelProbe:
    def __init__(self, prompt, reply, previous=None, *, hold=False):
        self.prompt = prompt
        self.reply = reply
        self.previous = previous
        self.hold = hold
        self.started = Event()
        self.release = Event()
        self.total_requests = 0
        self.requests = 0
        self.failure = None

    def response(self, body):
        self.total_requests += 1
        messages = body["messages"]
        if not any(message["role"] == "user" and self.prompt in json.dumps(message["content"])
                   for message in messages):
            return {"content": "Ready"}, "stop"
        require(body["model"] == codebuddy.MODEL and body.get("stream") is True,
                "unexpected CodeBuddy model request")
        if self.previous:
            require(any(message["role"] == "assistant" and self.previous in json.dumps(message["content"])
                        for message in messages), "CodeBuddy lost the previous assistant reply")
        self.requests += 1
        self.started.set()
        if self.hold:
            self.release.wait(20)
        return {"content": self.reply}, "stop"


class WriteProbe(codebuddy.Probe):
    def __init__(self, path, prompt):
        super().__init__({}, mounted=False, rejected=False)
        self.prompt = prompt
        self.args = {"file_path": str(path), "content": secrets.token_hex(24)}

    def response(self, body):
        require(body["model"] == codebuddy.MODEL, "unexpected CodeBuddy model")
        messages = body["messages"]
        if not any(message["role"] == "user" and self.prompt in json.dumps(message["content"])
                   for message in messages):
            return {"content": "Ready"}, "stop"
        self.requests += 1
        tools = {tool["function"]["name"]: tool["function"] for tool in body.get("tools", [])}
        if "write" not in self.calls:
            return self.call(tools, "write", "Write", self.args)
        self.result(messages, "write")
        return {"content": "CODEBUDDY_WRITE_FINISHED"}, "stop"


def check_file_approval(context, query, body, server):
    phase = "approval"
    for decision in ("once", "reject"):
        path = context.workspace / (decision + ".txt")
        prompt = "Try the workspace write " + secrets.token_hex(16)
        probe = server.probe = WriteProbe(path, prompt)
        request = {**body, "messages": [{"role": "user", "content": prompt}]}
        seen = []
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, "/chat/stream" + query, request)
            while not future.done():
                for row in get(context, phase, "/permission" + query):
                    if row["session_id"] != body["session_id"] or row["id"] in seen:
                        continue
                    metadata = row["metadata"]
                    matched = (probe.pending is not None and metadata.get("requested_channel") == "desktop-acp"
                               and metadata.get("arguments") == probe.args)
                    reply = decision if matched else "reject"
                    route = f"/permission/{row['id']}/reply" + query
                    context.check(phase, get(context, phase, route, {"reply": reply}) is True)
                    seen.append(row["id"])
                    context.check(phase, matched)
                if not future.done():
                    time.sleep(0.05)
            frames = events(future.result())
        context.check(phase, len(seen) == 1 and probe.failure is None and "write" in probe.calls)
        if decision == "once":
            context.effect(phase, path.read_text() == probe.args["content"] and "write" in probe.completed
                           and sum(f["type"] == "chat.done" for f in frames) == 1
                           and all(f["type"] != "chat.error" for f in frames))
        else:
            context.rejection(phase, not path.exists())


def check_mount_gates(context, query, body, server):
    phase = "mounts"
    marker = context.root / "mcp-marker"
    marker.write_text(secrets.token_hex(24))
    audit = context.root / "mcp-audit"
    selected = make_skill(context.workspace / ".shiju-harness/skills", "selected")["name"]
    with context.mcp_server("stdio", marker, audit) as mcp:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [mcp]}))
        for kind, name, error in (
            ("skills", selected, "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            defaults = {key: {"mode": "fixed", "value": [name] if key == kind else []}
                        for key in ("skills", "mcp")}
            context.request(phase, "/global/config", {"agents": {PROFILE: {"defaults": defaults}}},
                            method="PATCH")
            session = get(context, phase, "/session" + query, {"title": "CodeBuddy mount gate"})["id"]
            probe = server.probe = ModelProbe(secrets.token_hex(16), "UNEXPECTED_MODEL_REPLY")
            request = {**body, "session_id": session,
                       "messages": [{"role": "user", "content": probe.prompt}]}
            try:
                frames = events(context.request(phase, "/chat/stream" + query, request))
            except GatewayError as failure:
                rejected = failure.status == 400 and error in str(failure)
            else:
                rejected = (any(f["type"] == "chat.error" and error in str(f.get("error")) for f in frames)
                            and all(f["type"] != "chat.done" for f in frames))
            context.rejection(phase, rejected and probe.total_requests == 0 and not audit.exists())


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def turn(context, phase, query, body, server, previous=None):
    probe = server.probe = ModelProbe(secrets.token_hex(16), "CODEBUDDY_" + secrets.token_hex(16),
                                      previous, hold=phase == "cancellation")
    body = {**body, "messages": [{"role": "user", "content": "Reply to fixture " + probe.prompt}]}
    route = "/chat/stream" + query
    if probe.hold:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            future = pool.submit(context.request, phase, route, body,
                                 extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                frames = events(future.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(f["type"] == "chat.error" and f.get("error") == "cancelled"
                                  for f in frames) == 1
                       and all(f["type"] != "chat.done" for f in frames))
    else:
        gate = "requires a current full access grant for native tools"
        try:
            frames = events(context.request(phase, route, body))
        except GatewayError as error:
            if phase != "cli_local" or error.status != 400 or gate not in str(error):
                raise
            context.rejection(phase, probe.total_requests == 0)
            return None
        if phase == "cli_local" and any(
                f["type"] == "chat.error" and gate in str(f.get("error")) for f in frames):
            context.rejection(phase, probe.total_requests == 0
                              and all(f["type"] != "chat.done" for f in frames))
            return None
        text = "".join(frame["delta"] for frame in frames if frame["type"] == "chat.delta")
        context.effect(phase, probe.reply in text and sum(f["type"] == "chat.done" for f in frames) == 1
                       and all(f["type"] != "chat.error" for f in frames))
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return probe.reply


def cleanup(context, query, session):
    phase = "cleanup"
    pending = get(context, phase, "/permission" + query)
    context.check(phase, all(row["session_id"] != session for row in pending))
    context.close_gateway()
    context.effect(phase, not context.cleanup_failed)
    return {"status": "passed"}


def run(context):
    results = {phase: blocked("capability_unverified") for phase in (
        "installation", "launch", "cli_local", "session_model", "continuation", "cancellation",
        "recovery", "mounts", "approval", "cleanup",
    )}
    results["session_model"] = blocked("source_unverified")
    context.env.update(npm_config_prefix=str(context.root / "npm"), npm_config_ignore_scripts="true")
    context.start_gateway()
    query = "?" + urlencode({"directory": str(context.workspace)})
    session = get(context, "launch", "/session" + query, {"title": "CodeBuddy Linux fixture"})["id"]
    check_sources(context, query, session)
    spec, results["installation"] = install(context)
    if spec is None:
        results["launch"] = blocked(results["installation"]["reason"])
        results["cleanup"] = cleanup(context, query, session)
        return results

    key = secrets.token_hex(24)
    state = context.home / "codebuddy-fixture"
    state.mkdir(mode=0o700)
    with model_server(codebuddy.Handler, key) as server:
        server.probe = ModelProbe(secrets.token_hex(16), "Ready")
        native = context.root / "native-controls"
        native.mkdir(mode=0o700)
        check_native_controls(context, spec, dict(context.env, **codebuddy.loopback_environment(native, server)))
        # Keep fixture credentials out of persisted gateway config.
        context.env.update(codebuddy.loopback_environment(state, server))
        context.start_gateway()
        discovered = get(context, "launch", DEFAULTS)[AGENT]
        context.check("launch", discovered["command"] == spec["command"] and discovered["args"] == ["--acp"])
        context.request("launch", "/global/config", {
            "workspace_dir": str(context.workspace),
            "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                                  "defaults": {"skills": {"mode": "fixed", "value": []},
                                               "mcp": {"mode": "fixed", "value": []}}}},
        }, method="PATCH")
        body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)}}
        previous = turn(context, "cli_local", query, body, server)
        if previous is None:
            # The fixed native profile cannot claim a confined desktop launch.
            results["cleanup"] = cleanup(context, query, session)
            return results
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        results["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary.get("agent_binding", {}).get("acp_agent") == AGENT)
        results["launch"] = {"status": "passed"}
        previous = turn(context, "continuation", query, body, server, previous)
        results["continuation"] = {"status": "passed"}
        turn(context, "cancellation", query, body, server)
        previous = turn(context, "cancellation", query, body, server, previous)
        results["cancellation"] = {"status": "passed"}
        context.start_gateway()
        turn(context, "recovery", query, body, server, previous)
        results["recovery"] = {"status": "passed"}
        check_file_approval(context, query, body, server)
        check_mount_gates(context, query, body, server)
        results["cleanup"] = cleanup(context, query, session)
    return results
