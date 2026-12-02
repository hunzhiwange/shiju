"""Exercise the fixed VT Code Linux CLI and its production capability gates."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import require
from verify_acp_linux_backend import PHASES, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import vtcode

AGENT = "vtcode"
PROFILE = "acp-vtcode"
INSTALL = "/desktop/acp-install/vtcode"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
GATES = {
    "session_model": "source_unverified",
    "mounts": "capability_unverified",
    "approval": "capability_unverified",
}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def reject(context, phase, route, body, reason, *, method=None):
    try:
        stream = context.request(phase, route, body, method=method)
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
    patches = vtcode.ROOT / "patches/acp-model-source/vtcode"
    manifest = json.loads((patches / "linux.json").read_text())
    target = manifest["targets"][context.architecture]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    entry = runtime / manifest["directory"] / manifest["bin"]
    context.check(phase, manifest["version"] == vtcode.VERSION)
    for patch in manifest["managed_source_candidate"]["patches_in_order"]:
        context.check(phase, vtcode.checksum(patches / patch["file"]) == patch["sha256"])
    context.check(phase, not entry.exists() and not get(context, phase, INSTALLED)[AGENT])
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    for _ in range(2):
        if not get(context, phase, INSTALL + "?report=true", method="POST")["success"]:
            return None
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == manifest["args"]
                       and spec["env"] == manifest["env"]
                       and get(context, phase, INSTALLED)[AGENT] is True)
    verify_elf(entry, context.architecture)
    context.check(phase, vtcode.checksum(entry) == target["executable_sha256"])

    # Preserve the ELF header and mode so this exercises digest validation.
    with entry.open("r+b") as binary:
        binary.seek(-1, os.SEEK_END)
        original = binary.read(1)
        binary.seek(-1, os.SEEK_END)
        binary.write(bytes([original[0] ^ 1]))
        binary.flush()
        try:
            context.rejection(phase, not get(context, phase, INSTALLED)[AGENT]
                              and get(context, phase, DEFAULTS)[AGENT]["command"] != str(entry))
        finally:
            binary.seek(-1, os.SEEK_END)
            binary.write(original)
    context.effect(phase, get(context, phase, INSTALLED)[AGENT] is True)
    return entry


def configure_profile(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query, *, grant=False):
    session = get(context, phase, "/session" + query, {"title": "VT Code Linux acceptance"})["id"]
    if grant:
        full_access(context, phase, query, session, True)
    return session


def full_access(context, phase, query, session, enabled):
    context.check(phase, get(context, phase, f"/session/{session}/full-access" + query,
                             enabled, method="PUT") is enabled)


def chat(context, session, prompt, *, granted=True):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace), "full_access": granted},
            "messages": [{"role": "user", "content": prompt}]}


def check_gates(context, query):
    phase = "session_model"
    session = new_session(context, phase, query)
    sources = get(context, phase, "/acp-model-source/vtcode")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in sources)
    context.rejection(phase, {"source": phase, "status": "unsupported",
                              "reason": "unsupported_cli"} in sources)
    reject(context, phase, f"/session/{session}/acp-model-source" + query,
           {"agent": AGENT, "selection": {"source": phase}},
           "no verified entry point for the selected model source", method="PUT")
    reject(context, "approval", "/chat/stream" + query,
           chat(context, session, "Check access policy.", granted=False),
           "requires a current full access grant for native tools")

    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    attachment, audit = context.root / "vtcode-mcp-value", context.root / "vtcode-mcp-audit"
    attachment.write_text(secrets.token_hex(24))
    with context.mcp_server("stdio", attachment, audit) as mcp:
        config = context.workspace / ".vwacprc.json"
        config.write_text(json.dumps({"mcpServers": [mcp]}))
        try:
            for kind, name, reason in (
                ("skills", skill["name"], "no verified Linux skill directory mount"),
                ("mcp", mcp["name"], "no verified Linux session MCP launch"),
            ):
                configure_profile(context, "mounts", **{kind: [name]})
                mounted = new_session(context, "mounts", query, grant=True)
                reject(context, "mounts", "/chat/stream" + query,
                       chat(context, mounted, "Check mount policy."), reason)
        finally:
            config.unlink()
            configure_profile(context, "mounts")
    context.check("mounts", not audit.exists())


def running(entry):
    for path in Path("/proc").glob("[0-9]*/exe"):
        try:
            if path.readlink() == entry:
                return True
        except OSError:
            continue
    return False


class NativeProbe:
    def __init__(self, entry, history=(), *, hold=False):
        self.entry = entry
        self.history = history
        self.prompt = "VT Code Linux fixture " + secrets.token_hex(16)
        self.reply = "VTCODE_NATIVE_" + secrets.token_hex(16)
        self.failure = None
        self.received = 0
        self.requests = 0
        self.started, self.release = Event(), Event()
        self.hold = hold

    def response(self, body):
        self.received += 1
        users = json.dumps([row["content"] for row in body["messages"] if row["role"] == "user"])
        if self.prompt not in users:
            return {"content": "VT Code fixture"}, "stop"
        require(body["model"] == vtcode.MODEL and running(self.entry),
                "the fixed VT Code CLI did not request the fixture model")
        require(all(prompt in users for prompt in self.history), "VT Code omitted session history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(30), "VT Code cancellation did not release the model fixture")
        return {"content": self.reply}, "stop"


def turn(context, phase, query, session, server, entry, history=(), *, cancel=False):
    probe = server.probe = NativeProbe(entry, history, hold=cancel)
    route, body = "/chat/stream" + query, chat(context, session, probe.prompt)
    if cancel:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(20))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {},
                              method="POST")
                context.check(phase, receipt["cancelled"] is True)
                frames = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in frames) == 1
                       and all(row["type"] != "chat.done" for row in frames))
    else:
        frames = events(context.request(phase, route, body))
        reply = "".join(row["delta"] for row in frames if row["type"] == "chat.delta")
        context.effect(phase, probe.reply in reply
                       and sum(row["type"] == "chat.done" for row in frames) == 1
                       and all(row["type"] != "chat.error" for row in frames))
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return probe.prompt


def configure_model(context, server):
    context.env["ACP_COEXISTENCE_KEY"] = server.key
    (context.home / "vtcode.toml").write_text(f"""[agent]
