"""Check the fixed Grok supplier image and Windows gateway launch gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError


AGENT = "grok"
VERSION = "1.0.77"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = ("cli_local", "session_model")
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
FIRST_BLOCKER = "grok_managed_vendor_pe_install_unavailable"


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.load(error).get("error") == reason, category)
    else:
        check(False, category)


def check_image(verifier, path, candidate, architecture):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "grok_candidate_not_regular_file")
    check(path.stat().st_size == candidate["size"], "grok_candidate_size_mismatch")
    check(verifier.sha256(path) == candidate["sha256"], "grok_candidate_digest_mismatch")
    check(verifier.pe_architecture(path) == architecture, "grok_candidate_architecture_mismatch")


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/grok.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[context.architecture]]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION, "grok_contract_changed")
    image = os.environ.get("SHIJU_ACP_WINDOWS_GROK_EXE")
    if image:
        check_image(verifier, Path(image), candidate, context.architecture)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "grok_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "grok_install_not_rejected")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(spec["command"] == "" and spec.get("args", []) == [],
          "grok_unreviewed_launch_advertised")
    check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is False,
          "grok_unreviewed_install_discovered")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == len(SOURCES)
          and {row["source"] for row in sources} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "grok_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"grok_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})

    check(False, FIRST_BLOCKER)
