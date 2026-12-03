"""Check the fixed Vibe Windows candidates and the gateway's pending gates."""

import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import stat
import struct
import sys
from urllib.error import HTTPError
from zipfile import ZipFile

AGENT = "vibe"
VERSION = "3.0.4"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/vibe.json"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_VIBE_ARCHIVES"
INSTALL = f"/desktop/acp-install/{AGENT}"
DIAGNOSTIC = "/desktop/acp-diagnostic/vibe-stock-windows"
DIAGNOSTIC_STATUSES = {
    "connected", "authentication_required", "startup_failed", "handshake_failed",
    "timed_out", "cancelled",
}
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKERS = {
    "x64": "vibe_windows_patched_runtime_unavailable",
    "arm64": "vibe_windows_arm64_native_artifact_missing",
}
PATCHES = {
    "session_binding": "docs/shiju/acp-model-source/evidence/vibe/"
                       "mistral-vibe-3.0.4-session-binding.patch",
    "host_approval_reference": "patches/acp-model-source/vibe/linux-host-approval.patch",
}


def check_archive(verifier, path, artifact):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "vibe_archive_not_regular_file")
    check(path.stat().st_size == artifact["size"] and verifier.sha256(path) == artifact["sha256"],
          "vibe_archive_digest_mismatch")
    if "files" not in artifact and "patch_inputs_lf" not in artifact:
        return
    with ZipFile(path) as archive:
        members = {}
        for info in archive.infolist():
            members.setdefault(info.filename.casefold(), []).append(info)
        for name, expected in artifact.get("files", {}).items():
            entries = members.get(name.casefold(), ())
            check(len(entries) == 1 and entries[0].filename == name
                  and not entries[0].is_dir()
                  and stat.S_IFMT(entries[0].external_attr >> 16) in (0, stat.S_IFREG),
                  "vibe_archive_member_missing_or_ambiguous")
            data = archive.read(entries[0])
            check(hashlib.sha256(data).hexdigest() == expected, "vibe_archive_member_digest_mismatch")
            if name.endswith((".exe", ".dll", ".pyd")):
                check(len(data) >= 64 and data[:2] == b"MZ", "vibe_archive_invalid_pe")
                offset, = struct.unpack_from("<I", data, 60)
                check(64 <= offset <= len(data) - 26 and data[offset:offset + 4] == b"PE\0\0"
                      and data[offset + 24:offset + 26] == b"\x0b\x02", "vibe_archive_invalid_pe")
                check(data[offset + 4:offset + 6] == b"\x64\x86", "vibe_archive_wrong_architecture")
        for name, expected in artifact.get("patch_inputs_lf", {}).items():
            entries = members.get(name.casefold(), ())
            if expected is None:
                check(not entries, "vibe_patch_input_must_be_absent")
                continue
            check(len(entries) == 1 and entries[0].filename == name
                  and not entries[0].is_dir()
                  and stat.S_IFMT(entries[0].external_attr >> 16) in (0, stat.S_IFREG),
                  "vibe_patch_input_missing_or_ambiguous")
            # Preserve the archive bytes; normalize only the audited comparison.
            data = archive.read(entries[0]).replace(b"\r\n", b"\n")
            check(hashlib.sha256(data).hexdigest() == expected,
                  "vibe_patch_input_digest_mismatch")