provider = "local-provider"
default_model = "{vtcode.MODEL}"
reasoning_effort = "none"
[[custom_providers]]
name = "local-provider"
display_name = "Private model fixture"
base_url = "http://127.0.0.1:{server.server_port}/v1"
api_key_env = "ACP_COEXISTENCE_KEY"
model = "{vtcode.MODEL}"
models = ["{vtcode.MODEL}"]
api_format = "openai-chat"
supports_tools = true
""")


def run(context):
    result = {phase: {"status": "blocked", "reason": GATES.get(phase, "capability_unverified")}
              for phase in PHASES}
    entry = install(context)
    if entry is None:
        result["installation"]["reason"] = "artifact_unavailable"
        return result
    passed = {"status": "passed"}
    result["installation"] = passed
    query = "?" + urlencode({"directory": str(context.workspace)})

    with model_server(vtcode.Handler, secrets.token_hex(24)) as server:
        configure_model(context, server)
        context.start_gateway()
        configure_profile(context, "launch")
        server.probe = NativeProbe(entry)
        check_gates(context, query)
        context.check("approval", server.probe.received == 0 and server.probe.failure is None)
        session = new_session(context, "launch", query, grant=True)
        first = turn(context, "cli_local", query, session, server, entry)
        options = get(context, "cli_local", f"/session/{session}/acp-options" + query)
        context.check("cli_local", options["selected_model"] == {"source": "cli_local"})
        result["cli_local"] = {"status": "passed", "upstream": "loopback"}
        summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
        binding = summary["agent_binding"]
        context.effect("launch", binding["agent"] == PROFILE and binding["acp_agent"] == AGENT)
        result["launch"] = passed
        second = turn(context, "continuation", query, session, server, entry, [first])
        result["continuation"] = passed
        turn(context, "cancellation", query, session, server, entry, cancel=True)
        last = turn(context, "cancellation", query, session, server, entry, [first, second])
        result["cancellation"] = passed
        context.start_gateway()
        context.check("recovery", not running(entry))
        turn(context, "recovery", query, session, server, entry, [first, second, last])
        result["recovery"] = passed
        full_access(context, "approval", query, session, False)
        server.probe = NativeProbe(entry)
        reject(context, "approval", "/chat/stream" + query,
               chat(context, session, "Check revoked access.", granted=False),
               "requires a current full access grant for native tools")
        context.check("approval", server.probe.received == 0 and server.probe.failure is None)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed and not running(entry))
    result["cleanup"] = passed
    return result
