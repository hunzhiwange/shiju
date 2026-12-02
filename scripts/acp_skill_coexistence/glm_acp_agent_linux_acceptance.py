"""Exercise the installed GLM Linux artifact through the production gateway."""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import secrets
import shutil
import subprocess
from threading import Event
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process, require
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_linux_model_mounts import CATALOG, STDIO, review_policy, select_profile
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import (
    AGENT_PROFILE, PROVIDER, glm_skill_revision, interactive_turn, make_skill, model_server,
)

from . import glm_acp_agent as glm

REVISION = f"{glm.AGENT}-{glm.VERSION}-model-source-v5"
INSTALL = "/desktop/acp-install/" + glm.AGENT
DEFAULTS = "/global/config/acp/defaults"
MODEL_ID = f"{PROVIDER}/{glm.MODEL}"
PASSED = {"status": "passed"}


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def completed(context, phase, stream, reply):
    rows = events(stream)
    kinds = [row["type"] for row in rows]
    answer = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
    context.effect(phase, kinds.count("chat.done") == 1 and "chat.error" not in kinds and reply in answer)


def source_supported(context, phase, source):
    capabilities = get(context, phase, "/acp-model-source/" + glm.AGENT)["model_source_capabilities"]
    return {"source": source, "status": "supported"} in capabilities


def install(context, node):
    phase = "installation"
    contracts = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"
    contract = json.loads(contracts.read_text())[glm.AGENT]
    patches = ROOT / "patches/acp-model-source" / glm.AGENT
    overlays = {}
    for name in ("linux-host-mcp", "linux-session-model"):
        overlay = json.loads((patches / (name + ".json")).read_text())
        patch = (patches / f"{glm.AGENT}-{glm.VERSION}-{name}.patch").read_bytes()
        context.check(phase, hashlib.sha256(patch.replace(b"\r\n", b"\n")).hexdigest()
                      == overlay["patch_sha256"])
        overlays[name] = overlay["files"]
    # v4 and v5 replace the same base patch files. v5 must win discovery.
    helper_name = "dist/tools/session-mcp-client.js"
    files = {**contract["files"], **overlays["linux-host-mcp"]}
    context.check(phase, files[helper_name] != overlays["linux-session-model"][helper_name])
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / REVISION
    package = runtime / "node_modules" / glm.AGENT
    entry = package / contract["bin"]
    context.check(phase, contract["version"] == glm.VERSION and not runtime.exists())
    context.rejection(phase, not source_supported(context, phase, "session_model"))
    if not get(context, phase, INSTALL)["supported"]:
        return None, blocked("gateway_route_unavailable")
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if not receipt.get("success"):
            return None, blocked("artifact_unavailable")
        spec = get(context, phase, DEFAULTS)[glm.AGENT]
        context.effect(phase, spec["command"] == str(entry) and spec["args"] == [])
    lock = json.loads((runtime / "package-lock.json").read_text())["packages"]["node_modules/" + glm.AGENT]
    context.check(phase, (lock["version"], lock["integrity"]) == (glm.VERSION, contract["integrity"]))
    for name, digest in files.items():
        path = package / name
        context.check(phase, path.resolve(strict=True) == path and sha256(path) == digest)
    helper = package / helper_name
    original = helper.read_bytes()
    try:
        helper.write_bytes(b"invalid GLM MCP helper")
        context.rejection(phase, not get(context, phase, DEFAULTS)[glm.AGENT]["command"])
        context.rejection(phase, not source_supported(context, phase, "session_model"))
    finally:
        helper.write_bytes(original)
    context.effect(phase, get(context, phase, DEFAULTS)[glm.AGENT]["command"] == str(entry))
    version = subprocess.run([node, "--version"], env=context.env, capture_output=True,
                             text=True, check=True, timeout=15).stdout.strip()
    print(json.dumps({"version": glm.VERSION, "revision": REVISION, "node": version,
                      "node_sha256": sha256(Path(node)), "integrity": contract["integrity"], "files": files}))
    return str(entry), PASSED


