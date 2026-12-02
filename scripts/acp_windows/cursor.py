"""Check the fixed Cursor Windows ZIP and the gateway's current launch gates."""

import hashlib
import json
import os
from pathlib import Path
import stat
import struct
import sys
from urllib.error import HTTPError
from zipfile import ZipFile

AGENT = "cursor"
VERSION = "2026.11.11-b912975"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/cursor.json"
ARCHIVE_ENV = "SHIJU_ACP_WINDOWS_CURSOR_ARCHIVE"
TARGETS = {"x64": ("x86_64", 0x8664), "arm64": ("aarch64", 0xAA64)}
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKER = "cursor_windows_script_entry_not_bound"


def check_pe(check, source, size, machine, extension):
    dos = source.read(64)
    check(len(dos) == 64 and dos[:2] == b"MZ", "cursor_archive_invalid_pe")
    offset, = struct.unpack_from("<I", dos, 60)
    check(64 <= offset <= size - 26, "cursor_archive_invalid_pe")
    source.seek(offset)
    header = source.read(26)
    check(len(header) == 26 and header[:4] == b"PE\0\0" and header[24:] == b"\x0b\x02",
          "cursor_archive_invalid_pe")
    flags, = struct.unpack_from("<H", header, 22)
    expected_flags = 0x2002 if extension == ".node" else 2
    check(flags & 0x2002 == expected_flags, "cursor_archive_invalid_pe")
    check(struct.unpack_from("<H", header, 4)[0] == machine, "cursor_archive_wrong_architecture")


def verify_archive(verifier, path, candidate, machine):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "cursor_archive_not_regular_file")
    with path.open("rb") as stream:
        check(os.fstat(stream.fileno()).st_size == candidate["size"], "cursor_archive_size_mismatch")
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        check(digest.hexdigest() == candidate["sha256"], "cursor_archive_digest_mismatch")
        with ZipFile(stream) as archive:
            members = {}
            for member in archive.infolist():
                members.setdefault(member.filename.casefold(), []).append(member)
            for name, expected in candidate["files"].items():
                entries = members.get(name.casefold(), ())
                check(len(entries) == 1 and entries[0].filename == name
                      and not entries[0].is_dir()
                      and stat.S_IFMT(entries[0].external_attr >> 16) in (0, stat.S_IFREG),
                      "cursor_archive_member_missing_or_ambiguous")
                member = entries[0]
                digest = hashlib.sha256()
                with archive.open(member) as source:
                    extension = Path(name).suffix
                    if extension in (".exe", ".node"):
                        check_pe(check, source, member.file_size, machine, extension)
                        source.seek(0)
                    for block in iter(lambda: source.read(1024 * 1024), b""):
                        digest.update(block)
                check(digest.hexdigest() == expected, "cursor_archive_member_digest_mismatch")


def inspect_candidate(context, verifier):
    arch, machine = TARGETS[context.architecture]
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[arch]
    check = verifier.check
    check(contract["key"] == AGENT and target["status"] == "pending",
          "cursor_windows_contract_changed")
    candidate = target["candidate"]
    expected = {"launcher": "dist-package/cursor-agent.cmd",
                "engine": "dist-package/node.exe", "entry": "dist-package/index.js"}
    url = f"https://downloads.cursor.com/lab/{VERSION}/windows/{context.architecture}/agent-cli-package.zip"
    check(candidate["version"] == VERSION and candidate["args"] == ["acp"]
          and candidate["url"] == url and all(candidate[key] == name and name in candidate["files"]
                                               for key, name in expected.items()),
          "cursor_candidate_identity_changed")
    path = os.environ.get(ARCHIVE_ENV)
    if path:
        verify_archive(verifier, Path(path), candidate, machine)
    context._report["cursor_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "archive_checked": bool(path),
        "archive_sha256": candidate["sha256"],
        "engine_sha256": candidate["files"][candidate["engine"]],
        "entry_sha256": candidate["files"][candidate["entry"]],
    }


def reject(context, check, route, method, reason, category, body=None):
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
          "cursor_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "cursor_install_not_rejected")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "cursor_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "cursor_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "cursor-fixture/cursor-windows"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"cursor_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})
    raise verifier.Failure(BLOCKER)
