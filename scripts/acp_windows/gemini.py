"""Verify fixed Gemini candidates and the Windows gateway's current launch gates."""

import base64
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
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
STOCK_ENV = "SHIJU_ACP_WINDOWS_GEMINI_STOCK"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/gemini-stock-windows"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKER = "gemini_windows_managed_state_unavailable"


def apply_reviewed_patch(check, originals, patch, expected):
    """Apply exact unified hunks without a shell, fuzzy matching or newline conversion."""
    files = dict(originals)
    lines = patch.splitlines(keepends=True)
    check(bool(lines), "gemini_patch_format_invalid")
    index = 0
    while index < len(lines):
        check(lines[index].startswith(b"--- a/"), "gemini_patch_format_invalid")
        name = lines[index][6:].removesuffix(b"\n").decode("utf-8")
        index += 1
        check(index < len(lines) and lines[index] == b"+++ b/" + name.encode() + b"\n"
              and name in files, "gemini_patch_format_invalid")
        index += 1
        source = files[name].splitlines(keepends=True)
        output = []
        cursor = 0
        hunks = 0
        while index < len(lines) and lines[index].startswith(b"@@"):
            header = re.fullmatch(rb"@@ -(\d+),(\d+) \+(\d+),(\d+) @@\n", lines[index])
            check(header is not None, "gemini_patch_format_invalid")
            old_start, old_count, new_start, new_count = map(int, header.groups())
            start = old_start - 1
            check(cursor <= start <= len(source), "gemini_patch_context_mismatch")
            output.extend(source[cursor:start])
            check(len(output) == new_start - 1, "gemini_patch_context_mismatch")
            index += 1
            before, after = [], []
            while index < len(lines) and lines[index][:1] in (b" ", b"+", b"-"):
                if lines[index].startswith(b"--- a/"):
                    break
                line = lines[index]
                if line[:1] != b"+":
                    before.append(line[1:])
                if line[:1] != b"-":
                    after.append(line[1:])
                index += 1
            check(len(before) == old_count and len(after) == new_count,
                  "gemini_patch_format_invalid")
            check(source[start:start + old_count] == before, "gemini_patch_context_mismatch")
            output.extend(after)
            cursor = start + old_count
            hunks += 1
        check(hunks > 0, "gemini_patch_format_invalid")
        files[name] = b"".join([*output, *source[cursor:]])
    check(set(files) == set(expected) and all(
        hashlib.sha256(payload).hexdigest() == expected[name] for name, payload in files.items()
    ), "gemini_patch_output_mismatch")
    return files


def verify_npm(verifier, path, artifact, machine, *, destination=None, reviewed_patch=None):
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
            originals = {}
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
                originals[relative] = payload
                if name.endswith(".node"):
                    offset = int.from_bytes(payload[60:64], "little")
                    check(payload[:2] == b"MZ" and 64 <= offset <= len(payload) - 26
                          and payload[offset:offset + 4] == b"PE\0\0",
                          "gemini_conpty_pe_invalid")
                    (actual_machine,) = struct.unpack_from("<H", payload, offset + 4)
                    flags, magic = struct.unpack_from("<HH", payload, offset + 22)
                    check(flags & 0x2002 == 0x2002 and magic == 0x20b, "gemini_conpty_pe_invalid")
                    check(actual_machine == machine, "gemini_conpty_wrong_architecture")
            if reviewed_patch is not None:
                patch, expected = reviewed_patch
                check(set(expected) <= set(originals), "gemini_patch_baseline_changed")
                apply_reviewed_patch(check, {name: originals[name] for name in expected}, patch, expected)
            if destination is not None:
                stage_package(check, archive, destination)


def stage_package(check, archive, destination):
    """Materialize the verified archive inside the probe-owned runtime."""
    paths = {}
    entries = set()
    destination.mkdir(parents=True)
    for member in archive.getmembers():
        prefix, *parts = member.name.split("/")
        check(prefix == "package" and (member.isfile() or member.isdir())
              and (parts or member.isdir()), "gemini_stock_archive_path_invalid")
        for index, part in enumerate(parts, 1):
            check(part and part[-1] not in ". " and not PureWindowsPath(part).is_reserved()
                  and not any(ch in '<>:"\\|?*' or ord(ch) < 32 for ch in part),
                  "gemini_stock_archive_path_invalid")
            spelling = tuple(parts[:index])
            folded = tuple(item.casefold() for item in spelling)
            check(paths.setdefault(folded, spelling) == spelling,
                  "gemini_stock_archive_path_alias")
        identity = tuple(parts)
        check(identity not in entries, "gemini_stock_archive_path_alias")
        entries.add(identity)
        path = destination.joinpath(*parts)
        if member.isdir():
            path.mkdir(parents=True, exist_ok=True)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            with archive.extractfile(member) as source, path.open("xb") as target:
                shutil.copyfileobj(source, target)


