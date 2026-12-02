"""Exercise the fixed Junie Linux native entry through the gateway."""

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
from verify_acp_integration import require
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import junie

AGENT = "junie"
PROFILE = "acp-junie"
INSTALL = "/desktop/acp-install/junie"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, body, reason, *, method=None):
    try:
        stream = context.request(phase, route, body, method=method)
    except GatewayError as error:
        rejected = error.status == 400 and reason in str(error)
    else:
        frames = events(stream)
        rejected = (any(row["type"] == "chat.error" and reason in str(row.get("error"))
                        for row in frames)
                    and all(row["type"] != "chat.done" for row in frames))
    context.rejection(phase, rejected)


def install(context):
    phase = "installation"
    manifest = json.loads((junie.PATCH / AGENT / "linux-artifacts.json").read_text())
    target = manifest["targets"][context.architecture]
    runtime = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
               / manifest["native_revision"])
    entry = runtime / manifest["entry"]
    context.check(phase, get(context, phase, INSTALL)["supported"] is True and not entry.exists())
    if not all(shutil.which(command, path=context.env["PATH"]) for command in ("curl", "python3")):
        return None, {"status": "blocked", "reason": "runtime_unavailable"}

    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None, {"status": "blocked", "reason": "artifact_unavailable"}
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(entry) and spec["args"] == ["--acp=true"])
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True and entry.is_file())

    verify_elf(entry, context.architecture)
    for name, expected in target["files"].items():
        context.check(phase, junie.digest(runtime / name) == expected)
    version = subprocess.run([str(entry), "--version"], env=context.env, cwd=context.workspace,
                             capture_output=True, timeout=30)
    context.effect(phase, version.returncode == 0 and junie.VERSION.encode() in version.stdout)

    # Alter an application input so this checks the whole tree, not just the launcher.
    config = entry.parent.parent / "lib/app/junie.cfg"
    original = config.read_bytes()
    try:
        config.write_bytes(original + b"\n")
        context.rejection(phase, get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry)
                          and not get(context, phase, INSTALLED)[AGENT])
        report = get(context, phase, INSTALL + "?report=true", method="POST")
        context.rejection(phase, report["success"] is False)
    finally:
        config.write_bytes(original)
    context.effect(phase, get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, {"status": "passed"}


class NativeModel:
    def __init__(self, prompts, *, hold=False):
        self.prompts = prompts
        self.hold = hold
        self.reply = "JUNIE_NATIVE_" + secrets.token_hex(16)
        self.requests = 0
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        require(body["model"] == junie.MODEL, "Junie selected an unexpected model")
        if body.get("stream"):
            users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
            require(all(prompt in users for prompt in self.prompts), "Junie lost native prompt history")
            self.requests += 1
            self.started.set()
            if self.hold:
                require(self.release.wait(40), "Junie cancellation did not release the fixture")
        return {"content": self.reply}, "stop"


def configure_native_home(context, server):
    # Exercise the stock CLI's own model profile under cli_local. The managed
    # launcher and the vendor login both need independent evidence.
    home = context.home / ".junie"
    models = home / "models"
    home.mkdir(mode=0o700)
    models.mkdir(mode=0o700)
    (home / "config.json").write_text(json.dumps({
        "model": "custom:fixture", "brave": False, "auto-update": False,
        "mcp-default-locations": False, "model-locations": [str(models)],
    }))
    with (models / "fixture.json").open("x", opener=private_file) as file:
        json.dump({"id": junie.MODEL, "apiType": "OpenAICompletion", "apiKey": server.key,
                   "baseUrl": f"http://127.0.0.1:{server.server_port}/v1/chat/completions",
                   "maxContextLength": 32768}, file)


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
    session = get(context, phase, "/session" + query, {"title": "Junie Linux acceptance"})["id"]
    if grant:
        context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                                 True, method="PUT") is True)
    return session


def chat(context, session, prompt, *, full_access=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": full_access},
            "messages": [{"role": "user", "content": prompt}]}


def check_gates(context, query, session, server):
    route = f"/session/{session}/acp-model-source" + query
    local = {"source": "cli_local"}
    managed = {"source": "session_model"}
    capabilities = get(context, "cli_local", "/acp-model-source/junie")["model_source_capabilities"]
    context.check("cli_local", {**local, "status": "supported"} in capabilities)
    context.check("session_model", {**managed, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    reject(context, "session_model", route, {"agent": AGENT, "selection": managed},
           "no verified entry point for the selected model source", method="PUT")
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": local}, method="PUT")
    context.check("cli_local", selected["selected_model"] == local)

    stream = "/chat/stream" + query
    probe = server.probe = NativeModel([])
    ungranted = new_session(context, "approval", query)
    reject(context, "approval", stream, chat(context, ungranted, "Policy probe", full_access=False),
           "requires a current full access grant for native tools")

    skill_root = context.workspace / ".shiju-harness/skills"
    skill = make_skill(skill_root, "selected")
    attachment, audit = context.root / "junie-mcp-value", context.root / "junie-mcp-audit"
    attachment.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", attachment, audit) as mcp:
        configuration = context.workspace / ".vwacprc.json"
        configuration.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure_profile(context, "mounts", **{kind: [name]})
                mounted = new_session(context, "mounts", query, grant=True)
                reject(context, "mounts", stream, chat(context, mounted, "Mount probe"), reason)
        finally:
            configuration.unlink()
            configure_profile(context, "mounts")
    context.check("mounts", not audit.exists() and probe.requests == 0 and probe.failure is None)


def turn(context, phase, query, session, server, history=(), *, cancel=False):
    prompt = "Junie Linux turn " + secrets.token_hex(16)
    probe = server.probe = NativeModel([*history, prompt], hold=cancel)
    route = "/chat/stream" + query
    body = chat(context, session, prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as executor:
            future = executor.submit(context.request, phase, route, body,
                                     extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                frames = events(future.result(timeout=15))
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
    context.check(phase, probe.requests > 0 and probe.failure is None)
    return prompt


def run(context):
    result = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    result["session_model"]["reason"] = "source_unverified"
    entry, result["installation"] = install(context)
    if entry is None:
        return result

    query = "?" + urlencode({"directory": str(context.workspace)})
    configure_profile(context, "launch")
    session = new_session(context, "launch", query, grant=True)
    with model_server(junie.Handler, secrets.token_hex(24)) as server:
        configure_native_home(context, server)
        check_gates(context, query, session, server)
        first = turn(context, "cli_local", query, session, server)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT
                       and summary["full_access"] is True)
        result["launch"] = {"status": "passed"}
        second = turn(context, "continuation", query, session, server, [first])
        result["continuation"] = {"status": "passed"}
        turn(context, "cancellation", query, session, server, [first, second], cancel=True)
        last = turn(context, "cancellation", query, session, server, [first, second])
        result["cancellation"] = {"status": "passed"}

        context.start_gateway()
        context.check("recovery", get(context, "recovery", DEFAULTS)[AGENT]["command"] == str(entry))
        turn(context, "recovery", query, session, server, [first, second, last])
        result["recovery"] = {"status": "passed"}

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
