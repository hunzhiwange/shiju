"""Check Cortex Code's supplier archive and production Windows launch gates."""

import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tarfile
from urllib.error import HTTPError

AGENT = "cortex-code"
VERSION = "1.2.46+175654.6f8561fd271f"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = f"/acp-model-source/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
PE_MACHINES = {"x64": 0x8664, "arm64": 0xAA64}
DEEP_BLOCKER = "cortex_code_windows_isolated_model_mcp_relays_unavailable"


def reject(context, check, route, method, message, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == message,
                  category)
    else:
        check(False, category)


def check_entry(check, payload, size, architecture, expected_digest):
    # TAR streaming cannot seek backwards. Hash the header and skipped bytes as
    # they are consumed, keeping memory bounded even for a distant PE header.
    digest = hashlib.sha256()

    def read(length):
        data = payload.read(length)
        digest.update(data)
        return data

    dos = read(64)
    check(len(dos) == 64 and dos[:2] == b"MZ", "cortex_code_candidate_invalid_pe")
    offset, = struct.unpack_from("<I", dos, 60)
    check(64 <= offset <= size - 26, "cortex_code_candidate_invalid_pe")
    remaining = offset - 64
    while remaining:
        block = read(min(remaining, 1024 * 1024))
        check(bool(block), "cortex_code_candidate_invalid_pe")
        remaining -= len(block)
    header = read(26)
    check(len(header) == 26 and header[:4] == b"PE\0\0",
          "cortex_code_candidate_invalid_pe")
    machine, = struct.unpack_from("<H", header, 4)
    optional_size, flags, magic = struct.unpack_from("<HHH", header, 20)
    check(optional_size >= 112 and offset + 24 + optional_size <= size
          and flags & 0x2002 == 2 and magic == 0x20B,
          "cortex_code_candidate_invalid_pe")
    check(machine == PE_MACHINES[architecture], "cortex_code_candidate_wrong_architecture")
    while read(1024 * 1024):
        pass
    check(digest.hexdigest() == expected_digest, "cortex_code_candidate_entry_digest_mismatch")


def check_archive(verifier, path, candidate, architecture):
    check = verifier.check
    check(path.is_absolute() and path.is_file() and not verifier.linked(path)
          and path.resolve() == path,
          "cortex_code_candidate_not_regular_file")
    version = candidate["archive_root"] + "/cortex-version.txt"
    entry = candidate["archive_root"] + "/cortex.exe"
    with path.open("rb") as archive:
        check(os.fstat(archive.fileno()).st_size == candidate["size"],
              "cortex_code_candidate_size_mismatch")
        digest = hashlib.sha256()
        for block in iter(lambda: archive.read(1024 * 1024), b""):
            digest.update(block)
        check(digest.hexdigest() == candidate["archive_sha256"],
              "cortex_code_candidate_digest_mismatch")
        archive.seek(0)
        seen = set()
        with tarfile.open(fileobj=archive, mode="r|gz") as bundle:
            for member in bundle:
                if member.name not in (version, entry):
                    continue
                check(member.name not in seen and member.type in (tarfile.REGTYPE, tarfile.AREGTYPE)
                      and not member.issparse(), "cortex_code_candidate_member_invalid")
                seen.add(member.name)
                with bundle.extractfile(member) as payload:
                    if member.name == version:
                        check(member.size <= 64 and payload.read().strip() == VERSION.encode("ascii"),
                              "cortex_code_candidate_version_mismatch")
                    else:
                        check_entry(check, payload, member.size, architecture,
                                    candidate["entry_sha256"])
    check(seen == {version, entry}, "cortex_code_candidate_member_missing")


def verify_installed_tree(verifier, runtime, target, architecture):
    check = verifier.check
    expected = target['files']
    directories = set(target.get('archive_empty_directories', []))
    for name in (*expected, *directories):
        directories.update(parent.as_posix() for parent in Path(name).parents
                           if parent != Path('.'))
    seen_files = set()
    seen_directories = set()
    pending = [runtime]
    while pending:
        directory = pending.pop()
        check(directory.is_dir() and not verifier.linked(directory),
              'cortex_code_installed_directory_redirected')
        for path in directory.iterdir():
            name = path.relative_to(runtime).as_posix()
            check(not verifier.linked(path), 'cortex_code_installed_path_redirected')
            if path.is_dir():
                check(name in directories, 'cortex_code_installed_extra_directory')
                seen_directories.add(name)
                pending.append(path)
            else:
                check(path.is_file() and name in expected,
                      'cortex_code_installed_extra_file')
                check(verifier.sha256(path) == expected[name], 'cortex_code_installed_digest_mismatch')
                seen_files.add(name)
    check(seen_files == expected.keys() and seen_directories == directories,
          'cortex_code_installed_tree_incomplete')
    entry = runtime / target['bin']
    check(verifier.pe_architecture(entry) == architecture, 'cortex_code_installed_wrong_architecture')
    return entry


