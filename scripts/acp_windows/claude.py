"""Check fixed Claude Windows candidates and the production gateway gates."""

import hashlib
import importlib.util
import json
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import sys
import tarfile
from urllib.error import HTTPError


AGENT = "claude"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = ("cli_local", "session_model")
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
FIRST_BLOCKER = "claude_windows_managed_state_unavailable"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_CLAUDE_ARCHIVES"
STOCK_NODE_ENV = "SHIJU_ACP_WINDOWS_CLAUDE_STOCK_NODE"
FIXTURE_MODEL = "coexistence-fixture/claude-sonnet-4-6"


def candidate_artifacts(verifier, architecture):
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[architecture]]
    check = verifier.check
    check(contract["key"] == AGENT and target["status"] == "reviewed", "claude_contract_changed")
    legacy, effort = (target["candidate"][name] for name in ("legacy", "effort"))
    check(
        (legacy["adapter"]["version"], legacy["sdk"]["version"], legacy["code_version"])
        == ("0.26.0", "0.2.96", "2.1.96")
        and legacy["protocols"] == ["converted_chat", "native_messages"]
        and "cli.js" in legacy["sdk"]["files"] and "engine" not in legacy
        and (effort["adapter"]["version"], effort["sdk"]["version"], effort["code_version"])
        == ("0.31.0", "0.2.119", "2.1.119")
        and effort["protocols"] == ["native_messages"]
        and effort["engine"]["package"] == f"@anthropic-ai/claude-agent-sdk-win32-{architecture}"
        and effort["engine"]["version"] == effort["sdk"]["version"]
        and "claude.exe" in effort["engine"]["files"],
        "claude_candidate_route_or_identity_changed",
    )
    return legacy, effort


def production_contract(verifier, architecture):
    check = verifier.check
    arch = {"x64": "x86_64", "arm64": "aarch64"}[architecture]
    target = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))[arch]
    source = verifier.ROOT / "patches/acp-model-source/claude/freeze_windows.py"
    spec = importlib.util.spec_from_file_location("claude_windows_freeze", source)
    freeze = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(freeze)
    lock = freeze.read_lock()
    paths, excluded, edges = freeze.closure(lock, architecture)
    audit = target["dependency_lock"]
    check(target["status"] == "reviewed" and target["archive_format"] == "components"
          and target["layout"] == "standalone" and target["package"] == freeze.ADAPTER
          and target["version"] == "0.31.0-windows-stock-components-v1"
          and target["bin"] == "node.exe" and target["script"] == freeze.ENTRY
          and target["engine"] == f"node_modules/{freeze.SDK}-win32-{architecture}/claude.exe"
          and target["args"] == [] and target["cli_local"] is False and target["session_model"] is False
          and not target.get("patch_sha256") and not target.get("original")
          and not target.get("engine_version"), "claude_production_recipe_mismatch")
    check(audit["source"] == freeze.LOCK_URL and audit["sha256"] == freeze.LOCK_SHA256
          and audit["node_version"] == freeze.NODE_VERSION
          and (audit["adapter_version"], audit["sdk_version"], audit["code_version"])
              == ("0.31.0", "0.2.119", "2.1.119")
          and audit["edges"] == edges and audit["excluded"] == excluded
          and audit["lifecycle_scripts_executed"] is False
          and audit["assembly_scope"] == "user_gateway_only", "claude_dependency_lock_mismatch")
    adapter_path = f"node_modules/{freeze.ADAPTER}"
    records = {path: lock["packages"][path] for path in paths}
    records[adapter_path] = {"version": "0.31.0", "integrity": freeze.ADAPTER_INTEGRITY,
                             "resolved": target["candidate"]["effort"]["adapter"]["url"]}
    check(set(audit["packages"]) == set(records)
          and len(target["components"]) == len(records) + 2, "claude_dependency_closure_mismatch")
    outputs, prefixes = {}, set()
    for component in target["components"]:
        prefix = component.get("prefix")
        if prefix:
            check(prefix in records and prefix not in prefixes and component["format"] == "npm_tgz",
                  "claude_dependency_closure_mismatch")
            prefixes.add(prefix)
            record, package = records[prefix], audit["packages"][prefix]
            check(component["url"] == record["resolved"] and package["version"] == record["version"]
                  and package["integrity"] == record["integrity"]
                  and package["name"] == freeze.package_name(prefix)
                  and package["metadata_sha256"] == component["files"]["package.json"]["sha256"],
                  "claude_dependency_identity_mismatch")
        else:
            name, = component["files"]
            expected_url = (f"https://nodejs.org/dist/v{freeze.NODE_VERSION}/win-{architecture}/node.exe"
                            if name == "node.exe" else
                            f"https://raw.githubusercontent.com/nodejs/node/v{freeze.NODE_VERSION}/LICENSE")
            expected_hash = (freeze.NODE_SHA256[architecture] if name == "node.exe" else
                             "c738ae413cf561f174e34f6961f8ca458aae2369a73640dda6234c629b98bcc4")
            check(name in ("node.exe", "LICENSE.node") and component["format"] == "raw"
                  and component["url"] == expected_url and component["sha256"] == expected_hash,
                  "claude_node_identity_mismatch")
        for name, item in component["files"].items():
            path = f"{prefix}/{name}" if prefix else name
            check(path not in outputs, "claude_component_overlap")
            outputs[path] = item["sha256"]
    check(prefixes == set(records) and outputs == target["files"], "claude_production_tree_mismatch")
    return target


