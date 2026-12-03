"""Verify Qwen 0.26.7 Windows candidates and the production gateway gates."""

import base64
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import struct
import sys
import tarfile
from urllib.error import HTTPError
import zipfile

from acp_windows import qwen_components

AGENT = "qwen"
VERSION = "0.26.7"
NODE_VERSION = "22.23.4"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json"
PATCH = "patches/acp-model-source/qwen/patch.json"
ARTIFACTS_ENV = "SHIJU_ACP_WINDOWS_QWEN_ARTIFACTS"
STOCK_ENV = "SHIJU_ACP_WINDOWS_QWEN_STOCK"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/qwen-stock-windows"
DIAGNOSTIC_STATUSES = ("connected", "authentication_required", "startup_failed",
                       "handshake_failed", "timed_out", "cancelled")
TARGETS = {"x64": ("x86_64", 0x8664), "arm64": ("aarch64", 0xAA64)}
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
SOURCES = ("cli_local", "session_model")
BLOCKER = "qwen_windows_managed_node_entry_unavailable"
X64_BLOCKER = "qwen_windows_native_roundtrip_receipt_required"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"


def check_pe(stream, name, machine, check):
    dos = stream.read(64)
    check(len(dos) == 64 and dos[:2] == b"MZ", "qwen_candidate_invalid_pe")
    offset, = struct.unpack_from("<I", dos, 60)
    check(64 <= offset <= 1024 * 1024, "qwen_candidate_invalid_pe")
    stream.seek(offset)
    header = stream.read(26)
    check(len(header) == 26 and header[:4] == b"PE\0\0", "qwen_candidate_invalid_pe")
    actual, = struct.unpack_from("<H", header, 4)
    optional_size, flags, magic = struct.unpack_from("<HHH", header, 20)
    expected_flags = 2 if name.endswith(".exe") else 0x2002
    check(optional_size >= 112 and flags & 0x2002 == expected_flags and magic == 0x20B,
          "qwen_candidate_invalid_pe")
    check(actual == machine, "qwen_candidate_wrong_architecture")


def patched_digest(raw, replacements, check):
    for old, new in replacements:
        old = old.encode("utf-8")
        check(raw.count(old) == 1, "qwen_patch_context_mismatch")
        raw = raw.replace(old, new.encode("utf-8"))
    return hashlib.sha256(raw).hexdigest()


def verify_members(entries, name_of, regular, open_member, hashes, machine, patches, check):
    listed = {}
    for entry in entries:
        listed.setdefault(name_of(entry).casefold(), []).append(entry)
    for name, expected in hashes.items():
        matches = listed.get(name.casefold(), ())
        check(len(matches) == 1 and name_of(matches[0]) == name and regular(matches[0]),
              "qwen_candidate_invalid_member")
        with open_member(matches[0]) as source:
            if name.endswith((".exe", ".dll", ".node")):
                check_pe(source, name, machine, check)
                source.seek(0)
            digest = hashlib.sha256()
            for block in iter(lambda: source.read(1024 * 1024), b""):
                digest.update(block)
            check(digest.hexdigest() == expected, "qwen_candidate_member_digest_mismatch")
            if name in patches:
                replacements, expected_output = patches[name]
                source.seek(0)
                check(patched_digest(source.read(), replacements, check) == expected_output,
                      "qwen_patch_output_mismatch")


def stage_files(entries, name_of, regular, open_member, rules, check):
    claimed = {}
    for entry in entries:
        name = name_of(entry)
        if name.endswith("/"):
            continue
        for prefix, destination, only in rules:
            if not name.startswith(prefix):
                continue
            relative = name[len(prefix):]
            if only is not None and relative != only:
                continue
            parts = relative.split("/")
            check(regular(entry) and all(
                re.fullmatch(r"[A-Za-z0-9_+.@() -]+", part)
                and not part.endswith((".", " "))
                and not re.fullmatch(r"(?i:CON|PRN|AUX|NUL|(?:COM|LPT)[0-9])", part.split(".")[0])
                for part in parts), "qwen_stock_unsafe_archive_member")
            path = destination
            for index, part in enumerate(parts):
                path /= part
                identity = (str(path), index == len(parts) - 1)
                previous = claimed.setdefault(str(path).casefold(), identity)
                check(previous == identity, "qwen_stock_archive_path_collision")
            check(not path.exists(), "qwen_stock_archive_path_collision")
            path.parent.mkdir(parents=True, exist_ok=True)
            with open_member(entry) as source, path.open("xb") as output:
                shutil.copyfileobj(source, output)


