"""Exercise the pinned Auggie supplier through the real restricted Linux gateway."""

from base64 import b64encode
from concurrent.futures import ThreadPoolExecutor, wait
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import secrets
from threading import Event
import time
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process
from verify_acp_integration import require
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server
from verify_acp_linux_model_mounts import CATALOG, review_policy

from . import auggie

INSTALL_ROUTE = "/desktop/acp-install/auggie"
PROFILE = "acp-auggie"
PROVIDER = "auggie-linux-loopback"
MODEL_ID = f"{PROVIDER}/{auggie.MODEL}"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def stage_native(payload, package, contract):
    integrity = "sha512-" + b64encode(hashlib.sha512(payload).digest()).decode("ascii")
    if integrity != contract["integrity"]:
        raise ValueError("Auggie archive integrity mismatch")
    names = ("package.json", contract["bin"])
    contents = {}
    with tarfile.open(fileobj=BytesIO(payload), mode="r:gz") as archive:
        for name in names:
            members = [member for member in archive.getmembers() if member.name == f"package/{name}"]
            if len(members) != 1 or not members[0].isfile():
                raise ValueError("Unexpected Auggie archive layout")
            with archive.extractfile(members[0]) as source:
                contents[name] = source.read()
    entry_bytes = contents[contract["bin"]]
    if hashlib.sha256(entry_bytes).hexdigest() != contract["original"][contract["bin"]]:
        raise ValueError("Auggie original entry digest mismatch")
    manifest = json.loads(contents["package.json"])
    if (manifest.get("name"), manifest.get("version")) != (contract["package"], contract["version"]):
        raise ValueError("Unexpected Auggie archive package")
    # A failed write must not leave a discoverable, partial package. Reuse only
    # an exact previous staging result; never repair an operator-modified cache.
    if package.exists() or package.is_symlink():
        if (package.is_symlink() or not package.is_dir()
                or {path.name for path in package.iterdir()} != set(contents)
                or any((package / name).is_symlink() or not (package / name).is_file()
                       or (package / name).read_bytes() != content
                       for name, content in contents.items())
                or not os.access(package / contract["bin"], os.X_OK)):
            raise ValueError("Auggie staged package differs from verified archive")
        return package / contract["bin"]
    package.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.TemporaryDirectory(prefix=".auggie-stage-", dir=package.parent) as directory:
        staged = Path(directory) / "package"
        staged.mkdir(mode=0o700)
        for name, content in contents.items():
            (staged / name).write_bytes(content)
        (staged / contract["bin"]).chmod(0o700)
        staged.rename(package)
    entry = package / contract["bin"]
    return entry