def verify_node(verifier, binary, node, architecture):
    verifier.check(binary.is_file() and not verifier.linked(binary), "gemini_candidate_file_invalid")
    verifier.check(binary.stat().st_size == node["size"] and verifier.sha256(binary) == node["sha256"],
                   "gemini_node_digest_mismatch")
    verifier.check(verifier.pe_architecture(binary) == architecture, "gemini_node_wrong_architecture")


def copy_candidate(verifier, source_path, destination, size):
    check = verifier.check
    check(source_path.is_file() and not verifier.linked(source_path)
          and source_path.resolve() == source_path, "gemini_candidate_file_invalid")
    with source_path.open("rb") as source, destination.open("xb") as target:
        check(os.fstat(source.fileno()).st_size == size, "gemini_stock_input_size_mismatch")
        remaining = size
        while remaining:
            block = source.read(min(remaining, 1024 * 1024))
            check(block, "gemini_stock_input_size_mismatch")
            target.write(block)
            remaining -= len(block)
        check(not source.read(1), "gemini_stock_input_size_mismatch")


def load_candidate(verifier, architecture):
    arch, _ = TARGETS[architecture]
    check = verifier.check
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "reviewed",
          "gemini_windows_contract_changed")
    production_contract(target, check)
    candidate = target["candidate"]
    node = candidate["node"]
    packages = candidate["npm"]
    addon = f"{LOADER}-win32-{architecture}"
    check(candidate["entry"] == "bundle/gemini.js" and candidate["args"] == ["--experimental-acp"]
          and node["version"] == NODE_VERSION
          and node["url"] == f"https://nodejs.org/dist/v{NODE_VERSION}/win-{architecture}/node.exe"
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
    patch_bytes = (patch_dir / f"gemini-cli-{VERSION}-history.patch").read_bytes().replace(b"\r\n", b"\n")
    check(hashlib.sha256(patch_bytes).hexdigest() == patch["sha256"]
          and candidate["entry"] in reference
          and any(pair["original"] != pair["patched"] for pair in reference.values())
          and patch["reference_outputs"] == {name: pair["patched"] for name, pair in reference.items()}
          and all(packages[CLI]["members"].get(name) == pair["original"]
                  for name, pair in reference.items()), "gemini_patch_baseline_changed")

    check(candidate["packaging"] == {
        "archive_format": "zip", "bin": "node.exe",
        "script": f"node_modules/{CLI}/bundle/gemini.js",
        "variants": ["stock", "managed"], "capabilities_enabled": False,
    }, "gemini_packaging_identity_changed")
    return candidate, patch_bytes


def production_contract(target, check):
    candidate = target["candidate"]
    node = candidate["node"]
    license = node["license_source"]
    expected_sources = {(node["url"], node["size"], node["sha256"]),
                        (license["url"], license["size"], license["sha256"])}
    expected_sources.update((item["url"], item["size"], item["sha256"])
                            for item in candidate["npm"].values())
    check(target["archive_format"] == "components" and target["layout"] == "standalone"
          and target["bin"] == "node.exe"
          and target["script"] == f"node_modules/{CLI}/bundle/gemini.js"
          and target["args"] == ["--experimental-acp"]
          and target["cli_local"] is False and target["session_model"] is False
          and not target.get("patch_sha256") and not target.get("original")
          and len(target["components"]) == 5
          and {(item["url"], item["size"], item["sha256"]) for item in target["components"]}
              == expected_sources, "gemini_production_recipe_mismatch")
    outputs = {}
    for component in target["components"]:
        for name, item in component["files"].items():
            path = f"{component['prefix']}/{name}" if component.get("prefix") else name
            check(path not in outputs, "gemini_production_recipe_mismatch")
            outputs[path] = item["sha256"]
    check(outputs == target["files"] and len(outputs) == 475, "gemini_production_recipe_mismatch")


def install_runtime(context, verifier):
    return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                         method="POST", timeout=320))


def verify_installed_runtime(default, target, architecture, verifier):
    check = verifier.check
    command = Path(default["command"])
    root = command.parent
    check(command.is_absolute() and root.resolve() == root and not verifier.linked(root)
          and command.name == target["bin"]
          and default["args"] == [str(root / target["script"]), *target["args"]],
          "gemini_installed_launch_identity_mismatch")
    seen = set()
    for path in root.rglob("*"):
        check(not verifier.linked(path), "gemini_installed_path_redirected")
        if path.is_file():
            name = path.relative_to(root).as_posix()
            check(name in target["files"] and verifier.sha256(path) == target["files"][name],
                  "gemini_installed_file_mismatch")
            seen.add(name)
    check(seen == set(target["files"]) and verifier.pe_architecture(command) == architecture,
          "gemini_installed_tree_mismatch")
    return root


