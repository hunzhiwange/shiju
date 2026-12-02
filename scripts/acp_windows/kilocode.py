"""Check the fixed Windows Kilo Code install and its native ACP boundary."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "kilocode"
VERSION = "7.8.18"
ENTRY = "kilo.exe"
ARGS = ["acp", "--pure"]
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALLED = "/global/config/acp/installed"
DEFAULTS = "/global/config/acp/defaults"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
DEEP_BLOCKER = "kilocode_windows_restricted_runtime_unavailable"
ARCHITECTURES = {"x64": ("x86_64", "x64-baseline"), "arm64": ("aarch64", "arm64")}


def release_contract(verifier, architecture):
    arch, asset = ARCHITECTURES[architecture]
    path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows"
            / "kilocode.json")
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[arch]
    url = (f"https://github.com/Kilo-Org/kilocode/releases/download/v{VERSION}"
           f"/kilo-windows-{asset}.zip")
    verifier.check(contract["key"] == AGENT and target["status"] == "reviewed"
                   and target["version"] == VERSION and target["bin"] == ENTRY
                   and target["args"] == ARGS and target["archive_url"] == url
                   and target["cli_local"] is True and target["session_model"] is False
                   and {ENTRY, "console/index.html", "tree-sitter/tree-sitter-bash.wasm"}
                   <= target["files"].keys(), "kilocode_release_contract_changed")
    return target


def verify_model_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    cli_local = {"source": "cli_local", "status": "supported"}
    session_model = {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"}
    check(len(sources) == 2 and cli_local in sources and session_model in sources,
          "kilocode_model_source_gate_mismatch")
    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    native = {"source": "cli_local"}
    selected = json.loads(context.request(route, {"agent": AGENT, "selection": native}, method="PUT"))
    check(selected["selected_model"] == native, "kilocode_cli_local_selection_not_confirmed")
    try:
        context.request(route, {"agent": AGENT, "selection": {"source": "session_model"}}, method="PUT")
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                  "kilocode_session_model_wrong_rejection")
    else:
        check(False, "kilocode_session_model_not_rejected")
    saved = json.loads(context.request(f"/session/{session}/acp-options" + context.query))
    check(saved.get("acp_model_source") == "cli_local" and saved.get("selected_model") == native,
          "kilocode_cli_local_selection_changed_after_rejection")


def verify_install(context, verifier, target):
    check = verifier.check
    arch, _ = ARCHITECTURES[context.architecture]
    config_dir = Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_dir / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    entry = runtime / ENTRY
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists()
          and json.loads(context.request(INSTALLED))[AGENT] is False, "kilocode_install_not_cold")
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "kilocode_managed_install_not_advertised")

    def install():
        return json.loads(verifier.http_body(context.url, INSTALL + "?report=true",
                                             context.token, method="POST", timeout=320))

    report = install()
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "kilocode_cold_install_failed")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve() and spec["args"] == ARGS,
          "kilocode_gateway_entry_mismatch")
    expected = target["files"][ENTRY]
    check(not verifier.linked(runtime) and entry.is_file() and not verifier.linked(entry)
          and verifier.pe_architecture(entry) == context.architecture and verifier.sha256(entry) == expected,
          "kilocode_installed_identity_mismatch")
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "kilocode_install_not_discovered")

    report = install()
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "kilocode_install_not_idempotent")
    sidecar = runtime / "tree-sitter/tree-sitter-bash.wasm"
    check(not verifier.linked(sidecar.parent) and not verifier.linked(sidecar)
          and verifier.sha256(sidecar) == target["files"][sidecar.relative_to(runtime).as_posix()],
          "kilocode_sidecar_identity_mismatch")
    with sidecar.open("r+b") as fixture:
        original = fixture.read(1)
        try:
            fixture.seek(0)
            fixture.write(bytes([original[0] ^ 1]))
            fixture.flush()
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "kilocode_tampered_sidecar_discovered")
            report = install()
            check(report["success"] is False and report["message"] == "Windows ACP artifact checksum mismatch",
                  "kilocode_tampered_install_not_rejected")
        finally:
            fixture.seek(0)
            fixture.write(original)
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "kilocode_restored_install_not_discovered")
    context._report["kilocode_install"] = {
        "architecture": context.architecture, "version": VERSION, "entry_sha256": expected,
        "archive_sha256": target["archive_sha256"], "sidecar_tamper_rejected": True,
    }
    return entry


def verify_stock_entry(context, verifier, entry):
    check = verifier.check
    receipt = context._report["kilocode_stock"] = {}
    env = {"KILO_DISABLE_AUTOUPDATE": "1", "KILO_DISABLE_MODELS_FETCH": "1"}
    log = context.root / "kilocode-version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace,
                                 {**context.env, **env}, log, receipt) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "kilocode_version_process_architecture_mismatch")
        check(child.wait(timeout=20) == 0, "kilocode_version_command_failed")
    check(receipt.get("remaining_processes") == 0, "kilocode_version_cleanup_unverified")
    output = log.read_text(encoding="utf-8", errors="replace").strip()
    check(re.fullmatch(r"(?:kilo(?:code)? )?" + re.escape(VERSION), output, flags=re.IGNORECASE),
          "kilocode_stock_version_mismatch")
    receipt["initialize"] = status = json.loads(context.request(
        "/desktop/acp-diagnostic/kilocode-windows",
        {"command": str(entry), "args": ARGS, "env": env},
    ))
    check(status in {"connected", "authentication_required"}, "kilocode_stock_initialize_failed")


def run(context):
    verifier = sys.modules[type(context).__module__]
    target = release_contract(verifier, context.architecture)
    entry = verify_install(context, verifier, target)
    verify_model_sources(context, verifier.check)
    verify_stock_entry(context, verifier, entry)
    verifier.check(False, DEEP_BLOCKER)
