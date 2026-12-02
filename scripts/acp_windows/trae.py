"""Check TRAE's pinned Windows install, stock ACP handshake and model-source gates."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "trae"
VERSION = "0.121.3"
ENTRY = "trae-cli.exe"
ARGS = ["acp", "serve"]
TARGETS = {"x64": ("x86_64", "amd64"), "arm64": ("aarch64", "arm64")}
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/trae.json"
CDN = "https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = ("cli_local", "session_model")
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
DEEP_BLOCKER = "trae_windows_reviewed_private_launch_unavailable"


def read_contract(architecture, verifier):
    arch, release_arch = TARGETS[architecture]
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[arch]
    verifier.check(
        contract["key"] == AGENT and target["status"] == "reviewed"
        and target["layout"] == "standalone" and target["package"] == "trae-cli"
        and target["version"] == VERSION and target["bin"] == ENTRY
        and target["args"] == ARGS and set(target["files"]) == {ENTRY}
        and target["archive_url"] == f"{CDN}/trae-cli_{VERSION}_windows_{release_arch}.zip"
        and not target.get("patch_sha256") and not target.get("original")
        and all(target[source] is False for source in SOURCES)
        and all(re.fullmatch(r"[0-9a-f]{64}", digest)
                for digest in (target["archive_sha256"], target["files"][ENTRY])),
        "trae_windows_contract_changed",
    )
    return target


def verify_discovery(context, check, entry=None):
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))[AGENT]
    if entry is None:
        check(installed is False and spec["command"] == "" and not spec.get("args"),
              "trae_unverified_entry_discovered")
    else:
        command = Path(spec["command"])
        check(installed is True and command.is_absolute() and command.resolve() == entry.resolve()
              and spec["args"] == ARGS, "trae_wrong_discovered_entry")


def verify_identity(context, verifier, entry, target):
    verifier.check(
        entry.is_file() and not verifier.linked(entry) and not verifier.linked(entry.parent)
        and entry.resolve().is_relative_to(context.root.resolve())
        and {path.name for path in entry.parent.iterdir()} == {ENTRY}
        and verifier.pe_architecture(entry) == context.architecture
        and verifier.sha256(entry) == target["files"][ENTRY],
        "trae_wrong_installed_identity",
    )


def install(context, verifier):
    return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                         method="POST", timeout=320))


def verify_tamper_rejection(context, verifier, entry):
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        image.seek(-1, 2)
        image.write(bytes([original[0] ^ 1]))
    try:
        verify_discovery(context, verifier.check)
        result = install(context, verifier)
        verifier.check(
            result["success"] is False and result["message"] == "Windows ACP artifact checksum mismatch",
            "trae_tampered_install_not_rejected",
        )
    finally:
        with entry.open("r+b") as image:
            image.seek(-1, 2)
            image.write(original)
    verify_discovery(context, verifier.check, entry)


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected), "trae_unverified_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "trae-fixture/trae-windows"
        category = f"trae_{source}_selection_not_rejected"
        try:
            context.request(route, {"agent": AGENT, "selection": selection}, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                      category)
        else:
            check(False, category)


def verify_stock_entry(context, verifier, entry, evidence):
    check = verifier.check
    evidence["version_process"] = version_process = {}
    log = context.root / "trae-version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace, context.env,
                                 log, version_process) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "trae_version_wrong_process_architecture")
        check(child.wait(timeout=20) == 0, "trae_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(rf"(?<![\w.])v?{re.escape(VERSION)}(?![\w.])", output) is not None,
          "trae_version_mismatch")
    check(version_process.get("remaining_processes") == 0, "trae_version_cleanup_unverified")

    result = json.loads(context.request("/desktop/acp-diagnostic/trae-windows", {
        "command": str(entry), "args": ARGS, "env": {},
    }))
    evidence["diagnostic"] = result if result in (
        "connected", "authentication_required", "startup_failed", "handshake_failed",
        "timed_out", "cancelled",
    ) else "unexpected"
    check(result in ("connected", "authentication_required"), "trae_stock_initialize_failed")


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    target = read_contract(context.architecture, verifier)
    arch, _ = TARGETS[context.architecture]
    local = Path(context.env["LOCALAPPDATA"])
    config = Path(context.env.get("VIBEWINDOW_CONFIG_DIR", local / "shiju"))
    runtime = config / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "trae_install_not_cold")

    # An unreviewed file at the supplier's normal alias path must never win discovery.
    official_alias = local / "trae-cli" / "bin" / "traecli.exe"
    check(official_alias.resolve().is_relative_to(context.root.resolve()), "trae_alias_not_private")
    official_alias.parent.mkdir(parents=True)
    with official_alias.open("xb") as alias:
        alias.write(b"unreviewed placeholder")
    verify_discovery(context, check)
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "trae_managed_install_unavailable")
    result = install(context, verifier)
    check(result["success"] is True and "发布托管运行时" in result["steps"], "trae_cold_install_failed")
    entry = runtime / ENTRY
    verify_identity(context, verifier, entry, target)
    verify_discovery(context, check, entry)
    evidence = context._report["trae_install"] = {
        "architecture": context.architecture, "version": VERSION,
        "archive_sha256": target["archive_sha256"], "entry_sha256": target["files"][ENTRY],
        "cold_install": True, "unreviewed_alias_ignored": True,
    }

    result = install(context, verifier)
    check(result["success"] is True and "发布托管运行时" not in result["steps"],
          "trae_install_not_idempotent")
    evidence["idempotent"] = True
    verify_tamper_rejection(context, verifier, entry)
    verify_identity(context, verifier, entry, target)
    evidence["tamper_rejected"] = True
    verify_sources(context, check)
    evidence["model_sources_rejected"] = True
    verify_stock_entry(context, verifier, entry, evidence)
    verify_identity(context, verifier, entry, target)
    check(False, DEEP_BLOCKER)
