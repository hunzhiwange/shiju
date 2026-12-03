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
BASH_BINDINGS = {
    "x64": "dist-package/node_modules/tree-sitter-bash/prebuilds/win32-x64/tree-sitter-bash.node",
    "arm64": "dist-package/node_modules/tree-sitter-bash/build/Release/tree_sitter_bash_binding.node",
}
INSTALL = f"/desktop/acp-install/{AGENT}"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/cursor-stock-windows"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
SOURCES = ("cli_local", "session_model")
BLOCKER = "cursor_windows_vendor_login_and_managed_model_unverified"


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


def check_stock_entry(context, verifier, candidate, destination, state_root=None):
    check = verifier.check
    state = state_root if state_root is not None else destination / "state"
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
    receipt_key = "cursor_native" if state_root is not None else "cursor_stock"
    stock = context._report[receipt_key] = {"version_process": {}}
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
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["layout"] == "standalone"
          and target["cli_local"] is False and target["session_model"] is False,
          "cursor_windows_contract_changed")
    candidate = {"version": target["version"], "args": target["args"],
                 "url": target["archive_url"], "size": target["archive_size"],
                 "sha256": target["archive_sha256"], "files": target["files"],
                 "native_pe": target["native_pe"], "engine": target["bin"],
                 "entry": target["script"], "launcher": "dist-package/cursor-agent.cmd"}
    expected = {"launcher": "dist-package/cursor-agent.cmd",
                "engine": "dist-package/node.exe", "entry": "dist-package/index.js"}
    url = f"https://downloads.cursor.com/lab/{VERSION}/windows/{context.architecture}/agent-cli-package.zip"
    check(candidate["version"] == VERSION and candidate["args"] == ["acp"]
          and candidate["url"] == url and all(candidate[key] == name and name in candidate["files"]
                                               for key, name in expected.items())
          and candidate["engine"] in candidate["native_pe"]
          and BASH_BINDINGS[context.architecture] in candidate["native_pe"]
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


def verify_installed_tree(verifier, runtime, candidate, machine):
    check = verifier.check
    check(runtime.is_absolute() and runtime.resolve() == runtime
          and runtime.is_dir() and not verifier.linked(runtime), "cursor_installed_tree_redirected")
    files = set()
    directories = [runtime]
    while directories:
        for path in directories.pop().iterdir():
            check(not verifier.linked(path), "cursor_installed_tree_redirected")
            if path.is_dir():
                prefix = path.relative_to(runtime).as_posix() + "/"
                check(any(name.startswith(prefix) for name in candidate["files"]),
                      "cursor_installed_file_set_mismatch")
                directories.append(path)
            else:
                name = path.relative_to(runtime).as_posix()
                check(path.is_file() and name in candidate["files"],
                      "cursor_installed_file_set_mismatch")
                files.add(name)
                check(verifier.sha256(path) == candidate["files"][name],
                      "cursor_installed_digest_mismatch")
                if name in candidate["native_pe"]:
                    with path.open("rb") as source:
                        check_pe(check, source, path.stat().st_size, machine, path.suffix)
    check(files == set(candidate["files"]), "cursor_installed_file_set_mismatch")


def verify_tamper_rejection(context, check, path):
    with path.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is False,
                  "cursor_tampered_install_discovered")
            defaults = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
            check(defaults["command"] == "" and not defaults.get("args"),
                  "cursor_tampered_entry_exposed")
            report = json.loads(context.request(INSTALL + "?report=true", method="POST"))
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "cursor_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is True,
          "cursor_restored_install_not_discovered")


def verify_install(context, verifier, candidate):
    check = verifier.check
    arch, machine = TARGETS[context.architecture]
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "cursor_install_not_cold")
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "cursor_reviewed_install_not_advertised")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(default["command"] == "" and not default.get("args"),
          "cursor_uninstalled_entry_exposed")
    report = json.loads(context.request(INSTALL + "?report=true", method="POST"))
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "cursor_cold_install_failed")
    verify_installed_tree(verifier, runtime, candidate, machine)
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(default["command"] == str(runtime / candidate["engine"])
          and default["args"] == [str(runtime / candidate["entry"]), *candidate["args"]],
          "cursor_gateway_script_identity_mismatch")
    check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is True,
          "cursor_install_not_discovered")
    report = json.loads(context.request(INSTALL + "?report=true", method="POST"))
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "cursor_install_not_idempotent")
    for name in (candidate["engine"], candidate["entry"],
                 next(name for name in candidate["native_pe"] if name.endswith(".node"))):
        verify_tamper_rejection(context, check, runtime / name)
    check_stock_entry(context, verifier, candidate, runtime, context.root / "cursor-native-state")
    context._report["cursor_install"] = {
        "version": VERSION, "architecture": context.architecture,
        "archive_sha256": candidate["sha256"], "files": len(candidate["files"]),
        "native_pe": len(candidate["native_pe"]), "tamper_cases": 3,
        "absolute_script": True, "idempotent": True,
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
    candidate, destination = inspect_candidate(context, verifier)

    verify_install(context, verifier, candidate)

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
