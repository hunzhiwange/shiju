"""Assemble fixed official components in the gateway's private Windows stage."""

import hashlib
from pathlib import PurePosixPath
import shutil
import urllib.parse

from windows_tar import extract


def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            value.update(block)
    return value.hexdigest()


def install(contract, assets, runtime, opener, copy_download, apply_patch=None):
    # Rust validates paths, disjoint components and their exact output union
    # before launching this installer with -I inside its owner-only DACL stage.
    if contract.get("archive_format") != "components" or not contract.get("components"):
        raise RuntimeError("Invalid Windows ACP component recipe")
    if contract.get("package") == "pi-acp":
        from windows_pi_components import runtime_directory
        runtime = runtime_directory(runtime)
    outputs = {}
    for component in contract["components"]:
        for name, item in component["files"].items():
            path = f"{component['prefix']}/{name}" if component.get("prefix") else name
            if path in outputs:
                raise RuntimeError("Duplicate Windows ACP component output")
            outputs[path] = item["sha256"]
    original = contract.get("original", {})
    patch_hash = contract.get("patch_sha256")
    if bool(original) != bool(patch_hash) or (original and (
            apply_patch is None or not original.keys() <= contract["files"].keys())):
        raise RuntimeError("Invalid Windows ACP component patch recipe")
    if outputs != contract["files"] | original:
        raise RuntimeError("Windows ACP component outputs differ from the reviewed tree")
    runtime.mkdir()
    for index, component in enumerate(contract["components"]):
        parsed = urllib.parse.urlsplit(component["url"])
        if (parsed.scheme != "https" or not parsed.hostname or parsed.username is not None
                or parsed.fragment):
            raise RuntimeError("Windows ACP components require a fixed HTTPS source")
        archive = assets / f"component-{index}"
        with opener.open(component["url"], timeout=30) as response, archive.open("xb") as output:
            copy_download(response, output, component["size"])
        if archive.stat().st_size != component["size"] or digest(archive) != component["sha256"]:
            raise RuntimeError("Windows ACP component download identity mismatch")
        if component["format"] == "raw":
            if len(component["files"]) != 1 or component.get("prefix"):
                raise RuntimeError("Invalid raw Windows ACP component")
            name, = component["files"]
            destination = runtime / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            with archive.open("rb") as source, destination.open("xb") as output:
                shutil.copyfileobj(source, output)
            base = runtime
        elif component["format"] == "npm_tgz":
            base = runtime / component["prefix"]
            base.mkdir(parents=True, exist_ok=True)
            if contract.get("package") == "pi-acp":
                from windows_pi_components import extract as extract_pi
                extract_pi(archive, base, component["files"], "package", component["unpacked_size"])
            else:
                extract(archive, base, component["files"], "package", component["unpacked_size"])
        else:
            raise RuntimeError("Unknown Windows ACP component format")
        for name, expected in component["files"].items():
            file = base / name
            if file.stat().st_size != expected["size"] or digest(file) != expected["sha256"]:
                raise RuntimeError("Windows ACP component member identity mismatch")
        archive.unlink()
    directories = {str(parent) for name in outputs for parent in PurePosixPath(name).parents
                   if str(parent) != "."}
    seen = set()
    for path in runtime.rglob("*"):
        relative = path.relative_to(runtime).as_posix()
        attributes = getattr(path.lstat(), "st_file_attributes", 0)
        if path.is_symlink() or attributes & 0x400:
            raise RuntimeError("Redirected Windows ACP component path")
        if path.is_dir():
            if relative not in directories:
                raise RuntimeError("Unreviewed Windows ACP component directory")
        elif not path.is_file() or relative not in outputs or digest(path) != outputs[relative]:
            raise RuntimeError("Unreviewed Windows ACP component file")
        else:
            seen.add(relative)
    if seen != outputs.keys():
        raise RuntimeError("Incomplete Windows ACP component tree")
    if patch_hash:
        patch = assets / "reviewed.patch"
        if digest(patch) != patch_hash:
            raise RuntimeError("Windows ACP component patch checksum mismatch")
        apply_patch(runtime, patch, original)
        actual = {path.relative_to(runtime).as_posix(): digest(path)
                  for path in runtime.rglob("*") if path.is_file()}
        if actual != contract["files"]:
            raise RuntimeError("Windows ACP patched component tree mismatch")
