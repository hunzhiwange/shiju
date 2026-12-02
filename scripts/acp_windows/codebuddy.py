"""Check the pinned CodeBuddy npm inputs and production Windows gates."""

import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "codebuddy"
PACKAGE = "@tencent-ai/codebuddy-code"
VERSION = "2.179.3"
PTY_VERSION = "1.2.0-beta.14"
SANDBOX_PACKAGE = "@tencent-ai/sandbox-cli-win32-x64"
INSTALL = f"/desktop/acp-install/{AGENT}"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_CODEBUDDY_ARCHIVES"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
PE_MACHINES = {"x64": 0x8664, "arm64": 0xAA64, "x86": 0x14C}


def pe_machine(stream):
    header = stream.read(64)
    if len(header) != 64 or header[:2] != b"MZ":
        return None
    stream.seek(struct.unpack_from("<I", header, 60)[0])
    signature = stream.read(6)
    if len(signature) == 6 and signature[:4] == b"PE\x00\x00":
        return int.from_bytes(signature[4:], "little")
    return None


def check_archive(verifier, path, package, artifact):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and path.resolve() == path
          and not verifier.linked(path), "codebuddy_candidate_archive_not_regular")
    check(path.stat().st_size == artifact["size"], "codebuddy_candidate_archive_size_mismatch")
    check(verifier.sha256(path) == artifact["sha256"], "codebuddy_candidate_archive_digest_mismatch")
    expected = {"package/" + name: pins for name, pins in artifact["members"].items()}
    seen = set()
    with tarfile.open(path, "r:gz") as archive:
        for member in archive:
            if member.name not in expected:
                continue
            check(member.isfile() and member.name not in seen, "codebuddy_candidate_member_invalid")
            seen.add(member.name)
            pins = expected[member.name]
            with archive.extractfile(member) as stream:
                digest = hashlib.sha256()
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
                check(digest.hexdigest() == pins["sha256"], "codebuddy_candidate_member_digest_mismatch")
                if "machine" in pins:
                    stream.seek(0)
                    check(pe_machine(stream) == PE_MACHINES[pins["machine"]],
                          "codebuddy_candidate_member_architecture_mismatch")
                if member.name == "package/package.json":
                    stream.seek(0)
                    identity = json.load(stream)
                    check((identity.get("name"), identity.get("version")) ==
                          (package, artifact["version"]), "codebuddy_candidate_npm_identity_mismatch")
                    if package == PACKAGE:
                        check(identity.get("bin", {}).get(AGENT) == "./bin/codebuddy",
                              "codebuddy_candidate_entry_mismatch")
    check(seen == expected.keys(), "codebuddy_candidate_member_missing")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT
                     / "crates/libs/acp-agent-registry/src/managed_runtime/windows/codebuddy.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    arch = context.architecture
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[arch]]
    candidate = target["candidate"]
    archives = candidate["archives"]
    expected_versions = {
        PACKAGE: VERSION,
        "@lydell/node-pty": PTY_VERSION,
        f"@lydell/node-pty-win32-{arch}": PTY_VERSION,
    }
    if arch == "x64":
        expected_versions[SANDBOX_PACKAGE] = "5.12.0-beta.5"
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["entry"] == "bin/codebuddy" and candidate["args"] == ["--acp"]
          and {name: artifact["version"] for name, artifact in archives.items()} ==
          expected_versions, "codebuddy_candidate_contract_changed")
    patch_root = verifier.ROOT / "patches/acp-model-source/codebuddy"
    patch_inputs = candidate["patch_inputs"]
    check(set(patch_inputs) == {"apply.py", "patch.json"}
          and all(verifier.sha256(patch_root / name) == digest
                  for name, digest in patch_inputs.items()), "codebuddy_candidate_patch_digest_mismatch")

    local_archives = os.environ.get(ARCHIVES_ENV)
    if local_archives:
        for package, artifact in archives.items():
            archive = Path(local_archives) / artifact["url"].rsplit("/", 1)[-1]
            check_archive(verifier, archive, package, artifact)
        context._report["codebuddy_candidate"] = {
            "architecture": arch,
            "version": VERSION,
            "archives": {name: artifact["sha256"] for name, artifact in archives.items()},
        }

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "codebuddy_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT,
                      "codebuddy_unreviewed_install_not_rejected")

    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "codebuddy_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected),
          "codebuddy_unreviewed_model_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"codebuddy_{source}_selection_not_rejected",
                          {"agent": AGENT, "selection": {"source": source}})

    check(False, "codebuddy_reviewed_windows_npm_runtime_unavailable")
