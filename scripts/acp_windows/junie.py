"""Verify Junie's pinned Windows installation and original ACP handshake."""

import json
from pathlib import Path
import re
import sys
from urllib.error import HTTPError

AGENT = "junie"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
SOURCES = f"/acp-model-source/{AGENT}"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
MODEL_SOURCES = ("cli_local", "session_model")
TARGETS = {"x64": "x86_64", "arm64": "aarch64"}
CONTRACT = "crates/libs/acp-agent-registry/src/managed_runtime/windows/junie.json"
DIAGNOSTIC = "/desktop/acp-diagnostic/junie-stock-windows"
DIAGNOSTIC_STATUSES = {
    "connected", "authentication_required", "startup_failed", "handshake_failed",
    "timed_out", "cancelled",
}


def check_model_gates(context, check):
    options = json.loads(context.request(SOURCES))
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(MODEL_SOURCES)
          and {row["source"] for row in capabilities} == set(MODEL_SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in capabilities), "junie_unreviewed_model_source_advertised")
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in MODEL_SOURCES:
        try:
            context.request(route, {"agent": AGENT, "selection": {"source": source}}, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.load(error).get("error") == NO_MODEL_SOURCE,
                      f"junie_{source}_not_rejected")
        else:
            check(False, f"junie_{source}_not_rejected")


def install(context, verifier):
    return json.loads(verifier.http_body(
        context.url, INSTALL + "?report=true", context.token, method="POST", timeout=320,
    ))


def installed(context):
    return json.loads(context.request(INSTALLED))[AGENT]


def check_tamper(context, verifier, path, digest, label):
    check = verifier.check
    check(path.is_file() and not verifier.linked(path) and verifier.sha256(path) == digest,
          f"junie_installed_{label}_mismatch")
    with path.open("r+b") as image:
        image.seek(-1, 2)
        offset = image.tell()
        original = image.read(1)
        try:
            image.seek(offset)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(installed(context) is False, f"junie_tampered_{label}_discovered")
            response = install(context, verifier)
            check(response["success"] is False
                  and response["message"] == "Windows ACP artifact checksum mismatch",
                  f"junie_tampered_{label}_install_not_rejected")
        finally:
            image.seek(offset)
            image.write(original)
    check(verifier.sha256(path) == digest and installed(context) is True,
          f"junie_tampered_{label}_not_restored")


def check_install(context, verifier, contract):
    check = verifier.check
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == []
          and not instructions.get("unavailable_reason"), "junie_install_unavailable")
    default = json.loads(context.request(DEFAULTS))[AGENT]
    check(default["command"] == "" and not default.get("args") and installed(context) is False,
          "junie_expected_cold_install")

    response = install(context, verifier)
    check(response["success"] is True and "发布托管运行时" in response["steps"],
          "junie_cold_install_failed")
    check(installed(context) is True, "junie_install_not_discovered")

    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    base = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    target = TARGETS[context.architecture]
    runtime = base / "acp-runtime" / "windows" / f"{AGENT}-{contract['version']}-{target}"
    check(runtime.resolve().is_relative_to(context.root.resolve()), "junie_install_not_private")
    entry, java = (runtime / contract[key] for key in ("bin", "engine"))
    default = json.loads(context.request(DEFAULTS))[AGENT]
    check(Path(default["command"]) == entry and default["args"] == contract["args"],
          "junie_gateway_entry_mismatch")
    for image in (entry, java):
        check(image.is_file() and not verifier.linked(image)
              and verifier.pe_architecture(image) == context.architecture
              and verifier.sha256(image) == contract["files"][image.relative_to(runtime).as_posix()],
              "junie_installed_native_identity_mismatch")

    response = install(context, verifier)
    check(response["success"] is True and "发布托管运行时" not in response["steps"],
          "junie_install_not_idempotent")

    # A changed JAR must invalidate discovery even when both executables still match.
    jar_name, = (name for name in contract["files"] if name.startswith("junie/app/")
                 and name.endswith(".jar"))
    digest = contract["files"][jar_name]
    # The launcher config selects the JAR/JRE, and the JVM is loaded by Java.
    # Neither dependency may be trusted just because both EXEs still match.
    tamper_paths = {
        "jar": jar_name,
        "launcher_config": "junie/app/junie.cfg",
        "jvm": "junie/runtime/bin/server/jvm.dll",
    }
    for label, name in tamper_paths.items():
        check_tamper(context, verifier, runtime / name, contract["files"][name], label)
    context._report["junie_install"] = {
        "architecture": context.architecture,
        "version": contract["version"],
        "archive_sha256": contract["archive_sha256"],
        "launcher_sha256": contract["files"][contract["bin"]],
        "java_sha256": contract["files"][contract["engine"]],
        "jar_sha256": digest,
        "cold_install": True,
        "idempotent": True,
        "tampered_jar_rejected": True,
        "tamper_checks": {
            label: {"sha256": contract["files"][name], "rejected": True, "restored": True}
            for label, name in tamper_paths.items()
        },
    }
    return entry


def check_stock_entry(context, verifier, entry, args):
    check = verifier.check
    report = context._report["junie_stock"] = {"version_process": {}}
    home = context.root / "junie-stock-home"
    home.mkdir()
    env = {
        "JUNIE_HOME": str(home),
        "PATH": str(Path(context.env["SystemRoot"]) / "System32"),
    }
    log = context.root / "junie-stock-version.log"
    flags = ["--skip-update-check", "--share-anonymous-statistics=false"]
    with verifier.native_process([str(entry), "--version", *flags], context.workspace,
                                 {**context.env, **env}, log, report["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        report["version_process"]["architecture"] = architecture
        check(architecture == context.architecture, "junie_stock_process_architecture_mismatch")
        check(child.wait(timeout=20) == 0, "junie_stock_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(r"(?<![\d.])4100\.5(?![\d.])", output) is not None, "junie_stock_version_mismatch")
    check(report["version_process"].get("remaining_processes") == 0, "junie_stock_cleanup_unverified")
    result = json.loads(context.request(DIAGNOSTIC, {
        "command": str(entry), "args": [*args, *flags], "env": env,
    }))
    report["initialize"] = (
        result if isinstance(result, str) and result in DIAGNOSTIC_STATUSES else "unexpected"
    )
    check(report["initialize"] in ("connected", "authentication_required"),
          "junie_stock_initialize_failed")


def run(context):
    # Use the verifier's failure type when it runs as __main__.
    verifier = sys.modules[type(context).__module__]
    manifest = json.loads((verifier.ROOT / CONTRACT).read_text(encoding="utf-8"))
    contract = manifest[TARGETS[context.architecture]]
    verifier.check(manifest["key"] == AGENT and contract["status"] == "reviewed"
                   and contract["args"] == ["--acp=true"], "junie_install_contract_mismatch")
    entry = check_install(context, verifier, contract)
    check_model_gates(context, verifier.check)
    check_stock_entry(context, verifier, entry, contract["args"])
    raise verifier.Failure("junie_windows_reviewed_isolation_bridge_missing")