class ChatProbe:
    def __init__(self, previous=None, *, foreign=None, hold=False):
        self.prompt = "GLM fixture " + secrets.token_hex(16)
        self.reply = "GLM_ACK_" + secrets.token_hex(16)
        self.previous = previous
        self.foreign = foreign
        self.hold = hold
        self.requests = 0
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        messages = body["messages"]
        tools = {row["function"]["name"] for row in body.get("tools", [])}
        if "read_file" not in tools or not any(
            row["role"] == "user" and self.prompt in json.dumps(row["content"]) for row in messages
        ):
            # Gateway title generation is independent of the ACP turn.
            return {"content": "GLM fixture"}, "stop"
        require(body["model"] == glm.MODEL and body.get("stream") is True,
                "unexpected GLM model or non-streaming request")
        history = [json.dumps(row["content"]) for row in messages if row["role"] == "assistant"]
        if self.previous:
            require(any(self.previous in row for row in history), "missing GLM continuation history")
        if self.foreign:
            require(self.foreign not in json.dumps(messages), "GLM history crossed sessions")
        self.requests += 1
        self.started.set()
        if self.hold:
            self.release.wait(25)
        return {"content": self.reply}, "stop"


def turn(context, phase, query, body, server, previous=None, *, foreign=None, cancel=False):
    probe = server.probe = ChatProbe(previous, foreign=foreign, hold=cancel)
    body = {**body, "messages": [{"role": "user", "content": probe.prompt}]}
    route = "/chat/stream" + query
    if not cancel:
        completed(context, phase, context.request(phase, route, body), probe.reply)
    else:
        request_id = secrets.token_hex(16)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(context.request, phase, route, body,
                                  extra_headers={"X-VW-Stream-Request-ID": request_id})
            try:
                context.check(phase, probe.started.wait(15))
                receipt = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, receipt["cancelled"] is True)
                rows = events(pending.result(timeout=15))
            finally:
                probe.release.set()
        context.effect(phase, sum(row["type"] == "chat.error" and row.get("error") == "cancelled"
                                  for row in rows) == 1 and all(row["type"] != "chat.done" for row in rows))
    context.check(phase, probe.requests == 1 and probe.failure is None)
    return probe.reply


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "GLM Linux acceptance"})


def body_for(context, session, source):
    body = {"session_id": session, "agent": AGENT_PROFILE, "acp_model_source": source,
            "options": {"cwd": str(context.workspace), "full_access": False}}
    if source == "session_model":
        body["model"] = MODEL_ID
    return body


def check_selection(context, phase, options, source):
    selected = {"source": source}
    if source == "session_model":
        selected.update(model=MODEL_ID, provider_id=PROVIDER)
    context.check(phase, options["acp_model_source"] == source and options["selected_model"] == selected)


def select_source(context, phase, query, session, selection):
    return get(context, phase, f"/session/{session}/acp-model-source" + query,
               {"agent": glm.AGENT, "selection": selection}, method="PUT")


def reject_selection(context, phase, query, session, selection, reason):
    try:
        select_source(context, phase, query, session, selection)
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and reason in str(error))
    else:
        context.rejection(phase, False)


