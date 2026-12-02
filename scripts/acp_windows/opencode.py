"""Verify the fixed OpenCode Windows installation and its model-source gates."""

import json
from pathlib import Path
import re
import secrets
import sys
from urllib.error import HTTPError

AGENT = "opencode"
VERSION = "1.19.5"
ENTRY = "opencode.exe"
ARGS = ["acp", "--hostname", "127.0.0.1", "--port", "0", "--no-mdns"]
TARGETS = {"x64": ("x86_64", "x64-baseline"), "arm64": ("aarch64", "arm64")}
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/opencode.json"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKER = "opencode_windows_authenticated_launch_unavailable"


def read_contract(architecture, verifier):
    arch, release_target = TARGETS[architecture]
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[arch]
    package = f"opencode-windows-{release_target}"
    release = f"https://github.com/anomalyco/opencode/releases/download/v{VERSION}"
    verifier.check(
        contract["key"] == AGENT and target["status"] == "reviewed"
        and target["layout"] == "standalone" and target["package"] == package
        and target["version"] == VERSION and target["archive_url"] == f"{release}/{package}.zip"
        and target["bin"] == ENTRY and target["args"] == ARGS and set(target["files"]) == {ENTRY}
        and not target.get("patch_sha256") and not target.get("original")
        and all(target[source] is False for source in SOURCES)
        and all(re.fullmatch(r"[0-9a-f]{64}", digest)
                for digest in (target["archive_sha256"], target["files"][ENTRY])),
        "opencode_invalid_install_contract",
    )
    return target


def verify_discovery(context, check, entry=None):
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    installed = json.loads(context.request(INSTALLED))[AGENT]
    if entry is None:
        check(spec["command"] == "" and not spec.get("args") and installed is False,
              "opencode_unverified_entry_discovered")
    else:
        command = Path(spec["command"])
        check(command.is_absolute() and command.resolve() == entry.resolve()
              and spec["args"] == ARGS and installed is True, "opencode_wrong_discovered_entry")


def verify_identity(entry, target, architecture, verifier):
    verifier.check(
        not verifier.linked(entry.parent) and entry.is_file() and not verifier.linked(entry)
        and {path.name for path in entry.parent.iterdir()} == {ENTRY}
        and verifier.pe_architecture(entry) == architecture
        and verifier.sha256(entry) == target["files"][ENTRY],
        "opencode_wrong_installed_identity",
    )


def install(context, verifier):
    # The installer can spend longer than the normal gateway timeout downloading the ZIP.
    return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                         method="POST", timeout=320))


def verify_tamper_rejection(context, entry, verifier):
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
    try:
        with entry.open("r+b") as image:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
        verify_discovery(context, verifier.check)
        result = install(context, verifier)
        verifier.check(result["success"] is False
                       and result["message"] == "Windows ACP artifact checksum mismatch",
                       "opencode_tampered_install_not_rejected")
    finally:
        with entry.open("r+b") as image:
            image.seek(-1, 2)
            image.write(original)
    verify_discovery(context, verifier.check, entry)


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    capabilities = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected), "opencode_unverified_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        payload = {"agent": AGENT, "selection": {"source": source}}
        try:
            context.request(route, payload, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                      f"opencode_{source}_wrong_rejection")
        else:
            check(False, f"opencode_{source}_not_rejected")


def verify_initialize(context, entry, verifier):
    state = context.root / "opencode-diagnostic"
    state.mkdir()
    env = {
        "OPENCODE_TEST_HOME": str(state),
        "OPENCODE_DISABLE_AUTOUPDATE": "1",
        "OPENCODE_DISABLE_MODELS_FETCH": "1",
        "OPENCODE_DISABLE_PROJECT_CONFIG": "1",
        "OPENCODE_SERVER_PASSWORD": secrets.token_hex(32),
    }
    for kind in ("CONFIG", "CACHE", "DATA", "STATE"):
        directory = state / kind.lower()
        directory.mkdir()
        env[f"XDG_{kind}_HOME"] = str(directory)
    config = state / "config" / "opencode"
    config.mkdir()
    config_file = config / "opencode.json"
    config_file.write_text(json.dumps({"autoupdate": False, "share": "disabled"}), encoding="utf-8")
    env["OPENCODE_CONFIG"] = str(config_file)
    result = json.loads(context.request("/desktop/acp-diagnostic/opencode-windows", {
        "command": str(entry), "args": ARGS, "env": env,
    }))
    verifier.check(result in ("connected", "authentication_required"), "opencode_initialize_failed")
    return result


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    evidence = context._report["opencode_install"] = {}
    arch, _ = TARGETS[context.architecture]
    target = read_contract(context.architecture, verifier)
    config = Path(context.env.get("VIBEWINDOW_CONFIG_DIR", Path(context.env["LOCALAPPDATA"]) / "shiju"))
    runtime = config / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "opencode_install_not_cold")

    verify_discovery(context, check)
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "opencode_managed_install_unavailable")
    result = install(context, verifier)
    check(result["success"] is True and "发布托管运行时" in result["steps"], "opencode_cold_install_failed")
    entry = runtime / ENTRY
    verify_identity(entry, target, context.architecture, verifier)
    verify_discovery(context, check, entry)
    evidence.update(architecture=context.architecture, version=VERSION,
                    archive_sha256=target["archive_sha256"], entry_sha256=target["files"][ENTRY])

    result = install(context, verifier)
    check(result["success"] is True and "发布托管运行时" not in result["steps"],
          "opencode_install_not_idempotent")
    evidence["idempotent"] = True
    verify_tamper_rejection(context, entry, verifier)
    evidence["tamper_rejected"] = True

    evidence["version_process"] = version_process = {}
    log = context.root / "opencode-version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace, context.env,
                                 log, version_process) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "opencode_version_wrong_process_architecture")
        check(child.wait(timeout=20) == 0, "opencode_version_failed")
    check(VERSION in log.read_text(encoding="utf-8", errors="replace").split(),
          "opencode_version_mismatch")
    check(version_process.get("remaining_processes") == 0, "opencode_version_cleanup_unverified")

    verify_sources(context, check)
    evidence["model_sources_rejected"] = True
    evidence["diagnostic"] = verify_initialize(context, entry, verifier)
    check(False, BLOCKER)
