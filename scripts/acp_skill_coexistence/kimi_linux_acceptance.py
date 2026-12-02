"""Verify the pinned Kimi CLI through the gateway and probe the isolated managed candidate."""

import base64
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import ROOT, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import kimi

AGENT = "kimi"
PROFILE = "acp-kimi"
ASSETS = ROOT / "patches/acp-model-source/kimi"
INSTALL = "/desktop/acp-install/kimi"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
PASSED = {"status": "passed"}


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, body=None, *, method=None):
    return json.loads(context.request(phase, route, body, method))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def rejected(context, phase, route, body, reason, *, method=None):
    try:
        rows = events(context.request(phase, route, body, method))
    except GatewayError as error:
        observed = error.status == 400 and reason in str(error)
    else:
        observed = (any(row["type"] == "chat.error" and reason in str(row.get("error")) for row in rows)
                    and all(row["type"] != "chat.done" for row in rows))
    context.rejection(phase, observed)


def native_pids(entry):
    pids = set()
    for path in Path("/proc").glob("[0-9]*/exe"):
        try:
            # Kimi rewrites its process title. The kernel executable link remains stable.
            if path.readlink() == entry:
                pids.add(int(path.parent.name))
        except OSError:
            continue
    return pids


def install(context):
    phase = "installation"
    manifest = json.loads((ASSETS / "linux.json").read_text())
    target = manifest["targets"][context.architecture]
    runtime = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
               / f'kimi-{manifest["version"]}-linux-cli-{context.architecture}')
    entry = runtime / "kimi"
    context.check(phase, not runtime.exists())
    context.check(phase, not get(context, phase, INSTALLED).get(AGENT, False))
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    if not all(os.access(path, os.X_OK) for path in ("/usr/bin/python3", "/usr/bin/curl", "/usr/bin/zstd")):
        return None, blocked("runtime_unavailable")
    if not os.access(target["interpreter"], os.X_OK):
        return None, blocked("runtime_unavailable")

    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt.get("success") is not True:
            return None, {"status": "failed"}
        discovered = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, discovered["command"] == str(entry) and discovered["args"] == manifest["args"])
        context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)

    verify_elf(entry, context.architecture)
    context.check(phase, sha256(entry) == target["sha256"])
    version = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                             capture_output=True, timeout=15, check=True).stdout.decode().strip()
    context.check(phase, version == manifest["version"])

    # Exercise rediscovery with an invalid owned executable while keeping the fixture bytes.
    saved = runtime / "original"
    entry.rename(saved)
    try:
        entry.write_bytes(b"invalid Kimi executable")
        entry.chmod(0o700)
        context.rejection(phase, not get(context, phase, INSTALLED)[AGENT]
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
        context.rejection(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is False)
    finally:
        saved.replace(entry)
    context.effect(phase, get(context, phase, INSTALL + "?report=true", method="POST")["success"] is True
                   and get(context, phase, DEFAULTS)[AGENT]["command"] == str(entry))
    return entry, PASSED


def profile(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    get(context, phase, "/global/config", {"workspace_dir": str(context.workspace), "agents": {
        PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT}, "defaults": defaults},
    }}, method="PATCH")


def grant(context, phase, query, session, enabled):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                             enabled, method="PUT") is enabled)


def new_session(context, phase, query, *, full_access=False):
    session = get(context, phase, "/session" + query, {"title": "Kimi Linux acceptance"})["id"]
    if full_access:
        grant(context, phase, query, session, True)
    return session


def body(context, session, prompt):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": prompt}]}


def guard_gateway(context, query, session, mcp, skill):
    capabilities = get(context, "session_model", "/acp-model-source/kimi")["model_source_capabilities"]
    context.check("session_model", {"source": "session_model", "status": "unsupported",
                                    "reason": "unsupported_cli"} in capabilities)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)
    source = f"/session/{session}/acp-model-source" + query
    rejected(context, "session_model", source, {"agent": AGENT, "selection": {"source": "session_model"}},
             "no verified entry point for the selected model source", method="PUT")
    selection = get(context, "cli_local", source, {"agent": AGENT, "selection": {"source": "cli_local"}}, method="PUT")
    context.check("cli_local", selection["selected_model"] == {"source": "cli_local"})

    route = "/chat/stream" + query
    sample = body(context, session, "Check missing project access.")
    rejected(context, "approval", route, sample, "requires a current full access grant for native tools")
    grant(context, "approval", query, session, True)
    outside = {**sample, "options": {**sample["options"], "cwd": str(context.root)}}
    rejected(context, "approval", route, outside, "ACP cwd does not match the host session workspace")

    config = context.workspace / ".vwacprc.json"
    config.write_text(json.dumps({"mcpServers": [mcp]}))
    try:
        for kind, name, reason in (
            ("skills", skill, "no verified Linux skill directory mount"),
            ("mcp", mcp["name"], "no verified Linux session MCP launch"),
        ):
            profile(context, "mounts", **{kind: [name]})
            mounted = new_session(context, "mounts", query, full_access=True)
            rejected(context, "mounts", route, body(context, mounted, "Check mounted resources."), reason)
    finally:
        config.unlink()
        profile(context, "mounts")


