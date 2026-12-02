"""Verify the pinned iFlow candidate and the gateway's current Windows gates."""

import hashlib
import json
import os
import struct
import sys
import tarfile
from pathlib import Path
from urllib.error import HTTPError
from zipfile import ZipFile

AGENT = "iflow"
VERSION = "0.5.19"
PACKAGE = "@iflow-ai/iflow-cli"
PTY = "@lydell/node-pty"
ENTRY = "bundle/entry.js"
ENGINE = "bundle/iflow.js"
RIPGREP = "vendors/ripgrep/x64-win32/rg.exe"
PTY_FILES = ("conpty.node", "conpty_console_list.node")
RUNTIME = Path("crates/libs/acp-agent-registry/src/managed_runtime")
PATCH = Path("patches/acp-model-source/iflow/apply.py")
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_IFLOW_ARCHIVES"
TARGETS = {"x64": ("x86_64", 0x8664), "arm64": ("aarch64", 0xAA64)}
SOURCES = ("cli_local", "session_model")
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_SOURCE = "This CLI has no verified entry point for the selected model source"
BLOCKER = "iflow_windows_npm_entry_not_bound"


def verify_archive(verifier, path, pin, machines):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "iflow_archive_not_regular_file")
    with path.open("rb") as stream:
        check(os.fstat(stream.fileno()).st_size == pin["size"], "iflow_archive_size_mismatch")
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        check(digest.hexdigest() == pin["sha256"], "iflow_archive_digest_mismatch")
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:gz") as archive:
            members = {}
            for member in archive:
                members.setdefault(member.name.casefold(), []).append(member)
            for name, expected in pin["members"].items():
                full_name = "package/" + name
                entries = members.get(full_name.casefold(), ())
                check(len(entries) == 1 and entries[0].name == full_name and entries[0].isfile(),
                      "iflow_archive_member_missing_or_ambiguous")
                with archive.extractfile(entries[0]) as source:
                    data = source.read()
                check(hashlib.sha256(data).hexdigest() == expected, "iflow_archive_member_digest_mismatch")
                if name in machines:
                    check_pe(check, data, machines[name])


def check_pe(check, data, machine):
    check(len(data) >= 64 and data[:2] == b"MZ", "iflow_archive_invalid_pe")
    offset, = struct.unpack_from("<I", data, 60)
    check(64 <= offset <= len(data) - 26 and data[offset:offset + 4] == b"PE\0\0"
          and data[offset + 24:offset + 26] == b"\x0b\x02", "iflow_archive_invalid_pe")
    check(struct.unpack_from("<H", data, offset + 4)[0] == machine, "iflow_archive_wrong_architecture")


def verify_input(verifier, directory, pin):
    path = directory / pin["url"].rsplit("/", 1)[1]
    verifier.check(path.is_file() and not verifier.linked(path), "iflow_archive_not_regular_file")
    verifier.check(verifier.sha256(path) == pin["sha256"], "iflow_archive_digest_mismatch")
    return path


def inspect_candidate(context, verifier):
    check = verifier.check
    arch, machine = TARGETS[context.architecture]
    runtime = verifier.ROOT / RUNTIME
    lock = (runtime / "iflow-lock.json").read_bytes().replace(b"\r\n", b"\n")
    patch = (verifier.ROOT / PATCH).read_bytes().replace(b"\r\n", b"\n")
    packages = json.loads(lock)["packages"]
    contract = json.loads((runtime / "windows/iflow.json").read_bytes())
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "pending", "iflow_windows_contract_changed")
    candidate = target["candidate"]
    check(candidate["entry"] == ENTRY and candidate["args"] == ["--experimental-acp"]
          and candidate["bundled_ripgrep"] == (RIPGREP if arch == "x86_64" else None),
          "iflow_candidate_entry_changed")
    check(hashlib.sha256(lock).hexdigest() == candidate["lock_sha256"]
          and hashlib.sha256(patch).hexdigest() == candidate["model_source_patch_sha256"],
          "iflow_candidate_inputs_changed")
    node = candidate["node"]
    check(node["url"] == f"https://nodejs.org/dist/v22.22.3/win-{context.architecture}/node.exe",
          "iflow_candidate_node_changed")
    ripgrep = candidate.get("supplemental_ripgrep")
    if arch == "aarch64":
        release = "ripgrep-15.2.0-aarch64-pc-windows-msvc"
        check(ripgrep is not None
              and ripgrep["url"] == f"https://github.com/BurntSushi/ripgrep/releases/download/15.2.0/{release}.zip"
              and ripgrep["member"] == f"{release}/rg.exe"
              and ripgrep["destination"] == "vendors/ripgrep/arm64-win32/rg.exe",
              "iflow_candidate_ripgrep_changed")
    else:
        check(ripgrep is None, "iflow_candidate_ripgrep_changed")
    native_pty = PTY + "-win32-" + context.architecture
    archives = candidate["archives"]
    check(set(archives) == {PACKAGE, PTY, native_pty}, "iflow_candidate_packages_changed")
    check(archives[PACKAGE]["version"] == VERSION and archives[PTY]["version"] == "1.1.0"
          and archives[native_pty]["version"] == "1.1.0", "iflow_candidate_version_changed")
    check({ENTRY, ENGINE, RIPGREP}.issubset(archives[PACKAGE]["members"])
          and set(PTY_FILES).issubset(archives[native_pty]["members"]),
          "iflow_candidate_members_changed")
    archive_dir = os.environ.get(ARCHIVES_ENV)
    if archive_dir:
        directory = Path(archive_dir)
        check(directory.is_absolute() and directory.is_dir() and not verifier.linked(directory),
              "iflow_archive_directory_invalid")
        node_path = verify_input(verifier, directory, node)
        check(verifier.pe_architecture(node_path) == context.architecture, "iflow_archive_wrong_architecture")
        if ripgrep:
            with ZipFile(verify_input(verifier, directory, ripgrep)) as archive:
                data = archive.read(ripgrep["member"])
            check(hashlib.sha256(data).hexdigest() == ripgrep["member_sha256"],
                  "iflow_archive_member_digest_mismatch")
            check_pe(check, data, machine)
    for name, pin in archives.items():
        locked = packages["node_modules/" + name]
        check(pin["version"] == locked["version"] and pin["url"] == locked["resolved"]
              and pin["url"].startswith("https://registry.npmjs.org/")
              and pin["integrity"] == locked["integrity"], "iflow_candidate_lock_mismatch")
        if archive_dir:
            machines = {RIPGREP: 0x8664} if name == PACKAGE else {}
            if name == native_pty:
                machines = dict.fromkeys(PTY_FILES, machine)
            verify_archive(verifier, directory / pin["url"].rsplit("/", 1)[1], pin, machines)
    context._report["iflow_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "archives_checked": bool(archive_dir),
        "archives": {name: pin["sha256"] for name, pin in archives.items()},
        "entry_sha256": archives[PACKAGE]["members"][ENTRY],
        "node_sha256": node["sha256"],
        "bundled_native_ripgrep": candidate["bundled_ripgrep"] is not None,
        "ripgrep_sha256": ripgrep["member_sha256"] if ripgrep else archives[PACKAGE]["members"][RIPGREP],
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
          "iflow_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "iflow_install_not_rejected")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "iflow_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "iflow_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "iflow-fixture/iflow-windows"
        reject(context, check, route, "PUT", NO_SOURCE, f"iflow_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})
    raise verifier.Failure(BLOCKER)
