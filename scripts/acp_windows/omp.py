"""Verify the Windows OMP candidate and production gateway's closed gates."""

import json
import os
from pathlib import Path
import shutil
import sys
from urllib.error import HTTPError

AGENT = "omp"
VERSION = "18.22.0"
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/omp.json"
INSTALL = "/desktop/acp-install/omp"
UNAVAILABLE = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")
DIAGNOSTIC_STATUSES = (
    "connected", "authentication_required", "startup_failed", "handshake_failed",
    "timed_out", "cancelled",
)


def check_candidate(verifier, path, artifact, architecture):
    check = verifier.check
    check(path.is_absolute() and path.suffix.casefold() == ".exe" and path.is_file()
          and not verifier.linked(path) and path.resolve(strict=True) == path,
          "omp_candidate_not_regular_file")
    check(path.stat().st_size == artifact["size"], "omp_candidate_size_mismatch")
    check(verifier.pe_architecture(path) == architecture, "omp_candidate_architecture_mismatch")
    check(verifier.sha256(path) == artifact["sha256"], "omp_candidate_digest_mismatch")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def check_gateway_gates(context, check, evidence):
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == []
          and instructions.get("unavailable_reason") == UNAVAILABLE,
          "omp_unreviewed_install_advertised")
    require_rejection(context, check, INSTALL, "POST", UNAVAILABLE, "omp_install_not_rejected")
    evidence["install_rejected"] = True

    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))[AGENT]
    check(installed is False and spec["command"] == "" and not spec.get("args"),
          "omp_unreviewed_launch_advertised")
    options = json.loads(context.request("/acp-model-source/omp"))
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in SOURCES]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected),
          "omp_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "omp_unreviewed_identity_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    rejected = evidence["rejected_sources"] = []
    for source in SOURCES:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "omp-fixture/selected-model"
        require_rejection(context, check, route, "PUT", NO_MODEL_SOURCE,
                          f"omp_{source}_not_rejected", {"agent": AGENT, "selection": selection})
        rejected.append(source)


def check_stock_entry(context, verifier, path, candidate, evidence):
    check = verifier.check
    private = context.root / "OMP stock"
    state = private / "agent"
    state.mkdir(parents=True)
    entry = private / "omp.exe"
    shutil.copyfile(path, entry)
    check_candidate(verifier, entry, candidate, context.architecture)

    overrides = {
        "PI_CODING_AGENT_DIR": str(state),
        "PATH": str(Path(context.env["SystemRoot"]) / "System32"),
    }
    log = private / "version.log"
    stock = evidence["stock"] = {"version_process": {}}
    with verifier.native_process([str(entry), "--version"], context.workspace,
                                 {**context.env, **overrides}, log,
                                 stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "omp_stock_process_wrong_architecture")
        stock["version_process"]["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "omp_stock_version_failed")
    check(log.read_text(encoding="utf-8", errors="replace").strip() == f"omp/{VERSION}",
          "omp_stock_version_mismatch")
    check(stock["version_process"].get("remaining_processes") == 0,
          "omp_stock_version_cleanup_unverified")

    status = json.loads(context.request("/desktop/acp-diagnostic/omp-stock-windows", {
        "command": str(entry), "args": ["acp", "--no-extensions", "--no-lsp", "--offline"],
        "env": overrides,
    }))
    stock["initialize"] = status if status in DIAGNOSTIC_STATUSES else "unexpected"
    check(stock["initialize"] in ("connected", "authentication_required"),
          "omp_stock_initialize_failed")


def run(context):
    # The CLI runs as __main__. Use the verifier that owns the report's Failure type.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    contract = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    target = contract[arch]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION, "omp_contract_changed")

    local = os.environ.get("SHIJU_ACP_WINDOWS_OMP_CANDIDATE")
    stock = os.environ.get("SHIJU_ACP_WINDOWS_OMP_STOCK")
    check(stock in (None, "1") and (stock is None or local), "omp_stock_input_invalid")
    evidence = context._report["omp"] = {"candidate_checked": False}
    if local:
        path = Path(local)
        check_candidate(verifier, path, candidate, context.architecture)
        evidence.update(candidate_checked=True, version=VERSION, sha256=candidate["sha256"])

    check_gateway_gates(context, check, evidence)
    if stock:
        check_stock_entry(context, verifier, path, candidate, evidence)
    check(False, "omp_managed_raw_exe_install_unavailable")