def write_model_config(home, server, key_env, skill_root=None):
    home.mkdir(mode=0o700)
    extra = "" if skill_root is None else f"extra_skill_dirs = [{json.dumps(str(skill_root))}]\n"
    settings = (
        'default_model = "fixture"\ntelemetry = false\n' + extra
        + '[providers.fixture]\ntype = "openai"\n'
        f'base_url = "http://127.0.0.1:{server.server_port}/v1"\napi_key_env = "{key_env}"\n'
        f'[models.fixture]\nprovider = "fixture"\nmodel = "{kimi.MODEL}"\n'
        'max_context_size = 100000\nmax_output_size = 1024\ncapabilities = ["tool_use"]\n'
    )
    path = home / "config.toml"
    path.touch(mode=0o600, exist_ok=False)
    path.write_text(settings)


class ChatProbe:
    def __init__(self, entry, previous=None, *, foreign=None, pause=False):
        self.entry = entry
        self.prompt = "Kimi Linux fixture " + secrets.token_hex(12)
        self.answer = "KIMI_DONE_" + secrets.token_hex(12)
        self.previous = previous
        self.foreign = foreign
        self.pause = pause
        self.started = Event()
        self.release = Event()
        self.requests = 0
        self.failure = None

    def response(self, payload):
        require(payload["model"] == kimi.MODEL, "unexpected native Kimi model")
        messages = payload["messages"]
        current = any(row["role"] == "user" and self.prompt in json.dumps(row["content"]) for row in messages)
        if not current:
            return {"content": "Kimi fixture"}, "stop"
        require(payload.get("stream") is True and native_pids(self.entry), "no fixed Kimi streaming child")
        if self.previous:
            require(any(row["role"] == "assistant" and self.previous in json.dumps(row["content"])
                        for row in messages), "Kimi omitted the preceding assistant turn")
        if self.foreign:
            require(self.foreign not in json.dumps(messages), "Kimi history crossed session boundaries")
        self.requests += 1
        self.started.set()
        if self.pause:
            self.release.wait(20)
        return {"content": self.answer}, "stop"


def chat(context, phase, query, session, server, probe, *, cancel=False, read_access=False):
    server.probe = probe
    route = "/chat/stream" + query
    request = body(context, session, probe.prompt)
    if probe.pause:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, request,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                if cancel:
                    stop = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                    context.check(phase, stop["cancelled"] is True)
                if read_access:
                    options = get(context, phase, f"/session/{session}/acp-options" + query)
                    access = options.get("access_status") or {}
                    context.effect("approval", options["connected"] is True and access.get("requested") is True
                                   and access.get("backend") == AGENT and access.get("version") == kimi.VERSION
                                   and access.get("support") == "partial")
            finally:
                probe.release.set()
            rows = events(pending.result(timeout=20))
    else:
        rows = events(context.request(phase, route, request))
    if cancel:
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
    else:
        answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        context.effect(phase, probe.answer in answer and sum(row["type"] == "chat.done" for row in rows) == 1
                       and all(row["type"] != "chat.error" for row in rows))
    context.check(phase, probe.failure is None and probe.requests == 1)
    return probe.answer


