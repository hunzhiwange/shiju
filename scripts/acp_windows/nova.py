"""Verify the fixed Nova npm candidate and the production Windows launch gates."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "nova"
VERSION = "1.1.65"
ARCHIVE_URL = f"https://registry.npmjs.org/@compass-ai/nova/-/nova-{VERSION}.tgz"
CANDIDATE_ENV = "SHIJU_ACP_WINDOWS_NOVA_ARCHIVE"
INSTALL = f"/desktop/acp-install/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
SOURCES = ("cli_local", "session_model")


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == reason,
                  category)
    else:
        check(False, category)


def check_candidate(verifier, path, candidate):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path),
          "nova_candidate_not_regular_file")
    check(path.stat().st_size == candidate["size"], "nova_candidate_size_mismatch")
    check(verifier.sha256(path) == candidate["archive_sha256"], "nova_candidate_digest_mismatch")
    expected = {
        f"package/{candidate['entry']}": candidate["entry_sha256"],
        "package/dist/cli.js": candidate["bundle_sha256"],
    }
    with tarfile.open(path, mode="r:gz") as archive:
        members = archive.getmembers()
        for name, expected_digest in expected.items():
            matches = [member for member in members if member.name == name]
            check(len(matches) == 1 and matches[0].isreg(), "nova_candidate_member_not_regular")
            digest = hashlib.sha256()
            with archive.extractfile(matches[0]) as source:
                for block in iter(lambda: source.read(1024 * 1024), b""):
                    digest.update(block)
            check(digest.hexdigest() == expected_digest, "nova_candidate_member_digest_mismatch")


def run(context):
    # Use the verifier's Failure class even when the CLI is running as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/nova.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    architecture = context.architecture
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[architecture]]
    candidate = target["candidate"]
    native_package = "@compass-ai/nova-win32-x64" if architecture == "x64" else None
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION and candidate["archive_url"] == ARCHIVE_URL
          and candidate["entry"] == "scripts/bin-wrapper.mjs"
          and candidate["wrapper_native_package"] == native_package,
          "nova_candidate_contract_changed")
    archive = os.environ.get(CANDIDATE_ENV)
    if archive:
        check_candidate(verifier, Path(archive), candidate)
        context._report["nova_candidate"] = {
            "version": VERSION,
            "archive_sha256": candidate["archive_sha256"],
            "entry_sha256": candidate["entry_sha256"],
            "bundle_sha256": candidate["bundle_sha256"],
        }

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "nova_unreviewed_install_advertised")
    check(instructions.get("unavailable_reason") == NO_ARTIFACT,
          "nova_install_capability_reason_mismatch")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "nova_install_not_rejected")

    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "nova_unreviewed_launch_advertised")
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(SOURCES)
          and {row["source"] for row in capabilities} == set(SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in capabilities), "nova_unreviewed_model_source_advertised")

    route = f"/session/{context.new_session()}/acp-model-source" + context.query
    for source in SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"nova_{source}_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})

    check(False, "nova_reviewed_windows_npm_runtime_unavailable")