def verify_archive(path, artifact, machine, patches, verifier, *, stage=()):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "qwen_candidate_file_invalid")
    with path.open("rb") as source:
        size = artifact["size"]
        check(os.fstat(source.fileno()).st_size == size, "qwen_candidate_size_mismatch")
        # The files we execute must come from exactly the bytes we verified.
        stream = io.BytesIO(source.read(size + 1)) if stage else source
        if stage:
            check(stream.getbuffer().nbytes == size, "qwen_candidate_size_mismatch")
        sha256 = hashlib.sha256()
        sha512 = hashlib.sha512()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            sha256.update(block)
            sha512.update(block)
        check(sha256.hexdigest() == artifact["sha256"], "qwen_candidate_digest_mismatch")
        if "integrity" in artifact:
            integrity = "sha512-" + base64.b64encode(sha512.digest()).decode("ascii")
            check(integrity == artifact["integrity"], "qwen_candidate_integrity_mismatch")
            stream.seek(0)
            with tarfile.open(fileobj=stream, mode="r:gz") as archive:
                entries = archive.getmembers()
                verify_members(entries, lambda entry: entry.name, tarfile.TarInfo.isfile,
                               archive.extractfile, artifact["members"], machine, patches, check)
                if stage:
                    stage_files(entries, lambda entry: entry.name, tarfile.TarInfo.isfile,
                                archive.extractfile, stage, check)
        else:
            stream.seek(0)
            with zipfile.ZipFile(stream) as archive:
                def regular(entry):
                    return not entry.is_dir() and (entry.external_attr >> 16) & 0o170000 in (0, 0o100000)

                entries = archive.infolist()
                verify_members(entries, lambda entry: entry.filename, regular,
                               archive.open, artifact["members"], machine, patches, check)
                if stage:
                    stage_files(entries, lambda entry: entry.filename, regular, archive.open, stage, check)


def candidate_archives(candidate, arch, check):
    npm = candidate["npm"]
    check((candidate["version"], candidate["node_version"], candidate["args"])
          == (VERSION, NODE_VERSION, ["--acp", "--experimental-skills"]),
          "qwen_candidate_identity_changed")
    if arch == "x64":
        check((candidate["command"], candidate["entry"])
              == ("qwen-code/node/node.exe", "qwen-code/lib/cli-entry.js"),
              "qwen_candidate_entry_changed")
        url = f"https://github.com/QwenLM/qwen-code/releases/download/v{VERSION}/qwen-code-win-x64.zip"
        check(candidate["standalone"]["url"] == url, "qwen_candidate_identity_changed")
        packages = [npm]
        archives = [(candidate["standalone"], "qwen-code/lib/")]
    else:
        check((candidate["command"], candidate["entry"]) == ("node.exe", "cli-entry.js"),
              "qwen_candidate_entry_changed")
        packages = [npm, candidate["node"], *candidate["optional_conpty"]]
        archives = []
    expected = [("@qwen-code/qwen-code", VERSION)]
    if arch == "arm64":
        expected += [("node-win-arm64", NODE_VERSION), ("@lydell/node-pty", "1.2.0-beta.10"),
                     ("@lydell/node-pty-win32-arm64", "1.2.0-beta.10")]
    check([(package["package"], package["version"]) for package in packages] == expected,
          "qwen_candidate_identity_changed")
    for artifact in packages:
        name, version = artifact["package"], artifact["version"]
        basename = name.rsplit("/", 1)[-1]
        check(artifact["url"] == f"https://registry.npmjs.org/{name}/-/{basename}-{version}.tgz",
              "qwen_candidate_identity_changed")
        archives.append((artifact, "package/" if artifact is npm else ""))
    return archives


def stock_stage(candidate, artifact, runtime):
    if artifact is candidate.get("standalone"):
        return (("qwen-code/lib/", runtime / "qwen-code/lib", None),
                ("qwen-code/node/", runtime / "qwen-code/node", "node.exe"))
    if "standalone" in candidate:
        return ()
    if artifact is candidate["node"]:
        return (("package/bin/", runtime, "node.exe"),)
    if artifact is candidate["npm"]:
        return (("package/", runtime, None),)
    return (("package/", runtime / "node_modules" / artifact["package"], None),)


