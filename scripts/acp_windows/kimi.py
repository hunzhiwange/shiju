"""Check the fixed Kimi Windows installation, stock handshake and model gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "kimi"
VERSION = "2.5.0"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/kimi.json"
CANDIDATE_EXE_ENV = "SHIJU_ACP_WINDOWS_KIMI_EXE"
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
DIAGNOSTIC = "/desktop/acp-diagnostic/kimi-stock-windows"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
SOURCES = ("cli_local", "session_model")
BLOCKER = "kimi_windows_model_launch_unavailable"
STOCK_ENV = {"KIMI_CODE_NO_AUTO_UPDATE": "1", "KIMI_DISABLE_TELEMETRY": "1"}
DIAGNOSTIC_STATUSES = {
    "connected", "authentication_required", "startup_failed",
    "handshake_failed", "timed_out", "cancelled",
}


def verify_exe(verifier, path, target, arch):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "kimi_exe_not_regular_file")
    check(path.stat().st_size == target["archive_size"], "kimi_exe_size_mismatch")
    check(verifier.sha256(path) == target["archive_sha256"], "kimi_exe_digest_mismatch")
    check(verifier.pe_architecture(path) == arch, "kimi_exe_wrong_architecture")


def read_contract(verifier, arch):
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[TARGETS[arch]]
    url = f"https://code.kimi.com/kimi-code/binaries/{VERSION}/kimi-code-win32-{arch}.exe"
    verifier.check(
        contract["key"] == AGENT and target["status"] == "reviewed"
        and target["version"] == VERSION and target["archive_format"] == "pe"
        and target["archive_url"] == url and target["bin"] == "kimi.exe"
        and target["files"] == {"kimi.exe": target["archive_sha256"]}
        and target["args"] == ["acp"] and target["cli_local"] is False
        and target["session_model"] is False,
        "kimi_windows_contract_changed",
    )
    return target


def discover(context):
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    installed = json.loads(context.request(INSTALLED))[AGENT]
    return spec, installed


def require_discovery(context, check, entry, target):
    spec, installed = discover(context)
    command = Path(spec["command"])
    check(installed is True and command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == target["args"], "kimi_installed_entry_mismatch")


def verify_tamper_rejection(context, check, entry, install):
    with entry.open("r+b") as image:
        image.seek(-1, os.SEEK_END)
        original = image.read(1)
        image.seek(-1, os.SEEK_END)
        try:
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            spec, installed = discover(context)
            check(installed is False and spec["command"] == "" and not spec.get("args"),
                  "kimi_tampered_entry_discovered")
            result = install()
            check(result["success"] is False
                  and result["message"] == "Windows ACP artifact checksum mismatch",
                  "kimi_tampered_install_not_rejected")
        finally:
            image.seek(-1, os.SEEK_END)
            image.write(original)


def verify_installation(context, verifier, target):
    check = verifier.check

    def install():
        return json.loads(verifier.http_body(
            context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320,
        ))

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "kimi_install_unavailable")
    spec, installed = discover(context)
    check(spec["command"] == "" and not spec.get("args") and installed is False,
          "kimi_expected_cold_install")

    config_dir = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config_dir) if config_dir else Path(context.env["LOCALAPPDATA"]) / "shiju"
    arch = context.architecture
    runtime = base / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{TARGETS[arch]}"
    root = context.root.resolve()
    check(runtime.resolve().is_relative_to(root) and not runtime.exists(),
          "kimi_install_not_private_or_cold")

    result = install()
    check(result["success"] is True and "发布托管运行时" in result["steps"],
          "kimi_cold_install_failed")
    entry = runtime / target["bin"]
    check(not verifier.linked(runtime) and entry.resolve().is_relative_to(root),
          "kimi_installed_path_not_private")
    verify_exe(verifier, entry, target, arch)
    require_discovery(context, check, entry, target)

    result = install()
    check(result["success"] is True and "发布托管运行时" not in result["steps"],
          "kimi_install_not_idempotent")

    verify_tamper_rejection(context, check, entry, install)
    verify_exe(verifier, entry, target, arch)
    require_discovery(context, check, entry, target)
    context._report["kimi_install"] = {
        "architecture": arch, "version": VERSION, "sha256": target["archive_sha256"],
        "cold_install": True, "idempotent": True, "tamper_rejected": True,
    }
    return entry


def stock_environment(context, verifier, home):
    # Use the supplier's explicit override so the engine cannot select a
    # different git.exe/bash.exe through the gateway or workspace PATH.
    value = context.env.get("KIMI_SHELL_PATH") or os.getenv("KIMI_SHELL_PATH")
    verifier.check(bool(value), "kimi_git_bash_identity_unavailable")
    bash = Path(value)
    verifier.check(
        bash.is_absolute() and bash.is_file()
        and bash.name.lower() == "bash.exe"
        and not any(verifier.linked(path) for path in (bash, *bash.parents)),
        "kimi_git_bash_not_regular_absolute_exe",
    )
    verifier.check(verifier.pe_architecture(bash) == context.architecture,
                   "kimi_git_bash_wrong_architecture")
    # This is an observed image identity, not a supplier signature or a claim
    # that native subprocess permissions have been verified.
    context._report["kimi_git_bash"] = {
        "architecture": context.architecture, "sha256": verifier.sha256(bash),
    }
    return {**STOCK_ENV, "KIMI_CODE_HOME": str(home), "KIMI_SHELL_PATH": str(bash)}


def check_stock_entry(context, verifier, entry, target):
    check = verifier.check
    home = context.root / "kimi-stock-home"
    home.mkdir()
    env = stock_environment(context, verifier, home)
    log = context.root / "kimi-stock-version.log"
    stock = context._report["kimi_stock"] = {"version_process": {}}
    with verifier.native_process([str(entry), "--version"], context.workspace,
                                 {**context.env, **env}, log, stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "kimi_stock_process_wrong_architecture")
        stock["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "kimi_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "kimi_stock_version_cleanup_unverified")
    check(log.read_text(encoding="utf-8", errors="replace").strip() == VERSION,
          "kimi_stock_version_mismatch")
    stock["version"] = VERSION

    status = json.loads(context.request(DIAGNOSTIC, {
        "command": str(entry), "args": target["args"], "env": env,
    }))
    stock["initialize"] = status if isinstance(status, str) and status in DIAGNOSTIC_STATUSES else "unexpected"
    check(stock["initialize"] in ("connected", "authentication_required"),
          "kimi_stock_initialize_failed")


def require_rejection(context, check, route, selection, category):
    try:
        context.request(route, {"agent": AGENT, "selection": selection}, method="PUT")
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                  category)
    else:
        check(False, category)


def verify_model_gates(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "kimi_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "kimi_unverified_platform_metadata_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "kimi-fixture/kimi-windows"
        require_rejection(context, check, route, selection, f"kimi_{source}_not_rejected")


def run(context):
    verifier = sys.modules[type(context).__module__]
    target = read_contract(verifier, context.architecture)
    local_exe = os.getenv(CANDIDATE_EXE_ENV)
    if local_exe:
        verify_exe(verifier, Path(local_exe), target, context.architecture)
        context._report["kimi_local_exe_verified"] = True
    entry = verify_installation(context, verifier, target)
    verify_model_gates(context, verifier.check)
    check_stock_entry(context, verifier, entry, target)
    raise verifier.Failure(BLOCKER)
