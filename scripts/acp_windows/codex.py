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
    check(contract["key"] == AGENT and target["status"] == "pending",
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
    context._report["codex_candidate"] = {
        "archives_checked": sum(bool(path) for path in paths.values()),
        "archives": {key: {field: candidate[key][field] for field in ("version", "sha256")}
                     for key in expected},
        "patched_entry_sha256": candidate["patched_entry_sha256"],
    }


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
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    inspect_candidate(context, verifier)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "codex_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "codex_unreviewed_install_accepted")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and default.get("args", []) == [] and installed[AGENT] is False,
          "codex_unreviewed_launch_advertised")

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
    check(False, "codex_windows_managed_bridge_install_unavailable")
