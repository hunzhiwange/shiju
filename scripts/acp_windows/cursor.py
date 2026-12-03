"""Check the fixed Cursor Windows ZIP and the gateway's current launch gates."""

import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
from urllib.error import HTTPError
from zipfile import ZipFile

AGENT = "cursor"
VERSION = "2026.11.11-b912975"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/cursor.json"
ARCHIVE_ENV = "SHIJU_ACP_WINDOWS_CURSOR_ARCHIVE"
STOCK_ENV = "SHIJU_ACP_WINDOWS_CURSOR_STOCK"
TARGETS = {"x64": ("x86_64", 0x8664), "arm64": ("aarch64", 0xAA64)}
INSTALL = f"/desktop/acp-install/{AGENT}"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/cursor-stock-windows"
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


def safe_member(name):
    parts = name.split("/")
    return parts[0] == "dist-package" and len(parts) > 1 and all(
        re.fullmatch(r"@?[a-zA-Z0-9_.-]+", part) and not part.endswith(".")
        and not re.fullmatch(r"(?i:CON|PRN|AUX|NUL|(?:COM|LPT)[0-9])", part.split(".")[0])
        for part in parts
    )


def extraction_root(verifier, destination):
    check = verifier.check
    check(destination.is_absolute(), "cursor_stock_destination_not_private")
    # Do not follow an existing junction, symlink, or redirected ancestor.
    check(destination.resolve() == destination, "cursor_stock_destination_not_private")
    destination.mkdir(exist_ok=True)
    check(destination.is_dir() and not verifier.linked(destination)
          and not any(destination.iterdir()), "cursor_stock_destination_not_private")


def copy_member(source, digest, output=None):
    for block in iter(lambda: source.read(1024 * 1024), b""):
        digest.update(block)
        if output is not None:
            output.write(block)


def verify_archive(verifier, path, candidate, machine, destination=None):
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
                name = member.filename[:-1] if member.is_dir() else member.filename
                check(safe_member(name) or (member.is_dir() and name == "dist-package"),
                      "cursor_archive_unsafe_member")
                mode = stat.S_IFMT(member.external_attr >> 16)
                check(mode in ((0, stat.S_IFDIR) if member.is_dir() else (0, stat.S_IFREG)),
                      "cursor_archive_member_missing_or_ambiguous")
                if not member.is_dir():
                    members.setdefault(member.filename.casefold(), []).append(member)
            check(members.keys() == {name.casefold() for name in candidate["files"]},
                  "cursor_archive_file_set_mismatch")
            for name, expected in candidate["files"].items():
                check(safe_member(name), "cursor_archive_unsafe_member")
                entries = members.get(name.casefold(), ())
                check(len(entries) == 1 and entries[0].filename == name
                      and not entries[0].is_dir()
                      and stat.S_IFMT(entries[0].external_attr >> 16) in (0, stat.S_IFREG),
                      "cursor_archive_member_missing_or_ambiguous")
                member = entries[0]
                digest = hashlib.sha256()
                with archive.open(member) as source:
                    if name in candidate["native_pe"]:
                        check_pe(check, source, member.file_size, machine, Path(name).suffix)
                        source.seek(0)
                    copy_member(source, digest)
                check(digest.hexdigest() == expected, "cursor_archive_member_digest_mismatch")
            # No bytes are installed until every pinned member has passed review.
            if destination is not None:
                extraction_root(verifier, destination)
                for name, expected in candidate["files"].items():
                    output = destination / name
                    output.parent.mkdir(parents=True, exist_ok=True)
                    check(output.parent.resolve() == output.parent
                          and not verifier.linked(output.parent),
                          "cursor_stock_destination_not_private")
                    digest = hashlib.sha256()
                    with archive.open(members[name.casefold()][0]) as source, output.open("xb") as target:
                        copy_member(source, digest, target)
                    check(digest.hexdigest() == expected, "cursor_archive_member_digest_mismatch")


def check_stock_entry(context, verifier, candidate, destination):
    check = verifier.check
    state = destination / "state"
    env = verifier.private_environment(state)
    env["PATH"] = str(Path(env["SystemRoot"]) / "System32")
    env["NODE_DISABLE_COMPILE_CACHE"] = "1"
    env["CURSOR_CONFIG_DIR"] = str(state / "cursor-config")
    env["CURSOR_DATA_DIR"] = str(state / "cursor-data")
    env["AGENT_CLI_CREDENTIAL_STORE"] = "memory"
    engine = destination / candidate["engine"]
    entry = destination / candidate["entry"]
    command = [str(engine), str(entry)]
    log = state / "version.log"
    stock = context._report["cursor_stock"] = {"version_process": {}}
    with verifier.native_process([*command, "--version"], context.workspace, env, log,
                                 stock["version_process"]) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "cursor_stock_process_wrong_architecture")
        stock["architecture"] = context.architecture
        check(child.wait(timeout=20) == 0, "cursor_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "cursor_stock_version_cleanup_unverified")
    check(log.read_text(encoding="utf-8", errors="replace").strip() == VERSION,
          "cursor_stock_version_mismatch")
    stock["version"] = VERSION
    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": command[0], "args": [command[1], *candidate["args"]], "env": env,
    }))
    check(status in ("connected", "authentication_required"), "cursor_stock_initialize_failed")
    stock["initialize"] = status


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
                                               for key, name in expected.items())
          and candidate["engine"] in candidate["native_pe"]
          and set(candidate["native_pe"]) <= candidate["files"].keys(),
          "cursor_candidate_identity_changed")
    path = os.environ.get(ARCHIVE_ENV)
    stock = os.environ.get(STOCK_ENV)
    check(not stock or (stock == "1" and path), "cursor_stock_input_invalid")
    destination = None
    if stock:
        destination = context.root / "Cursor stock"
        destination.mkdir()
    if path:
        verify_archive(verifier, Path(path), candidate, machine, destination)
    context._report["cursor_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "archive_checked": bool(path),
        "archive_sha256": candidate["sha256"],
        "engine_sha256": candidate["files"][candidate["engine"]],
        "entry_sha256": candidate["files"][candidate["entry"]],
        "pinned_files": len(candidate["files"]),
    }
    return candidate, destination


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
    candidate, destination = inspect_candidate(context, verifier)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == []
          and instructions.get("unavailable_reason") == NO_ARTIFACT,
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
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "cursor_unreviewed_identity_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "cursor-fixture/cursor-windows"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"cursor_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})
    if destination is not None:
        check_stock_entry(context, verifier, candidate, destination)
    raise verifier.Failure(BLOCKER)
