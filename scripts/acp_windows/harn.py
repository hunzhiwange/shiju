"""Check Harn's Windows candidate identity and production gateway rejection."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError
from zipfile import BadZipFile, Path as ZipPath, ZipFile

AGENT = "harn"
VERSION = "0.10.201"
INSTALL = "/desktop/acp-install/harn"
DEFAULTS = "/global/config/acp/defaults"
MODEL_SOURCE = "/acp-model-source/harn"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"


def verify_candidate(path, candidate, verifier):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and path.resolve() == path
          and not verifier.linked(path), "harn_candidate_not_regular_file")
    check(path.stat().st_size == candidate["size"], "harn_candidate_size_mismatch")
    check(verifier.sha256(path) == candidate["sha256"], "harn_candidate_digest_mismatch")
    try:
        with ZipFile(path) as archive:
            check(archive.namelist().count("harn.exe") == 1,
                  "harn_candidate_engine_missing_or_duplicate")
            engine = ZipPath(archive, at="harn.exe")
            check(verifier.pe_architecture(engine) == "x64", "harn_candidate_engine_architecture_mismatch")
            check(verifier.sha256(engine) == candidate["engine_sha256"],
                  "harn_candidate_engine_digest_mismatch")
    except BadZipFile:
        check(False, "harn_candidate_invalid_zip")


def run(context):
    # The CLI owns Failure in __main__, so use the helpers from its Context module.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = verifier.ROOT / (
        "crates/libs/acp-agent-registry/src/managed_runtime/windows/harn.json"
    )
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    check(contract["key"] == AGENT and contract["x86_64"]["status"] == "pending"
          and contract["aarch64"] == {"status": "pending"}, "harn_contract_changed")
    candidate = contract["x86_64"]["candidate"]
    check(candidate["version"] == VERSION, "harn_candidate_version_changed")
    local = os.environ.get("SHIJU_ACP_WINDOWS_HARN_CANDIDATE")
    if local and context.architecture == "x64":
        verify_candidate(Path(local), candidate, verifier)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "harn_unreviewed_install_advertised")
    try:
        context.request(INSTALL, method="POST")
    except HTTPError as error:
        with error:
            check(error.code == 400, "harn_install_rejection_status")
            check(json.loads(error.read(4096)).get("error") == NO_ARTIFACT,
                  "harn_install_rejection_reason")
    else:
        check(False, "harn_unreviewed_install_accepted")

    default = json.loads(context.request(DEFAULTS))[AGENT]
    check(default["command"] == "" and default.get("args", []) == [],
          "harn_unreviewed_launch_advertised")
    options = json.loads(context.request(MODEL_SOURCE))["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")]
    check(len(options) == len(expected) and all(row in options for row in expected),
          "harn_unreviewed_model_source_advertised")

    if context.architecture == "x64":
        check(False, "harn_reviewed_windows_launcher_missing")
    check(False, "harn_native_windows_arm64_artifact_missing")
