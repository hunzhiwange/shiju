"""Verify the fixed VT Code install and launch gates on a private Windows gateway."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "vtcode"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = f"/acp-model-source/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
VERSION = "0.183.0"
EXE_SHA256 = "ed46491ffe0c9c659e8cb78c4b467a740a3574b48d863984f44f2034ffd448b5"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"


def install(context, verifier):
    return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                         method="POST", timeout=320))


def reject(context, check, route, method, message, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == message,
                  category)
    else:
        check(False, category)


def check_model_sources(context, check):
    options = json.loads(context.request(SOURCES))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == 2
          and {row["source"] for row in sources} == {"cli_local", "session_model"}
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "vtcode_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "vtcode_historical_release_advertised")
    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in ("cli_local", "session_model"):
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "vtcode-fixture/vtcode-windows"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, "vtcode_model_source_not_rejected",
               {"agent": AGENT, "selection": selection})


def check_altered_entry(context, verifier, entry, offset, replacement, architecture):
    check = verifier.check
    with entry.open("r+b") as image:
        image.seek(offset)
        original = image.read(len(replacement))
        check(len(original) == len(replacement) and original != replacement,
              "vtcode_bad_negative_fixture")
        image.seek(offset)
        image.write(replacement)
    try:
        check(verifier.pe_architecture(entry) == architecture, "vtcode_bad_negative_fixture")
        check(json.loads(context.request(INSTALLED))[AGENT] is False,
              "vtcode_altered_entry_discovered")
        spec = json.loads(context.request(DEFAULTS))[AGENT]
        check(spec["command"] == "" and not spec.get("args"),
              "vtcode_altered_entry_exposed")
        report = install(context, verifier)
        check(report["success"] is False and report["message"] == "Windows ACP artifact checksum mismatch",
              "vtcode_altered_entry_not_rejected")
    finally:
        with entry.open("r+b") as image:
            image.seek(offset)
            image.write(original)
    check(verifier.sha256(entry) == EXE_SHA256
          and json.loads(context.request(INSTALLED))[AGENT] is True,
          "vtcode_fixture_not_restored")


def check_stock_entry(context, verifier, entry, evidence):
    check = verifier.check
    evidence["version_process"] = version_process = {}
    log = context.root / "vtcode-version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace, context.env,
                                 log, version_process) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "vtcode_version_wrong_process_architecture")
        check(child.wait(timeout=20) == 0, "vtcode_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(rf"(?<![\w.])v?{re.escape(VERSION)}(?![\w.])", output) is not None,
          "vtcode_version_mismatch")
    check(version_process.get("remaining_processes") == 0, "vtcode_version_cleanup_unverified")
    result = json.loads(context.request("/desktop/acp-diagnostic/vtcode-windows", {
        "command": str(entry), "args": ["acp"],
        "env": {"VT_ACP_ENABLED": "1", "VT_ACP_ZED_ENABLED": "1"},
    }))
    evidence["diagnostic"] = result if result in (
        "connected", "authentication_required", "startup_failed", "handshake_failed",
        "timed_out", "cancelled",
    ) else "unexpected"
    check(result in ("connected", "authentication_required"), "vtcode_stock_initialize_failed")


def check_x64_install(context, verifier):
    check = verifier.check
    local = Path(context.env["LOCALAPPDATA"])
    config = Path(context.env.get("VIBEWINDOW_CONFIG_DIR", local / "shiju"))
    runtime = config / "acp-runtime/windows" / f"{AGENT}-{VERSION}-x86_64"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "vtcode_install_not_cold")
    report = install(context, verifier)
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "vtcode_cold_install_failed")

    entry = runtime / "vtcode.exe"
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == ["acp"], "vtcode_gateway_entry_mismatch")
    check(entry.is_file() and not verifier.linked(entry) and not verifier.linked(runtime)
          and verifier.pe_architecture(entry) == "x64" and verifier.sha256(entry) == EXE_SHA256,
          "vtcode_installed_identity_mismatch")
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "vtcode_install_not_discovered")

    evidence = context._report["vtcode_install"] = {
        "architecture": context.architecture, "version": VERSION, "entry_sha256": EXE_SHA256,
        "cold_install": True,
    }
    report = install(context, verifier)
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "vtcode_install_not_idempotent")
    evidence["idempotent"] = True

    with entry.open("rb") as image:
        image.seek(0x3C)
        machine_offset = int.from_bytes(image.read(4), "little") + 4
        last_byte = image.seek(-1, 2)
        changed_byte = bytes([image.read(1)[0] ^ 1])
    check_altered_entry(context, verifier, entry, last_byte, changed_byte, "x64")
    evidence["tamper_rejected"] = True
    check_altered_entry(context, verifier, entry, machine_offset,
                        (0xAA64).to_bytes(2, "little"), "arm64")
    evidence["wrong_architecture_rejected"] = True
    check_stock_entry(context, verifier, entry, evidence)


def run(context):
    # Keep failure categories visible when the verifier runs as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    x64 = context.architecture == "x64"
    instructions = json.loads(context.request(INSTALL))
    expected_reason = None if x64 else NO_ARTIFACT
    check(instructions["supported"] is x64 and instructions["commands"] == []
          and instructions.get("unavailable_reason") == expected_reason,
          "vtcode_install_capability_mismatch")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args"), "vtcode_uninstalled_entry_exposed")

    if not x64:
        reject(context, check, INSTALL, "POST", NO_ARTIFACT, "vtcode_arm64_install_not_rejected")
        check_model_sources(context, check)
        raise verifier.Failure("vtcode_arm64_native_artifact_missing")

    check_x64_install(context, verifier)
    check_model_sources(context, check)
    # Install identity and negative launch gates cannot satisfy deep acceptance.
    raise verifier.Failure("vtcode_windows_reviewed_isolated_launch_missing")
