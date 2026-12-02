"""Check the fixed Vibe Windows candidates and the gateway's pending gates."""

import hashlib
import json
import os
from pathlib import Path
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
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKERS = {
    "x64": "vibe_windows_managed_runtime_unavailable",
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
    if "files" not in artifact:
        return
    with ZipFile(path) as archive:
        members = {}
        for info in archive.infolist():
            members.setdefault(info.filename.casefold(), []).append(info)
        for name, expected in artifact["files"].items():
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


def verify_candidate(context, verifier):
    check = verifier.check
    manifest = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    x64 = context.architecture == "x64"
    target = manifest["x86_64" if x64 else "aarch64"]
    check(manifest["key"] == AGENT and target["status"] == "pending",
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
        for key, path in PATCHES.items():
            data = (verifier.ROOT / path).read_bytes().replace(b"\r\n", b"\n")
            check(hashlib.sha256(data).hexdigest() == candidate["patch_references"][key],
                  "vibe_patch_digest_mismatch")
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
    }


def reject(context, check, route, method, reason, failure, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason, failure)
    else:
        check(False, failure)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    verify_candidate(context, verifier)
    install = json.loads(context.request(INSTALL))
    check(install["supported"] is False and install["commands"] == [],
          "vibe_unreviewed_install_advertised")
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
    check(False, BLOCKERS[context.architecture])