def install_runtime(context, verifier):
    return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                         method="POST", timeout=600))


def verify_installed_runtime(default, target, architecture, verifier):
    check = verifier.check
    command = Path(default["command"])
    root = command.parent
    check(command.is_absolute() and root.resolve() == root and not verifier.linked(root)
          and command.name == "node.exe" and default["args"] == [str(root / target["script"])],
          "claude_installed_launch_identity_mismatch")
    seen = set()
    for path in root.rglob("*"):
        check(not verifier.linked(path), "claude_installed_path_redirected")
        if path.is_file():
            name = path.relative_to(root).as_posix()
            check(name in target["files"] and verifier.sha256(path) == target["files"][name],
                  "claude_installed_file_mismatch")
            seen.add(name)
            if name.endswith(".exe"):
                check(verifier.pe_architecture(path) == architecture, "claude_installed_pe_mismatch")
    check(seen == set(target["files"]), "claude_installed_tree_mismatch")
    return root


def check_archives(verifier, directory, artifacts):
    check = verifier.check
    check(directory.is_absolute() and directory.is_dir() and not verifier.linked(directory),
          "claude_candidate_directory_invalid")
    for artifact in artifacts:
        filename = artifact["url"].rsplit("/", 1)[-1]
        path = directory / filename
        check(path.is_file() and not verifier.linked(path), "claude_candidate_archive_missing")
        check(path.stat().st_size == artifact["size"], "claude_candidate_archive_size_mismatch")
        check(verifier.sha256(path) == artifact["sha256"], "claude_candidate_archive_digest_mismatch")


def inspect_package(verifier, directory, artifact):
    """Inventory fixed source packages without installing or executing npm code.

    Dependency declarations are audit input, not a resolved dependency lock.
    The caller must verify the archive digest before inspecting its contents.
    """
    check = verifier.check
    path = directory / artifact["url"].rsplit("/", 1)[-1]
    files = {}
    names = set()
    metadata = None
    with tarfile.open(path, mode="r:gz") as archive:
        for member in archive:
            # npm uses package/ paths. Reject aliases before Windows extraction
            # can merge entries or interpret backslashes/alternate data streams.
            parts = member.name.rstrip("/").split("/")
            check(parts[0] == "package" and all(
                part and part not in (".", "..") and not part.endswith((".", " "))
                and not PureWindowsPath(part).is_reserved()
                and not any(char in part for char in '\\:<>"|?*')
                for part in parts), "claude_candidate_package_path_invalid")
            key = "/".join(parts).casefold()
            check(key not in names and (member.isfile() or member.isdir()),
                  "claude_candidate_package_layout_invalid")
            names.add(key)
            if member.isdir():
                continue
            check(len(parts) > 1, "claude_candidate_package_layout_invalid")
            name = "/".join(parts[1:])
            with archive.extractfile(member) as source:
                if name == "package.json":
                    check(member.size <= 1024 * 1024, "claude_candidate_metadata_too_large")
                    payload = source.read()
                    try:
                        metadata = json.loads(payload)
                    except (ValueError, UnicodeError):
                        check(False, "claude_candidate_metadata_invalid")
                    digest = hashlib.sha256(payload).hexdigest()
                else:
                    hasher = hashlib.sha256()
                    for chunk in iter(lambda: source.read(65536), b""):
                        hasher.update(chunk)
                    digest = hasher.hexdigest()
            files[name] = digest
    check(all(files.get(name) == digest for name, digest in artifact["files"].items()),
          "claude_candidate_file_digest_mismatch")
    check(isinstance(metadata, dict) and metadata.get("name") == artifact["package"]
          and metadata.get("version") == artifact["version"],
          "claude_candidate_package_identity_mismatch")
    dependencies = {}
    for field in ("dependencies", "optionalDependencies", "peerDependencies"):
        declared = metadata.get(field, {})
        check(isinstance(declared, dict) and all(
            isinstance(name, str) and isinstance(version, str)
            for name, version in declared.items()), "claude_candidate_dependencies_invalid")
        dependencies[field] = declared
    return {"package": artifact["package"], "version": artifact["version"],
            "archive_sha256": artifact["sha256"], "files": files,
            "declared_dependencies": dependencies, "dependency_lock_complete": False}


