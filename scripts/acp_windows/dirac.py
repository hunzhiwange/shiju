"""Check Dirac's fixed Windows candidates and the current production gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "dirac"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
ARCHIVES_ENV = "SHIJU_ACP_WINDOWS_DIRAC_ARCHIVES"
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


def check_archive(verifier, path, artifact):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and path.resolve() == path
          and not verifier.linked(path), "dirac_candidate_archive_not_regular")
    check(path.stat().st_size == artifact["size"], "dirac_candidate_archive_size_mismatch")
    check(verifier.sha256(path) == artifact["sha256"], "dirac_candidate_archive_digest_mismatch")


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract = json.loads((verifier.ROOT /
        "crates/libs/acp-agent-registry/src/managed_runtime/windows/dirac.json").read_text(encoding="utf-8"))
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    target = contract[arch]
    candidate = target["candidate"]
    archives = candidate["archives"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and {key: item["version"] for key, item in archives.items()} == {
              "dirac-cli": "0.5.24", "@modelcontextprotocol/sdk": "1.32.2", "ripgrep": "13.0.0-10",
          } and archives["ripgrep"]["url"].endswith(f"-{arch}-pc-windows-msvc.zip"),
          "dirac_candidate_contract_changed")
    patch_root = verifier.ROOT / "patches/acp-model-source/dirac"
    patch_inputs = candidate["patch_inputs"]
    check(set(patch_inputs) == {"apply.py", "session-mcp.mjs", "apply-linux.py",
                                "apply-windows.py", "windows-session.mjs"}
          and all(verifier.sha256(patch_root / name) == digest
                  for name, digest in patch_inputs.items()), "dirac_candidate_patch_digest_mismatch")

    local_archives = os.environ.get(ARCHIVES_ENV)
    if local_archives:
        for artifact in archives.values():
            path = Path(local_archives) / artifact["url"].rsplit("/", 1)[-1]
            check_archive(verifier, path, artifact)
        context._report["dirac_candidate"] = {
            "architecture": context.architecture,
            "archives": {key: item["sha256"] for key, item in archives.items()},
        }

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "dirac_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT,
                      "dirac_unreviewed_install_rejection")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "dirac_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "dirac_unreviewed_model_source_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in SOURCES:
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"dirac_{source}_selection_not_rejected",
                          {"agent": AGENT, "selection": {"source": source}})

    check(False, "dirac_reviewed_windows_node_runtime_unavailable")
