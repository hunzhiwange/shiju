"""Check the pinned Auggie npm candidates and the production gateway gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "auggie"
VERSION = "0.37.1"
PTY_VERSION = "1.2.0-beta.14"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
ARCHIVE_ENV = "SHIJU_ACP_WINDOWS_AUGGIE_ARCHIVE"
PTY_ARCHIVE_ENV = "SHIJU_ACP_WINDOWS_AUGGIE_PTY_ARCHIVE"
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


def check_archive(verifier, path, candidate, kind):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          f"auggie_{kind}_not_regular_file")
    check(path.stat().st_size == candidate["size"], f"auggie_{kind}_size_mismatch")
    check(verifier.sha256(path) == candidate["archive_sha256"],
          f"auggie_{kind}_digest_mismatch")


def run(context):
    # Use the verifier's Failure class even when invoked as a script.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT
                     / "crates/libs/acp-agent-registry/src/managed_runtime/windows/auggie.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    architecture = context.architecture
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[architecture]]
    candidate = target["candidate"]
    pty = candidate["optional_pty"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["package"] == "@augmentcode/auggie"
          and candidate["version"] == VERSION and candidate["entry"] == "augment.mjs"
          and pty["package"] == "node-pty" and pty["version"] == PTY_VERSION
          and pty["prebuild"] == f"win32-{architecture}", "auggie_candidate_contract_changed")
    for env, package, kind in (
        (ARCHIVE_ENV, candidate, "npm_archive"),
        (PTY_ARCHIVE_ENV, pty, "pty_archive"),
    ):
        archive = os.environ.get(env)
        if archive:
            check_archive(verifier, Path(archive), package, kind)
            context._report.setdefault("auggie_candidates", {})[kind] = {
                "version": package["version"],
                "archive_sha256": package["archive_sha256"],
            }

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "auggie_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT,
                      "auggie_unreviewed_install_not_rejected")

    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "auggie_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(expected)
          and all(item in capabilities for item in expected),
          "auggie_unreviewed_model_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"auggie_{source}_selection_not_rejected",
                          {"agent": AGENT, "selection": {"source": source}})

    check(False, "auggie_reviewed_windows_npm_runtime_unavailable")
