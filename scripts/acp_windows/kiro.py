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
    "x64": "kiro_windows_v3_runtime_unreviewed",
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
    check(contract["key"] == AGENT, "kiro_windows_contract_changed")
    installer, entry = os.environ.get(INSTALLER_ENV), os.environ.get(ENTRY_ENV)
    stock = os.environ.get(STOCK_ENV)
    report = {"architecture": architecture, "fixed_release_available": architecture == "x64",
              "msi_checked": False, "entry_checked": False}
    context._report["kiro_candidate"] = report
    if architecture == "arm64":
        check(target["status"] == "pending" and target["blocker"] == BLOCKERS[architecture],
              "kiro_windows_contract_changed")
        check("candidate" not in target, "kiro_arm64_release_contract_changed")
        check(not installer and not entry and stock is None, "kiro_arm64_candidate_not_pinned")
        return

    check(stock in (None, "1") and (stock is None or entry), "kiro_stock_input_invalid")
    check(target["status"] == "reviewed" and target["archive_format"] == "msi"
          and not target["cli_local"] and not target["session_model"],
          "kiro_windows_contract_changed")
    candidate = {"version": target["version"], "url": target["archive_url"],
                 "args": target["args"], "size": target["archive_size"],
                 "sha256": target["archive_sha256"], "entry": {
                     "name": target["bin"], "size": target["msi"]["file_size"],
                     "sha256": target["files"][target["bin"]]}}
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


def check_install(context, verifier):
    check = verifier.check
    target = json.loads((verifier.ROOT / (
        "crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json"
    )).read_text(encoding="utf-8"))["x86_64"]
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "kiro_install_unavailable")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(default["command"] == "" and not default.get("args")
          and json.loads(context.request("/global/config/acp/installed"))[AGENT] is False,
          "kiro_expected_cold_install")
    base = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) if context.env.get("VIBEWINDOW_CONFIG_DIR")
            else Path(context.env["LOCALAPPDATA"]) / "shiju")
    runtime = base / "acp-runtime/windows" / f"kiro-{VERSION}-x86_64"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "kiro_install_not_private_or_cold")

    def install():
        return json.loads(verifier.http_body(
            context.url, INSTALL + "?report=true", context.token, method="POST", timeout=600,
        ))

    result = install()
    check(result["success"] is True and "发布托管运行时" in result["steps"],
          "kiro_cold_install_failed")
    entry = runtime / target["bin"]
    expected = {"size": target["msi"]["file_size"], "sha256": target["files"][target["bin"]]}
    check(not verifier.linked(runtime) and entry.resolve().is_relative_to(context.root.resolve()),
          "kiro_installed_path_not_private")
    verify_file(verifier, entry, expected, "installed_entry")
    check(verifier.pe_architecture(entry) == "x64", "kiro_installed_architecture_mismatch")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    command = Path(default["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and default["args"] == STOCK_ARGS
          and json.loads(context.request("/global/config/acp/installed"))[AGENT] is True,
          "kiro_installed_entry_mismatch")
    result = install()
    check(result["success"] is True and "发布托管运行时" not in result["steps"],
          "kiro_install_not_idempotent")
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is False,
                  "kiro_tampered_entry_discovered")
            result = install()
            check(result["success"] is False
                  and result["message"] == "Windows ACP artifact checksum mismatch",
                  "kiro_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    verify_file(verifier, entry, expected, "restored_entry")
    check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is True,
          "kiro_fixture_not_restored")
    context._report["kiro_install"] = {
        "architecture": "x64", "version": VERSION, "entry_sha256": expected["sha256"],
        "cold_install": True, "idempotent": True, "tamper_rejected": True,
    }


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    stock = inspect_candidate(context, verifier)

    if context.architecture == "x64":
        check_install(context, verifier)
    else:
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
