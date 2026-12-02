"""Verify the Windows OMP installation and production gateway's model gates."""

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
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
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
    check(path.stat().st_size == artifact["archive_size"], "omp_candidate_size_mismatch")
    check(verifier.pe_architecture(path) == architecture, "omp_candidate_architecture_mismatch")
    check(verifier.sha256(path) == artifact["archive_sha256"], "omp_candidate_digest_mismatch")


def require_rejection(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def check_install(context, verifier, target, arch, evidence):
    check = verifier.check
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "omp_install_unavailable")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = base / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "omp_install_not_cold_or_private")

    def installed():
        return json.loads(context.request(INSTALLED))[AGENT]

    def install():
        return json.loads(verifier.http_body(
            context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320,
        ))

    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(installed() is False and spec["command"] == "" and not spec.get("args"),
          "omp_uninstalled_entry_discovered")
    response = install()
    check(response["success"] is True and "发布托管运行时" in response["steps"],
          "omp_cold_install_failed")

    entry = runtime / target["bin"]
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(not verifier.linked(runtime) and command.is_absolute()
          and command.resolve(strict=True) == entry and spec["args"] == target["args"],
          "omp_installed_entry_mismatch")
    check_candidate(verifier, entry, target, context.architecture)
    check(installed() is True, "omp_installed_entry_not_discovered")
    evidence["cold_install"] = True

    response = install()
    check(response["success"] is True and "发布托管运行时" not in response["steps"],
          "omp_install_not_idempotent")
    check_candidate(verifier, entry, target, context.architecture)
    evidence["idempotent"] = True
    with entry.open("r+b") as image:
        image.seek(-1, os.SEEK_END)
        original = image.read(1)
        image.seek(-1, os.SEEK_END)
        try:
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(installed() is False, "omp_tampered_install_discovered")
            response = install()
            check(response["success"] is False
                  and response["message"] == "Windows ACP artifact checksum mismatch",
                  "omp_tampered_install_not_rejected")
        finally:
            image.seek(-1, os.SEEK_END)
            image.write(original)
    check(installed() is True, "omp_restored_entry_not_discovered")
    check_candidate(verifier, entry, target, context.architecture)
    evidence["tamper_rejected"] = True
    return entry


def check_gateway_gates(context, check, evidence):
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
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["version"] == VERSION and target["archive_format"] == "pe"
          and target["bin"] == "omp.exe" and target["args"] == ["acp"]
          and target["files"] == {"omp.exe": target["archive_sha256"]}
          and target["cli_local"] is False and target["session_model"] is False,
          "omp_contract_changed")

    local = os.environ.get("SHIJU_ACP_WINDOWS_OMP_CANDIDATE")
    stock = os.environ.get("SHIJU_ACP_WINDOWS_OMP_STOCK")
    check(stock in (None, "1"), "omp_stock_input_invalid")
    evidence = context._report["omp"] = {
        "version": VERSION, "sha256": target["archive_sha256"], "candidate_checked": False,
    }
    if local:
        check_candidate(verifier, Path(local), target, context.architecture)
        evidence["candidate_checked"] = True

    entry = check_install(context, verifier, target, arch, evidence)
    check_gateway_gates(context, check, evidence)
    if stock:
        check_stock_entry(context, verifier, entry, target, evidence)
    check(False, "omp_reviewed_windows_isolation_missing")
