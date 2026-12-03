"""Prepare an offline Gemini ZIP candidate; never install, publish or enable it."""

import argparse
import json
from pathlib import Path, PureWindowsPath
import re
import shutil
import struct
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts"))
import verify_acp_windows as verifier
from acp_windows import gemini


def runtime_path(name):
    """Match the shared Node ZIP path contract, including npm scopes."""
    parent = ""
    parts = name.split("/")
    for index, part in enumerate(parts):
        component = part.removeprefix("@") if parent == "node_modules" and index < len(parts) - 1 else part
        if (not re.fullmatch(r"[A-Za-z0-9._-]+", component) or component.endswith(".")
                or component in (".", "..") or PureWindowsPath(component).is_reserved()
                or re.match(r"^(COM|LPT)[0-9](?:\.|$)", component, re.IGNORECASE)):
            return False
        parent = part
    return True


def verify_native_files(runtime, architecture):
    machine = gemini.TARGETS[architecture][1]
    checked = []
    for path in sorted(runtime.rglob("*")):
        if path.suffix.lower() not in (".exe", ".dll", ".node"):
            continue
        verifier.check(path.is_file() and not verifier.linked(path), "gemini_zip_native_file_invalid")
        with path.open("rb") as stream:
            dos = stream.read(64)
            verifier.check(len(dos) == 64 and dos[:2] == b"MZ", "gemini_zip_native_pe_invalid")
            offset = struct.unpack_from("<I", dos, 60)[0]
            verifier.check(offset >= 64, "gemini_zip_native_pe_invalid")
            stream.seek(offset)
            header = stream.read(26)
        verifier.check(len(header) == 26 and header[:4] == b"PE\0\0", "gemini_zip_native_pe_invalid")
        actual, = struct.unpack_from("<H", header, 4)
        size, flags, magic = struct.unpack_from("<HHH", header, 20)
        verifier.check(size >= 112 and flags & 2 and magic == 0x20b, "gemini_zip_native_pe_invalid")
        verifier.check(bool(flags & 0x2000) == (path.suffix.lower() != ".exe"),
                       "gemini_zip_native_pe_invalid")
        verifier.check(actual == machine, "gemini_zip_native_wrong_architecture")
        checked.append(path.relative_to(runtime).as_posix())
    return checked


def write_zip(runtime, output):
    files = {}
    aliases = {}
    for path in sorted(runtime.rglob("*")):
        name = path.relative_to(runtime).as_posix()
        verifier.check(not verifier.linked(path) and runtime_path(name), "gemini_zip_path_invalid")
        for index in range(1, len(path.relative_to(runtime).parts) + 1):
            spelling = "/".join(path.relative_to(runtime).parts[:index])
            verifier.check(aliases.setdefault(spelling.lower(), spelling) == spelling,
                           "gemini_zip_path_alias")
        if path.is_dir():
            continue
        verifier.check(path.is_file(), "gemini_zip_path_invalid")
        files[name] = verifier.sha256(path)
    verifier.check(bool(files), "gemini_zip_empty")
    with zipfile.ZipFile(output, "x", compression=zipfile.ZIP_STORED) as archive:
        for name in sorted(files):
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 0
            info.external_attr = 0x20
            # Stream large bundles while keeping metadata and compression deterministic.
            with (runtime / name).open("rb") as source, archive.open(info, "w") as target:
                shutil.copyfileobj(source, target)
    return files


def prepare(inputs, root, architecture, variant):
    """root must be a new owner-only directory; output is a review candidate only."""
    check = verifier.check
    check(variant in ("stock", "managed"), "gemini_zip_variant_invalid")
    check(inputs.is_absolute() and inputs.is_dir() and inputs.resolve() == inputs
          and not verifier.linked(inputs), "gemini_candidate_directory_invalid")
    check(root.is_absolute() and root.resolve() == root and root.is_dir()
          and not verifier.linked(root), "gemini_candidate_directory_invalid")
    candidate, patch = gemini.load_candidate(verifier, architecture)
    _, machine = gemini.TARGETS[architecture]
    stage = Path(tempfile.mkdtemp(prefix="gemini-prepare-", dir=root))
    try:
        runtime = stage / "runtime"
        runtime.mkdir()
        node = runtime / "node.exe"
        gemini.copy_candidate(verifier, inputs / "node.exe", node, candidate["node"]["size"])
        gemini.verify_node(verifier, node, candidate["node"], architecture)
        for name, artifact in sorted(candidate["npm"].items()):
            source = inputs / artifact["url"].rsplit("/", 1)[1]
            archive = stage / source.name
            gemini.copy_candidate(verifier, source, archive, artifact["size"])
            gemini.verify_npm(verifier, archive, artifact, machine,
                              destination=runtime / "node_modules" / name)
            archive.unlink()
        package = runtime / "node_modules" / gemini.CLI
        if variant == "managed":
            expected = candidate["history_patch"]["reference_outputs"]
            outputs = gemini.apply_reviewed_patch(check, {
                name: (package / name).read_bytes() for name in expected
            }, patch, expected)
            for name, payload in outputs.items():
                (package / name).write_bytes(payload)
        filename = f"gemini-{gemini.VERSION}-windows-{architecture}-{variant}.zip"
        bundle = stage / filename
        native_files = verify_native_files(runtime, architecture)
        files = write_zip(runtime, bundle)
        layout = candidate["packaging"]
        check(layout["bin"] in files and layout["script"] in files, "gemini_zip_entry_missing")
        artifact = {
            "layout": "standalone", "package": gemini.CLI,
            "version": f"{gemini.VERSION}-windows-{variant}-v1",
            "archive_format": "zip", "archive_sha256": verifier.sha256(bundle),
            "archive_size": bundle.stat().st_size,
            "bin": layout["bin"], "script": layout["script"], "args": candidate["args"],
            "files": files, "cli_local": False, "session_model": False,
        }
        receipt = {
            "status": "pending", "candidate_only": True, "architecture": architecture,
            "variant": variant, "artifact": artifact,
            "native_files": native_files,
            "source_node_sha256": candidate["node"]["sha256"],
            "source_npm_sha256": {name: item["sha256"] for name, item in candidate["npm"].items()},
            "applied_patch_sha256": candidate["history_patch"]["sha256"] if variant == "managed" else None,
            "missing_evidence": ["reviewed_release_url", "native_security", "native_acceptance",
                                 "managed_state_and_approval_gates"],
        }
        (stage / "candidate.json").write_text(json.dumps(receipt, indent=2, sort_keys=True) + "\n",
                                              encoding="utf-8")
        # Publish only to a new private candidate directory; never overwrite an older result.
        result = root / f"candidate-{architecture}-{variant}"
        result.mkdir()
        try:
            for name in (filename, "candidate.json"):
                shutil.copyfile(stage / name, result / name)
        except BaseException:
            shutil.rmtree(result)
            raise
        return result
    finally:
        shutil.rmtree(stage)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("inputs", type=Path, help="absolute directory of pinned Node and npm archives")
    cli.add_argument("parent", type=Path, help="existing parent for a new owner-only directory")
    cli.add_argument("--architecture", required=True, choices=gemini.TARGETS)
    cli.add_argument("--variant", required=True, choices=("stock", "managed"))
    args = cli.parse_args()
    verifier.check(verifier.host_architecture() == args.architecture, "gemini_prepare_requires_native_host")
    private = verifier.create_private_root(args.parent.absolute())
    try:
        result = prepare(args.inputs, private, args.architecture, args.variant)
    except BaseException:
        shutil.rmtree(private)
        raise
    print(result)
