"""Check Amp's fixed npm inputs and its Windows production launch gates."""

import base64
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "amp-acp"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
MODEL_SOURCES = ("cli_local", "session_model")
PACKAGES = {
    "amp-acp": ("0.12.0", "dist/index.js", "SHIJU_ACP_WINDOWS_AMP_ADAPTER_ARCHIVE"),
    "@sourcegraph/amp": (
        "0.0.1778732631-gc5875c", "dist/main.js", "SHIJU_ACP_WINDOWS_AMP_WORKER_ARCHIVE",
    ),
}


def check_archive(verifier, path, name, package):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "amp_archive_not_regular_file")
    with path.open("rb") as stream:
        payload = stream.read(package["size"] + 1)
    integrity = "sha512-" + base64.b64encode(hashlib.sha512(payload).digest()).decode("ascii")
    check(len(payload) == package["size"]
          and hashlib.sha256(payload).hexdigest() == package["sha256"]
          and integrity == package["integrity"], "amp_archive_digest_mismatch")
    members = {"package/package.json": None, "package/" + package["entry"]: None}
    with tarfile.open(fileobj=BytesIO(payload), mode="r:gz") as archive:
        for member in archive:
            if member.name in members:
                check(member.isfile() and members[member.name] is None, "amp_archive_layout_mismatch")
                with archive.extractfile(member) as source:
                    members[member.name] = source.read()
    metadata, entry = members.values()
    check(metadata is not None and entry is not None, "amp_archive_layout_mismatch")
    fields = json.loads(metadata)
    check((fields.get("name"), fields.get("version")) == (name, package["version"]),
          "amp_package_identity_mismatch")
    check(hashlib.sha256(entry).hexdigest() == package["entry_sha256"], "amp_entry_digest_mismatch")


def inspect_candidate(context, verifier):
    check = verifier.check
    root = verifier.ROOT
    contract_path = root / "crates/libs/acp-agent-registry/src/managed_runtime/windows/amp-acp.json"
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    architecture = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    target = contract[architecture]
    check(contract["key"] == AGENT and target["status"] == "pending",
          "amp_windows_contract_changed")
    candidate = target["candidate"]
    archives = candidate["archives"]
    check(archives.keys() == PACKAGES.keys(), "amp_package_set_changed")
    patches = candidate["patch_inputs"]
    patch_root = root / "patches/acp-model-source/amp-acp"
    check(patches.keys() == {"apply.py", "local.mjs"}
          and all(hashlib.sha256((patch_root / name).read_bytes().replace(b"\r\n", b"\n")).hexdigest()
                  == digest for name, digest in patches.items()),
          "amp_patch_digest_mismatch")
    local = {name: os.environ.get(metadata[2]) for name, metadata in PACKAGES.items()}
    check(not any(local.values()) or all(local.values()), "amp_archive_pair_required")
    for name, (version, entry, _) in PACKAGES.items():
        package = archives[name]
        check((package["version"], package["entry"]) == (version, entry),
              "amp_package_pin_changed")
        if local[name]:
            check_archive(verifier, Path(local[name]), name, package)
    context._report["amp_candidate"] = {
        "archives_checked": sum(bool(path) for path in local.values()),
        "archives": {name: {key: package[key] for key in ("version", "sha256", "entry_sha256")}
                     for name, package in archives.items()},
        "patch_inputs": patches,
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
    check(instructions["supported"] is False and instructions["commands"] == []
          and instructions.get("unavailable_reason") == NO_ARTIFACT,
          "amp_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "amp_unreviewed_install_rejection")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "amp_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in MODEL_SOURCES]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "amp_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "amp_unverified_platform_metadata_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    options_route = f"/session/{session}/acp-options" + context.query
    rejected_sources = context._report["amp_candidate"]["rejected_sources"] = []
    for source in MODEL_SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "amp-fixture/selected-model"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"amp_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})
        session_options = json.loads(context.request(options_route))
        check(session_options["connected"] is False and session_options.get("selected_model") is None,
              "amp_rejected_selection_persisted")
        rejected_sources.append(source)
    check(False, "amp_windows_managed_npm_install_unavailable")
