"""Check the fixed Grok supplier image and Windows gateway launch gates."""

import json
import os
from pathlib import Path
import re
import sys
from urllib.error import HTTPError


AGENT = "grok"
VERSION = "1.0.77"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
DIAGNOSTIC = "/desktop/acp-diagnostic/grok-stock-windows"
SOURCES = ("cli_local", "session_model")
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
DIAGNOSTIC_STATUSES = {
    "connected", "authentication_required", "startup_failed",
    "handshake_failed", "timed_out", "cancelled",
}
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
FIRST_BLOCKER = "grok_windows_private_model_state_unavailable"


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.load(error).get("error") == reason, category)
    else:
        check(False, category)


def check_image(verifier, path, artifact, architecture):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "grok_candidate_not_regular_file")
    check(path.stat().st_size == artifact["archive_size"], "grok_candidate_size_mismatch")
    check(verifier.sha256(path) == artifact["archive_sha256"], "grok_candidate_digest_mismatch")
    check(verifier.pe_architecture(path) == architecture, "grok_candidate_architecture_mismatch")


def install(context, verifier):
    return json.loads(verifier.http_body(
        context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320,
    ))


def installed(context):
    return json.loads(context.request(INSTALLED))[AGENT]


def check_install(context, verifier, artifact):
    check = verifier.check
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "grok_install_unavailable")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args") and installed(context) is False,
          "grok_expected_cold_install")

    base = (Path(context.env["VIBEWINDOW_CONFIG_DIR"]) if context.env.get("VIBEWINDOW_CONFIG_DIR")
            else Path(context.env["LOCALAPPDATA"]) / "shiju")
    runtime = base / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{TARGETS[context.architecture]}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "grok_install_not_private_or_cold")
    result = install(context, verifier)
    check(result["success"] is True and "发布托管运行时" in result["steps"],
          "grok_cold_install_failed")

    entry = runtime / artifact["bin"]
    check(not verifier.linked(runtime) and entry.resolve().is_relative_to(context.root.resolve()),
          "grok_installed_path_not_private")
    check_image(verifier, entry, artifact, context.architecture)
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == artifact["args"] and installed(context) is True,
          "grok_installed_entry_mismatch")
    result = install(context, verifier)
    check(result["success"] is True and "发布托管运行时" not in result["steps"],
          "grok_install_not_idempotent")

    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(installed(context) is False, "grok_tampered_entry_discovered")
            result = install(context, verifier)
            check(result["success"] is False
                  and result["message"] == "Windows ACP artifact checksum mismatch",
                  "grok_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check_image(verifier, entry, artifact, context.architecture)
    check(installed(context) is True, "grok_fixture_not_restored")
    context._report["grok_install"] = {
        "architecture": context.architecture, "version": VERSION,
        "sha256": artifact["archive_sha256"], "cold_install": True,
        "idempotent": True, "tamper_rejected": True,
    }
    return entry


def check_stock_entry(context, verifier, entry, args):
    check = verifier.check
    home = context.root / "grok-stock-home"
    home.mkdir()
    env = {"GROK_HOME": str(home)}
    log = context.root / "grok-stock-version.log"
    stock = context._report["grok_stock"] = {"version_process": {}}
    with verifier.native_process([str(entry), "--version"], context.workspace,
                                 {**context.env, **env}, log, stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "grok_stock_process_wrong_architecture")
        stock["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "grok_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "grok_stock_version_cleanup_unverified")
    version = log.read_text(encoding="utf-8", errors="replace").strip()
    check(re.fullmatch(r"(?:grok )?1\.0\.77 \(50ca579fa996\)", version, re.IGNORECASE) is not None,
          "grok_stock_version_mismatch")
    stock["version"] = VERSION
    status = json.loads(context.request(DIAGNOSTIC, {
        "command": str(entry), "args": args, "env": env,
    }))
    stock["initialize"] = status if isinstance(status, str) and status in DIAGNOSTIC_STATUSES else "unexpected"
    check(stock["initialize"] in ("connected", "authentication_required"),
          "grok_stock_initialize_failed")


def check_signature(context, verifier, entry):
    """Ask Windows to validate trust before executing the pinned supplier PE."""
    check = verifier.check
    powershell = Path(context.env["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    check(powershell.is_absolute() and powershell.is_file(), "grok_signature_verifier_missing")
    script = r"""
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$signature = Get-AuthenticodeSignature -LiteralPath $env:SHIJU_GROK_SIGNATURE_TARGET
[ordered]@{
    status = $signature.Status.ToString()
    publisher = $(if ($signature.SignerCertificate) {
        $signature.SignerCertificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
    } else { '' })
    timestamped = ($null -ne $signature.TimeStamperCertificate)
} | ConvertTo-Json -Compress
"""
    log = context.root / "grok-signature.json"
    receipt = {}
    env = {**context.env, "SHIJU_GROK_SIGNATURE_TARGET": str(entry)}
    with verifier.native_process(
        [str(powershell), "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script],
        context.workspace, env, log, receipt,
    ) as (child, _):
        receipt["architecture"] = verifier.native_architecture(child.handle)
        check(child.wait(timeout=60) == 0, "grok_signature_verification_failed")
    check(receipt.get("remaining_processes") == 0, "grok_signature_cleanup_unverified")
    signature = json.loads(log.read_text(encoding="utf-8-sig"))
    check(isinstance(signature, dict) and signature.get("status") == "Valid",
          "grok_signature_not_trusted")
    check(signature.get("publisher") == "X Corp.", "grok_signature_publisher_mismatch")
    check(signature.get("timestamped") is True, "grok_signature_timestamp_missing")
    context._report["grok_signature"] = {**signature, "process": receipt}


def check_model_gates(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == len(SOURCES)
          and {row["source"] for row in sources} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "grok_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "grok_unverified_platform_metadata_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"grok_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    path = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/grok.json"
    contract = json.loads(path.read_text(encoding="utf-8"))
    artifact = contract[TARGETS[context.architecture]]
    check(contract["key"] == AGENT and artifact["status"] == "reviewed"
          and artifact["version"] == VERSION and artifact["archive_format"] == "pe"
          and artifact["bin"] == "grok.exe" and artifact["args"] == ["agent", "stdio"]
          and artifact["cli_local"] is False and artifact["session_model"] is False,
          "grok_contract_changed")
    image = os.environ.get("SHIJU_ACP_WINDOWS_GROK_EXE")
    if image:
        check_image(verifier, Path(image), artifact, context.architecture)

    entry = check_install(context, verifier, artifact)
    check_model_gates(context, check)
    check_signature(context, verifier, entry)
    check_stock_entry(context, verifier, entry, artifact["args"])
    check(False, FIRST_BLOCKER)