def lifecycle(context, query, source, server):
    session = new_session(context, source, query)["id"]
    context.check(source, source_supported(context, source, source))
    selection = {"source": source}
    if source == "session_model":
        reject_selection(context, source, query, session,
                         {"source": source, "model": MODEL_ID, "provider_id": "foreign-provider"},
                         "Provider identity mismatch")
        selection["model"] = MODEL_ID
    check_selection(context, source, select_source(context, source, query, session, selection), source)
    route = f"/session/{session}"
    body = body_for(context, session, source)
    previous = turn(context, source, query, body, server)
    summary = get(context, "launch", route + "/ui/summary" + query)
    binding = summary["agent_binding"]
    context.effect("launch", binding["agent"] == AGENT_PROFILE and binding["acp_agent"] == glm.AGENT
                   and summary["full_access"] is False)
    other_source = "session_model" if source == "cli_local" else "cli_local"
    reject_selection(context, source, query, session, {"source": other_source}, "requires a new session")

    previous = turn(context, "continuation", query, body, server, previous)
    other = new_session(context, "continuation", query)["id"]
    turn(context, "continuation", query, body_for(context, other, source), server, foreign=previous)
    turn(context, "cancellation", query, body, server, previous, cancel=True)
    previous = turn(context, "cancellation", query, body, server, previous)
    context.start_gateway()
    options = get(context, "recovery", route + "/acp-options" + query)
    check_selection(context, "recovery", options, source)
    turn(context, "recovery", query, body, server, previous)


def mount_turn(context, phase, query, session, model, fixtures, *,
               mounted, skill_only=False, restored=False, rejected=False):
    probe = model.probe = glm.Probe(fixtures, mounted, rejected, skill_only=skill_only, restored=restored)
    body = body_for(context, session, "session_model")
    body["messages"] = [{"role": "user", "content": "Read the selected fixture resources."}]
    stream, approvals, native, _ = interactive_turn(context.gateway_url, query, body, probe, rejected)
    completed(context, phase, stream, "GLM skill coexistence fixture finished")
    expected = {"native", "native_read"}
    if mounted:
        expected.update(("selected", "selected_read"))
        if not skill_only:
            expected.add("mcp")
    context.check(phase, not probe.failure and probe.requests == len(expected) + 1
                  and set(probe.completed) == expected and len(set(probe.completed.values())) == len(expected)
                  and not native)
    options = get(context, phase, f"/session/{session}/acp-options" + query)
    check_selection(context, phase, options, "session_model")
    return approvals


def mounts_and_approval(context, query, model, review_file, token):
    sources = context.workspace / ".shiju-harness/skills"
    fixtures = {"skills": {"native": make_skill(context.workspace / glm.NATIVE_DIR, "native"),
                           "selected": make_skill(sources, "selected"),
                           "unselected": make_skill(sources, "unselected")},
                "mcp": secrets.token_hex(24)}
    selected = fixtures["skills"]["selected"]["name"]
    phase = "mounts"
    profile = {"enabled": True, "runtime": {"kind": "acp", "backend": glm.AGENT},
               "defaults": {"skills": {"mode": "fixed", "value": [selected]},
                            "mcp": {"mode": "fixed", "value": []}}}
    context.request(phase, "/global/config", {"agents": {AGENT_PROFILE: profile}}, method="PATCH")
    session = new_session(context, phase, query)["id"]
    revision = glm_skill_revision(context.gateway_bin, context.root, context.env, context.workspace,
                                  session, remove=False)
    context.check(phase, mount_turn(context, phase, query, session, model, fixtures,
                                    mounted=True, skill_only=True) == [])
    updated = glm_skill_revision(context.gateway_bin, context.root, context.env, context.workspace,
                                 session, remove=True)
    context.check(phase, updated == revision + 1)
    context.check(phase, mount_turn(context, phase, query, session, model, fixtures,
                                    mounted=False, skill_only=True, restored=True) == [])

    phase = "approval"
    executable = Path("/bin/dash").resolve(strict=True)
    script = (STDIO.replace("__BEFORE_REPLY__", ":").replace("__CHALLENGE__", fixtures["mcp"])
              .replace("__RECEIPT__", '""'))
    definition = {"transport": "stdio", "command": str(executable), "args": ["-c", script]}
    (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [{
        "name": "coexistence", "command": definition["command"], "args": definition["args"], "env": [],
    }]}))
    profile["defaults"]["mcp"]["value"] = ["coexistence"]
    context.request(phase, "/global/config", {"agents": {AGENT_PROFILE: profile}}, method="PATCH")
    allowed = new_session(context, phase, query)
    review_policy(review_file, context.home, token, allowed["projectID"])
    headers = {"X-Agent-Apps-Token": token}
    record = get(context, phase, CATALOG, {"projectId": allowed["projectID"], "id": "coexistence",
                                         "connection": definition}, extra_headers=headers)["record"]
    reviewed = get(context, phase, CATALOG + "/coexistence", {
        "projectId": allowed["projectID"], "expectedRevision": record["revision"],
        "linuxStdioSelection": {"action": "select", "sha256": sha256(executable),
                                "allowedTools": ["read_probe"]},
    }, method="PUT", extra_headers=headers)
    context.check(phase, reviewed["record"] == record)
    context.effect(phase, mount_turn(context, phase, query, allowed["id"], model, fixtures,
                                     mounted=True) == ["once"])
    denied = new_session(context, phase, query)["id"]
    context.rejection(phase, mount_turn(context, phase, query, denied, model, fixtures,
                                        mounted=True, rejected=True) == ["reject"])


