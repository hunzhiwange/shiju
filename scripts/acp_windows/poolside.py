"""Check the pinned Poolside candidate and the Windows gateway launch gates."""

import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "poolside"
VERSION = "1.0.16"
INSTALL = f"/desktop/acp-install/{AGENT}"
UNAVAILABLE = "当前 Windows 架构暂无受审 ACP 托管制品"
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
        payload = stream.read(candidate["size"] + 1)
    check(len(payload) == candidate["size"] and hashlib.sha256(payload).hexdigest() == candidate["sha256"],
          "poolside_candidate_archive_mismatch")
    entry = context.root / candidate["bin"]
    with tarfile.open(fileobj=BytesIO(payload), mode="r:gz") as archive:
        members = archive.getmembers()
        check(len(members) == 1 and members[0].isfile() and members[0].name == entry.name,
              "poolside_candidate_archive_layout_mismatch")
        with archive.extractfile(members[0]) as source, entry.open("xb") as destination:
            shutil.copyfileobj(source, destination)
    check(verifier.sha256(entry) == candidate["bin_sha256"],
          "poolside_candidate_entry_digest_mismatch")
    check(verifier.pe_architecture(entry) == context.architecture,
          "poolside_candidate_architecture_mismatch")
    context._report["poolside_candidate"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "archive_sha256": candidate["sha256"],
        "entry_sha256": candidate["bin_sha256"],
    }


def run(context):
    # Use the loaded verifier's Failure class when it is running as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT
                     / "crates/libs/acp-agent-registry/src/managed_runtime/windows/poolside.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    arch, release_arch = {"x64": ("x86_64", "amd64"), "arm64": ("aarch64", "arm64")}[context.architecture]
    target = contract[arch]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "pending"
          and candidate["version"] == VERSION and candidate["bin"] == f"pool-windows-{release_arch}.exe",
          "poolside_candidate_contract_changed")
    local_archive = os.environ.get("SHIJU_ACP_WINDOWS_POOLSIDE_ARCHIVE")
    if local_archive:
        check_candidate(context, verifier, Path(local_archive), candidate)

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "poolside_unreviewed_install_advertised")
    reject(context, check, INSTALL, "POST", UNAVAILABLE, "poolside_unreviewed_install_rejection")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(spec["command"] == "" and spec.get("args", []) == [] and installed.get(AGENT) is False,
          "poolside_unreviewed_launch_advertised")

    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = ("cli_local", "session_model")
    expected = [{"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in sources]
    actual = options["model_source_capabilities"]
    check(options["connected"] is False and len(actual) == len(expected)
          and all(item in actual for item in expected),
          "poolside_unreviewed_model_source_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in sources:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE,
               f"poolside_{source}_selection_not_rejected",
               {"agent": AGENT, "selection": {"source": source}})

    check(False, "poolside_managed_tar_gz_install_unavailable")
