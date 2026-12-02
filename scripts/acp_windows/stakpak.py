"""Check Stakpak's Windows install identity and unavailable launch capabilities."""

import json
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "stakpak"
VERSION = "0.3.88"
ENTRY = "stakpak.exe"
ENTRY_SHA256 = "84962b28a1959ab1d6529046ab75f07f7553e2f7aa7fe68ef8377d7604dda5de"
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_REPORT = INSTALL + "?report=true"
SOURCES = f"/acp-model-source/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def check_model_sources(context, check):
    options = json.loads(context.request(SOURCES))
    capabilities = options["model_source_capabilities"]
    sources = ("cli_local", "session_model")
    check(options["connected"] is False and len(capabilities) == len(sources)
          and {row["source"] for row in capabilities} == set(sources)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in capabilities), "stakpak_unreviewed_model_source_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in sources:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE,
               f"stakpak_{source}_selection_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})


def check_x64_install(context, verifier):
    check = verifier.check
    runtime = (Path(context.env["LOCALAPPDATA"]) / "shiju/acp-runtime/windows"
               / f"{AGENT}-{VERSION}-x86_64")
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "stakpak_install_not_cold")
    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "stakpak_cold_install_failed")

    entry = runtime / ENTRY
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == ["acp"], "stakpak_gateway_entry_mismatch")
    check(entry.resolve().is_relative_to(context.root.resolve())
          and entry.is_file() and not verifier.linked(runtime) and not verifier.linked(entry)
          and verifier.pe_architecture(entry) == "x64" and verifier.sha256(entry) == ENTRY_SHA256,
          "stakpak_installed_identity_mismatch")
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "stakpak_install_not_discovered")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "stakpak_install_not_idempotent")

    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        image.seek(-1, 2)
        image.write(bytes([original[0] ^ 1]))
        image.flush()
        try:
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "stakpak_tampered_install_discovered")
            report = json.loads(context.request(INSTALL_REPORT, method="POST"))
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "stakpak_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(verifier.sha256(entry) == ENTRY_SHA256
          and json.loads(context.request(INSTALLED))[AGENT] is True,
          "stakpak_fixture_not_restored")


def run(context):
    # The verifier can run as __main__. Use its own Failure type for the receipt.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    x64 = context.architecture == "x64"
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is x64 and instructions["commands"] == [],
          "stakpak_install_capability_mismatch")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args"), "stakpak_uninstalled_entry_exposed")

    if x64:
        check_x64_install(context, verifier)
    else:
        reject(context, check, INSTALL, "POST", NO_ARTIFACT,
               "stakpak_arm64_install_not_rejected")

    check_model_sources(context, check)
    check(False, "stakpak_reviewed_isolated_launch_missing" if x64
          else "stakpak_arm64_native_artifact_missing")
