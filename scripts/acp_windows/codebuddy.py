"""Check the pinned CodeBuddy npm inputs and production Windows gates."""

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

AGENT = "codebuddy"
PACKAGE = "@tencent-ai/codebuddy-code"
VERSION = "2.179.3"
PTY_VERSION = "1.2.0-beta.14"
SANDBOX_PACKAGE = "@tencent-ai/sandbox-cli-win32-x64"
INSTALL = f"/desktop/acp-install/{AGENT}"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_CODEBUDDY_ARCHIVES"
STOCK_NODE_ENV = "SHIJU_ACP_WINDOWS_CODEBUDDY_STOCK_NODE"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/codebuddy-stock-windows"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
PE_MACHINES = {"x64": 0x8664, "arm64": 0xAA64, "x86": 0x14C}
DIAGNOSTIC_STATUSES = ("connected", "authentication_required", "startup_failed",
                       "handshake_failed", "timed_out", "cancelled")


def pe_machine(stream):
    header = stream.read(64)
    if len(header) != 64 or header[:2] != b"MZ":
        return None
    stream.seek(struct.unpack_from("<I", header, 60)[0])
    signature = stream.read(6)
    if len(signature) == 6 and signature[:4] == b"PE\x00\x00":
        return int.from_bytes(signature[4:], "little")
    return None


def check_archive(verifier, path, package, artifact, *, stock_package=None):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and path.resolve() == path
          and not verifier.linked(path), "codebuddy_candidate_archive_not_regular")
    check(path.stat().st_size == artifact["size"], "codebuddy_candidate_archive_size_mismatch")
    if stock_package is not None:
        # Check and extract the same private copy. Never execute files from the input directory.
        private_archive = stock_package.parent / path.name
        private_archive.parent.mkdir(parents=True, exist_ok=True)
        with path.open("rb") as source, private_archive.open("xb") as output:
            shutil.copyfileobj(source, output)
        path = private_archive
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
    if stock_package is not None:
        stage_stock_package(verifier, path, stock_package)
        path.unlink()


def stage_stock_package(verifier, path, destination):
    """Materialize regular files only, without tar metadata or Windows path aliases."""
    destination.mkdir(exist_ok=False)
    seen = set()
    with tarfile.open(path, "r:gz") as archive:
        for member in archive:
            components = member.name.removesuffix("/").split("/")
            verifier.check(
                components[0] == "package" and (member.isfile() or member.isdir())
                and all(
                    part and part[-1] not in ". "
                    and not any(char in '<>:"\\|?*' or ord(char) < 32 for char in part)
                    and not PureWindowsPath(part).is_reserved()
                    for part in components
                ),
                "codebuddy_stock_unsafe_archive_member",
            )
            parts = components[1:]
            identity = tuple(part.casefold() for part in parts)
            verifier.check(identity not in seen and (parts or member.isdir()),
                           "codebuddy_stock_duplicate_archive_path")
            seen.add(identity)
            target = destination.joinpath(*parts)
            if member.isdir():
                target.mkdir(parents=True, exist_ok=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                with archive.extractfile(member) as source, target.open("xb") as output:
                    shutil.copyfileobj(source, output)


def check_stock_launch(context, verifier, node, entry, args):
    check = verifier.check
    check(node.name.lower() == "node.exe" and node.is_absolute() and node.is_file()
          and node.resolve() == node and not verifier.linked(node), "codebuddy_stock_node_path")
    check(verifier.pe_architecture(node) == context.architecture,
          "codebuddy_stock_node_pe_architecture")
    stock_root = context.root / "CodeBuddy 原版"
    workspace = stock_root / "项目 工作区"
    workspace.mkdir()
    env = verifier.private_environment(stock_root)
    config = Path(env["HOME"]) / "codebuddy-config"
    config.mkdir()
    env.update(
        CODEBUDDY_CONFIG_DIR=str(config),
        WORKBUDDY_CONFIG_DIR=str(config),
        DISABLE_AUTOUPDATER="1",
        PATH=os.pathsep.join((str(node.parent), str(Path(env["SystemRoot"]) / "System32"))),
    )
    stock = context._report["codebuddy_stock"] = {
        "version_process": {},
        "node_sha256": verifier.sha256(node),
        "launcher_sha256": verifier.sha256(entry),
    }
    log = stock_root / "stock-version.log"
    command = [str(node), str(entry)]
    with verifier.native_process([*command, "--version"], workspace, env, log,
                                 stock["version_process"]) as (child, _):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "codebuddy_stock_process_architecture")
        stock["architecture"] = context.architecture
        check(child.wait(timeout=20) == 0, "codebuddy_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "codebuddy_stock_version_cleanup_unverified")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(rf"(?m)^{re.escape(VERSION)}(?:\s+\(CodeBuddy(?: Code)?\))?\s*$", output),
          "codebuddy_stock_version_mismatch")
    stock["version"] = VERSION
    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": str(node), "args": [str(entry), *args], "env": env,
    }))
    stock["initialize"] = status if status in DIAGNOSTIC_STATUSES else "unexpected"
    check(status in ("connected", "authentication_required"), "codebuddy_stock_initialize_failed")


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
    stock_node = os.environ.get(STOCK_NODE_ENV)
    check(not stock_node or local_archives, "codebuddy_stock_requires_pinned_archives")
    stock_modules = context.root / "CodeBuddy 原版" / "node_modules" if stock_node else None
    if local_archives:
        for package, artifact in archives.items():
            archive = Path(local_archives) / artifact["url"].rsplit("/", 1)[-1]
            check_archive(verifier, archive, package, artifact,
                          stock_package=stock_modules / package if stock_modules else None)
        context._report["codebuddy_candidate"] = {
            "architecture": arch,
            "version": VERSION,
            "archives": {name: artifact["sha256"] for name, artifact in archives.items()},
        }

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == []
          and instructions.get("unavailable_reason") == NO_ARTIFACT,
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
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "codebuddy_unreviewed_model_identity_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "coexistence-fixture/selected-model"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"codebuddy_{source}_selection_not_rejected",
                          {"agent": AGENT, "selection": selection})

    if stock_modules is not None:
        check_stock_launch(context, verifier, Path(stock_node),
                           stock_modules / PACKAGE / candidate["entry"], candidate["args"])
    check(False, "codebuddy_reviewed_windows_npm_runtime_unavailable")
