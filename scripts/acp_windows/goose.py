"""Check Goose v1.57.0 installation and fail closed at the Windows launch gate."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "goose"
VERSION = "1.57.0"
INSTALL = f"/desktop/acp-install/{AGENT}"
DIAGNOSTIC = "/desktop/acp-diagnostic/goose-stock-windows"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def verify_model_gates(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(SOURCES) and all(
        {"source": source, "status": "unsupported", "reason": "unsupported_cli"} in actual
        for source in SOURCES
    ), "goose_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "goose-fixture/goose-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"goose_{source}_selection_not_rejected",
                          {"agent": AGENT, "selection": selection})


def verify_install(context, verifier, target):
    check = verifier.check
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime/windows" / f"goose-{VERSION}-x86_64"
    entry = runtime / target["bin"]
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists()
          and json.loads(context.request(INSTALLED))[AGENT] is False, "goose_install_not_cold")

    def install():
        # The fixed upstream ZIP is about 51 MiB. Use the install route's
        # bounded budget for cold downloads, independent of chat timeouts.
        return json.loads(verifier.http_body(context.url, INSTALL + "?report=true",
                                             context.token, method="POST", timeout=310))

    report = install()
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "goose_cold_install_failed")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == ["acp"], "goose_gateway_entry_mismatch")
    expected = target["files"][target["bin"]]
    check(all(not verifier.linked(path) for path in (runtime, entry.parent, entry))
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == expected, "goose_installed_identity_mismatch")
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "goose_install_not_discovered")
    report = install()
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "goose_install_not_idempotent")

    with entry.open("r+b") as binary:
        binary.seek(-1, 2)
        original = binary.read(1)
        binary.seek(-1, 2)
        binary.write(bytes([original[0] ^ 1]))
        try:
            binary.flush()
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "goose_tampered_install_discovered")
            report = install()
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "goose_tampered_install_not_rejected")
        finally:
            binary.seek(-1, 2)
            binary.write(original)
    check(verifier.sha256(entry) == expected and json.loads(context.request(INSTALLED))[AGENT],
          "goose_restored_install_not_discovered")
    context._report["goose_install"] = {
        "version": VERSION, "architecture": context.architecture,
        "archive_sha256": target["archive_sha256"], "entry_sha256": expected,
    }
    return entry


def verify_stock_entry(context, verifier, entry):
    # Run only the verified original PE, under the private harness environment
    # and Job Object. Neither command starts a session or configures an account.
    check = verifier.check
    env = dict(context.env, GOOSE_PATH_ROOT=str(context.root / "goose-stock"),
               GOOSE_DISABLE_KEYRING="true")
    env_path = Path(env["GOOSE_PATH_ROOT"])
    env_path.mkdir()
    for name, args in (("version", ["--version"]), ("flag", ["acp", "--shiju-model-source"])):
        log = context.root / f"goose-{name}.log"
        receipt = {}
        observed = {"architecture": None}
        # Keep cleanup evidence even when identity, timeout or CLI checks fail.
        # The public receipt contains no private paths or CLI output.
        context._report["goose_install"][name + "_process"] = observed
        try:
            with verifier.native_process([str(entry), *args], context.workspace, env, log,
                                         receipt) as (child, _):
                architecture = verifier.native_architecture(child.handle)
                observed["architecture"] = (
                    architecture if architecture in ("x64", "arm64") else "unexpected"
                )
                check(architecture == context.architecture, "goose_stock_process_architecture_mismatch")
                status = child.wait(timeout=15)
        finally:
            for field in ("job_terminated", "exit_before_cleanup", "process_exit_code",
                          "remaining_processes", "cleanup_failed"):
                if field in receipt:
                    observed[field] = receipt[field]
        check(receipt.get("remaining_processes") == 0
              and receipt.get("cleanup_failed") is not True, "goose_stock_cleanup_unverified")
        output = log.read_text(encoding="utf-8", errors="replace").strip()
        if name == "version":
            check(status == 0 and re.fullmatch(r"(?:goose )?" + re.escape(VERSION), output),
                  "goose_stock_version_unverified")
        else:
            check(status == 2 and "unexpected argument '--shiju-model-source'" in output,
                  "goose_stock_managed_flag_differs")
        context._report["goose_install"][name + "_exit_code"] = status


def verify_stock_diagnostic(context, check, entry):
    # This gateway route sends initialize only. Its draft command is the
    # verified installed PE and uses the same private config as the CLI checks.
    status = json.loads(context.request(DIAGNOSTIC, {
        "command": str(entry), "args": ["acp"],
        "env": {"GOOSE_PATH_ROOT": str(context.root / "goose-stock"),
                "GOOSE_DISABLE_KEYRING": "true"},
    }))
    allowed = ("connected", "authentication_required", "startup_failed", "handshake_failed",
               "timed_out", "cancelled")
    context._report["goose_install"]["diagnostic"] = status if status in allowed else "unexpected"
    check(status in ("connected", "authentication_required"), "goose_stock_initialize_failed")


def verify_install_capability(context, check):
    instructions = json.loads(context.request(INSTALL))
    x64 = context.architecture == "x64"
    check(instructions["supported"] is x64 and instructions["commands"] == []
          and instructions.get("unavailable_reason") == (None if x64 else NO_ARTIFACT),
          "goose_install_capability_mismatch")


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/goose.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    check(contract["key"] == AGENT, "goose_contract_key_changed")
    verify_install_capability(context, check)
    if context.architecture == "arm64":
        candidate = contract["aarch64"]
        check(candidate["status"] == "pending" and candidate["candidate"]["version"] == VERSION
              and candidate["candidate"]["target"] == "aarch64-pc-windows-msvc",
              "goose_arm64_install_gate_changed")
        require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT,
                          "goose_arm64_install_not_rejected")
        spec = json.loads(context.request(DEFAULTS))[AGENT]
        check(not spec["command"] and not spec.get("args")
              and json.loads(context.request(INSTALLED))[AGENT] is False,
              "goose_arm64_unreviewed_entry_exposed")
        verify_model_gates(context, check)
        check(False, "goose_native_arm64_release_unavailable")

    target = contract["x86_64"]
    check(target["version"] == VERSION and target["status"] == "reviewed"
          and target["bin"] == "goose-package/goose.exe" and target["args"] == ["acp"]
          and target["cli_local"] is False and target["session_model"] is False,
          "goose_x64_install_gate_changed")
    entry = verify_install(context, verifier, target)
    verify_model_gates(context, check)
    verify_stock_entry(context, verifier, entry)
    verify_stock_diagnostic(context, check, entry)
    check(False, "goose_stock_launch_lacks_safe_approval_restore")
