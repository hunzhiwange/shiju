"""Check OMP's fixed Linux executable and production ACP gates through the gateway."""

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
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import omp

AGENT = "omp"
PROFILE = "acp-omp"
INSTALL = "/desktop/acp-install/omp"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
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
    manifest, artifact = omp.linux_artifact(context.architecture)
    revision = f"omp-{omp.VERSION}-linux-cli-{context.architecture}"
    entry = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / revision / manifest["bin"]
    fallback = get(context, phase, DEFAULTS)[AGENT]
    context.check(phase, get(context, phase, INSTALL)["supported"] is True and not entry.exists())
    context.check(phase, Path(fallback["command"]).name == "npx" and fallback["args"] == omp.NPM_ARGS)
    if not (Path("/usr/bin/curl").is_file() and shutil.which("python3", path=context.env["PATH"])):
        return None, fallback, blocked("runtime_unavailable")

    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, fallback, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == manifest["args"]
                       and get(context, phase, INSTALLED)[AGENT] is True)
    verify_elf(entry, context.architecture)
    context.check(phase, entry.stat().st_size == artifact["size"] and sha256(entry) == artifact["sha256"])
    version = subprocess.run([str(entry), "--version"], env=context.env, cwd=context.workspace,
                             capture_output=True, timeout=30)
    context.check(phase, version.returncode == 0 and version.stdout.strip() == f"omp/{omp.VERSION}".encode())

    # Keep the ELF header and file size valid so discovery must verify the digest.
    with entry.open("r+b") as binary:
        binary.seek(-1, 2)
        original = binary.read(1)
        try:
            binary.seek(-1, 2)
            binary.write(bytes([original[0] ^ 1]))
            binary.flush()
            context.rejection(phase, not get(context, phase, DEFAULTS)[AGENT]["command"]
                              and not get(context, phase, INSTALLED)[AGENT])
        finally:
            binary.seek(-1, 2)
            binary.write(original)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, fallback, PASSED


def initialize(context, phase, command, name, env):
    with platform_process(command, context.workspace, env, context.root / f"omp-{name}.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check(phase, hello["protocolVersion"] == 1 and hello["agentInfo"]["name"] == "omp"
                      and hello["agentInfo"]["version"] == omp.VERSION
                      and hello["agentCapabilities"]["loadSession"] is True
                      and any(method["id"] == "agent" for method in hello["authMethods"]))
        session, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
        context.check(phase, bool(session["sessionId"]))


def check_npm_fallback(context, fallback):
    if any(shutil.which(command, path=context.env["PATH"]) is None for command in ("npx", "node", "bun")):
        return blocked("runtime_unavailable")
    agent_dir = context.root / "omp-npm-agent"
    agent_dir.mkdir(mode=0o700)
    env = {**context.env, "PI_CODING_AGENT_DIR": str(agent_dir),
           "npm_config_cache": str(context.root / "omp-npm-cache"),
           "npm_config_fetch_retries": "0"}
    initialize(context, "installation", [fallback["command"], *fallback["args"]], "npm", env)
    return PASSED


def check_installed_arguments(context, entry):
    phase = "installation"
    context.request(phase, "/global/config", {
        "acp": {AGENT: {"command": str(entry), "args": ["acp", "--unreviewed"]}},
    }, method="PATCH")
    context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False)


