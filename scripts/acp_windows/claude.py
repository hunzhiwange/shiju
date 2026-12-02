"""Check fixed Claude Windows candidates and the production gateway gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError


AGENT = "claude"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = ("cli_local", "session_model")
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
FIRST_BLOCKER = "claude_managed_npm_install_unavailable"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json"


def candidate_artifacts(verifier, architecture):
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[architecture]]
    check = verifier.check
    check(contract["key"] == AGENT and target["status"] == "pending", "claude_contract_changed")
    legacy, effort = (target["candidate"][name] for name in ("legacy", "effort"))
    check(
        (legacy["adapter"]["version"], legacy["sdk"]["version"], legacy["code_version"])
        == ("0.26.0", "0.2.96", "2.1.96")
        and legacy["protocols"] == ["converted_chat", "native_messages"]
        and "cli.js" in legacy["sdk"]["files"] and "engine" not in legacy
        and (effort["adapter"]["version"], effort["sdk"]["version"], effort["code_version"])
        == ("0.31.0", "0.2.119", "2.1.119")
        and effort["protocols"] == ["native_messages"]
        and effort["engine"]["package"] == f"@anthropic-ai/claude-agent-sdk-win32-{architecture}"
        and effort["engine"]["version"] == effort["sdk"]["version"]
        and "claude.exe" in effort["engine"]["files"],
        "claude_candidate_route_or_identity_changed",
    )
    return (legacy["adapter"], legacy["sdk"], effort["adapter"], effort["sdk"], effort["engine"])


def check_archives(verifier, directory, artifacts):
    check = verifier.check
    check(directory.is_absolute() and directory.is_dir() and not verifier.linked(directory),
          "claude_candidate_directory_invalid")
    for artifact in artifacts:
        filename = artifact["url"].rsplit("/", 1)[-1]
        path = directory / filename
        check(path.is_file() and not verifier.linked(path), "claude_candidate_archive_missing")
        check(path.stat().st_size == artifact["size"], "claude_candidate_archive_size_mismatch")
        check(verifier.sha256(path) == artifact["sha256"], "claude_candidate_archive_digest_mismatch")


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.load(error).get("error") == reason, category)
    else:
        check(False, category)


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    artifacts = candidate_artifacts(verifier, context.architecture)
    archive_dir = os.environ.get("SHIJU_ACP_WINDOWS_CLAUDE_ARCHIVES")
    if archive_dir:
        check_archives(verifier, Path(archive_dir), artifacts)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "claude_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "claude_install_not_rejected")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(spec["command"] == "" and spec.get("args", []) == [],
          "claude_unreviewed_launch_advertised")
    check(json.loads(context.request("/global/config/acp/installed"))[AGENT] is False,
          "claude_unreviewed_install_discovered")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == len(SOURCES)
          and {row["source"] for row in sources} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "claude_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"claude_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})

    check(False, FIRST_BLOCKER)
