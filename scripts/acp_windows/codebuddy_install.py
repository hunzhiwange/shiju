"""Observe CodeBuddy's fixed official-component production install boundary."""

import json
import os
from pathlib import Path

from .codebuddy_recipe import INPUTS, PACKAGE, PREFIX, SCRIPT, SEARCH, VERSION, selected_package

INSTALL = "/desktop/acp-install/codebuddy"
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}


def production_contract(target, arch, check):
    sources = json.loads(INPUTS.read_text(encoding="utf-8"))
    node = next(row for row in sources["node"] if row["arch"] == arch)
    root = node["url"].rsplit("/", 1)[1].removesuffix(".zip")
    check(target["status"] == "reviewed" and target["layout"] == "standalone"
          and target["package"] == PACKAGE and target["version"] == VERSION
          and target["archive_format"] == "zip" and target["bin"] == root + "/node.exe"
          and target["script"] == SCRIPT and target["args"] == ["--acp"]
          and target["archive_url"] == node["url"] and target["archive_sha256"] == node["sha256"]
          and target["archive_size"] == node["size"]
          and target["cli_local"] is False and target["session_model"] is False,
          "codebuddy_component_contract_mismatch")
    packages = {row["package"]: row for row in sources["npm"] if selected_package(row["package"], arch)}
    check(set(target["recipe"]["packages"]) == set(packages), "codebuddy_dependency_closure_changed")
    check(len(target["archive_components"]) == len(packages), "codebuddy_component_count_mismatch")
    outputs, seen = set(), set()
    for component in target["archive_components"]:
        matches = [row for row in packages.values() if row["url"] == component["archive_url"]]
        check(len(matches) == 1, "codebuddy_component_source_changed")
        row, = matches
        check(row["package"] not in seen and component["archive_sha256"] == row["sha256"]
              and component["archive_size"] == row["size"] and component["archive_format"] == "tar_gz",
              "codebuddy_component_identity_changed")
        seen.add(row["package"])
        for name in component["members"].values():
            check(name not in outputs and name in target["files"], "codebuddy_component_overlap")
            outputs.add(name)
    check(set(target["files"]) - outputs == {target["bin"], root + "/LICENSE"},
          "codebuddy_component_union_mismatch")
    check(target["recipe"]["search"]["path"] == SEARCH
          and target["recipe"]["search"]["sha256"] == target["files"][SEARCH]
          and target["recipe"]["search"]["machine"] == {"x64": "0x8664", "arm64": "0xaa64"}[arch],
          "codebuddy_search_identity_mismatch")
    if arch == "arm64":
        source = next(component for component in target["archive_components"]
                      if "ripgrep-win32-arm64" in component["archive_url"])
        check(source["members"].get("package/bin/rg.exe") == SEARCH
              and all(value == "0xaa64" for value in target["recipe"]["native_files"].values())
              and PREFIX + "vendor/ripgrep/x64-win32/ripgrep.node" not in target["files"],
              "codebuddy_search_not_native_arm64")


def discovery(context):
    return (json.loads(context.request("/global/config/acp/defaults"))["codebuddy"],
            json.loads(context.request("/global/config/acp/installed"))["codebuddy"])


def require_discovery(context, verifier, runtime, target):
    spec, installed = discovery(context)
    verifier.check(installed is True and spec["command"] == str(runtime / target["bin"])
                   and spec["args"] == [str(runtime / target["script"]), *target["args"]],
                   "codebuddy_installed_entry_mismatch")


def verify_tree(runtime, target, verifier):
    verifier.check(runtime.is_absolute() and runtime.is_dir() and not verifier.linked(runtime),
                   "codebuddy_installed_runtime_invalid")
    actual = set()
    for path in runtime.rglob("*"):
        verifier.check(not verifier.linked(path), "codebuddy_installed_path_redirected")
        if path.is_dir():
            continue
        name = path.relative_to(runtime).as_posix()
        verifier.check(path.is_file() and name in target["files"]
                       and verifier.sha256(path) == target["files"][name],
                       "codebuddy_installed_tree_mismatch")
        if name.endswith((".exe", ".dll", ".node")):
            with path.open("rb") as stream:
                # Import lazily to keep recipe generation supplier-code free.
                from .codebuddy import pe_machine
                actual_machine = pe_machine(stream)
                verifier.check(actual_machine is not None
                               and hex(actual_machine) == target["recipe"]["native_files"].get(name),
                               "codebuddy_installed_native_machine_mismatch")
        actual.add(name)
    verifier.check(actual == target["files"].keys(), "codebuddy_installed_file_missing")


def verify_installation(context, verifier, target):
    check = verifier.check
    production_contract(target, context.architecture, check)
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "codebuddy_install_unavailable")
    spec, installed = discovery(context)
    check(not spec["command"] and not spec.get("args") and installed is False,
          "codebuddy_expected_cold_install")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = base / "acp-runtime/windows" / f"codebuddy-{VERSION}-{TARGETS[context.architecture]}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "codebuddy_install_not_private_or_cold")

    def install():
        return json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                             method="POST", timeout=600))

    result = install()
    check(result["success"] is True and "发布托管运行时" in result["steps"], "codebuddy_cold_install_failed")
    verify_tree(runtime, target, verifier)
    require_discovery(context, verifier, runtime, target)
    result = install()
    check(result["success"] is True and "发布托管运行时" not in result["steps"], "codebuddy_install_not_idempotent")
    for name in (target["script"], SEARCH):
        with (runtime / name).open("r+b") as stream:
            stream.seek(-1, os.SEEK_END)
            offset, original = stream.tell(), stream.read(1)
            try:
                stream.seek(offset)
                stream.write(bytes([original[0] ^ 1]))
                stream.flush()
                spec, installed = discovery(context)
                check(installed is False and not spec["command"] and not spec.get("args"),
                      "codebuddy_tampered_entry_discovered")
                result = install()
                check(result["success"] is False
                      and result["message"] == "Windows ACP artifact checksum mismatch",
                      "codebuddy_tampered_install_not_rejected")
            finally:
                stream.seek(offset)
                stream.write(original)
        require_discovery(context, verifier, runtime, target)
    context._report["codebuddy_install"] = {
        "version": VERSION, "architecture": context.architecture, "files": len(target["files"]),
        "node_zip_sha256": target["archive_sha256"], "search": target["recipe"]["search"],
        "cold_install": True, "idempotent": True, "tamper_rejected": True,
    }