def supported_node(env):
    node = shutil.which("node", path=env["PATH"])
    if node is None:
        return False
    try:
        result = subprocess.run([node, "--version"], env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return False
    version = re.fullmatch(rb"v(\d+)\.\d+\.\d+", result.stdout.strip())
    return result.returncode == 0 and version is not None and int(version[1]) >= 20


def get(context, phase, route, body=None, **options):
    return json.loads(context.request(phase, route, body, **options))


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def install_runtime(context, manifest):
    arch = {"x86_64": "x64", "aarch64": "arm64"}[context.architecture]
    target = manifest["targets"][arch]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / f"auggie-0.37.1-linux-{arch}-unix-v1"
    context.check("installation", bool(target.get("files")) and not runtime.exists())
    context.check("installation", get(context, "installation", INSTALL_ROUTE)["supported"] is True)
    for _ in range(2):
        report = get(context, "installation", INSTALL_ROUTE + "?report=true", method="POST", timeout=600)
        context.check("installation", report.get("success") is True)
        defaults = get(context, "installation", "/global/config/acp/defaults")["auggie"]
        context.effect("installation", defaults["command"] == str(runtime / "auggie")
                       and defaults["args"] == ["--acp"])
        context.check("installation", get(context, "installation", "/global/config/acp/installed",
                                          timeout=180)["auggie"] is True)
    context.discover_candidate(runtime / "auggie", runtime / "node", arguments=("--acp",))
    context.record_artifact_files(runtime, target["files"])
    verify_elf(runtime / "node", context.architecture)
    context.check("installation", sha256(runtime / "node") == target["node"]["entry_sha256"])
    return runtime, target


def observe(context, target):
    loader = target["library_closure"]["loader"]["soname"]
    context.observe_sandboxed_candidate(
        loader_sha256=target["files"]["libraries/" + loader]["sha256"],
        node_sha256=target["files"]["package/node"]["sha256"],
        guard_sha256=target["files"]["package/native/exec-lock.node"]["sha256"])


class LinuxModelHandler(auggie.Handler):
    """Advertise the same model the authenticated Chat fixture actually serves."""

    def do_GET(self):
        if (self.path != "/v1/models"
                or self.headers.get("Authorization") != "Bearer " + self.server.key):
            self.send_error(403)
            return
        data = json.dumps({"object": "list", "data": [
            {"id": auggie.MODEL, "object": "model"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


class ChatProbe:
    def __init__(self, previous=()):
        self.prompt = "Auggie Linux private turn " + secrets.token_hex(16)
        self.reply = "AUGGIE_LINUX_" + secrets.token_hex(16)
        self.previous = previous
        self.requests, self.failure = 0, None
        self.started, self.release = Event(), Event()

    def response(self, body):
        messages = body["messages"]
        if not any(row["role"] == "user" and self.prompt in json.dumps(row.get("content"))
                   for row in messages):
            return {"content": "Auggie private acceptance"}, "stop"
        require(body.get("model") == auggie.MODEL and body.get("stream") is True,
                "Auggie selected model or streaming protocol changed")
        require("view" in {row["function"]["name"] for row in body.get("tools", [])},
                "Auggie loopback request bypassed the supplier's native read tool")
        for value in self.previous:
            require(any(row["role"] == "assistant" and value in json.dumps(row.get("content"))
                        for row in messages), "Auggie continuation lost prior reply")
        self.requests += 1
        self.started.set()
        require(self.release.wait(30), "Auggie fixture did not release the live supplier observation")
        return {"content": self.reply}, "stop"

    def snapshot(self):
        return {"errors": int(self.failure is not None), "requests": [
            {"model": auggie.MODEL, "authenticated": True} for _ in range(self.requests)]}


def body(context, session, prompt):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "session_model",
            "model": MODEL_ID, "options": {"cwd": str(context.workspace), "full_access": False,
                                             "acp_permission_mode": "approve-reads"},
            "messages": [{"role": "user", "content": prompt}]}


def select_session(context, phase, query):
    session = get(context, phase, "/session" + query, {})
    selected = get(context, phase, f"/session/{session['id']}/acp-model-source" + query,
                   {"agent": "auggie", "selection": {"source": "session_model", "model": MODEL_ID}},
                   method="PUT", timeout=180)
    context.check(phase, selected["selected_model"]["source"] == "session_model"
                   and selected["selected_model"]["model"] == MODEL_ID)
    return session


def complete(context, phase, stream, reply):
    rows = events(stream)
    answer = "".join(row["delta"] for row in rows if row.get("type") == "chat.delta")
    context.effect(phase, reply in answer and sum(row.get("type") == "chat.done" for row in rows) == 1
                   and all(row.get("type") != "chat.error" for row in rows))


def stop_failed_turn(context, phase, query, request_id, pending):
    """A failed observation must not leave the pool waiting on a live SSE body."""
    if pending.done():
        return
    try:
        get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST", timeout=5)
    except Exception:
        # Preserve the original turn failure, but release its owned transport.
        context.close_gateway()
        return
    if not wait([pending], timeout=5).done:
        context.close_gateway()


def turn(context, phase, query, session, server, target, previous=(), *, cancel=False, probe=None,
         counter_service=None, rejected=False):
    probe = server.probe = probe or ChatProbe(previous)
    decisions, seen = [], set()
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(context.request, phase, "/chat/stream" + query,
                              body(context, session, probe.prompt),
                              extra_headers={"X-VW-Stream-Request-ID": request_id}, timeout=240)
        try:
            # Repeated artifact checks in the debug gateway exceeded 90 seconds
            # on ARM64. Keep startup bounded separately from cancellation below.
            deadline = time.monotonic() + 180
            while not probe.started.wait(0.05):
                if pending.done():
                    complete(context, phase, pending.result(), probe.reply)
                    context.check(phase, False)
                context.check(phase, time.monotonic() < deadline)
                if counter_service is not None:
                    for row in get(context, "approval", "/permission" + query):
                        if row["session_id"] != session or row["id"] in seen:
                            continue
                        metadata = row["metadata"]
                        context.check("approval", metadata.get("requested_channel") == "desktop-acp")
                        name = probe.permission(metadata)
                        context.check("approval", name is not None)
                        decision = "reject" if rejected and name == "read_probe" else "once"
                        context.check("approval", get(context, "approval", f"/permission/{row['id']}/reply" + query,
                                      {"reply": decision}) is True)
                        seen.add(row["id"])
                        decisions.append((name, decision))
            observe(context, target)
            if counter_service is not None:
                context.observe_counter_mcp(counter_service, approved=not rejected,
                    read_call_id=probe.ids["read_probe"], counter_call_id=probe.ids["execution_count"], model=auggie.MODEL)
            if cancel:
                stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
                rows = events(pending.result(timeout=15))
                context.effect(phase, sum(row.get("type") == "chat.error" and row.get("error") == "cancelled"
                                          for row in rows) == 1 and all(row.get("type") != "chat.done" for row in rows))
            else:
                probe.release.set()
                complete(context, phase, pending.result(timeout=30), probe.reply)
            context.check(phase, probe.requests > 0 and probe.failure is None)
        except BaseException:
            probe.release.set()
            stop_failed_turn(context, phase, query, request_id, pending)
            raise
        finally:
            probe.release.set()
    if phase == "session_model":
        context.observe_loopback_model(phase, probe, after=0, model=auggie.MODEL)
    summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
    context.check("launch", summary.get("full_access") is False
                   and summary.get("agent_binding", {}).get("agent") == PROFILE
                   and summary.get("agent_binding", {}).get("acp_agent") == "auggie")
    return probe.reply, decisions


class MountedProbe(ChatProbe):
    def __init__(self, fixtures, service, rejected):
        super().__init__()
        self.fixtures, self.service, self.rejected = fixtures, service, rejected
        self.step, self.pending, self.ids = 0, None, {}
        self.steps = ("native", "native_read", "selected", "selected_read", "read_probe", "execution_count")

    def response(self, body):
        if not any(row["role"] == "user" and self.prompt in json.dumps(row.get("content")) for row in body["messages"]):
            return {"content": "Auggie private acceptance"}, "stop"
        require(body.get("model") == auggie.MODEL and body.get("stream") is True, "Auggie mount model changed")
        self.requests += 1
        tools = {row["function"]["name"]: row["function"] for row in body.get("tools", [])}
        next_step = self.step
        if self.pending is not None:
            rows = [row for row in body["messages"] if row["role"] == "tool"
                    and row.get("tool_call_id") == self.pending["id"]]
            require(len(rows) == 1, "Auggie did not preserve the original tool result ID")
            text, step = str(rows[0]["content"]), self.pending["step"]
            if step in ("native", "native_read", "selected", "selected_read"):
                kind = step.removesuffix("_read")
                require(self.fixtures[kind]["attachment" if step.endswith("_read") else "body"] in text,
                        "Auggie skill read did not return the actual fixture content")
            elif step == "read_probe":
                require((self.service.read_nonce not in text and re.search(r"reject|denied|cancel", text, re.I))
                        if self.rejected else self.service.read_nonce + ":1" in text,
                        "Auggie read approval result changed")
            else:
                require(self.service.counter_nonce + (":0" if self.rejected else ":1") in text,
                        "Auggie did not return the independent MCP execution counter")
            next_step += 1
        else:
            serialized = json.dumps(body)
            entries = [json.loads(line) for row in body["messages"] if row["role"] == "system"
                       for line in row["content"].splitlines()
                       if line.startswith('{"name":') and '"location":' in line]
            for kind in ("native", "selected"):
                skill = self.fixtures[kind]
                matches = [entry for entry in entries if entry.get("name") == skill["name"]]
                root = Path("/tmp/work") / auggie.NATIVE_DIR if kind == "native" else Path("/run/shiju/skills")
                require(len(matches) == 1 and matches[0]["location"] == str(root / skill["name"] / "SKILL.md"),
                        "Auggie bypassed the native or selected skill scanner")
                require(skill["body"] not in serialized and skill["attachment"] not in serialized,
                        "Auggie activated a skill before reading it")
            require(self.fixtures["unselected"]["name"] not in serialized,
                    "Auggie exposed an unselected global skill")
        if next_step == len(self.steps):
            self.step = next_step
            self.pending = None
            self.started.set()
            require(self.release.wait(30), "Auggie mount proof was not observed")
            return {"content": self.reply}, "stop"
        step = self.steps[next_step]
        if step.startswith("native") or step.startswith("selected"):
            kind = step.removesuffix("_read")
            root = (Path("/tmp/work") / auggie.NATIVE_DIR if kind == "native" else Path("/run/shiju/skills"))
            path = root / self.fixtures[kind]["name"] / ("references/value.txt" if step.endswith("_read") else "SKILL.md")
            name, arguments = "view", {"type": "file", "path": str(path)}
        else:
            name, arguments = step + "_coexistence", {}
        require(name in tools, "Auggie did not advertise the selected native/managed tool")
        self.step = next_step
        call = "call_" + secrets.token_hex(12)
        self.pending = {"id": call, "name": name, "arguments": arguments, "step": step}
        self.ids[step] = call
        return {"tool_calls": [{"index": 0, "id": call, "type": "function",
                                "function": {"name": name, "arguments": json.dumps(arguments)}}]}, "tool_calls"

    def permission(self, metadata):
        if self.pending is None or metadata.get("arguments") != self.pending["arguments"]:
            return None
        title = metadata.get("title", "")
        step = self.pending["step"]
        if step in ("read_probe", "execution_count"):
            return step if title == "mcp__auggie__" + self.pending["name"] else None
        return step if re.search(r"view|read", title, re.I) else None


def reject_revoked_mcp(context, query, session, server):
    probe = server.probe = ChatProbe()
    try:
        stream = context.request("approval", "/chat/stream" + query,
                                 body(context, session, probe.prompt))
    except GatewayError as error:
        rejected = error.status in (400, 403, 409)
    else:
        rows = events(stream)
        rejected = any(row.get("type") == "chat.error" for row in rows) and not any(
            row.get("type") == "chat.done" for row in rows)
    context.rejection("approval", rejected and probe.requests == 0)


def mounts(context, query, server, target, service, policy, token):
    fixtures = {"native": make_skill(context.workspace / auggie.NATIVE_DIR, "native"),
                "selected": make_skill(context.home / ".skills", "selected"),
                "unselected": make_skill(context.home / ".skills", "unselected")}
    definition = service.definition
    (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [{
        "name": "coexistence", "command": definition["command"], "args": definition["args"], "env": [],
        "_meta": {"shiju.auggie.toolPolicy": {"allow": ["read_probe", "execution_count"], "deny": []}},
    }]}))
    context.request("mounts", "/global/config", {"agents": {PROFILE: {
        "enabled": True, "runtime": {"kind": "acp", "backend": "auggie"},
        "defaults": {"skills": {"mode": "fixed", "value": [fixtures["selected"]["name"]]},
                     "mcp": {"mode": "fixed", "value": ["coexistence"]}}}}}, method="PATCH")
    allowed = select_session(context, "mounts", query)
    review_policy(policy, context.home, token, allowed["projectID"])
    headers = {"X-Agent-Apps-Token": token}
    record = get(context, "mounts", CATALOG, {"projectId": allowed["projectID"], "id": "coexistence",
                                            "connection": definition}, extra_headers=headers)["record"]
    reviewed = get(context, "mounts", CATALOG + "/coexistence", {
        "projectId": allowed["projectID"], "expectedRevision": record["revision"],
        "linuxStdioSelection": {"action": "select", "sha256": service.executable_digest,
                                "allowedTools": ["read_probe", "execution_count"]}}, method="PUT", extra_headers=headers)
    context.check("mounts", reviewed["record"] == record)
    for rejected, session in ((False, allowed), (True, select_session(context, "approval", query))):
        service.begin_turn()
        probe = MountedProbe(fixtures, service, rejected)
        _, decisions = turn(context, "mounts", query, session["id"], server, target,
                            probe=probe, counter_service=service, rejected=rejected)
        context.check("approval", decisions.count(("read_probe", "reject" if rejected else "once")) == 1
                       and decisions.count(("execution_count", "once")) == 1)
    review = {"projectId": allowed["projectID"], "expectedRevision": record["revision"]}
    get(context, "approval", CATALOG + "/coexistence", {
        **review, "linuxStdioSelection": {"action": "disable"}}, method="PUT", extra_headers=headers)
    reject_revoked_mcp(context, query, allowed["id"], server)
    # Restore this independent review before testing model-key revocation.
    # Otherwise a disabled MCP review could hide a model authorization failure.
    get(context, "approval", CATALOG + "/coexistence", {
        **review, "linuxStdioSelection": {"action": "select", "sha256": service.executable_digest,
                                       "allowedTools": ["read_probe", "execution_count"]}},
        method="PUT", extra_headers=headers)


def run(context):
    results = {phase: blocked("capability_unverified") for phase in PHASES}
    results["cli_local"] = blocked("credential_unavailable")  # Never an offline-model prerequisite.
    manifest = json.loads((auggie.PATCH_DIR / "linux-runtime.json").read_text())
    policy, token = context.root / "mcp-access.json", secrets.token_urlsafe(32)
    context.env["SHIJU_AGENT_APPS_ACCESS_FILE"] = str(policy)
    # Enable only the closed protocol labels, never general ACP payload logs.
    context.env["RUST_LOG"] = "vw_acp::protocol_boundary=debug"
    context.start_gateway()
    runtime, target = install_runtime(context, manifest)
    results["installation"] = {"status": "passed"}
    with platform_process([str(runtime / "auggie"), "--acp"], context.workspace, context.env,
                          context.root / "auggie-native.log") as native:
        hello, _ = native.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.effect("launch", hello.get("protocolVersion") == 1)
    service = context.counter_mcp_service()
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(service.handler(LinuxModelHandler), secrets.token_hex(24)) as server:
        server.probe = ChatProbe()
        spec = get(context, "session_model", "/global/config/acp/defaults")["auggie"]
        context.request("session_model", "/global/config", {
            "workspace_dir": str(context.workspace), "acp": {"auggie": spec},
            "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "auggie"},
                "defaults": {"skills": {"mode": "fixed", "value": []}, "mcp": {"mode": "fixed", "value": []}}}},
            "providers": {PROVIDER: {"api": f"http://127.0.0.1:{server.server_port}/v1", "adapter": "openai-compatible",
                "models": {auggie.MODEL: {"status": "active", "tool_call": True, "limit": {"context": 100000, "output": 1024}}}}},
        }, method="PATCH")
        connection = get(context, "session_model", "/provider/connections", {
            "provider_id": PROVIDER, "method_id": "api-key", "input": {"key": server.key}})["connection"]
        identifier = connection["connection_id"]
        get(context, "session_model", f"/provider/connections/{identifier}/select", method="POST")
        capabilities = get(context, "session_model", "/acp-model-source/auggie")["model_source_capabilities"]
        context.check("session_model", {"source": "session_model", "status": "supported"} in capabilities)
        session = select_session(context, "session_model", query)["id"]
        first, _ = turn(context, "session_model", query, session, server, target)
        second, _ = turn(context, "continuation", query, session, server, target, (first,))
        results["launch"] = results["continuation"] = {"status": "passed"}
        results["session_model"] = {"status": "passed", "upstream": "loopback"}
        turn(context, "cancellation", query, session, server, target, (first, second), cancel=True)
        third, _ = turn(context, "cancellation", query, session, server, target, (first, second))
        results["cancellation"] = {"status": "passed"}
        context.start_gateway()
        restored = get(context, "recovery", f"/session/{session}/acp-options" + query)
        context.check("recovery", restored["selected_model"]["source"] == "session_model"
                       and restored["selected_model"]["model"] == MODEL_ID)
        turn(context, "recovery", query, session, server, target, (first, second, third))
        results["recovery"] = {"status": "passed"}
        mounts(context, query, server, target, service, policy, token)
        results["mounts"] = results["approval"] = {"status": "passed"}
        probe = server.probe = ChatProbe()
        context.request("session_model", f"/provider/connections/{identifier}", method="DELETE")
        try:
            denied = context.request("session_model", "/chat/stream" + query, body(context, session, probe.prompt))
        except GatewayError as error:
            rejected = error.status in (400, 401, 403)
        else:
            rows = events(denied)
            rejected = any(row.get("type") == "chat.error" for row in rows) and not any(row.get("type") == "chat.done" for row in rows)
        context.rejection("session_model", rejected and probe.requests == 0)
        context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
        context.close_gateway()
        context.effect("cleanup", not context.cleanup_failed)
        results["cleanup"] = {"status": "passed"}
    return results
