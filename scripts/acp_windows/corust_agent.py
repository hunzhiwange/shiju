"""Verify Corust's fixed Windows installer and fail closed at the launch boundary."""

import json
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "corust-agent"
VERSION = "0.6.0"
ENTRY = "corust-agent-acp.exe"
ENTRY_SHA256 = "64888116d03e68a695726cff675facf47e26f9f4c6b94de7e3ef71f6a8524681"
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_REPORT = INSTALL + "?report=true"
INSTALL_TIMEOUT = 310
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
SOURCES = ("cli_local", "session_model")
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.load(error).get("error") == reason, category)
    else:
        check(False, category)


def check_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(SOURCES)
          and {row["source"] for row in capabilities} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in capabilities), "corust_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE,
               f"corust_{source}_selection_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})


def check_discovery(context, check, entry=None):
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    installed = json.loads(context.request(INSTALLED))[AGENT]
    if entry is None:
        check(installed is False and spec["command"] == "" and not spec.get("args"),
              "corust_unverified_entry_discovered")
    else:
        command = Path(spec["command"])
        check(installed is True and command.is_absolute() and command.resolve() == entry.resolve()
              and spec.get("args", []) == [] and not spec.get("env"),
              "corust_gateway_entry_mismatch")


def check_x64_install(context, verifier):
    check = verifier.check
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-x86_64"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "corust_install_not_cold")

    def install():
        return json.loads(verifier.http_body(context.url, INSTALL_REPORT, context.token,
                                             method="POST", timeout=INSTALL_TIMEOUT))

    report = install()
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "corust_cold_install_failed")

    entry = runtime / ENTRY
    check_discovery(context, check, entry)
    check(entry.resolve().is_relative_to(context.root.resolve())
          and entry.is_file() and not verifier.linked(runtime) and not verifier.linked(entry)
          and verifier.pe_architecture(entry) == "x64" and verifier.sha256(entry) == ENTRY_SHA256,
          "corust_installed_identity_mismatch")
    report = install()
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "corust_install_not_idempotent")

    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        image.seek(-1, 2)
        image.write(bytes([original[0] ^ 1]))
        try:
            image.flush()
            check_discovery(context, check)
            report = install()
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "corust_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(verifier.sha256(entry) == ENTRY_SHA256, "corust_fixture_not_restored")
    check_discovery(context, check, entry)
    context._report["corust_install"] = {
        "architecture": "x64", "version": VERSION, "entry_sha256": ENTRY_SHA256,
    }


def run(context):
    # The entry script can run as __main__ and must recognize its own Failure.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    x64 = context.architecture == "x64"
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is x64 and instructions["commands"] == [],
          "corust_install_capability_mismatch")
    check_discovery(context, check)

    if x64:
        check_x64_install(context, verifier)
    else:
        reject(context, check, INSTALL, "POST", NO_ARTIFACT, "corust_arm64_install_not_rejected")
    check_sources(context, check)
    check(False, "corust_reviewed_windows_launch_missing" if x64
          else "corust_arm64_native_artifact_missing")
