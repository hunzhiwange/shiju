"""Exercise the stock TRAE Linux install and the gateway's fail-closed routes."""

import json
from mmap import ACCESS_READ, mmap
from pathlib import Path
import secrets
import shutil
import subprocess
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process
from verify_acp_linux_backend import PHASES, sha256, verify_elf
from verify_acp_model_source import ROOT
from verify_acp_skill_coexistence import make_skill

from . import trae

AGENT = "trae"
PROFILE = "acp-trae"
ARGS = ["acp", "serve"]
INSTALL = "/desktop/acp-install/trae"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
MANIFEST = ROOT / "patches/acp-model-source/trae/linux.json"
PASSED = {"status": "passed"}


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, path, body=None, *, method=None):
    return json.loads(context.request(phase, path, body, method=method))


def reject(context, phase, route, body, reason, *, method=None):
    try:
        stream = context.request(phase, route, body, method=method)
    except GatewayError as error:
        context.rejection(phase, error.status == 400 and reason in str(error))
    else:
        rows = [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]
        context.rejection(phase, any(row["type"] == "chat.error" and reason in str(row.get("error"))
                                     for row in rows)
                          and all(row["type"] != "chat.done" for row in rows))


def discovered(context, phase, entry):
    spec = get(context, phase, DEFAULTS)[AGENT]
    installed = get(context, phase, INSTALLED)[AGENT]
    if entry is None:
        return not spec["command"] and installed is False
    return (spec["command"] == str(entry) and spec["args"] == ARGS
            and not spec.get("env") and installed is True)


def install(context):
    phase = "installation"
    pin = json.loads(MANIFEST.read_text(encoding="utf-8"))
    target = pin["targets"][context.architecture]
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime" / pin["native_revision"]
    entry = runtime / pin["entry"]
    context.check(phase, pin["version"] == trae.VERSION and pin["entry"] == "traecli"
                  and pin["args"] == ARGS and not runtime.exists())
    context.check(phase, get(context, phase, INSTALL)["supported"] is True
                  and discovered(context, phase, None))
    if not shutil.which("python3", path=context.env["PATH"]):
        return None, blocked("runtime_unavailable")

    for _ in range(2):
        if get(context, phase, INSTALL + "?report=true", method="POST")["success"] is not True:
            return None, blocked("artifact_unavailable")
        context.effect(phase, discovered(context, phase, entry))
    context.check(phase, entry.resolve(strict=True) == entry
                  and {path.name for path in runtime.iterdir()} == {entry.name})
    verify_elf(entry, context.architecture)
    context.check(phase, sha256(entry) == target["executable_sha256"])
    with entry.open("rb") as binary, mmap(binary.fileno(), 0, access=ACCESS_READ) as image:
        context.check(phase, image.find(pin["build_commit"].encode("ascii")) >= 0)
    version = subprocess.run([str(entry), "--version"], cwd=context.workspace, env=context.env,
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0
                  and version.stdout.splitlines()[:1] == [f"trae-cli version {trae.VERSION}".encode()])

    with entry.open("r+b") as binary:
        binary.seek(-1, 2)
        original = binary.read(1)
        try:
            binary.seek(-1, 2)
            binary.write(bytes([original[0] ^ 1]))
            binary.flush()
            context.rejection(phase, discovered(context, phase, None))
        finally:
            binary.seek(-1, 2)
            binary.write(original)
    context.start_gateway()
    context.effect(phase, discovered(context, phase, entry))
    return entry, PASSED


def configure_profile(context, phase, **mounts):
    defaults = {kind: {"mode": "fixed", "value": mounts.get(kind, [])} for kind in ("skills", "mcp")}
    context.request(phase, "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": defaults}},
    }, method="PATCH")


def new_session(context, phase, query):
    return get(context, phase, "/session" + query, {"title": "TRAE Linux acceptance"})["id"]


def set_access(context, phase, query, session, granted):
    result = get(context, phase, f"/session/{session}/full-access" + query, granted, method="PUT")
    context.check(phase, result is granted)


def chat(context, session):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": "TRAE Linux gate fixture"}]}


def check_model_source(context, query, session):
    phase = "session_model"
    sources = get(context, phase, "/acp-model-source/trae")["model_source_capabilities"]
    context.check(phase, {"source": "cli_local", "status": "supported"} in sources)
    context.rejection(phase, {"source": "session_model", "status": "unsupported",
                              "reason": "unsupported_cli"} in sources)
    route = f"/session/{session}/acp-model-source" + query
    reject(context, phase, route, {"agent": AGENT, "selection": {"source": "session_model"}},
           "no verified entry point for the selected model source", method="PUT")
    options = get(context, "cli_local", route, {"agent": AGENT, "selection": {"source": "cli_local"}},
                  method="PUT")
    context.check("cli_local", options["selected_model"] == {"source": "cli_local"})


def check_mounts(context, query):
    phase = "mounts"
    skill = make_skill(context.workspace / ".shiju-harness/skills", "selected")
    attachment = context.root / "trae-mcp-value"
    attachment.write_text(secrets.token_hex(24))
    for transport in ("stdio", "sse"):
        audit = context.root / f"trae-{transport}-audit"
        with context.mcp_server(transport, attachment, audit) as mcp:
            config = context.workspace / ".vwacprc.json"
            config.write_text(json.dumps({"mcpServers": [mcp]}))
            try:
                for kind, name, reason in (
                    ("skills", skill["name"], "no verified Linux skill directory mount"),
                    ("mcp", mcp["name"], "no verified Linux session MCP launch"),
                ):
                    configure_profile(context, phase, **{kind: [name]})
                    session = new_session(context, phase, query)
                    set_access(context, phase, query, session, True)
                    reject(context, phase, "/chat/stream" + query, chat(context, session), reason)
                    context.check(phase, not audit.exists())
            finally:
                config.unlink()
                configure_profile(context, phase)


def run(context):
    results = {phase: blocked("capability_unverified") for phase in PHASES}
    results["session_model"] = blocked("source_unverified")
    entry, results["installation"] = install(context)
    if entry is None:
        results["launch"] = results["installation"]
        return results

    phase = "launch"
    spec = get(context, phase, DEFAULTS)[AGENT]
    status = get(context, phase, "/desktop/acp-diagnostic/trae-linux",
                 {key: spec[key] for key in ("command", "args")})
    context.effect(phase, status in ("connected", "authentication_required"))
    with platform_process([str(entry), *ARGS], context.workspace, context.env,
                          context.root / "trae-native.log") as peer:
        initialized, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check(phase, initialized["protocolVersion"] == 1)
        if status == "connected":
            session, _ = peer.call("session/new", {"cwd": str(context.workspace), "mcpServers": []})
            context.check(phase, bool(session["sessionId"]))
    results[phase] = PASSED
    results["cli_local"] = blocked("credential_unavailable")
    results["continuation"] = blocked("credential_unavailable")
    results["cancellation"] = blocked("credential_unavailable")
    results["recovery"] = blocked("credential_unavailable")

    query = "?" + urlencode({"directory": str(context.workspace)})
    configure_profile(context, phase)
    session = new_session(context, "session_model", query)
    check_model_source(context, query, session)
    for revoke in (False, True):
        if revoke:
            set_access(context, "approval", query, session, True)
            set_access(context, "approval", query, session, False)
        reject(context, "approval", "/chat/stream" + query, chat(context, session),
               "requires a current full access grant for native tools")
    check_mounts(context, query)

    context.check("cleanup", get(context, "cleanup", "/permission" + query) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    results["cleanup"] = PASSED
    return results
