"""Check the pinned Poolside candidate and the Windows gateway launch gates."""

import gzip
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import re
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "poolside"
VERSION = "1.0.16"
# Bound decompression before seeking to the next tar header or writing the PE.
MAX_ENTRY_SIZE = 256 * 1024 * 1024
INSTALL = f"/desktop/acp-install/{AGENT}"
STOCK_DIAGNOSTIC = "/desktop/acp-diagnostic/poolside-stock-windows"
STOCK_ARGS = ("acp", "--sandbox", "required")
DIAGNOSTIC_STATUSES = ("connected", "authentication_required", "startup_failed",
                       "handshake_failed", "timed_out", "cancelled")
CONSENT_REQUIRED = "Explicit acceptance of the current Poolside artifact EULA is required"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def check_candidate(context, verifier, path, candidate):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "poolside_candidate_not_regular_file")
    with path.open("rb") as stream:
        payload = stream.read(candidate["archive_size"] + 1)
    check(len(payload) == candidate["archive_size"] and hashlib.sha256(payload).hexdigest() == candidate["archive_sha256"],
          "poolside_candidate_archive_mismatch")
    entry = context.root / candidate["bin"]
    created = False
    try:
        unpacked_size = candidate["archive_unpacked_size"]
        check(0 < unpacked_size <= MAX_ENTRY_SIZE, "poolside_candidate_unpacked_size_invalid")
        with gzip.GzipFile(fileobj=BytesIO(payload)) as source:
            unpacked = source.read(unpacked_size + 1)
        check(len(unpacked) == unpacked_size, "poolside_candidate_unpacked_size_mismatch")
        with tarfile.open(fileobj=BytesIO(unpacked), mode="r:") as archive:
            member = archive.next()
            check(member is not None and member.isfile() and not member.issparse()
                  and member.name == entry.name and 0 < member.size <= MAX_ENTRY_SIZE
                  and member.size == candidate["bin_size"],
                  "poolside_candidate_archive_layout_mismatch")
            check(archive.next() is None, "poolside_candidate_archive_layout_mismatch")
            with archive.extractfile(member) as source, entry.open("xb") as destination:
                created = True
                remaining = member.size
                digest = hashlib.sha256()
                while remaining:
                    block = source.read(min(remaining, 1024 * 1024))
                    check(bool(block), "poolside_candidate_entry_truncated")
                    remaining -= len(block)
                    digest.update(block)
                    destination.write(block)
            check(digest.hexdigest() == candidate["files"][candidate["bin"]],
                  "poolside_candidate_entry_digest_mismatch")
        check(verifier.pe_architecture(entry) == context.architecture,
              "poolside_candidate_architecture_mismatch")
    except BaseException as error:
        # Remove only the file created by this attempt, including partial writes.
        # A pre-existing destination belongs to its caller and must be preserved.
        if created:
            entry.unlink()
        if isinstance(error, (tarfile.TarError, gzip.BadGzipFile, EOFError)):
            check(False, "poolside_candidate_archive_invalid")
        raise
    context._report["poolside_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "archive_sha256": candidate["archive_sha256"],
        "entry_sha256": candidate["files"][candidate["bin"]],
    }
    return entry


def check_stock_entry(context, verifier, entry):
    check = verifier.check
    env = {
        "XDG_CONFIG_HOME": str(context.root / "poolside-stock-config"),
        "PATH": str(Path(context.env["SystemRoot"]) / "System32"),
    }
    Path(env["XDG_CONFIG_HOME"]).mkdir()
    stock = context._report["poolside_stock"] = {"version_process": {}}
    log = context.root / "poolside-version.log"
    with verifier.native_process([str(entry), "--version"], context.workspace,
                                 {**context.env, **env}, log, stock["version_process"]) as (child, _):
        architecture = verifier.native_architecture(child.handle)
        check(architecture == context.architecture, "poolside_stock_process_wrong_architecture")
        stock["architecture"] = architecture
        check(child.wait(timeout=20) == 0, "poolside_stock_version_failed")
    check(stock["version_process"].get("remaining_processes") == 0,
          "poolside_stock_version_cleanup_unverified")
    version = log.read_text(encoding="utf-8", errors="replace").strip()
    check(re.fullmatch(r"(?:pool(?:-acp)? )?v?" + re.escape(VERSION), version) is not None,
          "poolside_stock_version_mismatch")
    stock["version"] = VERSION

    # The diagnostic starts no session, sends no prompt and does not authenticate.
    status = json.loads(context.request(STOCK_DIAGNOSTIC, {
        "command": str(entry), "args": list(STOCK_ARGS), "env": env,
    }))
    stock["initialize"] = status if status in DIAGNOSTIC_STATUSES else "unexpected"
    check(status in ("connected", "authentication_required"), "poolside_stock_initialize_failed")


def run(context):
    # Use the loaded verifier's Failure class when it is running as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT
                     / "crates/libs/acp-agent-registry/src/managed_runtime/windows/poolside.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    arch, release_arch = {"x64": ("x86_64", "amd64"), "arm64": ("aarch64", "arm64")}[context.architecture]
    target = contract[arch]
    candidate = {**target, "bin_size": {"x64": 50742672, "arm64": 46838160}[context.architecture]}
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and candidate["version"] == VERSION and candidate["bin"] == f"pool-windows-{release_arch}.exe",
          "poolside_candidate_contract_changed")
    local_archive = os.environ.get("SHIJU_ACP_WINDOWS_POOLSIDE_ARCHIVE")
    stock = os.environ.get("SHIJU_ACP_WINDOWS_POOLSIDE_STOCK")
    check(stock is None or (stock == "1" and local_archive), "poolside_stock_input_invalid")
    entry = check_candidate(context, verifier, Path(local_archive), candidate) if local_archive else None

    instructions = json.loads(context.request(INSTALL))
    expected_terms = {
        "agent": AGENT, "version": VERSION, "architecture": arch,
        "archive_sha256": candidate["archive_sha256"], "terms_url": "https://poolside.ai/eula",
    }
    check(instructions["supported"] is True and instructions["commands"] == []
          and instructions.get("terms") == expected_terms,
          "poolside_install_terms_mismatch")
    # Never manufacture an acceptance for the valid artifact. These requests must
    # stop before download, including the legacy report/cancellation entry shape.
    reject(context, check, INSTALL, "POST", CONSENT_REQUIRED, "poolside_missing_consent_not_rejected", {})
    reject(context, check, INSTALL + "?report=true&install_id=poolside-rejected", "POST",
           CONSENT_REQUIRED, "poolside_parallel_entry_missing_consent_not_rejected", {})
    reject(context, check, INSTALL, "POST", CONSENT_REQUIRED, "poolside_declined_consent_not_rejected",
           {"consent": {"accepted": False, "terms": expected_terms}})
    stale_terms = {**expected_terms, "version": "invalid-version"}
    reject(context, check, INSTALL, "POST", CONSENT_REQUIRED, "poolside_stale_consent_not_rejected",
           {"consent": {"accepted": True, "terms": stale_terms}})
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "poolside_rejected_install_changed_discovery")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = ("cli_local", "session_model")
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in sources]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected),
          "poolside_unreviewed_model_source_advertised")
    check("verified_cli_release" not in options and "verified_platform" not in options,
          "poolside_unverified_platform_metadata_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in sources:
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "poolside-fixture/poolside-windows"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE,
               f"poolside_{source}_selection_not_rejected",
               {"agent": AGENT, "selection": selection})

    if stock:
        check_stock_entry(context, verifier, entry)
    check(False, "poolside_windows_docker_host_isolation_unavailable")
