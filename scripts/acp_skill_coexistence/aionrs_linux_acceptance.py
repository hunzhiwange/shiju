"""Check Linux aionrs discovery and gates through the production gateway."""

import json
from pathlib import Path

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process


def run(context):
    route = "/desktop/acp-install/aionrs"
    instructions = json.loads(context.request("installation", route))
    context.check("installation", instructions["supported"] is False)
    try:
        context.request("installation", route, method="POST")
    except GatewayError as error:
        context.rejection("installation", error.status == 400)
    else:
        context.check("installation", False)

    defaults = json.loads(context.request("launch", "/global/config/acp/defaults"))
    spec = defaults["aionrs"]
    bridge = Path(spec["command"]).resolve(strict=True)
    context.check("launch", bridge == context.aionrs_bin and spec.get("args", []) == [])
    with platform_process([str(bridge)], context.workspace, context.env,
                          context.root / "aionrs-bridge.log") as process:
        initialize, _ = process.call("initialize", {
            "protocolVersion": 1, "clientCapabilities": {},
        })
        context.effect("launch", initialize["protocolVersion"] == 1)

    options = json.loads(context.request("session_model", "/acp-model-source/aionrs"))
    caps = {item["source"]: item for item in options["model_source_capabilities"]}
    context.rejection("session_model", caps["session_model"] == {
        "source": "session_model", "status": "unsupported", "reason": "unsupported_cli",
    })
    context.check("session_model", options["acp_model_source"] == "cli_local"
                  and caps["cli_local"]["status"] == "supported")

    # An ACP initialize response proves the bridge can start. Opening a session
    # also needs the independently reviewed native engine and its host boundary.
    return {
        "installation": {"status": "blocked", "reason": "artifact_unavailable"},
        "launch": {"status": "blocked", "reason": "artifact_unavailable"},
        "cli_local": {"status": "blocked", "reason": "artifact_unavailable"},
        "session_model": {"status": "blocked", "reason": "capability_unverified"},
        "continuation": {"status": "blocked", "reason": "artifact_unavailable"},
        "cancellation": {"status": "blocked", "reason": "artifact_unavailable"},
        "recovery": {"status": "blocked", "reason": "capability_unverified"},
        "mounts": {"status": "blocked", "reason": "capability_unverified"},
        "approval": {"status": "blocked", "reason": "capability_unverified"},
        "cleanup": {"status": "blocked", "reason": "artifact_unavailable"},
    }
