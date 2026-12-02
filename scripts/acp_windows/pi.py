"""Verify the fixed Pi Windows inputs and current production gateway gates."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "pi"
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
CONTRACT = Path("crates/libs/acp-agent-registry/src/managed_runtime/windows/pi.json")
PATCH_ROOT = Path("patches/acp-model-source/pi")
INPUTS_ENV = "SHIJU_ACP_WINDOWS_PI_INPUTS"
NODE_VERSION = "22.22.3"
BLOCKER = "pi_windows_node_entry_and_engine_not_bound"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")


def verify_file(verifier, path, pin, kind):
    check = verifier.check
    check(path.is_file() and not verifier.linked(path), f"pi_{kind}_not_regular_file")
    check(path.stat().st_size == pin["size"], f"pi_{kind}_size_mismatch")
    check(verifier.sha256(path) == pin["sha256"], f"pi_{kind}_digest_mismatch")


def verify_package(verifier, archive, pin, kind, entry_digest):
    verify_file(verifier, archive, {"size": pin["size"], "sha256": pin["archive_sha256"]}, kind)
    check = verifier.check
    entry_name = "package/" + pin["entry"]
    metadata_name = "package/package.json"
    with tarfile.open(archive, mode="r:gz") as source:
        members = [member for member in source if member.name in (entry_name, metadata_name)]
        check(len(members) == 2 and {member.name for member in members} == {entry_name, metadata_name}
              and all(member.isfile() for member in members), f"pi_{kind}_archive_layout_mismatch")
        with source.extractfile(metadata_name) as metadata_file:
            metadata = json.load(metadata_file)
        check((metadata.get("name"), metadata.get("version"), metadata.get("license"))
              == (pin["package"], pin["version"], pin["license"]), f"pi_{kind}_identity_mismatch")
        with source.extractfile(entry_name) as entry:
            check(hashlib.sha256(entry.read()).hexdigest() == pin[entry_digest],
                  f"pi_{kind}_entry_digest_mismatch")


def inspect_candidate(context, verifier):
    check = verifier.check
    arch = context.architecture
    root = verifier.ROOT
    contract = json.loads((root / CONTRACT).read_text(encoding="utf-8"))
    target = contract[TARGETS[arch]]
    check(contract["key"] == AGENT and target["status"] == "pending",
          "pi_windows_contract_changed")
    candidate = target["candidate"]
    patches = root / PATCH_ROOT
    reference = json.loads((patches / "linux.json").read_text(encoding="utf-8"))
    for name in ("adapter", "engine"):
        pin = candidate[name]
        check(all(pin.get(key) == value for key, value in reference[name].items()),
              f"pi_{name}_pin_changed")
    patch = patches / "pi-acp-0.0.22-state-dir.patch"
    patch_hash = hashlib.sha256(patch.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
    check(patch_hash == candidate["adapter"]["base_patch_sha256"], "pi_patch_digest_mismatch")
    extension = patches / "mcp-extension.mjs"
    extension_hash = hashlib.sha256(extension.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
    check(extension_hash == candidate["extension_sha256"], "pi_extension_digest_mismatch")

    node = candidate["node"]
    check(node["version"] == NODE_VERSION
          and node["url"] == f"https://nodejs.org/dist/v{NODE_VERSION}/win-{arch}/node.exe",
          "pi_node_pin_changed")
    local = os.getenv(INPUTS_ENV)
    if local:
        directory = Path(local)
        check(directory.is_absolute() and directory.is_dir() and not verifier.linked(directory),
              "pi_invalid_input_directory")
        for name, digest in (("adapter", "upstream_entry_sha256"), ("engine", "entry_sha256")):
            pin = candidate[name]
            archive = directory / pin["archive_url"].rsplit("/", 1)[1]
            verify_package(verifier, archive, pin, name, digest)
        exe = directory / "node.exe"
        verify_file(verifier, exe, node, "node")
        check(verifier.pe_architecture(exe) == arch, "pi_node_architecture_mismatch")

    context._report["pi_candidate"] = {
        "architecture": arch,
        "node_version": node["version"],
        "node_sha256": node["sha256"],
        "adapter_version": candidate["adapter"]["version"],
        "adapter_sha256": candidate["adapter"]["archive_sha256"],
        "engine_version": candidate["engine"]["version"],
        "engine_sha256": candidate["engine"]["archive_sha256"],
        "local_inputs_verified": bool(local),
    }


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
          "pi_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT, "pi_install_not_rejected")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "pi_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "pi_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "pi_unreviewed_identity_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "pi-fixture/pi-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"pi_{source}_not_rejected", {"agent": AGENT, "selection": selection})


def run(context):
    verifier = sys.modules[type(context).__module__]
    inspect_candidate(context, verifier)
    verify_gateway_gates(context, verifier.check)
    raise verifier.Failure(BLOCKER)
