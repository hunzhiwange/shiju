"""Check the pinned Kimi Windows candidate and the production gateway gates."""

import json
import os
from pathlib import Path
import sys
from urllib.error import HTTPError

AGENT = "kimi"
VERSION = "2.5.0"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/kimi.json"
CANDIDATE_EXE_ENV = "SHIJU_ACP_WINDOWS_KIMI_EXE"
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
BLOCKER = "kimi_windows_raw_exe_installer_unavailable"


def verify_exe(verifier, path, artifact, arch):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "kimi_candidate_not_regular_file")
    check(path.stat().st_size == artifact["size"], "kimi_candidate_size_mismatch")
    check(verifier.sha256(path) == artifact["sha256"], "kimi_candidate_digest_mismatch")
    check(verifier.pe_architecture(path) == arch, "kimi_candidate_wrong_architecture")


def inspect_candidate(context, verifier):
    arch = context.architecture
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[TARGETS[arch]]
    verifier.check(contract["key"] == AGENT and target["status"] == "pending",
                   "kimi_windows_contract_changed")
    candidate = target["candidate"]
    base = f"https://code.kimi.com/kimi-code/binaries/{VERSION}/kimi-code-win32-{arch}"
    verifier.check(candidate["version"] == VERSION and candidate["args"] == ["acp"]
                   and candidate["exe"]["url"] == base + ".exe"
                   and candidate["zstd"]["url"] == base + ".zst",
                   "kimi_candidate_contract_changed")
    local_exe = os.getenv(CANDIDATE_EXE_ENV)
    if local_exe:
        verify_exe(verifier, Path(local_exe), candidate["exe"], arch)
    context._report["kimi_candidate"] = {
        "version": VERSION, "architecture": arch,
        "exe_sha256": candidate["exe"]["sha256"],
        "zstd_sha256": candidate["zstd"]["sha256"],
        "local_exe_verified": bool(local_exe),
    }


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def verify_gateway_gates(context, check):
    install = json.loads(context.request(INSTALL))
    check(install["supported"] is False and install["commands"] == [],
          "kimi_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", NO_ARTIFACT, "kimi_install_not_rejected")
    default = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(default["command"] == "" and not default.get("args") and installed[AGENT] is False,
          "kimi_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected), "kimi_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "kimi-fixture/kimi-windows"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"kimi_{source}_not_rejected", {"agent": AGENT, "selection": selection})


def run(context):
    verifier = sys.modules[type(context).__module__]
    inspect_candidate(context, verifier)
    verify_gateway_gates(context, verifier.check)
    raise verifier.Failure(BLOCKER)
