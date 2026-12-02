"""Exercise the bundled Employee ACP through the Linux gateway.

Supply disposable, authorized test accounts as JSON on stdin from a private file.
Without that file, only the bundled entry point and local rejection paths are probed.
"""
import hashlib
import json
import os
import secrets
import stat
import subprocess
import sys
from urllib.parse import urlencode

from verify_acp_approval import GatewayError


BACKEND = "employee-acp"
PROFILE = "acp-employee-acp"
CREDENTIAL = "X-Vibewindow-Shiju-Credential"


def read_accounts():
    metadata = os.fstat(sys.stdin.fileno())
    if not stat.S_ISREG(metadata.st_mode):
        return None
    if metadata.st_uid != os.getuid() or metadata.st_mode & 0o077 or metadata.st_size > 16384:
        raise ValueError("invalid Employee ACP account file")
    data = json.load(sys.stdin)
    if not isinstance(data, dict) or set(data) != {"accounts", "shared_employee_id"}:
        raise ValueError("invalid Employee ACP account file")
    accounts = data["accounts"]
    if not isinstance(accounts, list) or len(accounts) != 2:
        raise ValueError("expected two Employee ACP accounts")
    for account in accounts:
        if not isinstance(account, dict) or set(account) != {"credential", "private_employee_id"}:
            raise ValueError("invalid Employee ACP account")
        if any(not isinstance(value, str) or not value.strip() for value in account.values()):
            raise ValueError("invalid Employee ACP account value")
    if accounts[0]["credential"] == accounts[1]["credential"]:
        raise ValueError("expected distinct Employee ACP credentials")
    shared = data["shared_employee_id"]
    if not isinstance(shared, str) or not shared.strip():
        raise ValueError("invalid shared employee target")
    return accounts, shared


def rejected(context, phase, status, path, body=None, method=None, *, headers=None, detail=None):
    try:
        context.request(phase, path, body, method, extra_headers=headers)
    except GatewayError as error:
        context.rejection(phase, error.status == status and (detail is None or detail in str(error)))
    else:
        context.rejection(phase, False)


def chat(marker, *, kind=None, employee=None, session=None):
    body = {"messages": [{"role": "user", "content": marker}]}
    if kind is not None:
        body.update(agent=PROFILE, options={"employee_target": {"kind": kind, "employee_id": employee}})
    if session is not None:
        body["session_id"] = session
    return body


def reply(context, phase, path, headers, body, marker, other_marker, *, streaming=False):
    raw = context.request(phase, path, body, extra_headers=headers)
    events = [json.loads(line[5:]) for line in raw.splitlines() if line.startswith("data:")]
    done = [event for event in events if event["type"] == "chat.done"]
    deltas = [event["delta"] for event in events if event["type"] == "chat.delta" and event["delta"]]
    text = "".join(deltas)
    context.check(phase, len(done) == 1 and done[0].get("finish_reason") != "cancelled")
    context.check(phase, not any(
        event["type"] in ("chat.error", "chat.tool", "chat.tool_calls") for event in events
    ))
    if streaming:
        context.check(phase, len(deltas) > 1)
    context.effect(phase, text.count(marker) == 1 and other_marker not in text)
    session = done[0]["session_id"]
    context.check(phase, isinstance(session, str) and session.startswith("ses_"))
    return session


