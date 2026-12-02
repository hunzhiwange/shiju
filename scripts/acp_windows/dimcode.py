"""Check DimCode's fixed Windows candidate and fail closed at the gateway gates."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "dimcode"
VERSION = "0.5.28"
PACKAGE = "dimcode-windows-x64"
MEMBER = "package/bin/dimcode.exe"
ARCHIVE_ENV = "SHIJU_ACP_WINDOWS_DIMCODE_ARCHIVE"
STOCK_ENV = "SHIJU_ACP_WINDOWS_DIMCODE_STOCK"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/dimcode-stock-windows"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
DIAGNOSTIC_STATUSES = ("connected", "authentication_required", "startup_failed",
                       "handshake_failed", "timed_out", "cancelled")


def check_archive(verifier, path, candidate, stock_entry=None):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "dimcode_archive_not_regular_file")
    check(path.stat().st_size == candidate["archive_size"]
          and verifier.sha256(path) == candidate["archive_sha256"], "dimcode_archive_digest_mismatch")
    expected = {"package/package.json", MEMBER}
    with tarfile.open(path, mode="r:gz") as archive:
        members = archive.getmembers()
        check(len(members) == len(expected) and {item.name for item in members} == expected
              and all(item.isfile() for item in members), "dimcode_archive_layout_mismatch")
        with archive.extractfile("package/package.json") as stream:
            metadata = json.load(stream)
        check((metadata.get("name"), metadata.get("version"), metadata.get("os"),
               metadata.get("cpu")) == (PACKAGE, VERSION, ["win32"], ["x64"]),
              "dimcode_package_identity_mismatch")
        with archive.extractfile(MEMBER) as stream:
            if stock_entry is None:
                digest = hashlib.sha256()
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
                actual = digest.hexdigest()
            else:
                with stock_entry.open("xb") as output:
                    shutil.copyfileobj(stream, output)
                actual = verifier.sha256(stock_entry)
        check(actual == candidate["source_sha256"], "dimcode_entry_digest_mismatch")


def check_stock_entry(context, verifier, entry, args):
    check = verifier.check
    check(verifier.pe_architecture(entry) == context.architecture, "dimcode_stock_pe_wrong_architecture")
    env = verifier.private_environment(entry.parent)
    home = entry.parent / "dimcode-state"
    home.mkdir()
    env.update(DIMCODE_HOME=str(home), PATH=str(Path(env["SystemRoot"]) / "System32"))
    stock = context._report["dimcode_stock"] = {"version_process": {}}
    log = entry.parent / "version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace, env, log,
                                 stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "dimcode_stock_process_wrong_architecture")
        stock["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "dimcode_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "dimcode_stock_version_cleanup_unverified")
    check(log.read_text(encoding="utf-8", errors="replace").strip() == f"dimcode {VERSION}",
          "dimcode_stock_version_mismatch")
    stock["version"] = VERSION

    # Exercise only the original initialize exchange. Production launch remains gated.
    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": str(entry), "args": args, "env": env,
    }))
    stock["initialize"] = status if status in DIAGNOSTIC_STATUSES else "unexpected"
    check(status in ("connected", "authentication_required"), "dimcode_stock_initialize_failed")


def reject(context, check, route, method, reason, failure, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  failure)
    else:
        check(False, failure)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/dimcode.json")
    manifest = json.loads(contract_path.read_text(encoding="utf-8"))
    x64 = context.architecture == "x64"
    target = manifest["x86_64" if x64 else "aarch64"]
    check(manifest["key"] == AGENT and target["status"] == "pending",
          "dimcode_windows_contract_changed")
    archive = os.environ.get(ARCHIVE_ENV)
    stock = os.environ.get(STOCK_ENV)
    check(stock in (None, "") or (stock == "1" and x64 and archive),
          "dimcode_stock_input_invalid")
    stock_entry = None
    if x64:
        candidate = target["candidate"]
        check((candidate["version"], candidate["package"], candidate["archive_member"],
               candidate["args"]) == (VERSION, PACKAGE, MEMBER, ["acp"]),
              "dimcode_candidate_identity_changed")
        patch = verifier.ROOT / "patches/acp-model-source/dimcode/apply.py"
        patch_bytes = patch.read_bytes().replace(b"\r\n", b"\n")
        check(hashlib.sha256(patch_bytes).hexdigest() == candidate["patch_sha256"],
              "dimcode_patch_digest_mismatch")
        if stock:
            directory = context.root / "DimCode stock"
            directory.mkdir()
            stock_entry = directory / "dimcode.exe"
        if archive:
            check_archive(verifier, Path(archive), candidate, stock_entry)
        context._report["dimcode_candidate"] = {
            "archive_checked": bool(archive),
            **{key: candidate[key] for key in (
                "version", "archive_sha256", "source_sha256", "managed_sha256", "patch_sha256"
            )},
        }
    else:
        check("candidate" not in target, "dimcode_unexpected_arm64_candidate")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == []
          and instructions.get("unavailable_reason") == NO_ARTIFACT,
          "dimcode_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "dimcode_install_not_rejected")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and not spec.get("args") and installed.get(AGENT) is False,
          "dimcode_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected),
          "dimcode_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "dimcode_unreviewed_identity_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "coexistence-fixture/selected-model"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"dimcode_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})
    if stock_entry is not None:
        check_stock_entry(context, verifier, stock_entry, candidate["args"])
    check(False, "dimcode_reviewed_tgz_install_unavailable" if x64
          else "dimcode_arm64_native_artifact_missing")