def run(context):
    results = {phase: blocked("capability_unverified") for phase in PHASES}
    node = shutil.which("node", path=context.env["PATH"])
    if node is None or any(shutil.which(tool, path=context.env["PATH"]) is None for tool in ("npm", "python3")):
        results["installation"] = blocked("runtime_unavailable")
        return results
    node = str(Path(node).resolve(strict=True))
    verify_elf(Path(node), context.architecture)
    entry, results["installation"] = install(context, node)
    if entry is None:
        return results

    review_file = context.root / "access.json"
    token = secrets.token_urlsafe(32)
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(glm.Handler, secrets.token_hex(24)) as native, \
         model_server(glm.Handler, secrets.token_hex(24)) as managed:
        native.probe = ChatProbe()
        managed.probe = ChatProbe()
        context.env.update(ACP_COEXISTENCE_KEY=managed.key, SHIJU_AGENT_APPS_ACCESS_FILE=str(review_file))
        native_state = context.home / "glm-native"
        native_state.mkdir(mode=0o700)
        native_env = {
            "ACP_GLM_MODEL": glm.MODEL, "ACP_GLM_AVAILABLE_MODELS": glm.MODEL,
            "ACP_GLM_BASE_URL": f"http://127.0.0.1:{native.server_port}{glm.API_PATH}",
            "Z_AI_API_KEY": native.key, "XDG_CONFIG_HOME": str(native_state),
            "ACP_GLM_SESSION_DIR": str(native_state),
        }
        with platform_process([node, entry], context.workspace, dict(context.env, **native_env),
                              context.root / "glm-native.log") as peer:
            hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", hello["protocolVersion"] == 1 and hello["agentInfo"]["version"] == glm.VERSION
                          and hello["agentCapabilities"]["loadSession"] is True)
            session, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
            context.check("launch", bool(session["sessionId"]))

        context.start_gateway()
        context.request("launch", "/global/config", {
            "workspace_dir": str(context.workspace),
            "acp": {glm.AGENT: {"command": entry, "args": [], "env": native_env}},
            "providers": {PROVIDER: {
                "api": f"http://127.0.0.1:{managed.server_port}{glm.API_PATH}", "adapter": glm.ADAPTER,
                "env": ["ACP_COEXISTENCE_KEY"], "models": {glm.MODEL: {
                    "status": "active", "temperature": True, "tool_call": True,
                    "limit": {"context": 100000, "output": glm.MODEL_OUTPUT_LIMIT},
                }},
            }},
        }, method="PATCH")
        select_profile(context.gateway_url, glm.AGENT, False)
        for source, model in (("cli_local", native), ("session_model", managed)):
            lifecycle(context, query, source, model)
            results[source] = {"status": "passed", "upstream": "loopback"}
        mounts_and_approval(context, query, managed, review_file, token)
        context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
    for phase in ("launch", "continuation", "cancellation", "recovery", "mounts", "approval", "cleanup"):
        results[phase] = PASSED
    return results
