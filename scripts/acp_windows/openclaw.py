"""Verify OpenClaw Windows candidate inputs and the pending gateway contract."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "openclaw"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/openclaw.json"
INPUTS_ENV = "SHIJU_ACP_WINDOWS_OPENCLAW_INPUTS"
TARGETS = {"x64": ("x86_64", "0x8664"), "arm64": ("aarch64", "0xaa64")}
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_ID = "openclaw-windows-pending-probe"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKER = "openclaw_reviewed_windows_runtime_unavailable"


def candidate_for(verifier, arch):
    key, machine = TARGETS[arch]
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[key]
    candidate = target.get("candidate", {})
    check = verifier.check
    check(contract["key"] == AGENT and target["status"] == "pending",
          "openclaw_windows_contract_changed")
    check(candidate["npm"]["package"] == AGENT and candidate["npm"]["version"] == "2026.10.10"
          and candidate["executable"] == "bin/node.exe"
          and candidate["args"] == ["node_modules/openclaw/openclaw.mjs", "acp"],
          "openclaw_candidate_entry_changed")
    node = candidate["node"]
    check(node["package"] == f"node-win-{arch}" and node["version"] == "24.22.3"
          and node["files"][candidate["executable"]]["machine"] == machine,
          "openclaw_candidate_node_changed")
    native = candidate["native_dependencies"]
    dependencies = {
        f"@openclaw/fs-safe-win32-{arch}-msvc": "0.26.5",
        f"@openclaw/proc-safe-win32-{arch}-msvc": "0.4.2",
        f"@lydell/node-pty-win32-{arch}": "1.2.0-beta.15",
    }
    if arch == "x64":
        dependencies["sqlite-vec-windows-x64"] = "0.1.9"
    check(len(native) == len(dependencies)
          and {row["package"]: row["version"] for row in native} == dependencies
          and all(row["files"] and all(file["machine"] == machine for file in row["files"].values())
                  for row in native), "openclaw_candidate_native_dependencies_changed")
    return candidate


def verify_inputs(verifier, directory, artifacts):
    check = verifier.check
    check(directory.is_absolute() and directory.is_dir() and not verifier.linked(directory)
          and directory.resolve() == directory, "openclaw_inputs_invalid_path")
    for artifact in artifacts:
        archive = directory / artifact["url"].rsplit("/", 1)[-1]
        check(archive.is_file() and not verifier.linked(archive), "openclaw_input_missing_or_linked")
        check(archive.stat().st_size == artifact["size"], "openclaw_input_size_mismatch")
        check(verifier.sha256(archive) == artifact["sha256"], "openclaw_input_digest_mismatch")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def verify_gateway_gates(context, check):
    install = json.loads(context.request(INSTALL))
    check(install["supported"] is False and install["commands"] == [],
          "openclaw_unreviewed_install_advertised")
    check(install.get("unavailable_reason") == NO_ARTIFACT,
          "openclaw_install_unavailable_reason_mismatch")
    query = f"?install_id={INSTALL_ID}"
    require_rejection(context, check, f"{INSTALL}{query}&report=true", "POST", NO_ARTIFACT,
                      "openclaw_install_not_rejected")
    progress = json.loads(context.request(f"{INSTALL}/progress{query}"))
    check(progress is None, "openclaw_rejected_install_created_progress")
    cancelled = json.loads(context.request(f"{INSTALL}{query}", method="DELETE"))
    check(cancelled is False, "openclaw_rejected_install_still_cancellable")

    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "openclaw_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "openclaw_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "openclaw-fixture/openclaw-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"openclaw_{source}_not_rejected", {"agent": AGENT, "selection": selection})


def run(context):
    # The script runner defines its own Failure class in the context module.
    verifier = sys.modules[type(context).__module__]
    arch = context.architecture
    candidate = candidate_for(verifier, arch)
    artifacts = [candidate["npm"], candidate["node"], *candidate["native_dependencies"]]
    inputs = os.environ.get(INPUTS_ENV)
    if inputs:
        verify_inputs(verifier, Path(inputs), artifacts)
    context._report["openclaw_candidate"] = {
        "version": candidate["npm"]["version"],
        "architecture": arch,
        "archives": {artifact["package"]: artifact["sha256"] for artifact in artifacts},
        "local_archives_verified": len(artifacts) if inputs else 0,
    }
    verify_gateway_gates(context, verifier.check)
    raise verifier.Failure(BLOCKER)
