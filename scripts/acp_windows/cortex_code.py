"""Check Cortex Code's supplier archive and production Windows launch gates."""

import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "cortex-code"
VERSION = "1.2.46+175654.6f8561fd271f"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = f"/acp-model-source/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
PE_MACHINES = {"x64": 0x8664, "arm64": 0xAA64}


def reject(context, check, route, method, message, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == message,
                  category)
    else:
        check(False, category)


def check_entry(check, payload, size, architecture, expected_digest):
    # TAR streaming cannot seek backwards. Hash the header and skipped bytes as
    # they are consumed, keeping memory bounded even for a distant PE header.
    digest = hashlib.sha256()

    def read(length):
        data = payload.read(length)
        digest.update(data)
        return data

    dos = read(64)
    check(len(dos) == 64 and dos[:2] == b"MZ", "cortex_code_candidate_invalid_pe")
    offset, = struct.unpack_from("<I", dos, 60)
    check(64 <= offset <= size - 26, "cortex_code_candidate_invalid_pe")
    remaining = offset - 64
    while remaining:
        block = read(min(remaining, 1024 * 1024))
        check(bool(block), "cortex_code_candidate_invalid_pe")
        remaining -= len(block)
    header = read(26)
    check(len(header) == 26 and header[:4] == b"PE\0\0",
          "cortex_code_candidate_invalid_pe")
    machine, = struct.unpack_from("<H", header, 4)
    optional_size, flags, magic = struct.unpack_from("<HHH", header, 20)
    check(optional_size >= 112 and offset + 24 + optional_size <= size
          and flags & 0x2002 == 2 and magic == 0x20B,
          "cortex_code_candidate_invalid_pe")
    check(machine == PE_MACHINES[architecture], "cortex_code_candidate_wrong_architecture")
    while read(1024 * 1024):
        pass
    check(digest.hexdigest() == expected_digest, "cortex_code_candidate_entry_digest_mismatch")


def check_archive(verifier, path, candidate, architecture):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path)
          and path.resolve() == path,
          "cortex_code_candidate_not_regular_file")
    version = candidate["archive_root"] + "/cortex-version.txt"
    entry = candidate["archive_root"] + "/cortex.exe"
    with path.open("rb") as archive:
        check(os.fstat(archive.fileno()).st_size == candidate["size"],
              "cortex_code_candidate_size_mismatch")
        digest = hashlib.sha256()
        for block in iter(lambda: archive.read(1024 * 1024), b""):
            digest.update(block)
        check(digest.hexdigest() == candidate["archive_sha256"],
              "cortex_code_candidate_digest_mismatch")
        archive.seek(0)
        seen = set()
        with tarfile.open(fileobj=archive, mode="r|gz") as bundle:
            for member in bundle:
                if member.name not in (version, entry):
                    continue
                check(member.name not in seen and member.type in (tarfile.REGTYPE, tarfile.AREGTYPE)
                      and not member.issparse(), "cortex_code_candidate_member_invalid")
                seen.add(member.name)
                with bundle.extractfile(member) as payload:
                    if member.name == version:
                        check(member.size <= 64 and payload.read().strip() == VERSION.encode("ascii"),
                              "cortex_code_candidate_version_mismatch")
                    else:
                        check_entry(check, payload, member.size, architecture,
                                    candidate["entry_sha256"])
    check(seen == {version, entry}, "cortex_code_candidate_member_missing")


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/cortex-code.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[context.architecture]]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION, "cortex_code_contract_changed")
    evidence = {"architecture": context.architecture, "version": VERSION, "archive_checked": False}
    context._report["cortex_code_candidate"] = evidence
    archive = os.environ.get("SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE")
    if archive:
        check_archive(verifier, Path(archive), candidate, context.architecture)
        evidence.update(archive_checked=True, archive_sha256=candidate["archive_sha256"],
                        entry_sha256=candidate["entry_sha256"],
                        pe_machine=hex(PE_MACHINES[context.architecture]))

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "cortex_code_unreviewed_install_advertised")
    check(instructions.get("unavailable_reason") == NO_ARTIFACT,
          "cortex_code_install_capability_reason_mismatch")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "cortex_code_install_not_rejected")

    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and spec.get("args", []) == [],
          "cortex_code_unreviewed_launch_advertised")
    check(json.loads(context.request(INSTALLED))[AGENT] is False,
          "cortex_code_unreviewed_runtime_discovered")
    options = json.loads(context.request(SOURCES))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == 2
          and {row["source"] for row in sources} == {"cli_local", "session_model"}
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "cortex_code_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "cortex_code_unverified_release_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in ("cli_local", "session_model"):
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "cortex-fixture/cortex-windows"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"cortex_code_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})

    check(False, "cortex_code_managed_vendor_tar_install_unavailable")
