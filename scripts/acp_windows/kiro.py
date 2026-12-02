"""Check the fixed Kiro MSI candidate and the current Windows gateway gates."""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sys
from urllib.error import HTTPError

AGENT = "kiro"
VERSION = "3.0.0"
STOCK_ARGS = ["acp", "--agent-engine", "v3", "--auth-method", "cli"]
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
BLOCKERS = {
    "x64": "kiro_windows_msi_runtime_unavailable",
    "arm64": "kiro_windows_arm64_fixed_artifact_unavailable",
}
INSTALLER_ENV = "SHIJU_ACP_WINDOWS_KIRO_MSI"
ENTRY_ENV = "SHIJU_ACP_WINDOWS_KIRO_EXE"
STOCK_ENV = "SHIJU_ACP_WINDOWS_KIRO_STOCK"
INSTALL = f"/desktop/acp-install/{AGENT}"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/kiro-stock-windows"
DIAGNOSTIC_STATUSES = (
    "connected", "authentication_required", "startup_failed", "handshake_failed", "timed_out",
    "cancelled",
)
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")


def verify_file(verifier, path, expected, kind):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path)
          and path.resolve() == path, f"kiro_{kind}_path_invalid")
    with path.open("rb") as stream:
        check(os.fstat(stream.fileno()).st_size == expected["size"], f"kiro_{kind}_size_mismatch")
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        check(digest.hexdigest() == expected["sha256"], f"kiro_{kind}_digest_mismatch")


def inspect_candidate(context, verifier):
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    architecture = context.architecture
    target = contract[TARGETS[architecture]]
    check = verifier.check
    check(contract["key"] == AGENT and target["status"] == "pending"
          and target["blocker"] == BLOCKERS[architecture], "kiro_windows_contract_changed")
    installer, entry = os.environ.get(INSTALLER_ENV), os.environ.get(ENTRY_ENV)
    stock = os.environ.get(STOCK_ENV)
    report = {"architecture": architecture, "fixed_release_available": architecture == "x64",
              "msi_checked": False, "entry_checked": False}
    context._report["kiro_candidate"] = report
    if architecture == "arm64":
        check("candidate" not in target, "kiro_arm64_release_contract_changed")
        check(not installer and not entry and stock is None, "kiro_arm64_candidate_not_pinned")
        return

    check(stock in (None, "1") and (stock is None or entry), "kiro_stock_input_invalid")
    candidate = target["candidate"]
    expected_entry = candidate["entry"]
    url = ("https://prod.download.cli.kiro.dev/stable/3.0.0/"
           "kiro-cli-x86_64-pc-windows-msvc.msi")
    check(candidate["version"] == VERSION and candidate["url"] == url
          and candidate["args"] == STOCK_ARGS
          and expected_entry["name"] == "kiro-cli.exe"
          and all(type(item["size"]) is int and item["size"] > 0
                  and re.fullmatch(r"[0-9a-f]{64}", item["sha256"])
                  for item in (candidate, expected_entry)), "kiro_candidate_identity_changed")
    report.update(version=VERSION, msi_sha256=candidate["sha256"],
                  entry_sha256=expected_entry["sha256"])
    if installer:
        verify_file(verifier, Path(installer), candidate, "msi")
        report["msi_checked"] = True
    if entry:
        image = Path(entry)
        check(image.name.casefold() == expected_entry["name"], "kiro_entry_name_invalid")
        verify_file(verifier, image, expected_entry, "entry")
        check(verifier.pe_architecture(image) == architecture, "kiro_entry_architecture_mismatch")
        report["entry_checked"] = True
        if stock:
            return image, expected_entry, report


def check_stock_entry(context, verifier, image, expected_entry, report):
    check = verifier.check
    private = context.root / "Kiro stock"
    private.mkdir()
    entry = private / expected_entry["name"]
    shutil.copyfile(image, entry)
    verify_file(verifier, entry, expected_entry, "stock_entry")
    check(verifier.pe_architecture(entry) == context.architecture, "kiro_stock_entry_wrong_architecture")

    home, runtime = private / "home", private / "runtime"
    home.mkdir()
    runtime.mkdir()
    overrides = {
        "KIRO_HOME": str(home),
        "KIRO_RUNTIME_DIR": str(runtime),
        "KIRO_NO_AUTO_UPDATE": "1",
        "PATH": str(Path(context.env["SystemRoot"]) / "System32"),
    }
    log = private / "version.log"
    stock = report["stock"] = {"version_process": {}}
    with verifier.native_process([str(entry), "--version"], context.workspace,
                                 {**context.env, **overrides}, log,
                                 stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "kiro_stock_process_wrong_architecture")
        stock["version_process"]["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "kiro_stock_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(rf"(?im)^kiro-cli v?{re.escape(VERSION)}[ \t]*$", output) is not None,
          "kiro_stock_version_mismatch")
    check(stock["version_process"].get("remaining_processes") == 0,
          "kiro_stock_version_cleanup_unverified")

    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": str(entry), "args": STOCK_ARGS, "env": overrides,
    }))
    stock["initialize"] = status if status in DIAGNOSTIC_STATUSES else "unexpected"
    check(stock["initialize"] in ("connected", "authentication_required"),
          "kiro_stock_initialize_failed")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    stock = inspect_candidate(context, verifier)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "kiro_unreviewed_install_advertised")
    check(instructions.get("unavailable_reason") == NO_ARTIFACT,
          "kiro_install_capability_reason_mismatch")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT, "kiro_install_not_rejected")

    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))[AGENT]
    check(installed is False and default["command"] == "" and not default.get("args"),
          "kiro_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected), "kiro_unreviewed_model_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "kiro-fixture/kiro-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"kiro_{source}_not_rejected", {"agent": AGENT, "selection": selection})
    if stock:
        check_stock_entry(context, verifier, *stock)
    check(False, BLOCKERS[context.architecture])