def verify_candidate(context, verifier):
    check = verifier.check
    manifest = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    x64 = context.architecture == "x64"
    target = manifest["x86_64" if x64 else "aarch64"]
    check(manifest["key"] == AGENT and target["status"] == ("reviewed" if x64 else "pending"),
          "vibe_contract_changed")
    if x64:
        candidate = target["candidate"]
        standalone, wheel = candidate["standalone"], candidate["wheel"]
        check(candidate["version"] == VERSION
              and standalone["entry"] == "vibe-acp.exe"
              and wheel["entry"] == "vibe/acp/entrypoint.py"
              and standalone["engine"] == "_internal/" + wheel["engine"]
              and wheel["engine"] == "mistralai_vibe_local_harness/_native.pyd"
              and all(artifact["entry"] in artifact["files"]
                      and artifact["engine"] in artifact["files"]
                      for artifact in (standalone, wheel)),
              "vibe_candidate_identity_changed")
        check(target["archive_sha256"] == standalone["sha256"]
              and target["archive_url"] == standalone["url"]
              and target["archive_size"] == standalone["size"]
              and target["bin"] == standalone["entry"]
              and target["engine"] == standalone["engine"]
              and len(target["files"]) == 423
              and all(target["files"].get(name) == value for name, value in standalone["files"].items())
              and target["cli_local"] is False and target["session_model"] is False,
              "vibe_stock_contract_identity_changed")
        for key, path in PATCHES.items():
            data = (verifier.ROOT / path).read_bytes().replace(b"\r\n", b"\n")
            check(hashlib.sha256(data).hexdigest() == candidate["patch_references"][key],
                  "vibe_patch_digest_mismatch")
        baseline = json.loads((verifier.ROOT / "docs/shiju/acp-model-source/evidence/vibe/"
                               "upstream-hashes.json").read_text(encoding="utf-8"))
        check(wheel.get("patch_inputs_lf") == baseline, "vibe_patch_input_contract_changed")
        artifacts = (standalone, wheel)
    else:
        source = target["source"]
        check("candidate" not in target and source["version"] == VERSION
              and source["commit"] == manifest["x86_64"]["candidate"]["source_commit"],
              "vibe_arm64_source_identity_changed")
        artifacts = (source,)

    directory = os.environ.get(ARCHIVES_ENV)
    if directory:
        root = Path(directory)
        check(root.is_absolute() and root.is_dir() and not verifier.linked(root),
              "vibe_archive_directory_invalid")
        for artifact in artifacts:
            check_archive(verifier, root / artifact["url"].rsplit("/", 1)[1], artifact)
    context._report["vibe_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "archives_checked": bool(directory),
        "archive_sha256": [artifact["sha256"] for artifact in artifacts],
        "patch_inputs_checked": bool(directory) and x64,
    }
    if directory and x64:
        return root / standalone["url"].rsplit("/", 1)[1], standalone
    return None


