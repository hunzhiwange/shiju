"""Check Cortex Code's supplier archive and production Windows launch gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "cortex-code"
VERSION = "1.2.46+175654.6f8561fd271f"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = f"/acp-model-source/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"


def reject(context, check, route, method, message, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == message,
                  category)
    else:
        check(False, category)


def check_archive(verifier, path, candidate):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "cortex_code_candidate_not_regular_file")
    check(path.stat().st_size == candidate["size"], "cortex_code_candidate_size_mismatch")
    check(verifier.sha256(path) == candidate["archive_sha256"],
          "cortex_code_candidate_digest_mismatch")


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/cortex-code.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[context.architecture]]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION, "cortex_code_contract_changed")
    archive = os.environ.get("SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE")
    if archive:
        check_archive(verifier, Path(archive), candidate)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "cortex_code_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "cortex_code_install_not_rejected")

    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and spec.get("args", []) == [],
          "cortex_code_unreviewed_launch_advertised")
    options = json.loads(context.request(SOURCES))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == 2
          and {row["source"] for row in sources} == {"cli_local", "session_model"}
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "cortex_code_unreviewed_model_source_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in ("cli_local", "session_model"):
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"cortex_code_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})

    check(False, "cortex_code_managed_vendor_tar_install_unavailable")
