"""Exercise Pi's official Linux CLI route and the managed capability gates."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import correlated_result, pi

PROFILE = "acp-pi"
INSTALL = "/desktop/acp-install/pi"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
MODEL_PROVIDER = "pi-linux-fixture"
PASSED = {"status": "passed"}


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, body=None, *, method=None):
    return json.loads(context.request(phase, route, body, method))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, body, reason, *, method=None):
    try:
        stream = context.request(phase, route, body, method)
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        frames = events(stream)
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                        for row in frames)
                    and all(row["type"] != "chat.done" for row in frames))
    context.rejection(phase, observed)


def install(context):
    phase = "installation"
    instructions = get(context, phase, INSTALL)
    context.check(phase, instructions["supported"] is True
                  and any("pi-acp@^0.0.22" in command for command in instructions["commands"]))
    node = shutil.which("node", path=context.env["PATH"])
    npm = shutil.which("npm", path=context.env["PATH"])
    if node is None or npm is None:
        return None, blocked("runtime_unavailable")
    verify_elf(Path(node).resolve(strict=True), context.architecture)
    prefix = context.home / ".local"
    context.env.update(
        NPM_CONFIG_PREFIX=str(prefix), NPM_CONFIG_IGNORE_SCRIPTS="true",
        NPM_CONFIG_REGISTRY="https://registry.npmjs.org/",
        NPM_CONFIG_FETCH_RETRIES="0", NPM_CONFIG_FETCH_TIMEOUT="20000",
        PATH=str(prefix / "bin") + os.pathsep + context.env["PATH"],
        PI_OFFLINE="1", PI_SKIP_VERSION_CHECK="1",
    )
    context.start_gateway()
    context.check(phase, not (prefix / "bin/pi-acp").exists())
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)["pi"]
        context.effect(phase, spec["command"] == str(prefix / "bin/pi-acp")
                       and not spec["args"] and get(context, phase, INSTALLED)["pi"] is True)

    manifest = json.loads(pi.LINUX_MANIFEST.read_text())
    pin = manifest["engine"]
    # npm pack reports the digest of the downloaded tarball. Install that same
    # archive into the isolated npm prefix so the engine cannot drift with PATH.
    pack = subprocess.run([npm, "pack", "--json", "--pack-destination", str(context.root),
                           pin["archive_url"]], cwd=context.root, env=context.env,
                          capture_output=True, timeout=40)
    if pack.returncode:
        return None, blocked("artifact_unavailable")
    receipt, = json.loads(pack.stdout)
    context.check(phase, receipt["integrity"] == pin["integrity"]
                  and Path(receipt["filename"]).name == receipt["filename"])
    engine_install = subprocess.run(
        [npm, "install", "--global", "--ignore-scripts", str(context.root / receipt["filename"])],
        cwd=context.root, env=context.env, capture_output=True, timeout=60,
    )
    if engine_install.returncode:
        return None, blocked("artifact_unavailable")
    adapter, engine = pi.linux_native_entries(prefix / "lib/node_modules", context.architecture)
    context.check(phase, Path(spec["command"]).resolve(strict=True) == adapter
                  and (prefix / "bin/pi").resolve(strict=True) == engine)
    version = subprocess.run([str(engine), "--version"], env=context.env, cwd=context.workspace,
                             capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0
                  and version.stdout.strip() == pin["version"].encode())
    context.env["PI_ACP_PI_COMMAND"] = str(engine)
    return (spec["command"], engine), PASSED


def check_native_methods(context, command):
    phase = "launch"
    with platform_process([command], context.workspace, context.env, context.root / "pi.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        capabilities = hello["agentCapabilities"]
        context.check(phase, hello["protocolVersion"] == 1
                      and hello["agentInfo"]["name"] == "pi-acp"
                      and hello["agentInfo"]["version"] == pi.VERSION
                      and capabilities["loadSession"] is True
                      and capabilities["mcpCapabilities"] == {"http": False, "sse": False}
                      and bool(hello["authMethods"]))
        new, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
        sid = new["sessionId"]
        model = f"{MODEL_PROVIDER}/{pi.MODEL}"
        context.check(phase, new["models"]["currentModelId"] == model)
        peer.call("session/set_mode", {"sessionId": sid, "modeId": "off"})
        peer.call("session/set_model", {"sessionId": sid, "modelId": model})


def configure_native_home(context, server):
    directory = context.home / ".pi/agent"
    directory.mkdir(mode=0o700, parents=True)
    models = {"providers": {MODEL_PROVIDER: {
        "baseUrl": f"http://127.0.0.1:{server.server_port}/v1",
        "api": "openai-completions", "apiKey": server.key,
        "models": [{"id": pi.MODEL, "name": "Pi fixture", "reasoning": False,
                    "input": ["text"], "contextWindow": 16000, "maxTokens": 1000}],
    }}}
    for name, data in (
        ("models.json", models),
        ("settings.json", {"defaultProvider": MODEL_PROVIDER, "defaultModel": pi.MODEL,
                           "quietStartup": True}),
    ):
        with (directory / name).open("x", opener=lambda path, flags: os.open(path, flags, 0o600)) as file:
            json.dump(data, file)


class NativeTurn:
    def __init__(self, history=(), *, read=None, hold=False):
        self.prompt = "Pi Linux fixture " + secrets.token_hex(16)
        self.reply = "PI_NATIVE_" + secrets.token_hex(16)
        self.history = history
        self.read = read
        self.hold = hold
        self.call_id = "call_" + secrets.token_hex(12)
        self.requests = 0
        self.read_completed = False
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        messages = body["messages"]
        users = json.dumps([item["content"] for item in messages if item["role"] == "user"])
        if self.prompt not in users:
            return {"content": "Pi fixture"}, "stop"
        require(body["model"] == pi.MODEL and body.get("stream") is True,
                "unexpected Pi model or streaming mode")
        require(all(marker in users for marker in self.history), "Pi lost native turn history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(40), "Pi cancellation did not release the fixture")
        if self.read is not None:
            attachment, value = self.read
            if self.requests == 1:
                tools = {tool["function"]["name"] for tool in body["tools"]}
                require("read" in tools, "native Pi read tool missing")
                return {"tool_calls": [{"index": 0, "id": self.call_id, "type": "function",
                    "function": {"name": "read", "arguments": json.dumps({"path": str(attachment)})},
                }]}, "tool_calls"
            results = [dict(message, tool_use_id=message["tool_call_id"]) for message in messages
                       if message["role"] == "tool"]
            correlated_result(results, self.call_id, value)
            self.read_completed = True
        return {"content": self.reply}, "stop"


def configure_profile(context, phase, **mounts):
    defaults = {name: {"mode": "fixed", "value": list(mounts.get(name, ()))}
                for name in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "pi"},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query, *, grant=False):
    sid = get(context, phase, "/session" + query, {"title": "Pi Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{sid}/full-access" + query,
                                 True, method="PUT") is True)
    return sid


def chat(context, sid, prompt, *, full_access=True):
    return {"session_id": sid, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": full_access},
            "messages": [{"role": "user", "content": prompt}]}


def check_gates(context, query, server):
    sources = get(context, "session_model", "/acp-model-source/pi")["model_source_capabilities"]
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in sources)
    context.rejection("session_model", {
        "source": "session_model", "status": "unsupported", "reason": "unsupported_cli",
    } in sources)
    sid = new_session(context, "session_model", query)
    reject(context, "session_model", f"/session/{sid}/acp-model-source" + query,
           {"agent": "pi", "selection": {"source": "session_model"}},
           "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体", method="PUT")
    route = "/chat/stream" + query
    probe = server.probe = NativeTurn()
    reject(context, "approval", route, chat(context, sid, probe.prompt, full_access=False),
           "a current full access grant is required")

    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    value, audit = context.root / "pi-mcp-value", context.root / "pi-mcp-audit"
    value.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", value, audit) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure_profile(context, "mounts", **{kind: [name]})
                sid = new_session(context, "mounts", query, grant=True)
                reject(context, "mounts", route, chat(context, sid, probe.prompt), reason)
        finally:
            config.unlink()
            configure_profile(context, "mounts")
    context.check("approval", probe.requests == 0 and probe.failure is None and not audit.exists()
                  and get(context, "approval", "/permission" + query) == [])


def engine_processes(engine):
    """Observe the exact private engine running in RPC mode, without logging argv."""
    matches = set()
    for proc in Path("/proc").iterdir():
        if not proc.name.isdigit():
            continue
        try:
            if proc.stat().st_uid != os.getuid():
                continue
            args = (proc / "cmdline").read_bytes().split(b"\0")
        except OSError:
            continue
        if args[1:4] == [os.fsencode(engine), b"--mode", b"rpc"]:
            matches.add(int(proc.name))
    return matches


def turn(context, phase, query, sid, server, history=(), *, read=None, cancel_engine=None):
    probe = server.probe = NativeTurn(history, read=read, hold=cancel_engine is not None)
    route = "/chat/stream" + query
    body = chat(context, sid, probe.prompt)
    if cancel_engine is not None:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                context.check(phase, bool(engine_processes(cancel_engine)))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                frames = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) == 1
                       and all(row["type"] != "chat.done" for row in frames))
    else:
        frames = events(context.request(phase, route, body))
        answer = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in answer
                       and sum(row["type"] == "chat.done" for row in frames) == 1
                       and all(row["type"] != "chat.error" for row in frames))
    context.check(phase, probe.failure is None and probe.requests == (2 if read else 1))
    if read is not None:
        context.effect(phase, probe.read_completed is True)
    return probe.prompt


def run(context):
    reports = {phase: blocked("capability_unverified") for phase in PHASES}
    reports["session_model"] = blocked("source_unverified")
    artifact, reports["installation"] = install(context)
    if artifact is None:
        return reports

    command, engine = artifact
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(pi.Handler, secrets.token_hex(24)) as server:
        server.probe = NativeTurn()
        configure_native_home(context, server)
        context.start_gateway()
        configure_profile(context, "launch")
        check_native_methods(context, command)
        check_gates(context, query, server)
        session = new_session(context, "launch", query, grant=True)
        attachment = context.workspace / "native-read.txt"
        value = secrets.token_hex(24)
        attachment.write_text(value)
        first = turn(context, "cli_local", query, session, server, read=(attachment, value))
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        reports["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == "pi"
                       and summary["full_access"] is True)
        reports["launch"] = PASSED

        second = turn(context, "continuation", query, session, server, [first])
        reports["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, [first, second], cancel_engine=engine)
        last = turn(context, "cancellation", query, session, server, [first, second])
        reports["cancellation"] = PASSED

        context.start_gateway()
        context.check("recovery", get(context, "recovery", DEFAULTS)["pi"]["command"] == command)
        turn(context, "recovery", query, session, server, [first, second, last])
        reports["recovery"] = PASSED

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not engine_processes(engine))
    reports["cleanup"] = PASSED
    return reports
