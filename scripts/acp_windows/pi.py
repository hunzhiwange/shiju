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
BLOCKER = "pi_windows_restricted_tools_not_bound"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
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
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["archive_format"] == "components"
          and not target["cli_local"] and not target["session_model"],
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
    windows_patch = root / CONTRACT.with_suffix(".patch")
    check(hashlib.sha256(windows_patch.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
          == target["patch_sha256"], "pi_windows_patch_digest_mismatch")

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
    check(install["supported"] is True and install["commands"] == []
          and not install.get("unavailable_reason"), "pi_component_install_unavailable")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    node = Path(default["command"])
    check(node.is_absolute() and node.name == "node.exe"
          and default.get("args") == [str(node.parent / "node_modules/pi-acp/dist/index.js")]
          and installed[AGENT] is True, "pi_installed_launch_identity_mismatch")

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


def verify_installation(context, verifier):
    check = verifier.check
    target = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))[TARGETS[context.architecture]]
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = base / "acp-runtime/windows" / f"pi-{target['version']}-{TARGETS[context.architecture]}"
    check(runtime.resolve().is_relative_to(context.root.resolve()), "pi_install_outside_private_probe")
    for attempt in range(2):
        result = json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                               method="POST", timeout=600))
        check(result["success"] is True, "pi_component_install_failed")
        if attempt:
            check("发布托管运行时" not in result["steps"], "pi_component_install_not_idempotent")
        actual = set()
        for path in runtime.rglob("*"):
            check(not verifier.linked(path), "pi_installed_path_redirected")
            if path.is_dir():
                continue
            name = path.relative_to(runtime).as_posix()
            check(path.is_file() and name in target["files"], "pi_installed_extra_file")
            check(verifier.sha256(path) == target["files"][name], "pi_installed_digest_mismatch")
            actual.add(name)
        check(actual == target["files"].keys(), "pi_installed_file_missing")
        check(verifier.pe_architecture(runtime / "node.exe") == context.architecture,
              "pi_installed_node_wrong_architecture")
        default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
        check(default["command"] == str(runtime / target["bin"])
              and default.get("args") == [str(runtime / target["script"])],
              "pi_installed_launch_identity_mismatch")
    context._report["pi_install"] = {"version": target["version"], "files": len(target["files"]),
                                    "components": len(target["components"]), "idempotent": True,
                                    "model_sources_enabled": False}


def run(context):
    verifier = sys.modules[type(context).__module__]
    inspect_candidate(context, verifier)
    verify_installation(context, verifier)
    verify_gateway_gates(context, verifier.check)
    raise verifier.Failure(BLOCKER)
