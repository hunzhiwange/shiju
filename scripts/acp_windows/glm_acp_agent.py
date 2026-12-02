"""Exercise the GLM compatibility installer and launch gates on a private gateway."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from urllib.error import HTTPError

AGENT = "glm-acp-agent"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = ("cli_local", "session_model")
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"


def load_identity(context, verifier):
    check = verifier.check
    root = verifier.ROOT
    contracts = root / "crates/libs/acp-agent-registry/src/managed_runtime"
    base = json.loads((contracts / "contracts.json").read_text(encoding="utf-8"))[AGENT]
    windows = json.loads((contracts / "windows/glm-acp-agent.json").read_text(encoding="utf-8"))
    target = windows[{"x64": "x86_64", "arm64": "aarch64"}[context.architecture]]
    identity = target["npm"]
    check(windows["key"] == AGENT and target["status"] == "glm_compat"
          and identity["version"] == base["version"] == "1.17.1"
          and identity["runtime_revision"] == 3
          and identity["archive_url"] == f"https://registry.npmjs.org/{AGENT}/-/{AGENT}-1.17.1.tgz"
          and identity["integrity"] == base["integrity"]
          and identity["entry"] == base["bin"] == "dist/index.js"
          and identity["entry_sha256"] == base["files"][base["bin"]],
          "glm_contract_identity_mismatch")
    patch = root / "patches/acp-model-source/glm-acp-agent/glm-acp-agent-1.17.1-skills.patch"
    digest = hashlib.sha256(patch.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
    check(digest == identity["patch_sha256"] == base["patch_sha256"], "glm_patch_digest_mismatch")
    archive = os.environ.get("SHIJU_ACP_WINDOWS_GLM_ARCHIVE")
    if archive:
        path = Path(archive)
        check(path.is_absolute() and path.is_file() and not verifier.linked(path)
              and path.stat().st_size == identity["archive_size"]
              and verifier.sha256(path) == identity["archive_sha256"], "glm_archive_digest_mismatch")
    context._report["glm"] = {
        "version": identity["version"], "runtime_revision": identity["runtime_revision"],
        "patch_sha256": digest, "entry_sha256": identity["entry_sha256"],
        "local_archive_checked": bool(archive), "checks": [],
    }
    return identity, base["files"]


def discovery(context, check, entry=None):
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    if entry is None:
        check(spec["command"] == "", "glm_unverified_entry_advertised")
    else:
        check(Path(spec["command"]).is_absolute() and Path(spec["command"]).resolve() == entry.resolve(),
              "glm_direct_js_entry_missing")
    check(not spec.get("args") and installed.get(AGENT) is (entry is not None),
          "glm_install_discovery_mismatch")
    status = {"status": "supported"} if entry else {"status": "unsupported", "reason": "unsupported_cli"}
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    actual = options["model_source_capabilities"]
    check(len(actual) == len(SOURCES) and all({"source": source, **status} in actual for source in SOURCES),
          "glm_model_source_capabilities_mismatch")


def reject_missing_source(context, check):
    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        try:
            context.request(route, {"agent": AGENT, "selection": {"source": source}}, method="PUT")
        except HTTPError as error:
            with error:
                check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                      "glm_missing_model_source_rejection_mismatch")
        else:
            check(False, "glm_missing_model_source_accepted")


def diagnose(context, check, name, command, expected, args=()):
    result = context.request(f"/desktop/acp-diagnostic/glm-{name}",
                             {"command": str(command), "args": list(args), "env": {}})
    check(json.loads(result) == expected, f"glm_{name}_diagnostic_mismatch")


def reject_redirected_entry(context, verifier, entry):
    check = verifier.check
    directory = entry.parent
    target = directory.with_name("dist-acceptance-target")
    check(not target.exists(), "glm_reparse_fixture_exists")
    powershell = Path(context.env["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    directory.rename(target)
    try:
        command = (
            "$ErrorActionPreference = 'Stop'; "
            "New-Item -ItemType Junction -Path $env:GLM_TEST_LINK -Target $env:GLM_TEST_TARGET | Out-Null"
        )
        result = subprocess.run([str(powershell), "-NoProfile", "-NonInteractive", "-Command", command],
                                env={**context.env, "GLM_TEST_LINK": str(directory),
                                     "GLM_TEST_TARGET": str(target)},
                                capture_output=True, timeout=10)
        check(result.returncode == 0 and verifier.linked(directory) and entry.is_file(),
              "glm_reparse_fixture_creation_failed")
        discovery(context, check)
        diagnose(context, check, "redirected", entry, "startup_failed")
    finally:
        if directory.exists() and verifier.linked(directory):
            directory.rmdir()
        target.rename(directory)


def run(context):
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    identity, files = load_identity(context, verifier)
    checks = context._report["glm"]["checks"]
    local = Path(context.env["LOCALAPPDATA"])
    config = Path(context.env.get("VIBEWINDOW_CONFIG_DIR", local / "shiju"))
    revision = f"{AGENT}-{identity['version']}-model-source-v{identity['runtime_revision']}"
    runtime = config / "acp-runtime" / revision
    package = runtime / "node_modules" / AGENT
    entry = package / identity["entry"]
    check(config.resolve().is_relative_to(context.root.resolve()), "glm_install_outside_private_root")
    check(not runtime.exists(), "glm_cold_install_not_empty")

    discovery(context, check)
    reject_missing_source(context, check)
    checks.append("cold_missing")
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "glm_compat_installer_missing")

    def install(category):
        report = verifier.http_body(context.url, INSTALL + "?report=true", context.token,
                                    method="POST", timeout=150)
        check(json.loads(report)["success"] is True, category)

    install("glm_cold_install_failed")
    for name, expected in files.items():
        path = package / name
        check(path.is_file() and not verifier.linked(path)
              and path.resolve() == context.root.resolve() / path.relative_to(context.root)
              and verifier.sha256(path) == expected,
              "glm_installed_file_mismatch")
    discovery(context, check, entry)
    diagnose(context, check, "connect", entry, "authentication_required")
    checks.append("cold_install_and_initialize")

    install("glm_idempotent_install_failed")
    discovery(context, check, entry)
    checks.append("idempotent_install")
    diagnose(context, check, "legacy_argv", entry, "startup_failed", ["-y", AGENT + "@1.17.1"])
    shim = runtime / "node_modules/.bin/glm-acp-agent.cmd"
    check(shim.is_file(), "glm_npm_shim_fixture_missing")
    diagnose(context, check, "npm_shim", shim, "startup_failed")
    checks.append("shim_and_argv_refused")

    original = entry.read_bytes()
    try:
        entry.write_bytes(original + b"\n// Windows acceptance digest fixture\n")
        discovery(context, check)
        diagnose(context, check, "tampered", entry, "startup_failed")
    finally:
        entry.write_bytes(original)
    discovery(context, check, entry)
    checks.append("tamper_refused_and_restored")
    reject_redirected_entry(context, verifier, entry)
    discovery(context, check, entry)
    checks.append("reparse_refused_and_restored")

    # A successful diagnostic proves initialize only. The deep verifier also
    # requires live Node process identity and model/tool correlation per turn.
    check(False, "glm_gateway_deep_evidence_incomplete")
