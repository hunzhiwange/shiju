"""Check the pinned Windows CLI and the Copilot gateway capability boundary."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "copilot"
VERSION = "1.0.105"
ENTRY = "copilot.exe"
ARGS = ["--acp", "--stdio", "--no-auto-update"]
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_REPORT = INSTALL + "?report=true"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
DEEP_BLOCKER = "copilot_windows_reviewed_session_model_unavailable"


def verify_install(context, verifier):
    check = verifier.check
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    path = (verifier.ROOT
            / "crates/libs/acp-agent-registry/src/managed_runtime/windows/copilot.json")
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["version"] == VERSION and target["bin"] == ENTRY
          and target["args"] == ARGS and set(target["files"]) == {ENTRY},
          "copilot_release_contract_changed")

    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "copilot_install_not_cold")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "copilot_managed_install_not_advertised")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args"), "copilot_uninstalled_entry_exposed")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "copilot_cold_install_failed")
    entry = runtime / ENTRY
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve() and spec["args"] == ARGS,
          "copilot_gateway_entry_mismatch")
    digest = target["files"][ENTRY]
    check(not verifier.linked(runtime) and entry.is_file() and not verifier.linked(entry)
          and entry.resolve().is_relative_to(context.root.resolve())
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == digest
          and {item.name for item in runtime.iterdir()} == {ENTRY},
          "copilot_installed_identity_mismatch")
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "copilot_install_not_discovered")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "copilot_install_not_idempotent")
    verify_tamper_rejection(context, entry, check)

    receipt = {"architecture": context.architecture, "version": VERSION, "entry_sha256": digest,
               "archive_sha256": target["archive_sha256"]}
    log = context.root / "copilot-version.log"
    with verifier.native_process(
        [str(entry), "--no-auto-update", "--version"], context.workspace, context.env, log, receipt,
    ) as (child, _job):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "copilot_version_process_architecture_mismatch")
        check(child.wait(timeout=20) == 0, "copilot_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(rf"(?<![\w.]){re.escape(VERSION)}(?![\w.])", output) is not None,
          "copilot_version_mismatch")
    check(receipt.get("remaining_processes") == 0, "copilot_version_cleanup_unverified")
    context._report["copilot_install"] = receipt


def verify_tamper_rejection(context, entry, check):
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "copilot_tampered_install_discovered")
            report = json.loads(context.request(INSTALL_REPORT, method="POST"))
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "copilot_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(json.loads(context.request(INSTALLED))[AGENT] is True,
          "copilot_restored_install_not_discovered")


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(len(sources) == 2
          and {"source": "cli_local", "status": "supported"} in sources
          and {"source": "session_model", "status": "unsupported",
               "reason": "unsupported_cli"} in sources, "copilot_model_source_gate_mismatch")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    native = {"source": "cli_local"}
    selected = json.loads(context.request(route, {"agent": AGENT, "selection": native}, method="PUT"))
    check(selected["selected_model"] == native, "copilot_cli_local_selection_not_confirmed")

    try:
        context.request(route, {"agent": AGENT, "selection": {"source": "session_model"}}, method="PUT")
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                  "copilot_session_model_wrong_rejection")
    else:
        check(False, "copilot_session_model_not_rejected")


def run(context):
    verifier = sys.modules[type(context).__module__]
    verify_install(context, verifier)
    verify_sources(context, verifier.check)
    verifier.check(False, DEEP_BLOCKER)