def inspect_candidate(context, verifier):
    check = verifier.check
    arch = context.architecture
    target, machine = TARGETS[arch]
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    check(contract["key"] == AGENT and contract[target]["status"] == "reviewed",
          "qwen_windows_contract_changed")
    candidate = contract[target]["candidate"]
    archives = candidate_archives(candidate, arch, check)
    patch = candidate["patch"]
    patch_path = verifier.ROOT / PATCH
    check(verifier.sha256(patch_path) == patch["sha256"], "qwen_patch_digest_mismatch")
    spec = json.loads(patch_path.read_text(encoding="utf-8"))
    rows = {row["path"]: row for row in spec["files"]}
    outputs = patch["reference_outputs"]
    check(spec["version"] == VERSION and set(rows) == set(outputs),
          "qwen_patch_contract_mismatch")
    for artifact, prefix in archives:
        if prefix:
            check(all(artifact["members"].get(prefix + name) == row["sha256"]
                      and outputs[name] != row["sha256"] for name, row in rows.items()),
                  "qwen_patch_input_mismatch")
    directory = os.getenv(ARTIFACTS_ENV)
    stock = os.getenv(STOCK_ENV)
    check(not stock or (stock == "1" and directory), "qwen_stock_requires_pinned_archives")
    runtime = context.root / "Qwen 原版" / "runtime" if stock else None
    if directory:
        root = Path(directory)
        check(root.is_absolute() and root.is_dir() and root.resolve() == root
              and not verifier.linked(root), "qwen_candidate_directory_invalid")
        for artifact, prefix in archives:
            patches = {prefix + name: (row["replacements"], outputs[name])
                       for name, row in rows.items()} if prefix else {}
            verify_archive(root / artifact["url"].rsplit("/", 1)[-1],
                           artifact, machine, patches, verifier,
                           stage=stock_stage(candidate, artifact, runtime) if stock else ())
        if arch == "x64":
            reviewed = contract[target]
            production_contract(reviewed, check)
            artifact = candidate["standalone"]
            verify_archive(root / artifact["url"].rsplit("/", 1)[-1],
                           {**artifact, "members": reviewed["files"] | reviewed.get("original", {})}, machine, {}, verifier)
    context._report["qwen_candidate"] = {
        "version": VERSION,
        "architecture": arch,
        "node_version": NODE_VERSION,
        "archive_sha256": {artifact["url"].rsplit("/", 1)[-1]: artifact["sha256"]
                           for artifact, _ in archives},
        "patch_sha256": patch["sha256"],
        "archives_checked": bool(directory),
    }
    return candidate, runtime


