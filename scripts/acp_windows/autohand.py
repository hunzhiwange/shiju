"""Verify the pinned AutoHand Windows installation and model source gates."""

import json
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "autohand"
VERSION = "0.9.11"
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_REPORT = INSTALL + "?report=true"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
OPTIONAL_INSTALL_ENV = {
    "AUTOHAND_SKIP_AHTRACES_INSTALL": "1",
    "AUTOHAND_SKIP_COMPUTER_CONTROL_INSTALL": "1",
}


def verify_install(context, verifier):
    check = verifier.check
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/autohand.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))[arch]
    check(contract["version"] == VERSION, "autohand_contract_version_changed")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "autohand_install_not_cold")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "autohand_managed_install_not_advertised")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args"), "autohand_uninstalled_entry_exposed")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "autohand_cold_install_failed")
    entry = runtime / "autohand.exe"
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == ["--acp"]
          and all(spec["env"].get(key) == value for key, value in OPTIONAL_INSTALL_ENV.items()),
          "autohand_gateway_entry_mismatch")
    expected = contract["files"]["autohand.exe"]
    check(not verifier.linked(runtime) and entry.is_file() and not verifier.linked(entry)
          and entry.resolve().is_relative_to(context.root.resolve())
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == expected,
          "autohand_installed_identity_mismatch")
    check({item.name for item in runtime.iterdir()} == {entry.name},
          "autohand_unreviewed_component_installed")
    check(json.loads(context.request(INSTALLED))[AGENT] is True,
          "autohand_install_not_discovered")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "autohand_install_not_idempotent")

    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        image.seek(-1, 2)
        image.write(bytes([original[0] ^ 1]))
        try:
            image.flush()
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "autohand_tampered_install_discovered")
            report = json.loads(context.request(INSTALL_REPORT, method="POST"))
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "autohand_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(json.loads(context.request(INSTALLED))[AGENT] is True,
          "autohand_restored_install_not_discovered")
    context._report["autohand_install"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "entry_sha256": expected,
    }


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(len(sources) == 2
          and {"source": "cli_local", "status": "supported"} in sources
          and {"source": "session_model", "status": "unsupported",
               "reason": "unsupported_cli"} in sources, "autohand_model_source_gate_mismatch")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    native = {"source": "cli_local"}
    selected = json.loads(context.request(route, {"agent": AGENT, "selection": native},
                                         method="PUT"))
    check(selected["selected_model"] == native, "autohand_cli_local_selection_not_confirmed")
    try:
        context.request(route, {"agent": AGENT, "selection": {"source": "session_model"}},
                        method="PUT")
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                  "autohand_session_model_wrong_rejection")
    else:
        check(False, "autohand_session_model_not_rejected")


def run(context):
    # Match the verifier's Failure class when its entry script runs as __main__.
    verifier = sys.modules[type(context).__module__]
    verify_install(context, verifier)
    verify_sources(context, verifier.check)
    verifier.check(False, "autohand_windows_reviewed_session_model_unavailable")
