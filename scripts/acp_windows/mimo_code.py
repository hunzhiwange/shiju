"""Verify the pinned MiMo Code install and its current Windows capability boundary."""

import json
from pathlib import Path
import re

from verify_acp_windows import (
    Failure,
    ROOT,
    check,
    http_body,
    linked,
    native_architecture,
    native_process,
    pe_architecture,
    sha256,
)

AGENT = "mimo-code"
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALLED = "/global/config/acp/installed"
CATALOG = "/global/config/acp/catalog"
CAPABILITIES = f"/acp-model-source/{AGENT}"
CONTRACT = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/mimo-code.json"


def installed(context):
    return json.loads(context.request(INSTALLED)).get(AGENT) is True


def install(context):
    return json.loads(http_body(
        context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320,
    ))


def check_sources(context):
    options = json.loads(context.request(CAPABILITIES))
    sources = options["model_source_capabilities"]
    expected = {"cli_local", "session_model"}
    check(len(sources) == len(expected) and {item["source"] for item in sources} == expected
          and all(item["status"] == "unsupported" and item["reason"] == "unsupported_cli"
                  for item in sources), "mimo_unreviewed_model_source_advertised")


def run(context):
    # This evidence is distinct from the public deep-turn and live adapter counts.
    evidence = context._report["mimo_code"] = {}
    check(context.model == "loopback", "mimo_native_model_route_unavailable")
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))[arch]
    check(contract["status"] == "reviewed" and contract["args"] == ["acp", "--pure"],
          "mimo_invalid_install_contract")
    expected_digest = contract["files"][contract["bin"]]
    version = contract["version"]
    check(not installed(context), "mimo_expected_cold_install")
    check(json.loads(context.request(INSTALL))["supported"] is True,
          "mimo_install_unavailable")
    check_sources(context)

    check(install(context)["success"] is True, "mimo_cold_install_failed")
    check(installed(context), "mimo_not_discovered_after_install")
    evidence["cold_install"] = True
    spec = json.loads(context.request(CATALOG))["defaults"][AGENT]
    entry = Path(spec["command"])
    expected_entry = (Path(context.env["LOCALAPPDATA"]) / "shiju" / "acp-runtime" / "windows"
                      / f"{AGENT}-{version}-{arch}" / contract["bin"])
    check(entry == expected_entry and not linked(entry) and spec["args"] == contract["args"],
          "mimo_wrong_discovered_entry")
    check(pe_architecture(entry) == context.architecture and sha256(entry) == expected_digest,
          "mimo_wrong_artifact")

    stamp = entry.stat().st_mtime_ns
    check(install(context)["success"] is True and stamp == entry.stat().st_mtime_ns,
          "mimo_install_not_idempotent")
    evidence["idempotent_install"] = True
    original_size = entry.stat().st_size
    with entry.open("ab") as stream:
        stream.write(b"shiju-windows-mimo-integrity-fixture")
    try:
        check(not installed(context), "mimo_tampered_artifact_discovered")
        check(install(context)["success"] is False, "mimo_tampered_install_accepted")
    finally:
        with entry.open("r+b") as stream:
            stream.truncate(original_size)
    check(sha256(entry) == expected_digest and installed(context), "mimo_artifact_restore_failed")
    evidence["tampered_install_rejected"] = True
    check_sources(context)
    evidence["model_sources_unsupported"] = True

    env = {f"MIMOCODE_DISABLE_{name}": "1" for name in
           ("AUTOUPDATE", "MODELS_FETCH", "PROJECT_CONFIG", "CLAUDE_CODE", "GIT")}
    log = context.root / "mimo-version.log"
    evidence["version_process"] = version_process = {}
    with native_process([str(entry), "--version"], context.workspace, {**context.env, **env},
                        log, version_process) as (child, _):
        check(native_architecture(child.handle) == context.architecture,
              "mimo_version_process_architecture_mismatch")
        check(child.wait(timeout=20) == 0, "mimo_version_command_failed")
    check(re.search(rf"(?m)^{re.escape(version)}\s*$",
                    log.read_text(encoding="utf-8", errors="replace")) is not None,
          "mimo_version_unverified")
    evidence["artifact"] = {"version": version, "architecture": context.architecture,
                            "sha256": expected_digest}

    # The desktop diagnostic exercises initialize only. It never prompts the
    # original supplier process, which has no reviewed tool boundary here.
    evidence["diagnostic"] = json.loads(context.request(
        "/desktop/acp-diagnostic/mimo-code-windows",
        {"command": str(entry), "args": contract["args"], "env": env},
    ))
    check(evidence["diagnostic"] in {"connected", "authentication_required"},
          "mimo_initialize_failed")
    raise Failure("mimo_windows_process_and_mcp_sandbox_unavailable")