def inspect_candidate(context, verifier):
    _, machine = TARGETS[context.architecture]
    candidate, patch_bytes = load_candidate(verifier, context.architecture)
    node, packages, patch = candidate["node"], candidate["npm"], candidate["history_patch"]
    check = verifier.check
    archives = os.environ.get(ARCHIVES_ENV)
    stock = os.environ.get(STOCK_ENV)
    check(not stock or (stock == "1" and archives), "gemini_stock_input_invalid")
    stock_root = None
    if archives:
        root = Path(archives)
        check(root.is_absolute() and root.is_dir() and root.resolve() == root
              and not verifier.linked(root), "gemini_candidate_directory_invalid")
        binary = root / "node.exe"
        if stock:
            stock_root = context.root / "Gemini 原版"
            stock_root.mkdir()
            private_node = stock_root / "node.exe"
            copy_candidate(verifier, binary, private_node, node["size"])
            binary = private_node
        verify_node(verifier, binary, node, context.architecture)
        for name, artifact in packages.items():
            input_archive = root / artifact["url"].rsplit("/", 1)[1]
            destination = stock_root / "node_modules" / name if stock_root else None
            if stock_root:
                # Hash and extract a stable private copy, including files outside the member sample.
                archive = stock_root / input_archive.name
                copy_candidate(verifier, input_archive, archive, artifact["size"])
            else:
                archive = input_archive
            verify_npm(verifier, archive, artifact, machine, destination=destination,
                       reviewed_patch=(patch_bytes, patch["reference_outputs"]) if name == CLI else None)
            if stock_root:
                archive.unlink()

    context._report["gemini_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "artifacts_checked": bool(archives),
        "patch_outputs_checked": bool(archives),
        "node_sha256": node["sha256"],
        "npm_sha256": {name: artifact["sha256"] for name, artifact in packages.items()},
        "history_patch_sha256": patch["sha256"],
    }
    return (stock_root, candidate) if stock_root else None


def verify_stock(context, verifier, root, candidate):
    check = verifier.check
    env = verifier.private_environment(root)
    home = Path(env["HOME"])
    settings = home / ".gemini"
    settings.mkdir()
    (settings / "settings.json").write_text(json.dumps({
        "general": {"disableAutoUpdate": True},
        "privacy": {"usageStatisticsEnabled": False},
        "telemetry": {"enabled": False},
        "advanced": {"ignoreLocalEnv": True},
    }), encoding="utf-8")
    env.update(
        GEMINI_CLI_HOME=str(home),
        GEMINI_CLI_SYSTEM_SETTINGS_PATH=str(root / "stock-system-settings.json"),
        GEMINI_CLI_SYSTEM_DEFAULTS_PATH=str(root / "stock-system-defaults.json"),
        GEMINI_CLI_TRUSTED_FOLDERS_PATH=str(root / "stock-trusted-folders.json"),
        PATH=str(Path(env["SystemRoot"]) / "System32"),
    )
    command = [str(root / "node.exe"), str(root / "node_modules" / CLI / candidate["entry"])]
    stock = context._report["gemini_stock"] = {"version_process": {}, "flag_process": {}}
    for name, args in (("version", ["--version"]),
                       ("flag", [*candidate["args"], "--shiju-model-source"])):
        log = root / (name + ".log")
        receipt = stock[name + "_process"]
        with verifier.native_process([*command, *args], context.workspace, env, log, receipt) as (child, _):
            check(verifier.native_architecture(child.handle) == context.architecture,
                  "gemini_stock_process_wrong_architecture")
            status = child.wait(timeout=25)
        check(receipt.get("remaining_processes") == 0, "gemini_stock_cleanup_unverified")
        output = log.read_text(encoding="utf-8", errors="replace")
        if name == "version":
            check(status == 0 and VERSION in (line.strip() for line in output.splitlines()),
                  "gemini_stock_version_failed")
            stock["version"] = VERSION
        else:
            check(status != 0 and any("unknown argument" in line.lower() and "shiju-model-source" in line
                                      for line in output.splitlines()), "gemini_stock_managed_flag_not_rejected")
            stock["managed_flag_rejected"] = True

    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": command[0], "args": [command[1], *candidate["args"]], "env": env,
    }))
    check(status in ("connected", "authentication_required"), "gemini_stock_initialize_failed")
    stock["initialize"] = status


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
    stock = inspect_candidate(context, verifier)
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "gemini_install_unavailable")
    result = install_runtime(context, verifier)
    check(result["success"] is True, "gemini_component_install_failed")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(installed[AGENT] is True, "gemini_installed_runtime_not_discovered")
    target = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))[TARGETS[context.architecture][0]]
    root = verify_installed_runtime(default, target, context.architecture, verifier)
    check(root.resolve().is_relative_to(context.root.resolve()), "gemini_install_outside_private_fixture")
    repeated = install_runtime(context, verifier)
    check(repeated["success"] is True and "发布托管运行时" not in repeated["steps"],
          "gemini_install_not_idempotent")
    context._report["gemini_install"] = {"files": len(target["files"]), "components": 5,
                                          "idempotent": True, "cli_local": False, "session_model": False}
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "gemini_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "gemini_unreviewed_identity_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "gemini-fixture/gemini-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"gemini_{source}_not_rejected", {"agent": AGENT, "selection": selection})
    if stock is not None:
        verify_stock(context, verifier, *stock)
    raise verifier.Failure(BLOCKER)