def candidate_command(context):
    manifest = json.loads((ASSETS / "linux-managed-process.json").read_text())
    tools = [shutil.which(name, path=context.env["PATH"]) for name in ("node", "npm", "patch", "curl")]
    if not all(tools):
        return None
    node, npm, patch, curl = tools
    version = subprocess.run([node, "--version"], env=context.env, capture_output=True,
                             timeout=10, check=True).stdout.decode().strip()
    matched = re.fullmatch(r"v(\d+)\.(\d+)\.(\d+)", version)
    minimum = tuple(map(int, manifest["node"].removeprefix(">=").split(".")))
    if not matched or tuple(map(int, matched.groups())) < minimum:
        return None

    stage = context.root / "kimi-managed-candidate"
    stage.mkdir(mode=0o700)
    archive = stage / "kimi.tgz"
    subprocess.run([curl, "--disable", "--fail", "--silent", "--show-error", "--location",
                    "--proto", "=https", "--proto-redir", "=https", "--max-time", "120",
                    "--output", str(archive), manifest["tarball"]], env=context.env, check=True)
    integrity = base64.b64encode(hashlib.sha512(archive.read_bytes()).digest()).decode("ascii")
    context.check("session_model", "sha512-" + integrity == manifest["integrity"])

    subprocess.run([npm, "install", "--ignore-scripts", "--omit=optional", "--no-audit", "--no-fund",
                    "--registry=https://registry.npmjs.org/", str(archive)], cwd=stage, env=context.env,
                   capture_output=True, check=True, timeout=120)
    package = stage / "node_modules" / manifest["package"]
    entry = package / manifest["entry"]
    patch_file = ASSETS / manifest["patch"]
    context.check("session_model", sha256(entry) == manifest["source_sha256"]
                  and sha256(patch_file) == manifest["patch_sha256"])
    subprocess.run([patch, "--batch", "--forward", "--fuzz=0", "-p1", "-i", str(patch_file)],
                   cwd=package, env=context.env, capture_output=True, check=True, timeout=15)
    context.check("session_model", sha256(entry) == manifest["patched_sha256"])
    return [node, str(entry), *manifest["args"]]


def candidate_turn(context, peer, server, session, probe, decision=None):
    server.probe = probe
    calls = []

    def on_frame(frame):
        if frame.get("method") != "session/request_permission":
            return
        params = frame["params"]
        call = params["toolCall"]
        context.check("approval", not calls and decision is not None and params["sessionId"] == session
                      and probe.approves(call | {"arguments": call.get("rawInput")}))
        options = {item["kind"]: item["optionId"] for item in params["options"]}
        context.check("approval", decision in options)
        calls.append(call["toolCallId"])
        reply = {"jsonrpc": "2.0", "id": frame["id"], "result": {
            "outcome": {"outcome": "selected", "optionId": options[decision]},
        }}
        peer.child.stdin.write(json.dumps(reply) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": "Read the fixture resources."}],
    }, on_frame)
    expected = {"native", "native_read"}
    if probe.mounted:
        expected.update(("selected", "selected_read", "mcp"))
    context.check("mounts", probe.failure is None and probe.completed.keys() == expected
                  and probe.requests == len(expected) + 1)
    context.check("approval", len(calls) == int(decision is not None))
    context.effect("mounts", result["stopReason"] == "end_turn"
                   and "COEXISTENCE_DONE" in "".join(text_updates(frames)))


def candidate(context, command, server, mcp, audit, fixtures):
    view = context.root / "shiju-session-skills-kimi"
    view.mkdir(mode=0o700)
    selected = fixtures["skills"]["selected"]
    (view / selected["name"]).symlink_to(selected["path"], target_is_directory=True)
    home = context.home / "kimi-candidate"
    write_model_config(home, server, "VW_KIMI_RELAY_TOKEN", view)
    env = dict(context.env, KIMI_CODE_HOME=str(home), VW_KIMI_RELAY_TOKEN=server.key,
               VW_ACP_LAUNCH_REFERENCE="kimi-linux-candidate")
    env.pop("KIMI_FIXTURE_API_KEY", None)

    # Observe leakage by presence only and never write the environment or values.
    script = context.root / "mcp-check-environment.py"
    script.write_text(
        "import os, sys\n"
        "if any(key in os.environ for key in ('VW_ACP_LAUNCH_REFERENCE', 'VW_KIMI_RELAY_TOKEN')):\n"
        "    raise SystemExit('private Kimi environment leaked')\n"
        "os.execv(sys.executable, [sys.executable, *sys.argv[1:]])\n"
    )
    scoped = {**mcp, "args": [str(script), *mcp["args"]]}
    initialize = {"protocolVersion": 1, "clientCapabilities": {}}
    base = {"cwd": str(context.workspace), "mcpServers": []}
    with platform_process(command, context.workspace, env, context.root / "kimi-candidate.log") as peer:
        hello, _ = peer.call("initialize", initialize)
        proc = Path("/proc") / str(peer.child.pid)
        context.check("session_model", (proc / "exe").resolve() == Path(command[0]).resolve()
                      and peer.child.args == command
                      and hello["protocolVersion"] == 1 and hello["agentInfo"]["version"] == kimi.VERSION)
        for decision in ("allow_once", "reject_once"):
            new, _ = peer.call("session/new", {**base, "mcpServers": [scoped]})
            mode = next(option["currentValue"] for option in new["configOptions"] if option["id"] == "mode")
            context.check("approval", mode == "default")
            candidate_turn(context, peer, server, new["sessionId"], kimi.Probe(fixtures, True, decision == "reject_once"),
                           decision)
            observed = audit.read_text().splitlines() == ["stdio"]
            if decision == "allow_once":
                context.effect("approval", observed)
            else:
                context.rejection("approval", observed)

    # Relaunch with a clean mount view and verify both resource types are gone.
    (view / selected["name"]).unlink()
    with platform_process(command, context.workspace, env, context.root / "kimi-candidate-unmounted.log") as peer:
        peer.call("initialize", initialize)
        new, _ = peer.call("session/new", base)
        candidate_turn(context, peer, server, new["sessionId"], kimi.Probe(fixtures, False, False))
    context.check("mounts", audit.read_text().splitlines() == ["stdio"])


