"""Check Snow's fixed Windows inputs and the gateway's pending gates."""

import base64
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "snow"
VERSION = "0.9.14"
ENTRY = "bundle/cli.mjs"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/snow.json"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_SNOW_ARCHIVES"
INSTALL = "/desktop/acp-install/snow"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
PE_MACHINES = {"x64": 0x8664, "arm64": 0xAA64}


def pe_machine(data):
    if len(data) >= 64 and data[:2] == b"MZ":
        offset, = struct.unpack_from("<I", data, 60)
        if (64 <= offset <= len(data) - 26 and data[offset:offset + 4] == b"PE\0\0"
                and data[offset + 24:offset + 26] == b"\x0b\x02"):
            return struct.unpack_from("<H", data, offset + 4)[0]
    return None


def check_archive(verifier, path, package, artifact):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and path.resolve() == path
          and not verifier.linked(path), "snow_candidate_archive_not_regular")
    check(path.stat().st_size == artifact["size"], "snow_candidate_archive_size_mismatch")
    data = path.read_bytes()
    integrity = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode("ascii")
    check(hashlib.sha256(data).hexdigest() == artifact["sha256"]
          and integrity == artifact["integrity"], "snow_candidate_archive_digest_mismatch")

    expected = {"package/" + name: pins for name, pins in artifact["members"].items()}
    seen = set()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        for member in archive:
            if member.name not in expected:
                continue
            check(member.isfile() and member.name not in seen, "snow_candidate_member_invalid")
            seen.add(member.name)
            with archive.extractfile(member) as stream:
                content = stream.read()
            pins = expected[member.name]
            check(hashlib.sha256(content).hexdigest() == pins["sha256"],
                  "snow_candidate_member_digest_mismatch")
            if "machine" in pins:
                check(pe_machine(content) == PE_MACHINES[pins["machine"]],
                      "snow_candidate_member_architecture_mismatch")
            if member.name == "package/package.json":
                identity = json.loads(content)
                check((identity.get("name"), identity.get("version"), identity.get("license"))
                      == (package, artifact["version"], artifact["license"]),
                      "snow_candidate_npm_identity_mismatch")
                if package == "snow-ai":
                    check(identity.get("bin", {}).get(AGENT) == ENTRY
                          and identity.get("engines", {}).get("node") == ">=22",
                          "snow_candidate_entry_mismatch")
    check(seen == expected.keys(), "snow_candidate_member_missing")


def verify_candidate(context, verifier):
    check = verifier.check
    contract_path = verifier.ROOT / CONTRACT
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    arch = context.architecture
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[arch]]
    candidate = target["candidate"]
    packages = candidate["archives"]
    ripgrep = f"@vscode/ripgrep-win32-{arch}"
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["entry"] == ENTRY and candidate["args"] == ["--acp"]
          and candidate["node"] == {"minimum": 22, "machine": arch}
          and {name: artifact["version"] for name, artifact in packages.items()}
          == {"snow-ai": VERSION, "@vscode/ripgrep": "1.18.0", ripgrep: "1.18.0"}
          and packages[ripgrep]["members"]["bin/rg.exe"]["machine"] == arch,
          "snow_candidate_contract_changed")
    patch = contract_path.with_suffix(".patch").read_bytes().replace(b"\r\n", b"\n")
    check(hashlib.sha256(patch).hexdigest() == candidate["patch_sha256"],
          "snow_candidate_patch_digest_mismatch")

    directory = os.environ.get(ARCHIVES_ENV)
    if directory:
        root = Path(directory)
        check(root.is_absolute() and root.is_dir() and root.resolve() == root
              and not verifier.linked(root), "snow_candidate_archive_directory_invalid")
        for package, artifact in packages.items():
            archive = root / artifact["url"].rsplit("/", 1)[-1]
            check_archive(verifier, archive, package, artifact)
    context._report["snow_candidate"] = {
        "version": VERSION, "architecture": arch, "archives_checked": bool(directory),
        "archive_sha256": {name: artifact["sha256"] for name, artifact in packages.items()},
        "patch_sha256": candidate["patch_sha256"],
        "expected_patched_entry_sha256": candidate["patched_entry_sha256"],
    }


def require_rejection(context, check, route, method, reason, failure, body=None):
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
    verify_candidate(context, verifier)
    install = json.loads(context.request(INSTALL))
    check(install["supported"] is False and install["commands"] == [],
          "snow_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT, "snow_install_not_rejected")

    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and not spec.get("args") and installed.get(AGENT) is False,
          "snow_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "snow_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"snow_{source}_not_rejected",
                          {"agent": AGENT, "selection": {"source": source}})
    context._report["snow_gateway_gates_observed"] = True
    check(False, "snow_reviewed_windows_npm_runtime_unavailable")
