"""Verify the pinned MiMo Code install and its current Windows capability boundary."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "mimo-code"
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALLED = "/global/config/acp/installed"
CATALOG = "/global/config/acp/catalog"
CAPABILITIES = f"/acp-model-source/{AGENT}"
SOURCES = ("cli_local", "session_model")
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"


def installed(context):
    return json.loads(context.request(INSTALLED)).get(AGENT) is True


def install(context, verifier):
    return json.loads(verifier.http_body(
        context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320,
    ))


def check_sources(context, check):
    options = json.loads(context.request(CAPABILITIES))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == len(SOURCES) and all(
        {"source": source, "status": "unsupported", "reason": "unsupported_cli"} in sources
        for source in SOURCES
    ), "mimo_unreviewed_model_source_advertised")
    check("verified_cli_release" not in options and "verified_platform" not in options,
          "mimo_unverified_windows_model_metadata")


def check_source_rejections(context, check):
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        category = f"mimo_{source}_selection_not_rejected"
        try:
            context.request(route, {"agent": AGENT, "selection": {"source": source}}, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.loads(error.read(4096)).get("error")
                      == NO_MODEL_SOURCE, category)
        else:
            check(False, category)


def run(context):
    # The verifier runs as __main__. Use its Failure class so the public receipt
    # retains the precise failure category and can still redact unknown errors.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    # This evidence is distinct from the public deep-turn and live adapter counts.
    evidence = context._report["mimo_code"] = {}
    check(context.model == "loopback", "mimo_native_model_route_unavailable")
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    contract_path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/mimo-code.json"
    contract = json.loads(contract_path.read_text(encoding="utf-8"))[arch]
    check(contract["status"] == "reviewed" and contract["args"] == ["acp", "--pure"],
          "mimo_invalid_install_contract")
    expected_digest = contract["files"][contract["bin"]]
    version = contract["version"]
    check(not installed(context), "mimo_expected_cold_install")
    check(json.loads(context.request(INSTALL))["supported"] is True,
          "mimo_install_unavailable")
    check_sources(context, check)

    check(install(context, verifier)["success"] is True, "mimo_cold_install_failed")
    check(installed(context), "mimo_not_discovered_after_install")
    evidence["cold_install"] = True
    spec = json.loads(context.request(CATALOG))["defaults"][AGENT]
    entry = Path(spec["command"])
    config_dir = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config_dir) if config_dir else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{version}-{arch}"
    check(entry == runtime / contract["bin"] and entry.is_absolute()
          and entry.resolve().is_relative_to(context.root.resolve())
          and not verifier.linked(runtime) and not verifier.linked(entry)
          and spec["args"] == contract["args"],
          "mimo_wrong_discovered_entry")
    check(verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == expected_digest,
          "mimo_wrong_artifact")

    stamp = entry.stat().st_mtime_ns
    check(install(context, verifier)["success"] is True and stamp == entry.stat().st_mtime_ns,
          "mimo_install_not_idempotent")
    evidence["idempotent_install"] = True
    original_size = entry.stat().st_size
    with entry.open("ab") as stream:
        stream.write(b"shiju-windows-mimo-integrity-fixture")
    try:
        check(not installed(context), "mimo_tampered_artifact_discovered")
        report = install(context, verifier)
        check(report["success"] is False and report["message"] == "Windows ACP artifact checksum mismatch",
              "mimo_tampered_install_not_rejected_by_checksum")
    finally:
        with entry.open("r+b") as stream:
            stream.truncate(original_size)
    check(verifier.sha256(entry) == expected_digest and installed(context),
          "mimo_artifact_restore_failed")
    evidence["tampered_install_rejected"] = True
    check_sources(context, check)
    check_source_rejections(context, check)
    evidence["model_sources_unsupported"] = True

    env = {f"MIMOCODE_DISABLE_{name}": "1" for name in
           ("AUTOUPDATE", "MODELS_FETCH", "PROJECT_CONFIG", "CLAUDE_CODE", "GIT")}
    log = context.root / "mimo-version.log"
    evidence["version_process"] = version_process = {}
    with verifier.native_process([str(entry), "--version"], context.workspace, {**context.env, **env},
                                 log, version_process) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "mimo_version_process_architecture_mismatch")
        check(child.wait(timeout=20) == 0, "mimo_version_command_failed")
    check(re.search(rf"(?m)^{re.escape(version)}\s*$",
                    log.read_text(encoding="utf-8", errors="replace")) is not None,
          "mimo_version_unverified")
    evidence["artifact"] = {"version": version, "architecture": context.architecture,
                            "sha256": expected_digest}

    # The desktop diagnostic exercises initialize only. It never prompts the
    # original supplier process, which has no reviewed tool boundary here.
    diagnostic = json.loads(context.request(
        "/desktop/acp-diagnostic/mimo-code-windows",
        {"command": str(entry), "args": contract["args"], "env": env},
    ))
    known = ("connected", "authentication_required", "startup_failed", "handshake_failed",
             "timed_out", "cancelled")
    evidence["diagnostic"] = diagnostic if diagnostic in known else "unexpected"
    check(diagnostic in known[:2], "mimo_initialize_failed")
    raise verifier.Failure("mimo_windows_process_and_mcp_sandbox_unavailable")
