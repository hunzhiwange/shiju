"""Check the fixed siGit Windows candidates and the production gateway gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "sigit"
VERSION = "1.7.10"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
CANDIDATE_ENV = "SHIJU_ACP_WINDOWS_SIGIT_CANDIDATE"
SOURCES = ("cli_local", "session_model")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def check_candidate(context, verifier, path, candidate):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "sigit_candidate_not_regular_file")
    check(path.stat().st_size == candidate["size"], "sigit_candidate_size_mismatch")
    check(verifier.sha256(path) == candidate["sha256"], "sigit_candidate_digest_mismatch")
    check(verifier.pe_architecture(path) == context.architecture,
          "sigit_candidate_architecture_mismatch")
    context._report["sigit_candidate"] = {
        "version": candidate["version"],
        "architecture": context.architecture,
        "sha256": candidate["sha256"],
    }


def run(context):
    # The acceptance CLI defines Failure in __main__ when invoked as a script.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT
                     / "crates/libs/acp-agent-registry/src/managed_runtime/windows/sigit.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    arch, release_arch = {"x64": ("x86_64", "amd64"), "arm64": ("aarch64", "arm64")}[context.architecture]
    target = contract[arch]
    candidate = target["candidate"]
    expected_entry = f"sigit-win-{release_arch}.exe"
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION and candidate["bin"] == expected_entry
          and candidate["url"] == f"https://github.com/getsigit/sigit/releases/download/v{VERSION}/{expected_entry}",
          "sigit_candidate_contract_changed")
    local_exe = os.environ.get(CANDIDATE_ENV)
    if local_exe:
        check_candidate(context, verifier, Path(local_exe), candidate)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "sigit_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT,
                      "sigit_unreviewed_install_rejection")

    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "sigit_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected),
          "sigit_unreviewed_model_source_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in SOURCES:
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"sigit_{source}_selection_not_rejected",
                          {"agent": AGENT, "selection": {"source": source}})

    check(False, "sigit_reviewed_windows_artifact_unavailable")
