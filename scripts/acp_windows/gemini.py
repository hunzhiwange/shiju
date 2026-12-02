"""Verify fixed Gemini candidates and the Windows gateway's current launch gates."""

import base64
import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "gemini"
CLI = "@google/gemini-cli"
LOADER = "@lydell/node-pty"
VERSION = "0.66.0"
NODE_VERSION = "22.22.3"
TARGETS = {"x64": ("x86_64", 0x8664), "arm64": ("aarch64", 0xAA64)}
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/gemini.json"
PATCH_DIR = "patches/acp-model-source/gemini"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_GEMINI_ARTIFACTS"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKER = "gemini_managed_npm_entry_unavailable"


def verify_npm(verifier, path, artifact, machine):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "gemini_candidate_file_invalid")
    with path.open("rb") as stream:
        check(os.fstat(stream.fileno()).st_size == artifact["size"], "gemini_archive_size_mismatch")
        sha256 = hashlib.sha256()
        sha512 = hashlib.sha512()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            sha256.update(block)
            sha512.update(block)
        integrity = "sha512-" + base64.b64encode(sha512.digest()).decode("ascii")
        check(sha256.hexdigest() == artifact["sha256"] and integrity == artifact["integrity"],
              "gemini_archive_digest_mismatch")
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:gz") as archive:
            members = {}
            for member in archive:
                members.setdefault(member.name.casefold(), []).append(member)
            for relative, digest in artifact["members"].items():
                name = f"package/{relative}"
                matches = members.get(name.casefold(), [])
                check(len(matches) == 1 and matches[0].name == name and matches[0].isfile(),
                      "gemini_archive_member_invalid")
                with archive.extractfile(matches[0]) as source:
                    payload = source.read()
                check(hashlib.sha256(payload).hexdigest() == digest, "gemini_member_digest_mismatch")
                if name.endswith(".node"):
                    offset = int.from_bytes(payload[60:64], "little")
                    check(payload[:2] == b"MZ" and 64 <= offset <= len(payload) - 26
                          and payload[offset:offset + 4] == b"PE\0\0",
                          "gemini_conpty_pe_invalid")
                    (actual_machine,) = struct.unpack_from("<H", payload, offset + 4)
                    flags, magic = struct.unpack_from("<HH", payload, offset + 22)
                    check(flags & 0x2002 == 0x2002 and magic == 0x20b, "gemini_conpty_pe_invalid")
                    check(actual_machine == machine, "gemini_conpty_wrong_architecture")


def inspect_candidate(context, verifier):
    arch, machine = TARGETS[context.architecture]
    check = verifier.check
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "pending",
          "gemini_windows_contract_changed")
    candidate = target["candidate"]
    node = candidate["node"]
    packages = candidate["npm"]
    addon = f"{LOADER}-win32-{context.architecture}"
    check(candidate["entry"] == "bundle/gemini.js" and candidate["args"] == ["--experimental-acp"]
          and node["version"] == NODE_VERSION
          and node["url"] == f"https://nodejs.org/dist/v{NODE_VERSION}/win-{context.architecture}/node.exe"
          and set(packages) == {CLI, LOADER, addon}, "gemini_candidate_identity_changed")
    for name, version in ((CLI, VERSION), (LOADER, "1.1.0"), (addon, "1.1.0")):
        package = packages[name]
        basename = name.rsplit("/", 1)[1]
        check(package["version"] == version
              and package["url"] == f"https://registry.npmjs.org/{name}/-/{basename}-{version}.tgz",
              "gemini_candidate_identity_changed")

    patch_dir = verifier.ROOT / PATCH_DIR
    patch = candidate["history_patch"]
    reference = json.loads((patch_dir / "hashes.json").read_text(encoding="utf-8"))
    check(verifier.sha256(patch_dir / f"gemini-cli-{VERSION}-history.patch") == patch["sha256"]
          and candidate["entry"] in reference
          and any(pair["original"] != pair["patched"] for pair in reference.values())
          and patch["reference_outputs"] == {name: pair["patched"] for name, pair in reference.items()}
          and all(packages[CLI]["members"].get(name) == pair["original"]
                  for name, pair in reference.items()), "gemini_patch_baseline_changed")

    archives = os.environ.get(ARCHIVES_ENV)
    if archives:
        root = Path(archives)
        check(root.is_absolute() and root.is_dir() and root.resolve() == root
              and not verifier.linked(root), "gemini_candidate_directory_invalid")
        binary = root / "node.exe"
        check(binary.is_file() and not verifier.linked(binary), "gemini_candidate_file_invalid")
        check(binary.stat().st_size == node["size"] and verifier.sha256(binary) == node["sha256"],
              "gemini_node_digest_mismatch")
        check(verifier.pe_architecture(binary) == context.architecture, "gemini_node_wrong_architecture")
        for artifact in packages.values():
            verify_npm(verifier, root / artifact["url"].rsplit("/", 1)[1], artifact, machine)

    context._report["gemini_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "artifacts_checked": bool(archives),
        "node_sha256": node["sha256"],
        "npm_sha256": {name: artifact["sha256"] for name, artifact in packages.items()},
        "history_patch_sha256": patch["sha256"],
    }


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason, category)
    else:
        check(False, category)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    inspect_candidate(context, verifier)
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "gemini_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT, "gemini_install_not_rejected")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "gemini_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "gemini_unreviewed_model_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "gemini-fixture/gemini-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"gemini_{source}_not_rejected", {"agent": AGENT, "selection": selection})
    raise verifier.Failure(BLOCKER)
