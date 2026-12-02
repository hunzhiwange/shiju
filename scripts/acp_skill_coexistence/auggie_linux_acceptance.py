"""Check Auggie native discovery and the production Linux capability gates."""

import json
import os
from pathlib import Path
import shutil
from urllib.parse import urlencode

from verify_acp_approval import GatewayError
from verify_acp_integration import platform_process

from . import auggie

INSTALL_ROUTE = "/desktop/acp-install/auggie"


def blocked(reason):
    return {"status": "blocked", "reason": reason}


def check_source_gate(context, query, session):
    capabilities = json.loads(context.request("session_model", "/acp-model-source/auggie"))
    sources = capabilities["model_source_capabilities"]
    context.check("session_model", {"source": "cli_local", "status": "supported"} in sources)
    context.check("session_model", [item for item in sources if item["source"] == "session_model"]
                  == [{"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"}])
    route = f"/session/{session}/acp-model-source" + query
    try:
        context.request("session_model", route,
                        {"agent": "auggie", "selection": {"source": "session_model"}}, method="PUT")
    except GatewayError as error:
        context.rejection("session_model", error.status == 400 and
                          "no verified entry point for the selected model source" in str(error))
    else:
        context.check("session_model", False)

    native = json.loads(context.request("cli_local", route,
        {"agent": "auggie", "selection": {"source": "cli_local"}}, method="PUT"))
    context.check("cli_local", native.get("selected_model") == {"source": "cli_local"})


def install_native(context, prefix):
    phase = "installation"
    instructions = json.loads(context.request(phase, INSTALL_ROUTE))
    if not instructions["supported"] or any(
            shutil.which(program, path=context.env["PATH"]) is None for program in ("node", "npm")):
        return None, blocked("runtime_unavailable")

    contract = json.loads((auggie.MANAGED_DIR / "contracts.json").read_text())["auggie"]
    package = prefix / "lib/node_modules" / contract["package"]
    context.check(phase, not package.exists())
    for _ in range(2):
        report = json.loads(context.request(phase, INSTALL_ROUTE + "?report=true", method="POST"))
        if report.get("success") is not True:
            return None, blocked("artifact_unavailable")
        spec = json.loads(context.request(phase, "/global/config/acp/defaults"))["auggie"]
        command = Path(spec["command"])
        context.check(phase, command.is_absolute() and spec["args"] == ["--acp"])
        try:
            entry, _ = auggie.verify_package_entry(command, package, contract, original=True)
        except (FileNotFoundError, AssertionError):
            # The generic npm route may have installed a different release.
            # Never execute that release or report it as a verified install.
            return None, blocked("artifact_unavailable")
        auggie.verify_version(entry, context.env)
        context.effect(phase, True)
    return entry, {"status": "passed"}


def run(context):
    prefix = context.root / "npm"
    context.env.update(npm_config_prefix=str(prefix), npm_config_ignore_scripts="true",
                       AUGMENT_DISABLE_AUTO_UPDATE="1")
    context.env["PATH"] = str(prefix / "bin") + os.pathsep + context.env["PATH"]
    context.start_gateway()
    query = "?" + urlencode({"directory": str(context.workspace)})
    route = "/session" + query
    session = json.loads(context.request("launch", route, {"title": "Auggie Linux acceptance"}))["id"]
    check_source_gate(context, query, session)
    entry, installation = install_native(context, prefix)
    if entry is not None:
        # An unauthenticated native handshake checks the installed artifact.
        # Formal Auggie prompt execution requires a supplier account and a current grant.
        with platform_process([str(entry), "--acp"], context.workspace, context.env,
                              context.root / "auggie-native.log") as client:
            initialized, _ = client.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            context.check("launch", initialized["protocolVersion"] == 1)

    context.request("cleanup", f"/session/{session}" + query)
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    return {
        "installation": installation,
        "launch": blocked("credential_unavailable" if entry else installation["reason"]),
        "cli_local": blocked("credential_unavailable"),
        "session_model": blocked("source_unverified"),
        "continuation": blocked("credential_unavailable"),
        "cancellation": blocked("capability_unverified"),
        "recovery": blocked("capability_unverified"),
        "mounts": blocked("capability_unverified"),
        "approval": blocked("capability_unverified"),
        "cleanup": {"status": "passed"},
    }
