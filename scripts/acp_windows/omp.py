"""Verify the Windows OMP candidate and production gateway's closed gates."""

import json
import os
from pathlib import Path
from urllib.error import HTTPError

from verify_acp_windows import Failure, ROOT, check, linked, pe_architecture, sha256

AGENT = "omp"
VERSION = "18.22.0"
CONTRACT = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/omp.json"
INSTALL = "/desktop/acp-install/omp"
UNAVAILABLE = "当前 Windows 架构暂无受审 ACP 托管制品"


def check_candidate(path, artifact, architecture):
    check(path.is_absolute() and path.is_file() and not linked(path),
          "omp_candidate_not_regular_file")
    check(path.stat().st_size == artifact["size"], "omp_candidate_size_mismatch")
    check(pe_architecture(path) == architecture, "omp_candidate_architecture_mismatch")
    check(sha256(path) == artifact["sha256"], "omp_candidate_digest_mismatch")


def run(context):
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
    target = contract[arch]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION, "omp_contract_changed")

    local = os.environ.get("SHIJU_ACP_WINDOWS_OMP_CANDIDATE")
    if local:
        check_candidate(Path(local), candidate, context.architecture)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "omp_unreviewed_install_advertised")
    try:
        context.request(INSTALL, method="POST")
    except HTTPError as error:
        with error:
            check(error.code == 400, "omp_install_rejection_status")
            check(json.loads(error.read(4096)).get("error") == UNAVAILABLE,
                  "omp_install_rejection_reason")
    else:
        raise Failure("omp_unreviewed_install_accepted")

    defaults = json.loads(context.request("/global/config/acp/defaults"))
    spec = defaults[AGENT]
    check(spec["command"] == "" and spec.get("args", []) == [],
          "omp_unreviewed_launch_advertised")
    options = json.loads(context.request("/acp-model-source/omp"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")]
    actual = options["model_source_capabilities"]
    check(len(actual) == len(expected) and all(item in actual for item in expected),
          "omp_unreviewed_model_source_advertised")
    raise Failure("omp_managed_raw_exe_install_unavailable")