def stage_stock_entry(context, verifier, source, artifact):
    # Recheck a private snapshot so extraction always reads the verified bytes.
    snapshot = context.root / "vibe-stock.zip"
    with source.open("rb") as original, snapshot.open("xb") as output:
        # The source may change after the preflight. Bound the snapshot by its pin.
        output.write(original.read(artifact["size"] + 1))
    check_archive(verifier, snapshot, artifact)
    runtime = context.root / "vibe-stock"
    check = verifier.check
    with ZipFile(snapshot) as archive:
        names = set()
        for item in archive.infolist():
            name = item.filename.removesuffix("/")
            parts = name.split("/")
            kind = stat.S_IFMT(item.external_attr >> 16)
            check(
                all(re.fullmatch(r"[A-Za-z0-9_. -]+", part)
                    and part == part.strip(" ") and not part.endswith(".")
                    and not PureWindowsPath(part).is_reserved() for part in parts)
                and item.orig_filename == item.filename
                and kind in (0, stat.S_IFDIR if item.is_dir() else stat.S_IFREG)
                and not item.external_attr & 0x400
                and name.casefold() not in names,
                "vibe_stock_archive_unsafe_path",
            )
            names.add(name.casefold())
        runtime.mkdir()
        for item in archive.infolist():
            target = runtime.joinpath(*item.filename.removesuffix("/").split("/"))
            if item.is_dir():
                target.mkdir(parents=True, exist_ok=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                with archive.open(item) as source_file, target.open("xb") as destination:
                    shutil.copyfileobj(source_file, destination)
    return runtime / artifact["entry"]


def verify_stock_entry(context, verifier, entry):
    check = verifier.check
    evidence = context._report["vibe_stock"] = {}
    home = context.root / "vibe-stock-home"
    home.mkdir()
    (home / "config.toml").write_text("enable_telemetry = false\n", encoding="utf-8")
    stock_env = {
        "VIBE_HOME": str(home),
        "VIBE_TEST_DISABLE_KEYRING": "1",
        "PYTHON_KEYRING_BACKEND": "keyring.backends.null.Keyring",
    }
    env = {**context.env, **stock_env}
    for name, args in (
        ("version", ["--version"]),
        ("binding_flag", ["--session-model-config", str(home / "absent.toml")]),
    ):
        log = context.root / f"vibe-stock-{name}.log"
        process = evidence[name] = {}
        with verifier.native_process([str(entry), *args], context.workspace, env,
                                     log, process) as (child, _):
            process["architecture"] = verifier.native_architecture(child.handle)
            status = child.wait(timeout=20)
        check(process["architecture"] == "x64", "vibe_stock_wrong_process_architecture")
        check(process.get("remaining_processes") == 0, "vibe_stock_cleanup_unverified")
        output = log.read_text(encoding="utf-8", errors="replace").strip()
        if name == "version":
            check(status == 0 and re.fullmatch(
                rf"(?:(?:mistral[- ]vibe|vibe(?:-acp)?)(?: version)? )?v?{re.escape(VERSION)}",
                output, re.IGNORECASE,
            ), "vibe_stock_version_unverified")
        else:
            check(status == 2 and "unrecognized arguments: --session-model-config" in output,
                  "vibe_stock_binding_flag_not_rejected")
        process["exit_code"] = status
    result = json.loads(context.request(DIAGNOSTIC, {
        "command": str(entry), "args": [], "env": stock_env,
    }))
    evidence["diagnostic"] = result if isinstance(result, str) and result in DIAGNOSTIC_STATUSES else "unexpected"
    check(evidence["diagnostic"] in ("connected", "authentication_required"),
          "vibe_stock_initialize_failed")


def reject(context, check, route, method, reason, failure, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason, failure)
    else:
        check(False, failure)


def install_stock(context, verifier):
    """Use the production cold-install route, its exact full tree, and rediscovery."""
    check = verifier.check
    target = json.loads((verifier.ROOT / CONTRACT).read_text())["x86_64"]
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "vibe_stock_install_unavailable")
    base = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) if context.env.get("VIBEWINDOW_CONFIG_DIR")
            else Path(context.env["LOCALAPPDATA"]) / "shiju")
    runtime = base / "acp-runtime/windows/vibe-3.0.4-x86_64"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "vibe_stock_install_not_private_or_cold")

    def install():
        return json.loads(verifier.http_body(
            context.url, INSTALL + "?report=true", context.token, method="POST", timeout=240,
        ))

    result = install()
    check(result["success"] is True and "发布托管运行时" in result["steps"], "vibe_stock_cold_install_failed")
    files = {path.relative_to(runtime).as_posix(): path for path in runtime.rglob("*") if path.is_file()}
    check(files.keys() == target["files"].keys() and not verifier.linked(runtime),
          "vibe_stock_install_tree_mismatch")
    for name, path in files.items():
        check(not verifier.linked(path) and verifier.sha256(path) == target["files"][name],
              "vibe_stock_install_file_mismatch")
    entry = runtime / target["bin"]
    defaults = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))[AGENT]
    check(Path(defaults["command"]).resolve() == entry.resolve() and defaults["args"] == []
          and installed is True, "vibe_stock_not_rediscovered")
    result = install()
    check(result["success"] is True and "发布托管运行时" not in result["steps"], "vibe_stock_install_not_idempotent")
    # Mutate only this test's private installation, restore even on rejection failure.
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            result = install()
            check(result["success"] is False and result["message"] == "Windows ACP artifact checksum mismatch",
                  "vibe_stock_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
            image.flush()
    check(verifier.sha256(entry) == target["files"][target["bin"]], "vibe_stock_fixture_not_restored")
    context._report["vibe_install"] = {"files": len(files), "cold_install": True,
                                       "idempotent": True, "tamper_rejected": True}
    return entry


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    verify_candidate(context, verifier)
    entry = None
    if context.architecture == "x64":
        entry = install_stock(context, verifier)
    else:
        install = json.loads(context.request(INSTALL))
        check(install["supported"] is False and install["commands"] == [],
              "vibe_unreviewed_install_advertised")
        check(install.get("unavailable_reason") == NO_ARTIFACT, "vibe_install_reason_mismatch")
        reject(context, check, INSTALL, "POST", NO_ARTIFACT, "vibe_install_not_rejected")
        defaults = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
        installed = json.loads(context.request("/global/config/acp/installed"))
        check(defaults["command"] == "" and not defaults.get("args") and installed[AGENT] is False,
              "vibe_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected),
          "vibe_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"vibe_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})
    if entry is not None:
        verify_stock_entry(context, verifier, entry)
    check(False, BLOCKERS[context.architecture])