def extract_engine(verifier, directory, artifact, entry):
    filename = artifact["url"].rsplit("/", 1)[-1]
    with tarfile.open(directory / filename, mode="r:gz") as archive:
        members = [member for member in archive.getmembers()
                   if member.name == f"package/{entry.name}"]
        verifier.check(len(members) == 1 and members[0].isfile(),
                       "claude_stock_engine_archive_layout_mismatch")
        with archive.extractfile(members[0]) as source, entry.open("xb") as output:
            shutil.copyfileobj(source, output)
    verifier.check(verifier.sha256(entry) == artifact["files"][entry.name],
                   "claude_stock_engine_digest_mismatch")


def observe_version(context, verifier, command, directory, env, report, pattern, category):
    log = directory / (category + ".log")
    with verifier.native_process(command, directory, env, log, report) as (child, _):
        report["architecture"] = verifier.native_architecture(child.handle)
        verifier.check(report["architecture"] == context.architecture,
                       "claude_stock_process_architecture_mismatch")
        verifier.check(child.wait(timeout=20) == 0, f"claude_stock_{category}_version_failed")
    verifier.check(report.get("remaining_processes") == 0, "claude_stock_cleanup_unverified")
    match = re.fullmatch(pattern, log.read_text(encoding="utf-8", errors="replace").strip())
    verifier.check(match is not None, f"claude_stock_{category}_version_mismatch")
    report["version"] = match[1]


def check_stock_versions(context, verifier, directory, node, legacy_sdk, effort_engine, report):
    check = verifier.check
    check(node.is_absolute() and node.is_file() and not verifier.linked(node)
          and node.name.casefold() == "node.exe", "claude_stock_node_path_invalid")
    node = node.resolve(strict=True)
    check(verifier.pe_architecture(node) == context.architecture,
          "claude_stock_node_architecture_mismatch")

    private = context.root / "Claude stock engine"
    private.mkdir()
    env = verifier.private_environment(private)
    env.update(PATH=str(Path(env["SystemRoot"]) / "System32"),
               DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
    report["node"] = {"sha256": verifier.sha256(node)}
    observe_version(context, verifier, [str(node), "--version"], private, env, report["node"],
                    r"v((?:1[89]|[2-9]\d|\d{3,})\.\d+\.\d+)", "node")

    legacy, effort = private / "cli.js", private / "claude.exe"
    extract_engine(verifier, directory, legacy_sdk, legacy)
    extract_engine(verifier, directory, effort_engine, effort)
    check(verifier.pe_architecture(effort) == context.architecture,
          "claude_stock_engine_architecture_mismatch")
    for tier, command, version, artifact, entry in (
        ("legacy", [str(node), str(legacy)], "2.1.96", legacy_sdk, legacy),
        ("effort", [str(effort)], "2.1.119", effort_engine, effort),
    ):
        report[tier] = {"sha256": artifact["files"][entry.name]}
        observe_version(context, verifier, [*command, "--version"], private, env, report[tier],
                        rf"({re.escape(version)}) \(Claude Code\)", tier)


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    legacy, effort = candidate_artifacts(verifier, context.architecture)
    target = production_contract(verifier, context.architecture)
    archive_dir = os.environ.get(ARCHIVES_ENV)
    stock_node = os.environ.get(STOCK_NODE_ENV)
    check(not stock_node or archive_dir, "claude_stock_requires_pinned_archives")
    report = context._report["claude_candidate"] = {"archives_checked": False}
    if archive_dir:
        artifacts = (legacy["adapter"], legacy["sdk"], effort["adapter"], effort["sdk"],
                     effort["engine"])
        check_archives(verifier, Path(archive_dir), artifacts)
        report["packages"] = [inspect_package(verifier, Path(archive_dir), artifact)
                              for artifact in artifacts]
        report["archives_checked"] = True

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "claude_install_unavailable")
    result = install_runtime(context, verifier)
    check(result["success"] is True, "claude_component_install_failed")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is True,
          "claude_installed_runtime_not_discovered")
    root = verify_installed_runtime(spec, target, context.architecture, verifier)
    check(root.resolve().is_relative_to(context.root.resolve()), "claude_install_outside_private_fixture")
    repeated = install_runtime(context, verifier)
    check(repeated["success"] is True and "发布托管运行时" not in repeated["steps"],
          "claude_install_not_idempotent")
    report["installation"] = {"files": len(target["files"]), "components": len(target["components"]),
                              "packages": len(target["dependency_lock"]["packages"]),
                              "dependency_lock_complete": True,
                              "adapter": "0.31.0", "sdk": "0.2.119", "engine": "2.1.119",
                              "idempotent": True, "cli_local": False, "session_model": False}

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == len(SOURCES)
          and {row["source"] for row in sources} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "claude_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "claude_unreviewed_identity_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = FIXTURE_MODEL
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"claude_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})

    if stock_node:
        report["stock"] = {}
        check_stock_versions(context, verifier, Path(archive_dir), Path(stock_node),
                             legacy["sdk"], effort["engine"], report["stock"])
    check(False, FIRST_BLOCKER)