class NativeModel:
    def __init__(self, history=(), *, hold=False):
        self.prompt = "OMP Linux fixture " + secrets.token_hex(16)
        self.reply = "OMP_NATIVE_" + secrets.token_hex(16)
        self.history = history
        self.hold = hold
        self.requests = 0
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
        if self.prompt not in users:
            return {"content": "OMP fixture"}, "stop"
        require(body["model"] == omp.MODEL and body.get("stream") is True,
                "wrong OMP model or streaming contract")
        require(all(prompt in users for prompt in self.history), "missing OMP session history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(40), "OMP cancellation did not release the fixture")
        return {"content": self.reply}, "stop"


def configure_native_home(context, server):
    directory = context.home / ".omp/agent"
    directory.mkdir(mode=0o700, parents=True)
    models = directory / "models.yml"
    with models.open("x", opener=private_file) as stream:
        json.dump({"providers": {"omp-fixture": {
            "api": "openai-completions", "apiKey": server.key,
            "baseUrl": f"http://127.0.0.1:{server.server_port}/v1",
            "models": [{"id": omp.MODEL, "name": "OMP fixture", "contextWindow": 32768,
                        "maxTokens": 1024}],
        }}}, stream)
    context.env["PI_CODING_AGENT_DIR"] = str(directory)


def private_file(path, flags):
    return os.open(path, flags, 0o600)


def configure_profile(context, phase, **mounts):
    defaults = {name: {"mode": "fixed", "value": list(mounts.get(name, ()))}
                for name in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query, *, grant=False):
    session = get(context, phase, "/session" + query, {"title": "OMP Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                                 True, method="PUT") is True)
    return session


def chat(context, session, prompt, *, full_access=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": full_access},
            "messages": [{"role": "user", "content": prompt}]}


def check_gates(context, query, server):
    capabilities = get(context, "session_model", "/acp-model-source/omp")["model_source_capabilities"]
    context.check("session_model", {"source": "cli_local", "status": "supported"} in capabilities)
    context.rejection("session_model", {
        "source": "session_model", "status": "unsupported", "reason": "unsupported_cli",
    } in capabilities)
    session = new_session(context, "session_model", query)
    reject(context, "session_model", f"/session/{session}/acp-model-source" + query,
           {"agent": AGENT, "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", method="PUT")

    stream = "/chat/stream" + query
    probe = server.probe = NativeModel()
    reject(context, "approval", stream, chat(context, session, probe.prompt, full_access=False),
           "requires a current full access grant for native tools")
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    value, audit = context.root / "omp-mcp-value", context.root / "omp-mcp-audit"
    value.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", value, audit) as mcp:
        configuration = context.workspace / ".vwacprc.json"
        configuration.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure_profile(context, "mounts", **{kind: [name]})
                session = new_session(context, "mounts", query, grant=True)
                reject(context, "mounts", stream, chat(context, session, probe.prompt), reason)
        finally:
            configuration.unlink()
            configure_profile(context, "mounts")
    context.check("approval", not audit.exists() and probe.requests == 0 and probe.failure is None
                  and get(context, "approval", "/permission" + query) == [])


def turn(context, phase, query, session, server, history=(), *, cancel=False):
    probe = server.probe = NativeModel(history, hold=cancel)
    route = "/chat/stream" + query
    body = chat(context, session, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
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
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return probe.prompt


def run(context):
    result = {phase: blocked("capability_unverified") for phase in PHASES}
    result["session_model"] = blocked("source_unverified")
    entry, fallback, result["installation"] = install(context)
    if entry is None:
        return result

    query = "?" + urlencode({"directory": str(context.workspace)})
    configure_profile(context, "launch")
    with model_server(omp.Handler, secrets.token_hex(24)) as server:
        server.probe = NativeModel()
        configure_native_home(context, server)
        initialize(context, "launch", [str(entry), "acp"], "native", context.env)
        result["installation"] = check_npm_fallback(context, fallback)
        context.start_gateway()
        check_gates(context, query, server)
        session = new_session(context, "launch", query, grant=True)
        first = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT
                       and summary["full_access"] is True)
        result["launch"] = PASSED
        second = turn(context, "continuation", query, session, server, [first])
        result["continuation"] = PASSED
        turn(context, "cancellation", query, session, server, [first, second], cancel=True)
        last = turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = PASSED

        context.start_gateway()
        context.check("recovery", get(context, "recovery", DEFAULTS)[AGENT]["command"] == str(entry))
        turn(context, "recovery", query, session, server, [first, second, last])
        result["recovery"] = PASSED
        check_installed_arguments(context, entry)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = PASSED
    return result
