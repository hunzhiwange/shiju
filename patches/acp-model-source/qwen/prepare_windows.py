#!/usr/bin/env python3
"""Prepare the fixed x64 Qwen tree without executing Node or supplier code."""
import argparse
import difflib
import hashlib
import io
import importlib.util
import json
from pathlib import Path
import stat
import zipfile

ROOT = Path(__file__).resolve().parents[3]
CONTRACT = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def prepare(archive_path, output, architecture="x86_64", archives=None):
    manifest = json.loads(CONTRACT.read_text(encoding="utf-8"))
    if architecture not in ("x86_64", "aarch64"):
        raise ValueError("Unsupported Qwen Windows architecture")
    target = manifest[architecture]
    recipe_path = Path(__file__).with_name("patch.json")
    recipe_bytes = recipe_path.read_bytes()
    recipe = json.loads(recipe_bytes)
    candidate = target["candidate"]
    if sha256(recipe_bytes) != candidate["patch"]["sha256"]:
        raise ValueError("Qwen patch recipe differs from the reviewed candidate")
    archive_bytes = archive_path.read_bytes()
    if (len(archive_bytes), sha256(archive_bytes)) != (
        target["archive_size"], target["archive_sha256"]
    ):
        raise ValueError("Qwen ZIP differs from the fixed upstream source")
    inputs = target["files"] | target.get("original", {})
    components = target.get("archive_components", [])
    if components and archives is None:
        raise ValueError("Qwen ARM64 preparation requires the fixed archive directory")
    component_paths = {path for component in components for path in component["members"].values()}
    primary_inputs = {path: value for path, value in inputs.items() if path not in component_paths}
    output.mkdir(mode=0o700)
    runtime = output / "runtime"
    runtime.mkdir(mode=0o700)
    with zipfile.ZipFile(io.BytesIO(archive_bytes)) as archive:
        members = {}
        for member in archive.infolist():
            if member.filename not in primary_inputs:
                continue
            if (member.filename in members or member.is_dir()
                    or stat.S_IFMT(member.external_attr >> 16) not in (0, stat.S_IFREG)):
                raise ValueError("Qwen ZIP has a duplicate or nonregular input")
            members[member.filename] = member
        if members.keys() != primary_inputs.keys():
            raise ValueError("Qwen ZIP is missing the reviewed dependency closure")
        for name, member in members.items():
            if (not name or any(part in ("", ".", "..") for part in name.split("/"))
                    or "\\" in name or ":" in name or name.startswith("/")):
                raise ValueError("Unsafe Qwen archive path")
            data = archive.read(member)
            if sha256(data) != inputs[name]:
                raise ValueError("Qwen input checksum mismatch: " + name)
            path = runtime / name
            path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            path.write_bytes(data)
    if components:
        helper = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows_archive_components.py"
        spec = importlib.util.spec_from_file_location("qwen_windows_archive_components", helper)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        for component in components:
            module.extract_component(archives / component["archive_url"].rsplit("/", 1)[-1],
                                     runtime, component, inputs)
    patch = []
    original = {}
    for row in recipe["files"]:
        name = "qwen-code/lib/" + row["path"]
        path = runtime / name
        before = path.read_bytes()
        if sha256(before) != row["sha256"]:
            raise ValueError("Qwen patch input checksum mismatch")
        after = before.decode("utf-8")
        for old, new in row["replacements"]:
            if after.count(old) != 1:
                raise ValueError("Qwen patch context mismatch")
            after = after.replace(old, new)
        data = after.encode("utf-8")
        if sha256(data) != candidate["patch"]["reference_outputs"][row["path"]]:
            raise ValueError("Qwen patch output checksum mismatch")
        patch.extend(difflib.unified_diff(
            before.decode("utf-8").splitlines(keepends=True), after.splitlines(keepends=True),
            fromfile="a/" + name, tofile="b/" + name, n=1,
        ))
        original[name] = row["sha256"]
        target["files"][name] = sha256(data)
        path.write_bytes(data)
    patch_bytes = "".join(patch).encode("utf-8")
    target["patch_sha256"] = sha256(patch_bytes)
    target["original"] = original
    (output / "reviewed.patch").write_bytes(patch_bytes)
    (output / "contract.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    fingerprint = hashlib.sha256()
    for name, digest in sorted(target["files"].items()):
        fingerprint.update(name.encode("utf-8") + b"\0" + bytes.fromhex(digest))
    receipt = {
        "architecture": architecture, "version": target["version"],
        "archive_url": target["archive_url"], "archive_sha256": target["archive_sha256"],
        "patch_sha256": target["patch_sha256"], "files": len(target["files"]),
        "permission_fingerprint": fingerprint.hexdigest(),
        "supplier_processes_executed": 0,
    }
    (output / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--architecture", choices=("x86_64", "aarch64"), default="x86_64")
    parser.add_argument("--archives", type=Path,
                        help="directory containing the fixed additional upstream archives")
    args = parser.parse_args()
    print(json.dumps(prepare(args.archive.resolve(strict=True), args.output.absolute(),
                             args.architecture, args.archives), indent=2))
