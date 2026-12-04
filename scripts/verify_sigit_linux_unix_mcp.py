#!/usr/bin/env python3
"""Collect or consume independent siGit Unix MCP acceptance evidence."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import secrets
import shutil
from socketserver import ThreadingMixIn, UnixStreamServer
import stat
import tempfile
from threading import Lock, Thread
import time
from urllib.parse import urlencode

from acp_skill_coexistence import sigit
from verify_acp_approval import (
    GatewayError, environment, expect_reply_error, gateway, request,
)
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import linux_process_stat, sha256, verify_binary, verify_elf
from verify_acp_linux_model_mounts import CATALOG, STDIO, review_policy
from verify_acp_skill_coexistence import model_server
from verify_sigit_linux_readonly_candidate import (
    INTERPRETERS, MCP_REVISION, MODEL, WORKSPACE, host_architecture, inspect_artifact, prompt,
)
from verify_sigit_linux_reviewed_gateway import (
    MODEL_ID, PROFILE, ModelHandler, body, check_installation, check_reaped,
    configure, events, get, observe_gateway_process,
)

MANIFEST = Path("patches/acp-model-source/sigit/linux-unix-mcp-reviewed.json")
SOURCE = MANIFEST.with_name("linux.json")
READ_ONLY_MANIFEST = MANIFEST.with_name("linux-readonly.json")
SERVICE = "coexistence"
TOOL = "read_probe"
TOOL_NAME = f"mcp__{SERVICE}__{TOOL}"
ROUTE = f"/shiju-vtcode-mcp/{SERVICE}"
ORIGIN = "http://127.0.0.1:1"
TOOL_ARGS = {"tag": "fixture"}
TOOL_SCHEMA = {"type": "object", "properties": {"tag": {"type": "string"}}, "required": ["tag"]}


def read_json(path):
    return json.loads(path.read_text())


def write_json(path, value):
    with path.open("x") as output:
        json.dump(value, output, sort_keys=True, indent=2)
        output.write("\n")


def runtime_contract(report):
    return {
        "revision": MCP_REVISION, "version": sigit.VERSION,
        "target": report["architecture"] + "-unknown-linux-gnu",
        "entry": "package/sigit", "args": ["--acp"],
        "files": {name: {key: pin[key] for key in ("sha256", "executable")}
                  for name, pin in report["files"].items()},
    }


def review_inputs(approval_file, isolation_file, mcp_file):
    envelope = read_json(approval_file)
    approval = envelope["reviewed_runtime"]
    native, mounted = read_json(isolation_file), read_json(mcp_file)
    revision = read_json(sigit.ROOT / SOURCE)["unix_mcp_candidate"]
    require(envelope["experimental_only"] is True
            and native["revision"] == mounted["revision"] == revision["revision"] == MCP_REVISION
            and native["candidate_only"] is True and native["formal_gateway"] is False
            and mounted["candidate_only"] is True and mounted["formal_gateway"] is False
            and native["architecture"] == mounted["architecture"] and native["architecture"] in INTERPRETERS
            and approval["prepared_tree_sha256"] == native["source_tree_sha256"]
            == mounted["source_tree_sha256"] == revision["prepared_tree_sha256"]
            and approval["isolation_receipt_sha256"] == sha256(isolation_file)
            and approval["unix_mcp_isolation_receipt_sha256"] == sha256(mcp_file)
            and sha256(isolation_file) != sha256(mcp_file)
            and approval["runtime"] == runtime_contract(native)
            and mounted["engine_sha256"] == native["files"]["package/sigit"]["sha256"]
            and mounted["supervisor_sha256"] == native["supervisor_sha256"]
            and mounted["executions"] == 1 and mounted["rejected_service_attempts"] == 0
            and mounted["revoked_service_executions"] == 0
            and mounted["removed_socket_paths"] == 2 and native["processes_reaped"] is True,
            "siGit experimental input does not match both independently reviewed receipts")
    return approval


def prepare(checkout, approval):
    require(checkout.resolve(strict=True) == checkout and checkout != sigit.ROOT
            and not os.path.lexists(checkout / ".git"), "use a separate git archive checkout")
    source_file = checkout / SOURCE
    require(source_file.resolve(strict=True) == source_file
            and source_file.read_bytes() == (sigit.ROOT / SOURCE).read_bytes(),
            "the archive must carry the reviewed Unix MCP source pin")
    readonly_file = checkout / READ_ONLY_MANIFEST
    require(readonly_file.resolve(strict=True) == readonly_file
            and read_json(readonly_file)["reviewed_runtimes"] == {},
            "the Unix MCP experiment requires an empty read-only approval table")
    target_file = checkout / MANIFEST
    require(target_file.resolve(strict=True) == target_file
            and read_json(target_file) == {"reviewed_runtimes": {}},
            "the archive must carry the original empty Unix MCP manifest")
    target = approval["runtime"]["target"]
    target_file.write_text(json.dumps({"reviewed_runtimes": {target: approval}}, indent=2) + "\n")
    print(sha256(target_file))


class ToolTurn:
    def __init__(self, *, mounted=True, outcome=True):
        self.marker = "SIGIT-TURN-" + secrets.token_hex(12)
        self.call_id = "call_" + secrets.token_hex(12)
        self.reply = "SIGIT-REPLY-" + secrets.token_hex(12)
        self.mounted = mounted
        self.outcome = outcome
        self.value = None
        self.requests = 0
        self.failure = None

    def response(self, payload):
        require(payload["model"] == MODEL, "unexpected siGit fixture model")
        if not any(row["role"] == "user" and self.marker in json.dumps(row["content"])
                   for row in payload["messages"]):
            return {"content": "siGit fixture"}, "stop"
        require(payload["stream"] is True, "siGit did not stream")
        names = [item["function"]["name"] for item in payload.get("tools", ())]
        require(names == ([TOOL_NAME] if self.mounted else []), "unexpected siGit tool catalog")
        self.requests += 1
        if self.results(payload):
            return {"content": self.reply}, "stop"
        return {"tool_calls": [{"index": 0, "id": self.call_id, "type": "function", "function": {
            "name": TOOL_NAME, "arguments": json.dumps(TOOL_ARGS),
        }}]}, "tool_calls"

    def results(self, payload):
        if not self.mounted:
            require(self.requests == 1, "unmounted turn made an unexpected continuation")
            return True
        if self.requests == 1:
            return False
        require(self.requests == 2 and self.value, "unexpected siGit continuation")
        results = [row for row in payload["messages"] if row["role"] == "tool"
                   and row["tool_call_id"] == self.call_id]
        require(len(results) == 1 and (self.value in str(results[0]["content"])) is self.outcome,
                "siGit changed tool call identity or returned an unauthorized result")
        return True


class Grant:
    """Synthetic one-shot broker for the independent ACP fixture."""

    def __init__(self):
        self._lock = Lock()
        self._pending = None
        self._current = True
        self.attempts = self.executions = 0

    def issue(self, call_id):
        with self._lock:
            require(self._current and self._pending is None, "duplicate or revoked fixture approval")
            self._pending = call_id

    def revoke(self):
        with self._lock:
            self._current = False
            self._pending = None

    def consume(self, params):
        with self._lock:
            self.attempts += 1
            if not self._current or self._pending is None or params != {
                "name": TOOL, "arguments": TOOL_ARGS, "_meta": {"shijuCallId": self._pending},
            }:
                return False
            self._pending = None
            self.executions += 1
            return True


class ProjectionHandler(sigit.Handler):
    def address_string(self):
        return "private-unix"

    def do_POST(self):
        size = int(self.headers["Content-Length"])
        require(0 < size <= 65536, "invalid MCP body length")
        message = json.loads(self.rfile.read(size))
        if (self.path != ROUTE or self.headers.get("Authorization") != "Bearer " + self.server.key
                or message["jsonrpc"] != "2.0" or message["id"] != 1):
            self.send_error(403)
            return
        if message["method"] == "tools/list" and message["params"] == {}:
            self.server.discoveries += 1
            value = {"tools": [{"name": TOOL, "inputSchema": TOOL_SCHEMA}]}
        elif message["method"] == "tools/call" and self.server.grant.consume(message["params"]):
            value = {"content": [{"type": "text", "text": self.server.value}]}
        else:
            self.send_error(403)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": value}).encode())


class UnixModelHandler(sigit.Handler):
    def address_string(self):
        return "private-unix"


class UnixHttpServer(ThreadingMixIn, UnixStreamServer):
    daemon_threads = True


@contextmanager
def unix_server(path, handler):
    with UnixHttpServer(str(path), handler) as server:
        path.chmod(0o600)
        server.key = secrets.token_hex(32)
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()
    path.unlink()


def native_turn(peer, sid, model, projection, decision):
    probe = model.probe = ToolTurn(mounted=decision is not None, outcome=decision == "allow_once")
    probe.value = projection.value
    observed = []

    def callback(frame):
        if "id" not in frame:
            return
        params = frame["params"]
        call = params["toolCall"]
        require(frame["method"] == "session/request_permission" and params["sessionId"] == sid
                and decision is not None and not observed and call["title"] == TOOL_NAME
                and call["toolCallId"] == probe.call_id and call["rawInput"] == TOOL_ARGS
                and {row["optionId"] for row in params["options"]} == {"allow_once", "reject_once"},
                "siGit did not request approval for the exact one-shot MCP tool")
        observed.append(decision)
        if decision in ("allow_once", "revoked"):
            projection.grant.issue(probe.call_id)
        if decision == "revoked":
            projection.grant.revoke()
        option = "reject_once" if decision == "reject_once" else "allow_once"
        reply = {"jsonrpc": "2.0", "id": frame["id"], "result": {
            "outcome": {"outcome": "selected", "optionId": option},
        }}
        peer.child.stdin.write(json.dumps(reply) + "\n")
        peer.child.stdin.flush()

    result, frames = peer.call("session/prompt", prompt(sid, probe), on_frame=callback)
    require(result["stopReason"] == "end_turn" and probe.reply in "".join(text_updates(frames))
            and probe.failure is None and probe.requests == (1 if decision is None else 2)
            and observed == ([] if decision is None else [decision]),
            "siGit ACP prompt, approval, or model continuation failed")
    if decision is not None:
        updates = [frame["params"]["update"] for frame in frames if frame.get("method") == "session/update"]
        terminal = [row["status"] for row in updates if row.get("toolCallId") == probe.call_id
                    and row.get("status") in ("completed", "failed")]
        require(terminal == ["completed" if decision == "allow_once" else "failed"],
                "siGit lost the MCP terminal status for the approved model ID")


def native(args):
    arch = host_architecture()
    evidence = inspect_artifact(args.candidate, arch, unix_mcp=True)
    contract = runtime_contract(evidence)
    verify_elf(args.supervisor, arch)
    supervisor_sha256 = sha256(args.supervisor)
    with tempfile.TemporaryDirectory(prefix="sigit-mcp-", dir="/tmp") as folder:
        root = Path(folder).resolve()
        env = environment(root)
        stage = root / "stage"
        stage.mkdir(mode=0o700)
        for name in ("package", "libraries"):
            shutil.copytree(args.candidate / name, stage / name)
        for name in ("workspace", "config", "state"):
            (stage / name).mkdir(mode=0o700)
        model_path, mcp_path = root / "model.sock", root / "mcp.sock"
        workers = set()
        with unix_server(model_path, UnixModelHandler) as model, unix_server(mcp_path, ProjectionHandler) as projection:
            projection.grant, projection.value, projection.discoveries = Grant(), secrets.token_hex(24), 0
            descriptor = os.open(stage / "config/sigit.json", os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            with os.fdopen(descriptor, "w") as stream:
                json.dump({"model": MODEL, "token": model.key, "mcp_token": projection.key}, stream)
            spec = {"type": "http", "name": SERVICE, "url": ORIGIN + ROUTE, "headers": [
                {"name": "Authorization", "value": "Bearer " + projection.key},
            ]}
            command = [str(args.supervisor), str(stage), "--unix-sockets", str(model_path), str(mcp_path)]
            with platform_process(command, stage / "workspace", env, root / "supervisor.log") as peer:
                hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
                require(hello["agentInfo"]["version"] == sigit.VERSION
                        and hello["agentCapabilities"]["mcpCapabilities"]["http"] is True,
                        "siGit candidate did not advertise its Unix MCP projection")
                identity = linux_process_stat(Path("/proc"), peer.child.pid)
                for worker in observe_gateway_process(identity, contract):
                    workers.add((worker["pid"], worker["start"]))
                session, _ = peer.call("session/new", {"cwd": WORKSPACE, "mcpServers": [spec]})
                sid = session["sessionId"]
                native_turn(peer, sid, model, projection, "allow_once")
                require(projection.grant.attempts == projection.grant.executions == 1, "approved tool did not run once")
                native_turn(peer, sid, model, projection, "reject_once")
                require(projection.grant.attempts == 1, "rejected tool reached the projection")
                native_turn(peer, sid, model, projection, "revoked")
                require(projection.grant.attempts == 2 and projection.grant.executions == 1,
                        "revoked approval reached the synthetic service")
                peer.call("session/load", {"sessionId": sid, "cwd": WORKSPACE, "mcpServers": []})
                native_turn(peer, sid, model, projection, None)
                require(projection.discoveries == 1, "unexpected MCP discovery after removal")
            check_reaped(workers)
        require(not model_path.exists() and not mcp_path.exists(), "Unix fixture sockets survived cleanup")
    write_json(args.isolation, dict(evidence, revision=MCP_REVISION, supervisor_sha256=supervisor_sha256,
                                    processes_reaped=True))
    write_json(args.mcp, {
        "architecture": arch, "candidate_only": True, "formal_gateway": False,
        "revision": MCP_REVISION, "source_tree_sha256": evidence["source_tree_sha256"],
        "engine_sha256": contract["files"]["package/sigit"]["sha256"], "supervisor_sha256": supervisor_sha256,
        "executions": 1, "rejected_service_attempts": 0, "revoked_service_executions": 0,
        "removed_socket_paths": 2,
    })


def catalog(url, session, root, env, policy_token, value):
    policy = root / "access.json"
    review_policy(policy, Path(env["HOME"]), policy_token, session["projectID"])
    headers = {"X-Agent-Apps-Token": policy_token}
    executable = Path("/bin/dash").resolve(strict=True)
    schema = json.dumps(TOOL_SCHEMA, separators=(",", ":"))
    script = (STDIO.replace('{"type":"object","properties":{}}', schema)
              .replace("__CHALLENGE__", value).replace("__BEFORE_REPLY__", ":")
              .replace("__RECEIPT__", '"|execution=$count|"'))
    definition = {"transport": "stdio", "command": str(executable), "args": ["-c", script]}
    (root / "workspace/.vwacprc.json").write_text(json.dumps({"mcpServers": [{
        "name": SERVICE, "command": definition["command"], "args": definition["args"], "env": [],
    }]}))
    record = json.loads(request(url, CATALOG, {
        "projectId": session["projectID"], "id": SERVICE, "connection": definition,
    }, extra_headers=headers))["record"]

    def review(action):
        submission = {"action": action}
        if action == "select":
            submission.update(sha256=sha256(executable), allowedTools=[TOOL])
        result = json.loads(request(url, f"{CATALOG}/{SERVICE}", {
            "projectId": session["projectID"], "expectedRevision": record["revision"],
            "linuxStdioSelection": submission,
        }, method="PUT", extra_headers=headers))
        require(result["record"] == record, "review changed the service definition")

    def select(active):
        get(url, "/global/config", {"agents": {PROFILE: {
            "enabled": True, "runtime": {"kind": "acp", "backend": "sigit"},
            "defaults": {"skills": {"mode": "fixed", "value": []},
                         "mcp": {"mode": "fixed", "value": [SERVICE] if active else []}},
        }}}, method="PATCH")

    return review, select


def mounted_socket(pid, filename, directories, *, parent=Path("/tmp")):
    inside = (Path("/proc") / str(pid) / "root/run/shiju" / filename).stat()
    require(stat.S_ISSOCK(inside.st_mode), "siGit relay mount is not a Unix socket")
    matches = []
    for path in parent.glob(f"{directories}/{filename}"):
        try:
            if os.path.samestat(path.stat(), inside):
                matches.append(path)
        except FileNotFoundError:
            continue
    require(len(matches) == 1, f"could not identify the host socket for the siGit {filename} mount")
    return matches[0]


def formal_turn(url, query, sid, model, value, identity, contract, workers, sockets, *,
                mcp_parent, approve, disable=None):
    probe = model.probe = ToolTurn(outcome=approve)
    probe.value = value
    permission = None
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(request, url, "/chat/stream" + query, body(sid, probe.marker), timeout=65)
        deadline = time.monotonic() + 40
        while not pending.done() and permission is None:
            rows = [row for row in get(url, "/permission" + query) if row["session_id"] == sid]
            require(len(rows) <= 1 and time.monotonic() < deadline, "expected a single siGit host approval")
            if not rows:
                time.sleep(0.05)
                continue
            row, = rows
            metadata = row["metadata"]
            require(metadata["requested_channel"] == "desktop-acp" and metadata["title"] == TOOL_NAME
                    and metadata["arguments"] == TOOL_ARGS,
                    "formal permission does not bind the current MCP name and arguments")
            permission = f"/permission/{row['id']}/reply" + query
            try:
                chain = observe_gateway_process(identity, contract)
                for worker in chain:
                    workers.add((worker["pid"], worker["start"]))
                pid = chain[0]["pid"]
                sockets.update((mounted_socket(pid, "relay.sock", "shiju-acp-relay-*"),
                                mounted_socket(pid, "mcp.sock", "shiju-sigit-mcp-*", parent=mcp_parent)))
                if disable is None:
                    require(get(url, permission, {"reply": "once" if approve else "reject"}) is True,
                            "gateway did not acknowledge its permission reply")
                else:
                    disable()
            except Exception:
                try:
                    get(url, permission, {"reply": "reject"}, timeout=5)
                except (GatewayError, OSError):
                    pass
                raise
        rows = events(pending.result(timeout=30))
    require(permission is not None and probe.failure is None, "siGit bypassed formal MCP approval")
    kinds = [row["type"] for row in rows]
    if disable is None:
        require(kinds.count("chat.done") == 1 and "chat.error" not in kinds
                and probe.reply in "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
                and probe.requests == 2, "siGit formal MCP continuation failed")
        terminals = [row for row in rows if row["type"] == "chat.tool" and row.get("kind") == "complete"]
        require(len(terminals) == 1 and terminals[0]["call_id"] == probe.call_id
                and terminals[0]["status"] == ("completed" if approve else "failed"),
                "formal MCP changed the approved call ID or terminal status")
    else:
        errors = [row["error"] for row in rows if row["type"] == "chat.error"]
        require(len(errors) == 1 and "Reviewed ACP MCP selection was revoked" in errors[0]
                and "chat.done" not in kinds and probe.requests == 1,
                "revoked approval reached a model continuation")
    expect_reply_error(url, permission, "once", 404)
    return probe.call_id


def select_draft_model(url, query, project_id):
    session = get(url, "/session" + query, {})
    require(session["projectID"] == project_id, "siGit changed fixture project")
    sid = session["id"]
    selected = get(url, f"/session/{sid}/acp-model-source" + query, {
        "agent": "sigit", "selection": {"source": "session_model", "model": MODEL_ID},
    }, method="PUT")["selected_model"]
    require(selected["source"] == "session_model" and selected["model"] == MODEL_ID,
            "siGit model selection did not persist")
    return sid


def formal(args, approval, report):
    arch = host_architecture()
    contract = approval["runtime"]
    require(runtime_contract(inspect_artifact(args.candidate, arch, unix_mcp=True)) == contract,
            "the candidate differs from independent output review")
    require(sha256(args.gateway_bin) == args.gateway_sha256, "unexpected gateway binary digest")
    with tempfile.TemporaryDirectory(prefix="sigit-v6-gateway-") as folder:
        root = Path(folder).resolve()
        workspace = root / "workspace"
        workspace.mkdir(mode=0o700)
        env = environment(root)
        mcp_parent = Path(env["TMPDIR"])
        policy_token = secrets.token_urlsafe(32)
        env["SHIJU_AGENT_APPS_ACCESS_FILE"] = str(root / "access.json")
        binary, report["gateway"] = verify_binary(args.gateway_bin, "gateway", arch, workspace, env)
        identity, workers, sockets = {}, set(), set()
        query = "?" + urlencode({"directory": str(workspace)})

        def started(pid):
            identity.update(linux_process_stat(Path("/proc"), pid))

        with model_server(ModelHandler, secrets.token_hex(32)) as model:
            model.probe, model.requests = ToolTurn(mounted=False), {"post": 0, "get": 0}
            with gateway(str(binary), root, env, cwd=workspace, on_started=started, verify_cleanup=True) as url:
                report["stage"] = "install"
                check_installation(url, Path(env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime",
                                   args.candidate, contract, unix_mcp=True)
                report["cold_install_tamper_link_and_idempotence"] = True
                report["stage"] = "model_and_selection"
                configure(url, workspace, model)
                cap = get(url, "/acp-model-source/sigit")["model_source_capabilities"]
                require({"source": "session_model", "status": "supported"} in cap
                        and {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"} in cap,
                        "unexpected siGit mounted model capabilities")
                value = secrets.token_hex(24)
                project = get(url, "/session" + query, {})
                review, select = catalog(url, project, root, env, policy_token, value)
                review("select")
                select(True)
                sid = select_draft_model(url, query, project["projectID"])
                report["stage"] = "approval"
                allowed = formal_turn(url, query, sid, model, value + "|execution=1|",
                                      identity, contract, workers, sockets, mcp_parent=mcp_parent, approve=True)
                denied = formal_turn(url, query, sid, model, value, identity, contract, workers, sockets,
                                     mcp_parent=mcp_parent, approve=False)
                require(allowed != denied, "a second turn reused an approved call")
                report["approved_calls"] = report["denied_calls"] = 1
                report["stage"] = "revoke_pending"
                revoked = formal_turn(url, query, sid, model, value, identity, contract, workers, sockets,
                                      mcp_parent=mcp_parent, approve=False, disable=lambda: review("disable"))
                require(revoked not in (allowed, denied), "revocation reused another turn's call")
                report["call_ids"] = {"approved": allowed, "denied": denied, "revoked": revoked}
                report["permission_replays_rejected"] = 3
                before = dict(model.requests)
                try:
                    rejected = events(request(url, "/chat/stream" + query, body(sid, secrets.token_hex(12))))
                    require(any(row["type"] == "chat.error" for row in rejected)
                            and all(row["type"] != "chat.done" for row in rejected),
                            "revoked selection was accepted")
                except GatewayError as error:
                    require(error.status in (400, 403), "unexpected revoked selection HTTP status")
                require(before == model.requests and get(url, "/permission" + query) == [],
                        "revoked selection reached model or approval dispatch")
                report["post_revoke_model_requests"] = 0
                report["stage"] = "removed"
                select(False)
                # The admitted MCP defaults stay frozen on the revoked session.
                unmounted_sid = select_draft_model(url, query, project["projectID"])
                require(unmounted_sid != sid, "siGit reused the revoked session for the empty selection")
                probe = model.probe = ToolTurn(mounted=False)
                removed = events(request(url, "/chat/stream" + query, body(unmounted_sid, probe.marker)))
                require(probe.requests == 1 and probe.failure is None
                        and probe.reply in "".join(row["delta"] for row in removed if row["type"] == "chat.delta")
                        and all(row["type"] not in ("chat.tool", "chat.error") for row in removed),
                        "the fresh unmounted session did not complete chat without tools")
                report["unmounted_session_passed"] = True
            check_reaped(workers)
            require(len(sockets) == 6 and all(not path.exists() for path in sockets),
                    "a request-owned siGit relay socket survived or was reused")
            report["reaped_relay_sockets"] = len(sockets)
    report.update(stage="complete", gateway_cleanup=True, experimental_gateway_passed=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    inspect = modes.add_parser("inspect")
    independent = modes.add_parser("native")
    stamp = modes.add_parser("prepare")
    gateway_mode = modes.add_parser("formal")
    for mode in (inspect, independent, gateway_mode):
        mode.add_argument("--candidate", type=Path, required=True)
    for mode in (inspect, gateway_mode):
        mode.add_argument("--output", type=Path, required=True)
    independent.add_argument("--supervisor", type=Path, required=True)
    for mode in (independent, stamp, gateway_mode):
        for evidence in ("isolation", "mcp"):
            mode.add_argument("--" + evidence, type=Path, required=True)
    for mode in (stamp, gateway_mode):
        mode.add_argument("--review", type=Path, required=True)
    stamp.add_argument("checkout", type=Path)
    gateway_mode.add_argument("--gateway-bin", type=Path, required=True)
    gateway_mode.add_argument("--gateway-sha256", required=True)
    args = parser.parse_args()
    if args.mode == "inspect":
        write_json(args.output, inspect_artifact(args.candidate.absolute(), host_architecture(), unix_mcp=True))
    elif args.mode == "native":
        args.candidate = args.candidate.absolute()
        args.supervisor = args.supervisor.resolve(strict=True)
        require(args.isolation.resolve() != args.mcp.resolve()
                and not (os.path.lexists(args.isolation) or os.path.lexists(args.mcp)),
                "provide two fresh independent receipt paths")
        native(args)
    elif args.mode == "prepare":
        prepare(args.checkout.absolute(), review_inputs(args.review, args.isolation, args.mcp))
    else:
        args.candidate = args.candidate.absolute()
        report = {"stage": "inputs", "revision": MCP_REVISION, "experimental_only": True,
                  "experimental_gateway_passed": False, "production_approved": False}
        try:
            formal(args, review_inputs(args.review, args.isolation, args.mcp), report)
        except Exception as error:
            report["error_type"] = type(error).__name__
            if isinstance(error, AssertionError):
                report["assertion"] = str(error)
            if isinstance(error, GatewayError):
                report["http_status"] = error.status
            raise SystemExit(f"siGit Unix MCP experiment failed at {report['stage']}: {report['error_type']}") from None
        finally:
            write_json(args.output, report)


if __name__ == "__main__":
    main()
