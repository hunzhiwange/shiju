#!/usr/bin/env python3
"""Verify the independent siGit Skill candidate and a separately reviewed experimental gateway."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import shutil
import tempfile
from threading import Event
import time
from urllib.parse import urlencode

from acp_skill_coexistence import sigit
from verify_acp_approval import GatewayError, environment, expect_reply_error, gateway, request
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import linux_process_stat, sha256, verify_binary, verify_elf
from verify_acp_linux_model_mounts import replace_session_mount
from verify_acp_skill_coexistence import make_skill, model_server
from verify_sigit_linux_readonly_candidate import (
    INTERPRETERS, MODEL, SKILL_REVISION, WORKSPACE, expect_mcp_rejection, host_architecture,
    inspect_artifact, prompt,
)
from verify_sigit_linux_reviewed_gateway import (
    PROFILE, ModelHandler, body, check_installation, check_reaped, configure, events, get,
    observe_gateway_process,
)
from verify_sigit_linux_unix_mcp import (
    UnixModelHandler, mounted_socket, read_json, select_draft_model, unix_server, write_json,
)

ASSETS = Path("patches/acp-model-source/sigit")
SOURCE = ASSETS / "linux-skill-snapshot.json"
REVIEW = ASSETS / "linux-skill-snapshot-reviewed.json"
ROOT = "/run/shiju/skills"
CAPABILITY = {"fs": {"readTextFile": True, "writeTextFile": False}, "terminal": False,
              "_meta": {"shiju.sigit.skillSnapshot.v1": True}}
ONCE = {"allow_once", "reject_once"}
COUNTS = {
    "activated": 1, "attachments_read": 1, "unselected_calls": 2, "rejected_reads": 0,
    "wrong_id_reads": 0, "wrong_path_reads": 0, "revoked_reads": 0, "unmounted_turns": 1,
    "mcp_rejections": 1,
}


def runtime_contract(report):
    return {
        "revision": SKILL_REVISION, "version": sigit.VERSION,
        "target": report["architecture"] + "-unknown-linux-gnu",
        "entry": "package/sigit", "args": ["--acp"],
        "files": {name: {key: pin[key] for key in ("sha256", "executable")}
                  for name, pin in report["files"].items()},
    }


def review_inputs(approval_file, isolation_file, skill_file):
    approval_record = read_json(approval_file)
    approval = approval_record["reviewed_runtime"]
    isolation, skill = read_json(isolation_file), read_json(skill_file)
    source = read_json(sigit.ROOT / SOURCE)
    require(approval_record["experimental_only"] is True
            and isolation.get("revision") == skill.get("revision") == source["revision"] == SKILL_REVISION
            and isolation["candidate_only"] is skill["candidate_only"] is True
            and isolation["formal_gateway"] is skill["formal_gateway"] is False
            and isolation["architecture"] == skill["architecture"] and skill["architecture"] in INTERPRETERS
            and approval["prepared_tree_sha256"] == isolation["source_tree_sha256"]
            == skill["source_tree_sha256"] == source["prepared_tree_sha256"]
            and approval["isolation_receipt_sha256"] == sha256(isolation_file)
            and approval["skill_snapshot_isolation_receipt_sha256"] == sha256(skill_file)
            and sha256(isolation_file) != sha256(skill_file)
            and approval["runtime"] == runtime_contract(isolation)
            and skill["engine_sha256"] == isolation["files"]["package/sigit"]["sha256"]
            and skill["supervisor_sha256"] == isolation["supervisor_sha256"]
            and skill["observed_cases"] == COUNTS and skill["mounted_read_only"] is True
            and skill["removed_socket_paths"] == 1 and isolation["processes_reaped"] is True,
            "independent review does not bind the two siGit Skill receipts")
    return approval


def prepare(checkout, approval):
    require(checkout.is_dir() and checkout.resolve(strict=True) == checkout
            and checkout != sigit.ROOT and not os.path.lexists(checkout / ".git"),
            "use a separate git archive checkout")
    for relative in (SOURCE, ASSETS / "linux-skill-snapshot.patch", ASSETS / "linux.json",
                     ASSETS / "linux-readonly.json", ASSETS / "linux-unix-mcp-reviewed.json", REVIEW):
        path = checkout / relative
        require(path.resolve(strict=True) == path and path.read_bytes() == (sigit.ROOT / relative).read_bytes(),
                "the archive must carry unmodified siGit pins and empty approval tables")
        if relative.name.endswith("-reviewed.json") or relative.name == "linux-readonly.json":
            require(read_json(path)["reviewed_runtimes"] == {}, "the experimental archive must have empty review tables")
    target = approval["runtime"]["target"]
    review = checkout / REVIEW
    review.write_text(json.dumps({"reviewed_runtimes": {target: approval}}, indent=2) + "\n")
    print(sha256(review))


class SkillTurn:
    def __init__(self, selected, hidden, *, action=None, request_name=None, marker=None, read_path=None):
        self.selected = selected
        self.hidden = hidden
        self.marker = marker or "SIGIT-SKILL-TURN-" + secrets.token_hex(12)
        self.reply = "SIGIT-SKILL-REPLY-" + secrets.token_hex(12)
        self.call_id = "skill_" + secrets.token_hex(12)
        self.action = action
        self.name = request_name or (selected["name"] if selected else None)
        self.path = (f"{ROOT}/{self.name}/SKILL.md" if action == "skill"
                     else read_path or f"{ROOT}/{self.name}/references/value.txt")
        self.arguments = {"name": self.name} if action == "skill" else {"path": self.path}
        self.expected = None
        self.requests = 0
        self.failure = None
        self.arrived = Event()
        self.serve = Event()
        self.serve.set()

    def response(self, payload):
        require(payload["model"] == MODEL, "unexpected siGit fixture model")
        if not any(row["role"] == "user" and self.marker in json.dumps(row["content"])
                   for row in payload["messages"]):
            return {"content": "siGit Skill fixture"}, "stop"
        require(payload["stream"] is True, "siGit Skill turn did not stream")
        self.requests += 1
        if self.requests == 1:
            self.arrived.set()
            require(self.serve.wait(30), "timed out observing the isolated siGit Skill turn")
        tools = {row["function"]["name"]: row["function"] for row in payload.get("tools", [])}
        if self.selected is None:
            require(not tools and self.action is None and self.requests == 1,
                    "siGit exposed a tool without a Skill selection")
            return {"content": self.reply}, "stop"
        require(set(tools) == {"skill", "read_file"}
                and self.selected["name"] in tools["skill"]["description"]
                and self.hidden["name"] not in json.dumps(tools),
                "siGit published an incorrect Skill catalog")
        if self.requests == 1:
            require(self.action is not None, "mounted turn must exercise a tool")
            return {"tool_calls": [{"index": 0, "id": self.call_id, "type": "function", "function": {
                "name": self.action, "arguments": json.dumps(self.arguments),
            }}]}, "tool_calls"
        results = [row["content"] for row in payload["messages"]
                   if row["role"] == "tool" and row["tool_call_id"] == self.call_id]
        require(self.requests == 2 and len(results) == 1, "Skill result lost the model call identity")
        contents = json.dumps(results[0])
        markers = [entry[key] for entry in (self.selected, self.hidden) for key in ("body", "attachment")]
        require([marker for marker in markers if marker in contents] ==
                ([] if self.expected is None else [self.expected]),
                "Skill result did not match the single authorized synthetic marker")
        return {"content": self.reply}, "stop"


class NativeCallbacks:
    """Observe real vendor requests, with a synthetic ACP host and synthetic files."""
    def __init__(self, probe, session, decision, contents):
        self.probe, self.session, self.decision, self.contents = probe, session, decision, contents
        self.calls, self.reads = [], []
        self.opened = 0
        self.grant = None

    def callback(self, peer, frame):
        if "id" not in frame or "method" not in frame:
            return
        params, method = frame["params"], frame["method"]
        probe = self.probe
        if method == "session/request_permission":
            tool = params["toolCall"]
            require(self.decision is not None and not self.calls and params["sessionId"] == self.session
                    and tool["title"] == probe.action and tool["toolCallId"] == probe.call_id
                    and tool["rawInput"] == probe.arguments and len(params["options"]) == 2
                    and {row["optionId"] for row in params["options"]} == ONCE,
                    "unexpected Skill approval frame")
            self.calls.append(probe.call_id)
            if self.decision in ("allow_once", "revoked"):
                self.grant = (probe.call_id, probe.path)
            if self.decision == "wrong_id":
                self.grant = ("different-call", probe.path)
            if self.decision == "wrong_path":
                self.grant = (probe.call_id, f"{ROOT}/{probe.name}/SKILL.md")
            if self.decision == "revoked":
                self.grant = None
            option = "reject_once" if self.decision == "reject_once" else "allow_once"
            answer = {"result": {"outcome": {"outcome": "selected", "optionId": option}}}
        elif method == "fs/read_text_file":
            require(self.calls == [probe.call_id] and self.decision not in (None, "reject_once")
                    and not self.reads and params == {"sessionId": self.session, "path": probe.path,
                                                    "_meta": {"shijuCallId": probe.call_id}},
                    "unexpected Skill read callback identity, path, or repetition")
            self.reads.append(probe.path)
            if self.grant == (probe.call_id, probe.path):
                self.grant = None
                self.opened += 1
                answer = {"result": {"content": self.contents[probe.path].read_text()}}
            else:
                answer = {"error": {"code": -32602, "message": "synthetic host grant mismatch"}}
        else:
            raise AssertionError("unexpected vendor host callback")
        peer.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": frame["id"], **answer}) + "\n")
        peer.child.stdin.flush()

    def validate(self):
        require(len(self.calls) == int(self.decision is not None) and
                len(self.reads) == int(self.decision not in (None, "reject_once")) and
                self.opened == int(self.decision == "allow_once"),
                "Skill callback omission or unexpected read")


def check_acp_terminal(rows, probe):
    if probe.action is not None:
        updates = [frame["params"]["update"] for frame in rows if frame.get("method") == "session/update"]
        final = [row["status"] for row in updates if row.get("toolCallId") == probe.call_id
                 and row.get("status") in ("completed", "failed")]
        require(final == ["completed" if probe.expected is not None else "failed"],
                "ACP did not report the expected terminal status for the original Skill call")


def observe_snapshot(pid, selected):
    proc = Path("/proc") / str(pid)
    view = proc / "root/run/shiju/skills"
    require(sorted(item.name for item in view.iterdir()) == [selected["name"]],
            "isolated siGit contains the wrong Skill selection")
    mounts = [(row[4], row[5].split(",")) for line in (proc / "mountinfo").read_text().splitlines()
              if len(row := line.split()) > 6 and row[4] == ROOT]
    require(len(mounts) == 1 and "ro" in mounts[0][1], "Skill snapshot is not a read-only mount")
    return view.stat()


def run_native(args):
    arch = host_architecture()
    report = inspect_artifact(args.candidate, arch, skill_snapshot=True)
    contract = runtime_contract(report)
    verify_elf(args.supervisor, arch)
    supervisor_hash = sha256(args.supervisor)
    with tempfile.TemporaryDirectory(prefix="sigit-skill-", dir="/tmp") as folder:
        root = Path(folder).resolve()
        env = environment(root)
        stage = root / "stage"
        for name in ("package", "libraries"):
            shutil.copytree(args.candidate / name, stage / name)
        stage.chmod(0o700)
        for name in ("workspace", "config", "state", "skills"):
            (stage / name).mkdir(mode=0o700)
        selected = make_skill(stage / "skills", "chosen")
        hidden = make_skill(root / "outside", "hidden")
        contents = {f"{ROOT}/{selected['name']}/{name}": selected["path"] / name
                    for name in ("SKILL.md", "references/value.txt")}
        model_socket = root / "model.sock"
        workers = set()
        observed = dict.fromkeys(COUNTS, 0)
        with unix_server(model_socket, UnixModelHandler) as model:
            model.probe = SkillTurn(None, hidden)
            for mounted in (True, False):
                if not mounted:
                    selected["path"].rename(root / "removed-selection")
                config = stage / "config/sigit.json"
                descriptor = os.open(config, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
                with os.fdopen(descriptor, "w") as out:
                    json.dump({"model": MODEL, "token": model.key,
                               "skill_directories": [f"{ROOT}/{selected['name']}"] if mounted else []}, out)
                command = [str(args.supervisor), str(stage), "--skill-snapshot", str(model_socket)]
                with platform_process(command, stage / "workspace", env,
                                      root / f"supervisor-{mounted}.log") as peer:
                    hello = peer.call("initialize", {"protocolVersion": 1,
                                      "clientCapabilities": CAPABILITY if mounted else {}})[0]
                    require(hello["protocolVersion"] == 1 and hello["agentInfo"]["version"] == sigit.VERSION,
                            "unexpected siGit Skill candidate ACP identity")
                    owner = linux_process_stat(Path("/proc"), peer.child.pid)
                    chain = observe_gateway_process(owner, contract)
                    workers.update((worker["pid"], worker["start"]) for worker in chain)
                    pid = chain[0]["pid"]
                    if mounted:
                        observe_snapshot(pid, selected)
                        expect_mcp_rejection(peer)
                        observed["mcp_rejections"] += 1
                    else:
                        require(not list((Path("/proc") / str(pid) / "root/run/shiju/skills").iterdir()),
                                "removed selection remains visible in the sandbox")
                    session = peer.call("session/new", {"cwd": WORKSPACE, "mcpServers": []})[0]["sessionId"]
                    cases = (
                        ("activated", "skill", selected["name"], "allow_once", selected["body"]),
                        ("attachments_read", "read_file", selected["name"], "allow_once", selected["attachment"]),
                        ("unselected_calls", "skill", hidden["name"], None, None),
                        ("unselected_calls", "read_file", hidden["name"], None, None),
                        ("rejected_reads", "read_file", selected["name"], "reject_once", None),
                        ("wrong_id_reads", "read_file", selected["name"], "wrong_id", None),
                        ("wrong_path_reads", "read_file", selected["name"], "wrong_path", None),
                        ("revoked_reads", "read_file", selected["name"], "revoked", None),
                    ) if mounted else (("unmounted_turns", None, None, None, None),)
                    for label, action, name, decision, wanted in cases:
                        probe = model.probe = SkillTurn(selected if mounted else None, hidden,
                                                        action=action, request_name=name)
                        probe.expected = wanted
                        callbacks = NativeCallbacks(probe, session, decision, contents)
                        result, rows = peer.call("session/prompt", prompt(session, probe),
                                                 on_frame=lambda frame: callbacks.callback(peer, frame))
                        require(result["stopReason"] == "end_turn" and probe.failure is None
                                and probe.reply in "".join(text_updates(rows))
                                and probe.requests == (2 if action else 1),
                                f"siGit Skill ACP turn failed ({label})")
                        callbacks.validate()
                        check_acp_terminal(rows, probe)
                        observed[label] += (callbacks.opened if label.endswith("_reads")
                                            or label in ("activated", "attachments_read") else 1)
                check_reaped(workers)
        require(not model_socket.exists() and observed == COUNTS, "Skill probe results or socket cleanup disagree")
    require(not root.exists(), "native Skill snapshot fixture survived cleanup")
    write_json(args.isolation, dict(report, revision=SKILL_REVISION, supervisor_sha256=supervisor_hash,
                                    processes_reaped=True))
    write_json(args.skill, {
        "architecture": arch, "candidate_only": True, "formal_gateway": False,
        "revision": SKILL_REVISION, "source_tree_sha256": report["source_tree_sha256"],
        "engine_sha256": contract["files"]["package/sigit"]["sha256"], "supervisor_sha256": supervisor_hash,
        "observed_cases": observed, "mounted_read_only": True, "removed_socket_paths": 1,
    })


def match_snapshot_backing(pid, selected, parent):
    metadata = observe_snapshot(pid, selected)
    matches = []
    for path in parent.glob("shiju-reviewed-skills-*/skills"):
        try:
            if os.path.samestat(path.stat(), metadata):
                matches.append(path.parent)
        except FileNotFoundError:
            pass
    require(len(matches) == 1, "could not identify the request-owned Skill snapshot")
    return matches[0]


def check_permission_scope(url, query, session, row, probe, scope):
    metadata = row["metadata"]
    require(row["session_id"] == session and metadata["requested_channel"] == "desktop-acp"
            and metadata["title"] == probe.action and metadata["arguments"] == probe.arguments,
            "Skill approval does not bind the selected session, path or name")
    require(row["id"] != probe.call_id, "gateway confused approval and ACP call identities")
    # Desktop approval rows can carry a gateway-generated UI call ID. The
    # original ACP ID is checked in the terminal event and the model result.
    if scope is None:
        return
    foreign_query, foreign_session = scope
    route = f"/permission/{row['id']}/reply"
    expect_reply_error(url, f"/permission/{probe.call_id}/reply" + query, "once", 404)
    foreign = get(url, "/permission" + foreign_query)
    require(foreign_session != session and all(entry["id"] != row["id"] for entry in foreign),
            "foreign session workspace can observe the pending Skill approval")
    expect_reply_error(url, route + foreign_query, "once", 404)
    expect_reply_error(url, route + query, "always", 400)
    current = [entry["id"] for entry in get(url, "/permission" + query)
               if entry["session_id"] == session]
    require(current == [row["id"]], "a rejected reply consumed the original Skill approval")


def verify_formal_turn_result(probe, stream, *, historical_reads=None):
    kinds = [row["type"] for row in stream]
    reply_seen = probe.reply in "".join(row["delta"] for row in stream if row["type"] == "chat.delta")
    terminal = [(row["call_id"], row["status"]) for row in stream
                if row["type"] == "chat.tool" and row.get("kind") == "complete"]
    finish = [row.get("finish_reason") for row in stream if row["type"] == "chat.step_finish"]
    status = f"events={kinds}, finish={finish}, model_requests={probe.requests}, fixture_reply={reply_seen}"
    require(kinds.count("chat.done") == 1 and "chat.error" not in kinds,
            "formal gateway Skill turn did not close: " + status)
    if historical_reads is not None:
        markers = {"body": probe.selected["body"], "attachment": probe.selected["attachment"],
                   "pending": probe.selected["pending"], "hidden_body": probe.hidden["body"],
                   "hidden_attachment": probe.hidden["attachment"]}
        content_events = []
        for row in stream:
            encoded = json.dumps(row)
            for label, marker in markers.items():
                if marker in encoded:
                    content_events.append((row["type"], row.get("kind"), row.get("call_id"), label))
        allowed_history = {("chat.tool", "start", call_id, label) for label, call_id in historical_reads.items()}
        require(probe.requests == 1 and not reply_seen and finish == ["cancelled"]
                and terminal == [(probe.call_id, "failed")] and set(content_events) <= allowed_history,
                "revoked Skill did not cancel its original call without reading or reaching model continuation: "
                + f"{status}, terminal={terminal}, expected_id={probe.call_id}, content_events={content_events}")
        return len(content_events)
    require(reply_seen and probe.requests == (2 if probe.action else 1),
            "formal gateway Skill turn did not return the expected synthetic result: " + status)
    expected = [] if probe.action is None else [(probe.call_id, "completed" if probe.expected else "failed")]
    require(terminal == expected, "formal gateway changed the Skill call ID or terminal status")
    return 0


def run_formal_turn(url, query, session, probe, owner, contract, env, resources, *,
                    scope=None, approve=None, revoke=None, historical_reads=None):
    approval = None
    worker_ids, sockets, snapshots = resources
    request_id = secrets.token_hex(16)
    headers = {"X-VW-Stream-Request-ID": request_id}
    probe.serve.clear()
    with ThreadPoolExecutor(max_workers=1) as executor:
        pending = executor.submit(request, url, "/chat/stream" + query, body(session, probe.marker),
                                  timeout=65, extra_headers=headers)
        try:
            startup_deadline = time.monotonic() + 25
            try:
                while not probe.arrived.wait(0.05):
                    if pending.done():
                        pending.result()
                        raise AssertionError("formal Skill turn ended before reaching the synthetic model")
                    require(time.monotonic() < startup_deadline, "formal Skill turn did not reach the model")
                chain = observe_gateway_process(owner, contract)
                worker_ids.update((worker["pid"], worker["start"]) for worker in chain)
                pid = chain[0]["pid"]
                sockets.add(mounted_socket(pid, "relay.sock", "shiju-acp-relay-*"))
                if probe.selected is not None:
                    snapshots.add(match_snapshot_backing(pid, probe.selected, Path(env["TMPDIR"])))
                else:
                    require(not (Path("/proc") / str(pid) / "root/run/shiju/skills").exists(),
                            "formal gateway retained a removed Skill snapshot mount")
            finally:
                probe.serve.set()
            deadline = time.monotonic() + 40
            while not pending.done() and approval is None:
                rows = [row for row in get(url, "/permission" + query) if row["session_id"] == session]
                require(len(rows) <= 1 and time.monotonic() < deadline, "unexpected pending Skill approvals")
                if not rows:
                    time.sleep(0.04)
                    continue
                require(approve is not None, "gateway requested approval for an unselected Skill")
                row, = rows
                approval = f"/permission/{row['id']}/reply" + query
                check_permission_scope(url, query, session, row, probe, scope)
                if revoke is not None:
                    revoke()
                try:
                    require(get(url, approval, {"reply": "once" if approve else "reject"}) is True,
                            "unexpected gateway response to Skill approval")
                except GatewayError as error:
                    require(revoke is not None and error.status == 404,
                            "Skill permission vanished without a revision change")
            stream = events(pending.result(timeout=25))
        finally:
            if not pending.done():
                try:
                    get(url, f"/chat/stream/{request_id}/stop" + query, {}, method="POST", timeout=5)
                except (GatewayError, OSError):
                    pass
    require((approval is not None) is (approve is not None) and probe.failure is None,
            "gateway bypassed the requested Skill approval or returned an invalid model result")
    replayed = verify_formal_turn_result(probe, stream, historical_reads=historical_reads)
    if approval is not None:
        expect_reply_error(url, approval, "once", 404)
    return replayed


def select_profile(url, selected):
    get(url, "/global/config", {"agents": {PROFILE: {
        "enabled": True, "runtime": {"kind": "acp", "backend": "sigit"},
        "defaults": {"skills": {"mode": "fixed", "value": [selected["name"]]},
                     "mcp": {"mode": "fixed", "value": []}},
    }}}, method="PATCH")


def expect_link_rejection(url, query, session, model, selected, hidden, root):
    original = selected["path"] / "references/value.txt"
    backup = root / "original-skill-attachment"
    original.rename(backup)
    before = dict(model.requests)
    try:
        original.symlink_to(hidden["path"] / "references/value.txt")
        payload = body(session, "SIGIT-LINK-FIXTURE-" + secrets.token_hex(12))
        reason = "symbolic links inside skill sources are unsupported"
        try:
            stream = events(request(url, "/chat/stream" + query, payload, timeout=30))
        except GatewayError as error:
            require(error.status == 400 and reason in str(error), "gateway returned an unrelated link error")
        else:
            require(all(row["type"] != "chat.done" for row in stream) and
                    any(reason in str(row.get("error")) for row in stream if row["type"] == "chat.error"),
                    "gateway did not reject the linked Skill source during admission")
        require(model.requests == before and get(url, "/permission" + query) == [],
                "linked Skill reached model or approval dispatch")
    finally:
        original.unlink(missing_ok=True)
        backup.rename(original)
    require(original.read_text() == selected["attachment"], "regular Skill fixture was not restored")


def run_formal(args, approval, report):
    arch = host_architecture()
    runtime = approval["runtime"]
    require(runtime_contract(inspect_artifact(args.candidate, arch, skill_snapshot=True)) == runtime,
            "siGit Skill candidate differs from the independent review")
    require(sha256(args.gateway_bin) == args.gateway_sha256, "experimental gateway binary digest differs")
    report.update(architecture=arch, source_tree_sha256=approval["prepared_tree_sha256"],
                  engine_sha256=runtime["files"]["package/sigit"]["sha256"], gateway_sha256=args.gateway_sha256)
    with tempfile.TemporaryDirectory(prefix="sigit-skill-gateway-") as folder:
        root = Path(folder).resolve()
        workspace = root / "workspace"
        workspace.mkdir(mode=0o700)
        foreign_workspace = root / "foreign-workspace"
        foreign_workspace.mkdir(mode=0o700)
        env = environment(root)
        binary, report["gateway"] = verify_binary(args.gateway_bin, "gateway", arch, workspace, env)
        owner, workers, sockets, snapshots = {}, set(), set(), set()
        resources = (workers, sockets, snapshots)
        query = "?" + urlencode({"directory": str(workspace)})
        foreign_query = "?" + urlencode({"directory": str(foreign_workspace)})
        selected = make_skill(workspace / ".shiju-harness/skills", "chosen")
        hidden = make_skill(workspace / ".shiju-harness/skills", "hidden")
        selected["pending"] = secrets.token_hex(24)
        (selected["path"] / "references/pending.txt").write_text(selected["pending"])

        def started(pid):
            owner.update(linux_process_stat(Path("/proc"), pid))

        with model_server(ModelHandler, secrets.token_hex(32)) as model:
            model.requests, model.probe = {"get": 0, "post": 0}, SkillTurn(None, hidden)
            with gateway(str(binary), root, env, cwd=workspace, on_started=started, verify_cleanup=True) as url:
                report["stage"] = "install"
                check_installation(url, Path(env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime",
                                   args.candidate, runtime, skill_snapshot=True)
                report["cold_install_tamper_link_idempotence"] = True
                report["stage"] = "model_and_selection"
                configure(url, workspace, model)
                caps = get(url, "/acp-model-source/sigit")["model_source_capabilities"]
                require({"source": "session_model", "status": "supported"} in caps
                        and {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"} in caps,
                        "unexpected siGit Skill model capabilities")
                select_profile(url, selected)
                project = get(url, "/session" + query, {})
                session = select_draft_model(url, query, project["projectID"])
                foreign = get(url, "/session" + foreign_query, {})
                require(foreign["id"] != session, "foreign draft reused the selected Skill session")
                report["stage"] = "one_time_approval"
                accepted = {}
                for action, expected in (("skill", "body"), ("read_file", "attachment")):
                    probe = model.probe = SkillTurn(selected, hidden, action=action)
                    probe.expected = selected[expected]
                    run_formal_turn(url, query, session, probe, owner, runtime, env, resources,
                                    approve=True, scope=(foreign_query, foreign["id"]))
                    accepted[action] = probe.call_id
                require(len(set(accepted.values())) == 2, "Skill and attachment reused the same ACP call ID")
                report.update(original_approved_call_ids=accepted, wrong_http_ids_rejected=2,
                              foreign_session_workspace_replies_rejected=2, persistent_replies_rejected=2)
                report["stage"] = "link_admission"
                link_session = select_draft_model(url, query, project["projectID"])
                require(link_session != session, "link check reused the selected Skill session")
                expect_link_rejection(url, query, link_session, model, selected, hidden, root)
                report["linked_skill_sources_rejected_before_model"] = 1
                report["stage"] = "unselected_and_denied"
                for action in ("skill", "read_file"):
                    probe = model.probe = SkillTurn(selected, hidden, action=action, request_name=hidden["name"])
                    run_formal_turn(url, query, session, probe, owner, runtime, env, resources)
                probe = model.probe = SkillTurn(selected, hidden, action="read_file")
                run_formal_turn(url, query, session, probe, owner, runtime, env, resources, approve=False)
                report.update(unselected=2, denied_contents_returned=0)
                report["stage"] = "revoke_pending"
                pending_path = f"{ROOT}/{selected['name']}/references/pending.txt"
                probe = model.probe = SkillTurn(selected, hidden, action="read_file", read_path=pending_path)
                replayed = run_formal_turn(
                    url, query, session, probe, owner, runtime, env, resources, approve=True,
                    revoke=lambda: replace_session_mount(binary, root, env, workspace, session, []),
                    historical_reads={"body": accepted["skill"], "attachment": accepted["read_file"]},
                )
                require(get(url, "/permission" + query) == [], "revoked Skill left a permission pending")
                report.update(revoked_contents_returned=0, revoked_model_continuations=0,
                              revoked_call_id=probe.call_id, revoked_call_status="failed",
                              revoked_finish_reason="cancelled", approved_history_entries_replayed=replayed)
                report["stage"] = "unmounted_after_revoke"
                probe = model.probe = SkillTurn(None, hidden)
                run_formal_turn(url, query, session, probe, owner, runtime, env, resources)
                report["stage"] = "cleanup"
            check_reaped(workers)
            require(workers and sockets and snapshots and
                    all(not path.exists() for path in sockets | snapshots),
                    "siGit Skill process, Unix socket, or snapshot survived gateway cleanup")
    report.update(stage="complete", experimental_gateway_passed=True, selected=2, unselected=2,
                  denied_contents_returned=0, revoked_contents_returned=0, permission_replays_rejected=4,
                  unmounted_turns=1, reaped_relay_sockets=len(sockets), removed_snapshots=len(snapshots))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    inspect = modes.add_parser("inspect")
    native = modes.add_parser("native")
    review = modes.add_parser("prepare")
    formal = modes.add_parser("formal")
    for mode in (inspect, native, formal):
        mode.add_argument("--candidate", required=True, type=Path)
    for mode in (inspect, formal):
        mode.add_argument("--output", required=True, type=Path)
    for mode in (native, review, formal):
        mode.add_argument("--isolation", required=True, type=Path)
        mode.add_argument("--skill", required=True, type=Path)
    for mode in (review, formal):
        mode.add_argument("--approval", required=True, type=Path)
    native.add_argument("--supervisor", required=True, type=Path)
    review.add_argument("checkout", type=Path)
    formal.add_argument("--gateway-bin", required=True, type=Path)
    formal.add_argument("--gateway-sha256", required=True)
    args = parser.parse_args()
    if args.mode in ("native", "inspect", "formal"):
        outputs = [args.isolation, args.skill] if args.mode == "native" else [args.output]
        paths = {path.resolve() for path in outputs}
        require(len(paths) == len(outputs) and all(not os.path.lexists(path) for path in outputs),
                "use distinct, absent siGit receipt outputs")
    if args.mode == "native":
        run_native(args)
    elif args.mode == "inspect":
        write_json(args.output, dict(inspect_artifact(args.candidate, host_architecture(), skill_snapshot=True),
                                     revision=SKILL_REVISION))
    elif args.mode == "prepare":
        approval = review_inputs(args.approval, args.isolation, args.skill)
        prepare(args.checkout, approval)
    else:
        report = {"stage": "inputs", "revision": SKILL_REVISION, "experimental_only": True,
                  "experimental_gateway_passed": False, "formal_gateway": True, "production_approved": False}
        try:
            run_formal(args, review_inputs(args.approval, args.isolation, args.skill), report)
        except Exception as error:
            report["error_type"] = type(error).__name__
            if isinstance(error, AssertionError):
                report["assertion"] = str(error)
            if isinstance(error, GatewayError):
                report["http_status"] = error.status
            raise SystemExit(f"siGit Skill experiment failed at {report['stage']}: {report['error_type']}") from None
        finally:
            write_json(args.output, report)


if __name__ == "__main__":
    main()
