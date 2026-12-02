"""Verify Cortex Code's fixed native installation and closed Linux capability gates."""

import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process
from verify_acp_linux_backend import PHASES, verify_elf

from . import cortex_code

AGENT = "cortex-code"
PROFILE = "acp-cortex-code"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def get(context, phase, route, *args, **kwargs):
    return json.loads(context.request(phase, route, *args, **kwargs))


def install(context, manifest, target):
    phase = "installation"
    runtime = Path(context.env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
    revision = f"{AGENT}-{manifest['version']}-linux-{context.architecture}-native"
    executable = runtime / revision / manifest["entry"]
    context.check(phase, not executable.exists())
    context.check(phase, get(context, phase, INSTALLED)[AGENT] is False)
    context.check(phase, get(context, phase, INSTALL)["supported"] is True)
    for _ in range(2):
        receipt = get(context, phase, INSTALL + "?report=true", method="POST")
        if receipt.get("success") is not True:
            return None
        spec = get(context, phase, DEFAULTS)[AGENT]
        context.check(phase, spec["command"] == str(executable) and spec["args"] == manifest["args"])
        verify_elf(executable, context.architecture)
        digest = cortex_code.verify_linux_executable(executable, target["native_sha256"])
        context.effect(phase, digest == target["native_sha256"]
                       and get(context, phase, INSTALLED)[AGENT] is True)
    version = subprocess.run([str(executable), "--version"], cwd=context.workspace, env=context.env,
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    context.check(phase, version.returncode == 0 and version.stdout.strip() == b"Cortex Code v1.2.46")

    # Replace the private owned entry with an executable of the wrong digest.
    backup = executable.with_name("cortex-original")
    executable.rename(backup)
    try:
        executable.write_bytes(b"corrupt Cortex fixture")
        executable.chmod(0o700)
        context.rejection(phase, get(context, phase, INSTALLED)[AGENT] is False
                          and get(context, phase, DEFAULTS)[AGENT]["command"] != str(executable))
    finally:
        backup.replace(executable)
    context.check(phase, get(context, phase, INSTALLED)[AGENT] is True)
    return executable


def select_sources(context, query, session):
    phase = "session_model"
    capabilities = get(context, phase, "/acp-model-source/" + AGENT)["model_source_capabilities"]
    context.check(phase, {"source": phase, "status": "unsupported", "reason": "unsupported_cli"}
                  in capabilities)
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in capabilities)

    route = f"/session/{session}/acp-model-source" + query
    native = {"source": "cli_local"}
    selected = get(context, "cli_local", route, {"agent": AGENT, "selection": native}, method="PUT")
    context.check("cli_local", selected["selected_model"] == native)
    try:
        context.request(phase, route, {"agent": AGENT, "selection": {
            "source": phase, "model": f"cortex-fixture/{cortex_code.MODEL}",
        }}, method="PUT")
    except GatewayError as error:
        context.rejection(phase, error.status == 400
                          and "no verified entry point for the selected model source" in str(error))
    else:
        context.rejection(phase, False)
    options = get(context, phase, f"/session/{session}/acp-options" + query)
    context.check(phase, options["selected_model"] == native and options["connected"] is False)


def check_mount_gate(context, query):
    phase = "mounts"
    token = context.root / "mcp-token"
    token.write_text("private Cortex acceptance fixture")
    audit = context.root / "mcp-audit"
    with context.mcp_server("stdio", token, audit) as server:
        (context.workspace / ".vwacprc.json").write_text(json.dumps({"mcpServers": [server]}))
        context.request(phase, "/global/config", {"agents": {PROFILE: {"defaults": {
            "mcp": {"mode": "fixed", "value": [server["name"]]},
        }}}}, method="PATCH")
        session = get(context, phase, "/session" + query, {"title": "Cortex MCP gate"})["id"]
        options = get(context, phase, f"/session/{session}/acp-options" + query)
        context.check(phase, options.get("selected_model") is None and options["connected"] is False)
        body = {"session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)},
                "messages": [{"role": "user", "content": "Check the selected MCP fixture."}]}
        reason = "no verified Linux session MCP launch"
        try:
            stream = context.request(phase, "/chat/stream" + query, body)
        except GatewayError as error:
            rejected = error.status == 400 and reason in str(error)
        else:
            events = [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]
            rejected = (any(event["type"] == "chat.error" and reason in str(event.get("error"))
                            for event in events)
                        and all(event["type"] != "chat.done" for event in events))
        context.rejection(phase, rejected and not audit.exists())


def verify_candidate(context, executable, target):
    # The candidate ELF is checked separately and is never put on the gateway's PATH.
    candidate = context.root / "cortex-local"
    subprocess.run([sys.executable, "-I", str(cortex_code.PATCHES / "apply.py"), "--linux",
                    context.architecture, str(executable), str(candidate)],
                   cwd=context.workspace, env=context.env, stdin=subprocess.DEVNULL,
                   capture_output=True, timeout=60, check=True)
    verify_elf(candidate, context.architecture)
    digest = cortex_code.verify_linux_executable(candidate, target["local_sha256"])
    context.check("session_model", digest == target["local_sha256"])


def run(context):
    result = {phase: blocked("capability_unverified") for phase in PHASES}
    result["cli_local"] = blocked("credential_unavailable")
    result["session_model"] = blocked("source_unverified")
    manifest, target = cortex_code.linux_contract(context.architecture)
    executable = install(context, manifest, target)
    if executable is None:
        result["installation"] = blocked("artifact_unavailable")
        return result
    result["installation"] = {"status": "passed"}

    context.request("launch", "/global/config", {
        "workspace_dir": str(context.workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                             "defaults": {"skills": {"mode": "fixed", "value": []},
                                          "mcp": {"mode": "fixed", "value": []}}}},
    }, method="PATCH")
    query = "?" + urlencode({"directory": str(context.workspace)})
    session = get(context, "launch", "/session" + query, {"title": "Cortex Linux acceptance"})["id"]
    select_sources(context, query, session)
    # Native handshake is distinct from an authenticated gateway model turn.
    with platform_process([str(executable), *manifest["args"]], context.workspace, context.env,
                          context.root / "cortex-native.log") as peer:
        hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.check("launch", hello["protocolVersion"] == 1)
    result["launch"] = blocked("credential_unavailable")
    verify_candidate(context, executable, target)
    check_mount_gate(context, query)
    context.check("cleanup", not get(context, "cleanup", "/permission" + query))
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    result["cleanup"] = {"status": "passed"}
    return result