def run(context):
    passed = {"status": "passed"}
    missing = {"status": "blocked", "reason": "credential_unavailable"}
    unverified = {"status": "blocked", "reason": "capability_unverified"}
    results = dict.fromkeys(("launch", "cli_local", "continuation", "recovery"), missing)
    results.update(dict.fromkeys(("cancellation", "mounts", "approval"), unverified))

    install = "/desktop/acp-install/" + BACKEND
    instructions = json.loads(context.request("installation", install))
    installed = json.loads(context.request("installation", "/global/config/acp/installed"))
    context.check("installation", installed.get(BACKEND) is True)
    context.check("installation", instructions["supported"] is False and instructions["commands"] == [])
    rejected(context, "installation", 400, install, method="POST")
    help_page = subprocess.run([str(context.gateway_bin), BACKEND, "--help"],
                               env=context.env, cwd=context.workspace, stdin=subprocess.DEVNULL,
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=10)
    context.effect("installation", help_page.returncode == 0 and b"--employee-id" in help_page.stdout)
    results["installation"] = passed

    diagnostic = "/desktop/acp-diagnostic/" + BACKEND
    probe = {"builtin": BACKEND}
    context.effect("launch", json.loads(context.request("launch", diagnostic, probe)) == "connected")
    rejected(context, "launch", 400, "/global/config",
             {"acp": {BACKEND: {"command": "/fixture-must-not-run", "args": [], "env": {}}}},
             "PATCH", detail="launch configuration is reserved")
    query = "?" + urlencode({"directory": str(context.workspace)})
    stream = "/chat/stream" + query
    rejected(context, "launch", 401, stream, chat("missing credential", kind="private", employee="fixture"),
             detail="requires the current SHIJU account")
    session = json.loads(context.request("session_model", "/session" + query, {}))["id"]
    rejected(context, "session_model", 400, f"/session/{session}/acp-model-source" + query,
             {"agent": BACKEND, "selection": {"source": "session_model"}}, "PUT",
             detail="no verified entry point for the selected model source")
    results["session_model"] = {"status": "not_supported", "reason": "unsupported_by_version"}

    account_file = read_accounts()
    cleanup_headers = None
    if account_file is not None:
        accounts, shared = account_file
        local = []
        skeys = []
        for user in ("101", "102"):
            token = secrets.token_urlsafe(32)
            local.append({"Authorization": "Bearer " + token, "X-User-ID": user})
            skeys.append({"user_id": user, "name": "acceptance",
                          "skey_hash": hashlib.sha256(token.encode()).hexdigest()})
        context.request("launch", "/global/config",
                        {"gateway": {"auth_enabled": True, "skeys": skeys}}, "PATCH")
        headers = [{**scope, CREDENTIAL: account["credential"]} for scope, account in zip(local, accounts)]
        cleanup_headers = local[0]
        markers = ["shiju-" + secrets.token_hex(12) for _ in accounts]
        sessions = {}
        recall = ("Repeat the private test marker from the first message exactly once, "
                  "then write a long explanation of how a marker is used to test conversation continuity.")
        for index, account in enumerate(accounts):
            own = headers[index]
            marker, other = markers[index], markers[1 - index]
            first = f"Repeat this marker exactly once: {marker}. Then write three paragraphs about rain."
            for kind, employee in (("private", account["private_employee_id"]), ("shared", shared)):
                session = reply(context, "cli_local", stream, own,
                                chat(first, kind=kind, employee=employee), marker, other, streaming=True)
                sessions[index, kind] = session
                context.check("continuation", reply(
                    context, "continuation", stream, own, chat(recall, session=session),
                    marker, other, streaming=True,
                ) == session)
        context.check("continuation", len(set(sessions.values())) == len(sessions))
        results.update(launch=passed, cli_local={"status": "passed", "upstream": "supplier"},
                       continuation=passed)

        context.start_gateway()
        for (index, kind), session in sessions.items():
            own = headers[index]
            context.check("recovery", reply(
                context, "recovery", stream, own, chat(recall, session=session),
                markers[index], markers[1 - index],
            ) == session)
            other = 1 - index
            rejected(context, "recovery", 404, f"/session/{session}" + query, headers=headers[other])
            context.check("recovery", json.loads(context.request(
                "recovery", f"/session/{session}/message" + query, extra_headers=headers[other],
            )) == [])
            # Keep the local pairing fixed so this rejection specifically checks IAM binding.
            rejected(context, "recovery", 401, stream, chat("wrong account", session=session),
                     headers={**local[index], CREDENTIAL: accounts[other]["credential"]},
                     detail="belongs to another SHIJU account")
            wrong_kind = "shared" if kind == "private" else "private"
            rejected(context, "recovery", 400, stream,
                     chat("wrong target", kind=wrong_kind, employee=shared, session=session), headers=own)
        context.request("recovery", "/chat/employee-account/revoke", method="POST", extra_headers=headers[0])
        rejected(context, "recovery", 401, stream,
                 chat("revoked account", session=sessions[0, "shared"]), headers=headers[0])
        results["recovery"] = passed

    context.check("cleanup", json.loads(context.request(
        "cleanup", "/global/config/acp/installed", extra_headers=cleanup_headers,
    )).get(BACKEND) is True)
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    results["cleanup"] = passed
    return results
