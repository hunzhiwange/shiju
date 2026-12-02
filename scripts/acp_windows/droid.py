"""Verify the fixed Factory Droid install and its Windows model-source gates."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "droid"
VERSION = "1.9.0"
ARGS = ["exec", "--output-format", "acp"]
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
SOURCES = ("cli_local", "session_model")
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
DEEP_BLOCKER = "droid_windows_reviewed_acp_launch_unavailable"


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected),
          "droid_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        body = {"agent": AGENT, "selection": {"source": source}}
        category = f"droid_{source}_selection_not_rejected"
        try:
            context.request(route, body, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.loads(error.read(4096)).get("error")
                      == NO_MODEL_SOURCE, category)
        else:
            check(False, category)


def discovery(context, check, entry=None):
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    installed = json.loads(context.request(INSTALLED))[AGENT]
    if entry is None:
        check(installed is False and spec["command"] == "" and not spec.get("args"),
              "droid_unverified_entry_discovered")
    else:
        command = Path(spec["command"])
        check(installed is True and command.is_absolute() and command.resolve() == entry.resolve()
              and spec["args"] == ARGS, "droid_gateway_entry_mismatch")


def verify_tamper_rejection(context, check, entry, install):
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            discovery(context, check)
            report = install()
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "droid_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    discovery(context, check, entry)


def verify_stock_version(context, verifier, entry, receipt):
    # The raw PE version baseline has private Factory state and no account keys.
    home = context.root / "droid-stock"
    home.mkdir()
    env = dict(context.env, FACTORY_HOME_OVERRIDE=str(home),
               FACTORY_AIRGAP_ENABLED="true", FACTORY_DISABLE_KEYRING="true",
               FACTORY_DISABLE_DYNAMIC_CONFIG="true")
    log = context.root / "droid-version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace, env, log,
                                 receipt) as (child, _):
        verifier.check(verifier.native_architecture(child.handle) == context.architecture,
                       "droid_stock_process_architecture_mismatch")
        verifier.check(child.wait(timeout=20) == 0, "droid_stock_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    verifier.check(re.search(rf"(?m)^(?:droid )?{re.escape(VERSION)}\s*$", output) is not None,
                   "droid_stock_version_mismatch")
    verifier.check(receipt.get("remaining_processes") == 0, "droid_stock_cleanup_unverified")


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    arch = TARGETS[context.architecture]
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/droid.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["version"] == VERSION and target["bin"] == "droid.exe"
          and target["args"] == ARGS and set(target["files"]) == {"droid.exe"}
          and target["cli_local"] is False and target["session_model"] is False,
          "droid_release_contract_changed")

    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    entry = runtime / target["bin"]
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "droid_install_not_cold")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "droid_managed_install_not_advertised")
    discovery(context, check)

    def install():
        return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                             method="POST", timeout=310))

    report = install()
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "droid_cold_install_failed")
    discovery(context, check, entry)
    digest = target["files"][target["bin"]]
    check(runtime.is_dir() and not verifier.linked(runtime)
          and entry.is_file() and not verifier.linked(entry)
          and entry.resolve().is_relative_to(context.root.resolve())
          and {item.name for item in runtime.iterdir()} == {target["bin"]}
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == digest, "droid_installed_identity_mismatch")

    report = install()
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "droid_install_not_idempotent")
    verify_tamper_rejection(context, check, entry, install)
    check(verifier.sha256(entry) == digest, "droid_restored_install_digest_mismatch")
    receipt = {"architecture": context.architecture, "version": VERSION,
               "entry_sha256": digest, "archive_sha256": target["archive_sha256"]}
    context._report["droid_install"] = receipt
    verify_sources(context, check)
    verify_stock_version(context, verifier, entry, receipt)
    check(False, DEEP_BLOCKER)