def install_runtime(context, verifier, target):
    check = verifier.check
    arch = {'x64': 'x86_64', 'arm64': 'aarch64'}[context.architecture]
    config = context.env.get('VIBEWINDOW_CONFIG_DIR')
    config_root = Path(config) if config else Path(context.env['LOCALAPPDATA']) / 'shiju'
    runtime = config_root / 'acp-runtime/windows' / f'{AGENT}-{VERSION}-{arch}'
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          'cortex_code_install_root_not_clean_private')
    instructions = json.loads(context.request(INSTALL))
    check(instructions['supported'] is True and instructions['commands'] == [],
          'cortex_code_managed_install_not_advertised')

    def discovery(entry=None):
        spec = json.loads(context.request(DEFAULTS))[AGENT]
        installed = json.loads(context.request(INSTALLED))[AGENT]
        if entry is None:
            check(installed is False and spec['command'] == '' and not spec.get('args'),
                  'cortex_code_unreviewed_runtime_discovered')
        else:
            command = Path(spec['command'])
            check(installed is True and command.is_absolute() and command.resolve() == entry.resolve()
                  and spec['args'] == ['acp', 'serve'], 'cortex_code_gateway_entry_mismatch')

    def install():
        return json.loads(verifier.http_body(context.url, INSTALL + '?report=true', context.token,
                                             method='POST', timeout=610))

    discovery()
    report = install()
    check(report['success'] is True and '发布托管运行时' in report['steps'],
          'cortex_code_cold_install_failed')
    entry = verify_installed_tree(verifier, runtime, target, context.architecture)
    discovery(entry)
    report = install()
    check(report['success'] is True and '发布托管运行时' not in report['steps'],
          'cortex_code_install_not_idempotent')
    context._report['cortex_code_install'] = {
        'version': VERSION, 'architecture': context.architecture,
        'archive_sha256': target['archive_sha256'], 'files': len(target['files']),
        'materialized_links': len(target['archive_links']),
    }
    return entry


def run(context):
    # The executable verifier owns Failure when invoked as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/cortex-code.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    target = contract[{"x64": "x86_64", "arm64": "aarch64"}[context.architecture]]
    candidate = target["candidate"]
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and candidate["version"] == target['version'] == VERSION
          and target['cli_local'] is False and target['session_model'] is False,
          "cortex_code_contract_changed")
    evidence = {"architecture": context.architecture, "version": VERSION, "archive_checked": False}
    context._report["cortex_code_candidate"] = evidence
    archive = os.environ.get("SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE")
    if archive:
        check_archive(verifier, Path(archive), candidate, context.architecture)
        evidence.update(archive_checked=True, archive_sha256=candidate["archive_sha256"],
                        entry_sha256=candidate["entry_sha256"],
                        pe_machine=hex(PE_MACHINES[context.architecture]))

    install_runtime(context, verifier, target)
    options = json.loads(context.request(SOURCES))
    sources = options["model_source_capabilities"]
    check(options["connected"] is False and len(sources) == 2
          and {row["source"] for row in sources} == {"cli_local", "session_model"}
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "cortex_code_unreviewed_model_source_advertised")
    check(options.get("verified_cli_release") is None and options.get("verified_platform") is None,
          "cortex_code_unverified_release_advertised")

    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in ("cli_local", "session_model"):
        selection = {"source": source}
        if source == "session_model":
            selection["model"] = "cortex-fixture/cortex-windows"
        reject(context, check, route, "PUT", NO_MODEL_SOURCE, f"cortex_code_{source}_not_rejected",
               {"agent": AGENT, "selection": selection})

    check(False, DEEP_BLOCKER)
