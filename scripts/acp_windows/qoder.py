"""Verify Qoder's fixed Windows install and model-source rejection in the real gateway."""

import json
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "qoder"
VERSION = "1.1.88"
ENTRY = "qodercli.exe"
ARGS = ["--acp"]
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
SOURCES = ("cli_local", "session_model")
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"


def verify_discovery(context, check, entry=None):
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))[AGENT]
    if entry is None:
        check(installed is False and default["command"] == "" and not default.get("args"),
              "qoder_unverified_entry_discovered")
    else:
        command = Path(default["command"])
        check(installed is True and command.is_absolute() and command.resolve() == entry.resolve()
              and default["args"] == ARGS, "qoder_gateway_entry_mismatch")


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected), "qoder_unreviewed_source_advertised")

    session = f"/session/{context.new_session()}"
    route = f"{session}/acp-model-source" + context.query
    options_route = f"{session}/acp-options" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "qoder-fixture/qoder-windows"
        category = f"qoder_{source}_selection_not_rejected"
        try:
            context.request(route, {"agent": AGENT, "selection": selection}, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.loads(error.read(4096)).get("error")
                      == NO_MODEL_SOURCE, category)
        else:
            check(False, category)
        saved = json.loads(context.request(options_route))
        check(saved["connected"] is False and saved.get("selected_model") is None,
              f"qoder_{source}_rejected_selection_changed_session")


def verify_tamper_rejection(context, check, entry, install):
    # The caller has already verified this fresh installation in the private fixture.
    with entry.open("rb") as image:
        image.seek(-1, 2)
        original = image.read(1)
    try:
        with entry.open("r+b") as image:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
        verify_discovery(context, check)
        report = install()
        check(report["success"] is False
              and report["message"] == "Windows ACP artifact checksum mismatch",
              "qoder_tampered_install_not_rejected")
    finally:
        with entry.open("r+b") as image:
            image.seek(-1, 2)
            image.write(original)
    verify_discovery(context, check, entry)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    arch = TARGETS[context.architecture]
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/qoder.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["version"] == VERSION and target["bin"] == ENTRY
          and target["args"] == ARGS and set(target["files"]) == {ENTRY}
          and target["cli_local"] is False and target["session_model"] is False,
          "qoder_windows_contract_changed")

    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    entry = runtime / ENTRY
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "qoder_install_not_cold")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "qoder_managed_install_not_advertised")
    verify_discovery(context, check)

    def install():
        return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                             method="POST", timeout=310))

    report = install()
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "qoder_cold_install_failed")
    verify_discovery(context, check, entry)
    digest = target["files"][ENTRY]
    check(runtime.is_dir() and not verifier.linked(runtime)
          and entry.is_file() and not verifier.linked(entry)
          and entry.resolve().is_relative_to(context.root.resolve())
          and {item.name for item in runtime.iterdir()} == {ENTRY}
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == digest, "qoder_installed_identity_mismatch")
    receipt = {"architecture": context.architecture, "version": VERSION,
               "entry_sha256": digest, "archive_sha256": target["archive_sha256"],
               "cold_install": True}
    context._report["qoder_install"] = receipt

    report = install()
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "qoder_install_not_idempotent")
    receipt["repeat_install"] = True
    verify_tamper_rejection(context, check, entry, install)
    check(verifier.sha256(entry) == digest, "qoder_restored_install_digest_mismatch")
    receipt["tamper_rejected"] = True
    verify_sources(context, check)
    receipt["model_source_gates_checked"] = True
    check(False, "qoder_windows_reviewed_acp_launch_unavailable")