def check_stock_launch(context, verifier, candidate, runtime):
    check = verifier.check
    node, entry = runtime / candidate["command"], runtime / candidate["entry"]
    check(verifier.pe_architecture(node) == context.architecture, "qwen_stock_wrong_architecture")
    check(entry.is_file(), "qwen_stock_entry_missing")

    state = runtime.parent / "state"
    workspace = state / "项目 工作区"
    workspace.mkdir(parents=True)
    env = verifier.private_environment(state)
    home = state / "qwen-home"
    home.mkdir()
    (home / "settings.json").write_text(
        '{"general":{"enableAutoUpdate":false},"telemetry":{"enabled":false}}', encoding="utf-8")
    system = state / "system-settings.json"
    defaults = state / "system-defaults.json"
    for file in (system, defaults):
        file.write_text("{}", encoding="utf-8")
    env.update(
        QWEN_HOME=str(home),
        QWEN_RUNTIME_DIR=str(state / "qwen-runtime"),
        QWEN_CODE_SYSTEM_SETTINGS_PATH=str(system),
        QWEN_CODE_SYSTEM_DEFAULTS_PATH=str(defaults),
        NODE_DISABLE_COMPILE_CACHE="1",
        PATH=str(Path(env["SystemRoot"]) / "System32"),
    )
    stock = context._report["qwen_stock"] = {
        "version_process": {},
        "node_sha256": verifier.sha256(node),
        "entry_sha256": verifier.sha256(entry),
    }
    log = state / "version.log"
    command = [str(node), str(entry)]
    with verifier.native_process([*command, "--version"], workspace, env, log,
                                 stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "qwen_stock_process_wrong_architecture")
        stock["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "qwen_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "qwen_stock_version_cleanup_unverified")
    output = log.read_text(encoding="utf-8", errors="replace").strip()
    check(re.fullmatch(r"(?:qwen(?:-code)? )?v?" + re.escape(VERSION), output, re.IGNORECASE),
          "qwen_stock_version_mismatch")
    stock["version"] = VERSION
    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": command[0], "args": [command[1], *candidate["args"]], "env": env,
    }))
    stock["initialize"] = status if status in DIAGNOSTIC_STATUSES else "unexpected"
    check(status in ("connected", "authentication_required"), "qwen_stock_initialize_failed")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def verify_gateway_gates(context, check):
    install = json.loads(context.request(INSTALL))
    check(install["supported"] is False and install["commands"] == []
          and install.get("unavailable_reason") == NO_ARTIFACT,
          "qwen_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT, "qwen_install_not_rejected")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "qwen_unreviewed_launch_advertised")
    verify_model_gates(context, check)


def verify_model_gates(context, check, *, managed=False, cli_local=False):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    supported = {"session_model": managed, "cli_local": cli_local}
    expected = [({"source": source, "status": "supported"} if supported[source]
                 else {"source": source, "status": "unsupported", "reason": "unsupported_cli"})
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "qwen_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "qwen_unverified_platform_metadata_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        if cli_local and source == "cli_local":
            result = json.loads(context.request(route, {
                "agent": AGENT, "selection": {"source": "cli_local"},
            }, method="PUT"))
            check(result["acp_model_source"] == "cli_local"
                  and result["selected_model"]["source"] == "cli_local",
                  "qwen_native_source_selection_mismatch")
            continue
        if managed and source == "session_model":
            # The native end-to-end fixture exercises positive inference; do not
            # confuse an intentionally absent synthetic model with source rejection.
            continue
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "qwen-fixture/qwen-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"qwen_{source}_not_rejected", {"agent": AGENT, "selection": selection})


def production_contract(target, check):
    if target.get("archive_components"):
        return qwen_components.production_contract(target, check)
    candidate = target["candidate"]
    artifact = candidate["standalone"]
    check(target["status"] == "reviewed" and target["layout"] == "standalone"
          and target["package"] == "@qwen-code/qwen-code" and target["version"] == VERSION
          and target["archive_format"] == "zip"
          and target["archive_url"] == artifact["url"]
          and target["archive_size"] == artifact["size"]
          and target["archive_sha256"] == artifact["sha256"]
          and target["bin"] == candidate["command"] and target["script"] == candidate["entry"]
          and target["args"] == candidate["args"]
          and target["cli_local"] is True and isinstance(target["session_model"], bool)
          and bool(target.get("patch_sha256")) and bool(target.get("original")),
          "qwen_production_contract_mismatch")
    check(target["files"].get(target["bin"]) == artifact["members"][target["bin"]]
          and target["original"].get(target["script"]) == artifact["members"][target["script"]]
          and target["files"].get(target["script"]) == candidate["patch"]["reference_outputs"]["cli-entry.js"]
          and len(target["files"]) == candidate["runtime_selection"]["files"]
          and not any(name.startswith("qwen-code/lib/node_modules/@qwen-code/audio-capture/")
                      for name in target["files"]), "qwen_production_files_mismatch")
    patch_file = Path(__file__).resolve().parents[2] / "crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.patch"
    check(hashlib.sha256(patch_file.read_bytes()).hexdigest() == target["patch_sha256"],
          "qwen_production_patch_mismatch")


def discovery(context):
    return (json.loads(context.request(DEFAULTS))[AGENT],
            json.loads(context.request(INSTALLED))[AGENT])


def runtime_name(target, architecture="x64"):
    suffix = "-model-source-" + target["patch_sha256"][:12] if target.get("patch_sha256") else ""
    return f"qwen-{VERSION}-{TARGETS[architecture][0]}{suffix}"


def require_discovery(context, check, runtime, target):
    spec, installed = discovery(context)
    check(installed is True and spec["command"] == str(runtime / target["bin"])
          and spec["args"] == [str(runtime / target["script"]), *target["args"]],
          "qwen_installed_entry_mismatch")


def verify_installed_tree(runtime, target, verifier):
    check = verifier.check
    check(runtime.is_absolute() and runtime.is_dir() and not verifier.linked(runtime),
          "qwen_installed_runtime_invalid")
    actual = set()
    for path in runtime.rglob("*"):
        check(not verifier.linked(path), "qwen_installed_path_redirected")
        if path.is_dir():
            continue
        name = path.relative_to(runtime).as_posix()
        check(path.is_file() and name in target["files"], "qwen_installed_unreviewed_file")
        check(verifier.sha256(path) == target["files"][name], "qwen_installed_digest_mismatch")
        if name.endswith((".exe", ".dll", ".node")):
            with path.open("rb") as source:
                machine = target["candidate"]["runtime_selection"]["native_files"].get(name, "0x8664")
                check_pe(source, name, int(machine, 16), check)
        actual.add(name)
    check(actual == set(target["files"]), "qwen_installed_file_missing")


def verify_installation(context, verifier, target):
    check = verifier.check
    production_contract(target, check)
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "qwen_install_unavailable")
    spec, installed = discovery(context)
    check(spec["command"] == "" and not spec.get("args") and installed is False,
          "qwen_expected_cold_install")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    architecture = getattr(context, "architecture", "x64")
    runtime = base / "acp-runtime" / "windows" / runtime_name(target, architecture)
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "qwen_install_not_private_or_cold")

    def install():
        return json.loads(verifier.http_body(
            context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320))

    result = install()
    check(result["success"] is True and "发布托管运行时" in result["steps"], "qwen_cold_install_failed")
    verify_installed_tree(runtime, target, verifier)
    require_discovery(context, check, runtime, target)
    result = install()
    check(result["success"] is True and "发布托管运行时" not in result["steps"],
          "qwen_install_not_idempotent")

    platform = "arm64" if architecture == "arm64" else "x64"
    tamper = {"script": target["script"], "chunk": "qwen-code/lib/chunks/chunk-CW2OXNKS.js",
              "native_helper": f"qwen-code/lib/node_modules/@lydell/node-pty-win32-{platform}/"
                               f"prebuilds/win32-{platform}/conpty.node"}
    for label, name in tamper.items():
        path = runtime / name
        with path.open("r+b") as stream:
            stream.seek(-1, os.SEEK_END)
            offset = stream.tell()
            original = stream.read(1)
            try:
                stream.seek(offset)
                stream.write(bytes([original[0] ^ 1]))
                stream.flush()
                spec, installed = discovery(context)
                check(installed is False and spec["command"] == "" and not spec.get("args"),
                      f"qwen_tampered_{label}_discovered")
                result = install()
                check(result["success"] is False
                      and result["message"] == "Windows ACP artifact checksum mismatch",
                      f"qwen_tampered_{label}_install_not_rejected")
            finally:
                stream.seek(offset)
                stream.write(original)
        require_discovery(context, check, runtime, target)
    verify_installed_tree(runtime, target, verifier)
    context._report["qwen_install"] = {
        "architecture": architecture, "version": VERSION,
        "archive_sha256": target.get("archive_sha256"),
        "component_sha256": [item.get("sha256", item.get("archive_sha256"))
                             for item in target.get("archive_components", [])],
        "file_count": len(target["files"]), "cold_install": True, "idempotent": True,
        "tamper_rejected": list(tamper), "command": target["bin"], "script": target["script"],
        "cli_local": target["cli_local"], "session_model": target["session_model"],
    }


def run(context):
    verifier = sys.modules[type(context).__module__]
    candidate, runtime = inspect_candidate(context, verifier)
    manifest = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = manifest[TARGETS[context.architecture][0]]
    verify_installation(context, verifier, target)
    verify_model_gates(context, verifier.check, managed=target["session_model"],
                       cli_local=target["cli_local"])
    if runtime is not None:
        check_stock_launch(context, verifier, candidate, runtime)
    raise verifier.Failure("qwen_windows_arm64_session_launch_unavailable"
                           if context.architecture == "arm64" else X64_BLOCKER)
