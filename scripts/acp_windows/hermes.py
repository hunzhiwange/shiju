"""Verify the pinned Hermes inputs and Windows gateway launch gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError
from zipfile import BadZipFile, Path as ZipPath, ZipFile


AGENT = "hermes"
INSTALL = f"/desktop/acp-install/{AGENT}"
CANDIDATE_DIR = "SHIJU_ACP_WINDOWS_HERMES_INPUTS"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
FIRST_BLOCKER = "hermes_reviewed_windows_runtime_unavailable"
TARGETS = {"x64": ("x86_64", "amd64"), "arm64": ("aarch64", "arm64")}


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def candidate_for(verifier, architecture):
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/hermes.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    target_name, tag = TARGETS[architecture]
    target = contract[target_name]
    candidate = target["candidate"]
    wheels = {
        "hermes": ("0.19.0", "hermes_agent-0.19.0-py3-none-any.whl"),
        "acp_sdk": ("0.9.0", "agent_client_protocol-0.9.0-py3-none-any.whl"),
        "mcp": ("1.26.0", "mcp-1.26.0-py3-none-any.whl"),
        "pywin32": ("311", f"pywin32-311-cp312-cp312-win_{tag}.whl"),
    }
    unresolved = "pywinpty>=2.0.0,<3"
    if tag == "amd64":
        wheels["pywinpty"] = ("2.0.15", "pywinpty-2.0.15-cp312-cp312-win_amd64.whl")
        unresolved = None
    verifier.check(
        contract["key"] == AGENT and target["status"] == "pending"
        and candidate["entry_point"] == "hermes_cli.main:main"
        and candidate["args"] == ["acp"] and candidate["extras"] == ["acp", "cli", "mcp"]
        and candidate["unresolved_native_dependency"] == unresolved
        and candidate["python"]["version"] == "3.12.10"
        and candidate["python"]["filename"] == f"python-3.12.10-embed-{tag}.zip"
        and {kind: (row["version"], row["filename"])
             for kind, row in candidate["wheels"].items()} == wheels,
        "hermes_candidate_contract_changed",
    )
    return candidate


def check_input(verifier, directory, candidate, kind, architecture):
    path = directory / candidate["filename"]
    check = verifier.check
    check(path.is_file() and not verifier.linked(path), f"hermes_{kind}_input_missing_or_linked")
    check(path.stat().st_size == candidate["size"], f"hermes_{kind}_input_size_mismatch")
    check(verifier.sha256(path) == candidate["sha256"], f"hermes_{kind}_input_digest_mismatch")
    if kind == "python":
        try:
            with ZipFile(path) as archive:
                check(archive.namelist().count("python.exe") == 1,
                      "hermes_python_exe_missing_or_duplicate")
                executable = ZipPath(archive, at="python.exe")
                check(verifier.sha256(executable) == candidate["exe_sha256"],
                      "hermes_python_exe_digest_mismatch")
                check(verifier.pe_architecture(executable) == architecture,
                      "hermes_python_exe_architecture_mismatch")
        except BadZipFile:
            check(False, "hermes_python_input_invalid_zip")


def run(context):
    # Use the executable verifier's Failure class when invoked as a script.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    candidate = candidate_for(verifier, context.architecture)
    if inputs := os.environ.get(CANDIDATE_DIR):
        directory = Path(inputs)
        check(directory.is_absolute() and directory.is_dir() and not verifier.linked(directory)
              and directory.resolve() == directory, "hermes_invalid_candidate_directory")
        artifacts = {"python": candidate["python"], **candidate["wheels"]}
        verified = context._report.setdefault("hermes_verified_inputs", {})
        for kind, artifact in artifacts.items():
            check_input(verifier, directory, artifact, kind, context.architecture)
            verified[kind] = {"version": artifact["version"], "sha256": artifact["sha256"]}

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "hermes_unreviewed_install_advertised")
    check(instructions.get("unavailable_reason") == NO_ARTIFACT,
          "hermes_install_unavailable_reason_mismatch")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "hermes_install_not_rejected")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [],
          "hermes_unreviewed_launch_advertised")
    check(installed.get(AGENT) is False, "hermes_unreviewed_install_discovered")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected),
          "hermes_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "hermes_unverified_platform_metadata_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "hermes-fixture/selected-model"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"hermes_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})

    check(False, FIRST_BLOCKER)