def run(context):
    result = {phase: blocked("capability_unverified") for phase in PHASES}
    result["session_model"] = blocked("source_unverified")
    entry, result["installation"] = install(context)
    if entry is None:
        return result

    query = "?" + urlencode({"directory": str(context.workspace)})
    fixtures = {"skills": {
        "native": make_skill(context.workspace / kimi.NATIVE_DIR, "native"),
        "selected": make_skill(context.root / "skill-sources", "selected"),
        "unselected": make_skill(context.root / "skill-sources", "unselected"),
    }, "mcp": secrets.token_hex(24)}
    published = make_skill(context.workspace / ".shiju-harness/skills", "published")
    attachment, audit = context.root / "kimi-mcp-value", context.root / "kimi-mcp-audit"
    attachment.write_text(fixtures["mcp"])

    server_key = secrets.token_hex(24)
    with model_server(kimi.Handler, server_key) as server, context.mcp_server("stdio", attachment, audit) as mcp:
        home = context.home / "kimi-native"
        write_model_config(home, server, "KIMI_FIXTURE_API_KEY")
        context.env.update(KIMI_CODE_HOME=str(home), KIMI_FIXTURE_API_KEY=server_key,
                           KIMI_DISABLE_TELEMETRY="1", KIMI_CODE_NO_AUTO_UPDATE="1")
        context.start_gateway()
        profile(context, "launch")
        session = new_session(context, "launch", query)
        server.probe = ChatProbe(entry)
        guard_gateway(context, query, session, mcp, published["name"])
        context.check("approval", server.probe.requests == 0 and not native_pids(entry) and not audit.exists())

        previous = chat(context, "cli_local", query, session, server, ChatProbe(entry, pause=True), read_access=True)
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        context.effect("launch", summary["agent_binding"]["acp_agent"] == AGENT
                       and summary["agent_binding"]["agent"] == PROFILE and summary["full_access"] is True)
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        result["launch"] = PASSED

        previous = chat(context, "continuation", query, session, server, ChatProbe(entry, previous))
        other = new_session(context, "continuation", query, full_access=True)
        chat(context, "continuation", query, other, server, ChatProbe(entry, foreign=previous))
        chat(context, "cancellation", query, session, server, ChatProbe(entry, previous, pause=True), cancel=True)
        previous = chat(context, "cancellation", query, session, server, ChatProbe(entry, previous))

        context.start_gateway()
        context.check("recovery", not native_pids(entry))
        options = get(context, "recovery", f"/session/{session}/acp-options" + query)
        context.check("recovery", options["selected_model"] == {"source": "cli_local"})
        chat(context, "recovery", query, session, server, ChatProbe(entry, previous))
        for phase in ("continuation", "cancellation", "recovery"):
            result[phase] = PASSED

        grant(context, "approval", query, session, False)
        rejected(context, "approval", "/chat/stream" + query,
                 body(context, session, "Check revoked project access."),
                 "requires a current full access grant for native tools")
        command = candidate_command(context)
        if command:
            candidate(context, command, server, mcp, audit, fixtures)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not native_pids(entry))
    result["cleanup"] = PASSED
    return result
