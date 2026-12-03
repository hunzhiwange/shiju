"""Check the pinned Codex inputs and the Windows gateway's current launch gates."""

import base64
import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
from urllib.error import HTTPError


AGENT = "codex"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
ARCHITECTURES = {"x64": "x86_64", "arm64": "aarch64"}
PATCHES = ("codex-acp-2.5.0-model-source.patch", "codex-acp-2.5.0-windows-engine.patch")
ARCHIVE_ENV = {
    "adapter": "SHIJU_ACP_WINDOWS_CODEX_ADAPTER_ARCHIVE",
    "engine": "SHIJU_ACP_WINDOWS_CODEX_ENGINE_ARCHIVE",
}


def check_archive(verifier, path, package):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "codex_archive_not_regular_file")
    check(path.stat().st_size == package["size"], "codex_archive_size_mismatch")
    sha256 = hashlib.sha256()
    sha512 = hashlib.sha512()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            sha256.update(block)
            sha512.update(block)
        integrity = "sha512-" + base64.b64encode(sha512.digest()).decode("ascii")
        check(sha256.hexdigest() == package["sha256"] and integrity == package["integrity"],
              "codex_archive_digest_mismatch")
        stream.seek(0)
        files = package["files"]
        seen = set()
        with tarfile.open(fileobj=stream, mode="r|gz") as archive:
            for member in archive:
                name = member.name.removeprefix("package/")
                if member.name != "package/" + name or name not in files:
                    continue
                check(member.isfile() and name not in seen, "codex_archive_layout_mismatch")
                with archive.extractfile(member) as source:
                    if name == "package.json":
                        metadata = source.read(64 * 1024 + 1)
                        check(len(metadata) <= 64 * 1024, "codex_package_metadata_too_large")
                        digest = hashlib.sha256(metadata)
                        fields = json.loads(metadata)
                        check((fields.get("name"), fields.get("version"))
                              == (package["name"], package["version"]),
                              "codex_package_identity_mismatch")
                    else:
                        digest = hashlib.sha256()
                        for block in iter(lambda: source.read(1024 * 1024), b""):
                            digest.update(block)
                check(digest.hexdigest() == files[name], "codex_archive_member_digest_mismatch")
                seen.add(name)
        check(seen == files.keys(), "codex_archive_layout_mismatch")


def inspect_candidate(context, verifier):
    check = verifier.check
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/codex.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[ARCHITECTURES[context.architecture]]
    check(contract["key"] == AGENT and target["status"] == "reviewed" and not target["cli_local"] and not target["session_model"],
          "codex_windows_contract_changed")
    candidate = target["candidate"]
    expected = {
        "adapter": ("@agentclientprotocol/codex-acp", "2.5.0"),
        "engine": ("@openai/codex", f"0.165.0-win32-{context.architecture}"),
    }
    patches = candidate["patch_inputs"]
    patch_root = verifier.ROOT / "patches/acp-model-source/codex"
    check(patches.keys() == set(PATCHES) and all(
        hashlib.sha256((patch_root / name).read_bytes().replace(b"\r\n", b"\n")).hexdigest() == digest
        for name, digest in patches.items()
    ), "codex_patch_digest_mismatch")
    paths = {key: os.environ.get(name) for key, name in ARCHIVE_ENV.items()}
    check(bool(paths["adapter"]) == bool(paths["engine"]), "codex_archive_pair_required")
    for key, identity in expected.items():
        package = candidate[key]
        check((package["name"], package["version"]) == identity, "codex_package_pin_changed")
        if paths[key]:
            check_archive(verifier, Path(paths[key]), package)
    check(hashlib.sha256((path.parent / "codex.patch").read_bytes()).hexdigest()
          == target["patch_sha256"], "codex_combined_patch_digest_mismatch")
    context._report["codex_candidate"] = {
        "archives_checked": sum(bool(path) for path in paths.values()),
        "archives": {key: {field: candidate[key][field] for field in ("version", "sha256")}
                     for key in expected},
        "patched_entry_sha256": candidate["patched_entry_sha256"],
    }
    return target


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def verify_installed_tree(runtime, target, verifier, architecture):
    check = verifier.check
    check(runtime.is_absolute() and runtime.is_dir() and not verifier.linked(runtime),
          "codex_installed_runtime_invalid")
    actual = set()
    for path in runtime.rglob("*"):
        check(not verifier.linked(path), "codex_installed_path_redirected")
        if path.is_dir():
            continue
        name = path.relative_to(runtime).as_posix()
        check(path.is_file() and name in target["files"], "codex_installed_unreviewed_file")
        check(verifier.sha256(path) == target["files"][name], "codex_installed_digest_mismatch")
        if path.suffix.lower() == ".exe":
            check(verifier.pe_architecture(path) == architecture, "codex_installed_wrong_architecture")
        actual.add(name)
    check(actual == target["files"].keys(), "codex_installed_file_missing")


def verify_installation(context, verifier, target):
    check = verifier.check
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "codex_fixed_install_unavailable")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = base / "acp-runtime/windows" / f"codex-{target['version']}-{ARCHITECTURES[context.architecture]}"
    check(runtime.resolve().is_relative_to(context.root.resolve()), "codex_install_outside_private_probe")
    for attempt in range(2):
        result = json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                               method="POST", timeout=600))
        check(result["success"] is True, "codex_fixed_install_failed")
        if attempt:
            check("发布托管运行时" not in result["steps"], "codex_install_not_idempotent")
        verify_installed_tree(runtime, target, verifier, context.architecture)
        default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
        installed = json.loads(context.request("/global/config/acp/installed"))
        check(installed[AGENT] is True and default["command"] == str(runtime / target["bin"])
              and default["args"] == [str(runtime / target["script"])],
              "codex_installed_entry_mismatch")
    context._report["codex_install"] = {"version": target["version"], "files": len(target["files"]),
                                         "idempotent": True, "model_sources_enabled": False}


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    target = inspect_candidate(context, verifier)
    verify_installation(context, verifier, target)
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(SOURCES)
          and {row["source"] for row in capabilities} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in capabilities), "codex_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"codex_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})
    check(False, "codex_windows_model_native_acceptance_pending")
