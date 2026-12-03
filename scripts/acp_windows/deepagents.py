"""Check fixed DeepAgents Windows inputs and fail-closed production routes."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
from urllib.error import HTTPError
from zipfile import ZipFile

AGENT = "deepagents"
INSTALL = f"/desktop/acp-install/{AGENT}"
INPUTS_ENV = "SHIJU_ACP_WINDOWS_DEEPAGENTS_INPUTS"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
FIRST_BLOCKER = "deepagents_windows_model_native_acceptance_pending"
SOURCES = ("cli_local", "session_model")
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
VERSIONS = {"deepagents-acp": "0.1.42", "deepagents": "1.16.5"}


def source_digest(path):
    return hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def candidate_for(verifier, architecture):
    managed = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
    contract = json.loads((managed / "windows/deepagents.json").read_text(encoding="utf-8"))
    target = contract[TARGETS[architecture]]
    candidate = target["candidate"]
    node = candidate["node"]
    version = "22.22.3"
    stem = f"node-v{version}-win-{architecture}"
    verifier.check(
        contract["key"] == AGENT and target["status"] == "reviewed"
        and target["cli_local"] is False and target["session_model"] is False
        and target["script"] == candidate["entry"] and target["args"] == []
        and candidate["entry"] == "node_modules/deepagents-acp/dist/cli.js"
        and node["version"] == version and node["architecture"] == architecture
        and node["url"] == f"https://nodejs.org/dist/v{version}/{stem}.zip"
        and set(node["members"]) == {f"{stem}/node.exe", f"{stem}/node_modules/npm/bin/npm-cli.js"}
        and {name: item["version"] for name, item in candidate["npm"].items()} == VERSIONS,
        "deepagents_candidate_contract_changed",
    )
    lockfile = managed / "deepagents-lock.json"
    verifier.check(source_digest(lockfile) == candidate["lock_sha256"],
                   "deepagents_dependency_lock_mismatch")
    packages = json.loads(lockfile.read_text(encoding="utf-8"))["packages"]
    for name, artifact in candidate["npm"].items():
        locked = packages[f"node_modules/{name}"]
        verifier.check((locked["version"], locked["resolved"], locked["integrity"], locked["license"])
                       == (artifact["version"], artifact["url"], artifact["integrity"], artifact["license"]),
                       "deepagents_npm_lock_identity_mismatch")
    patch_root = verifier.ROOT / "patches/acp-model-source"
    verifier.check(all(source_digest(patch_root / path) == digest
                       for path, digest in candidate["patches"].items()),
                   "deepagents_overlay_digest_mismatch")
    return candidate


def check_archive(verifier, directory, name, artifact):
    path = directory / artifact["url"].rsplit("/", 1)[-1]
    check = verifier.check
    check(path.is_file() and path.resolve() == path and not verifier.linked(path),
          "deepagents_candidate_input_missing_or_linked")
    check(path.stat().st_size == artifact["size"], "deepagents_candidate_input_size_mismatch")
    check(verifier.sha256(path) == artifact["sha256"], "deepagents_candidate_input_digest_mismatch")
    if name == "node":
        with ZipFile(path) as archive:
            for member, digest in artifact["members"].items():
                check(hashlib.sha256(archive.read(member)).hexdigest() == digest,
                      "deepagents_candidate_node_member_digest_mismatch")
        return
    with tarfile.open(path, "r:gz") as archive:
        for member, digest in artifact["members"].items():
            item = archive.getmember("package/" + member)
            check(item.isfile(), "deepagents_candidate_npm_member_invalid")
            with archive.extractfile(item) as stream:
                data = stream.read()
            check(hashlib.sha256(data).hexdigest() == digest,
                  "deepagents_candidate_npm_member_digest_mismatch")
            if member == "package.json":
                metadata = json.loads(data)
                check((metadata.get("name"), metadata.get("version"), metadata.get("license"))
                      == (name, artifact["version"], artifact["license"]),
                      "deepagents_candidate_npm_identity_mismatch")
                if name == "deepagents-acp":
                    check(metadata.get("bin") == {"deepagents-acp": "dist/cli.js"},
                          "deepagents_candidate_npm_entry_mismatch")


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason, category)
    else:
        check(False, category)


def verify_installation(context, verifier):
    check = verifier.check
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/deepagents.json"
    target = json.loads(path.read_text(encoding="utf-8"))[TARGETS[context.architecture]]
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "deepagents_fixed_install_unavailable")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = base / "acp-runtime/windows" / f"deepagents-{target['version']}-{TARGETS[context.architecture]}"
    check(runtime.resolve().is_relative_to(context.root.resolve()), "deepagents_install_outside_private_probe")
    for attempt in range(2):
        result = json.loads(verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                               method="POST", timeout=600))
        check(result["success"] is True, "deepagents_fixed_install_failed")
        if attempt:
            check("发布托管运行时" not in result["steps"], "deepagents_install_not_idempotent")
        actual = set()
        for file in runtime.rglob("*"):
            check(not verifier.linked(file), "deepagents_installed_path_redirected")
            if file.is_dir():
                continue
            name = file.relative_to(runtime).as_posix()
            check(file.is_file() and name in target["files"], "deepagents_installed_extra_file")
            check(verifier.sha256(file) == target["files"][name], "deepagents_installed_digest_mismatch")
            if file.suffix.lower() in (".exe", ".dll", ".node"):
                check(verifier.pe_architecture(file) == context.architecture, "deepagents_installed_wrong_architecture")
            actual.add(name)
        check(actual == target["files"].keys(), "deepagents_installed_file_missing")
        default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
        installed = json.loads(context.request("/global/config/acp/installed"))
        check(installed[AGENT] is True and default["command"] == str(runtime / target["bin"])
              and default["args"] == [str(runtime / target["script"])], "deepagents_installed_entry_mismatch")
    context._report["deepagents_install"] = {"version": target["version"], "files": len(target["files"]),
                                              "idempotent": True, "model_sources_enabled": False}


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    candidate = candidate_for(verifier, context.architecture)
    receipt = context._report["deepagents_candidate"] = {
        "architecture": context.architecture, "entry": candidate["entry"],
        "archives_checked": {}, "lock_sha256": candidate["lock_sha256"],
    }
    if inputs := os.environ.get(INPUTS_ENV):
        directory = Path(inputs)
        check(directory.is_absolute() and directory.is_dir() and directory.resolve() == directory
              and not verifier.linked(directory), "deepagents_candidate_directory_invalid")
        for name, artifact in {"node": candidate["node"], **candidate["npm"]}.items():
            check_archive(verifier, directory, name, artifact)
            receipt["archives_checked"][name] = {"version": artifact["version"], "sha256": artifact["sha256"]}

    verify_installation(context, verifier)
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    capabilities = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected),
          "deepagents_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"deepagents_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})
    receipt["gateway_rejections_observed"] = True
    check(False, FIRST_BLOCKER)
