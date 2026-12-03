#!/usr/bin/env python3
"""Prepare a pinned private OMP source overlay; never build, install or publish."""
import argparse
import base64
import hashlib
import json
from pathlib import Path, PureWindowsPath
import shutil
import struct
import sys
import tarfile
import tempfile
from urllib.request import urlopen

ASSETS = Path(__file__).resolve().parent
sys.path.insert(0, str(ASSETS.parents[2] / "scripts"))
import verify_acp_windows as verifier


def digest(path, expected):
    if verifier.sha256(path) != expected:
        raise ValueError("OMP source identity mismatch: " + path.name)


def download(url, path, *, sha256=None, integrity=None):
    if not url.startswith("https://"):
        raise ValueError("OMP sources require HTTPS")
    hasher = hashlib.sha256() if sha256 else hashlib.sha512()
    with urlopen(url, timeout=120) as response, path.open("xb") as output:
        if not response.url.startswith("https://"):
            raise ValueError("OMP source redirect requires HTTPS")
        total = 0
        for block in iter(lambda: response.read(1024 * 1024), b""):
            total += len(block)
            if total > 256 * 1024 * 1024:
                raise ValueError("OMP source exceeds download limit")
            hasher.update(block)
            output.write(block)
    actual = hasher.hexdigest() if sha256 else "sha512-" + base64.b64encode(hasher.digest()).decode()
    if actual != (sha256 or integrity):
        raise ValueError("OMP downloaded source identity mismatch")


def extract_source(archive_path, destination, root):
    with tarfile.open(archive_path) as archive:
        entries = archive.getmembers()
        seen = set()
        total = 0
        for entry in entries:
            path = PureWindowsPath(entry.name)
            folded = str(path).casefold()
            total += entry.size
            if (not path.parts or path.parts[0] != root or path.drive or path.is_absolute()
                    or "\\" in entry.name or ":" in entry.name or ".." in path.parts
                    or folded in seen or not (entry.isfile() or entry.isdir())
                    or any(part.endswith((".", " ")) or PureWindowsPath(part).is_reserved()
                           for part in path.parts)
                    or total > 1024 * 1024 * 1024):
                raise ValueError("Unexpected OMP source member")
            seen.add(folded)
        # No links, devices, absolute paths, ADS, aliases or traversals remain.
        archive.extractall(destination, members=entries)


def extract_files(archive_path, destination, files):
    with tarfile.open(archive_path) as archive:
        for name, relative in files.items():
            entries = [entry for entry in archive.getmembers() if entry.name == name]
            if len(entries) != 1 or not entries[0].isfile():
                raise ValueError("Unexpected OMP dependency member")
            target = destination / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.extractfile(entries[0]) as source, target.open("xb") as output:
                shutil.copyfileobj(source, output)


def addon_architecture(path):
    # Native Node addons are PE DLLs; the EXE-only shared verifier rejects DLLs.
    with path.open("rb") as stream:
        dos = stream.read(64)
        if len(dos) != 64 or dos[:2] != b"MZ":
            raise ValueError("Invalid OMP native PE")
        offset, = struct.unpack_from("<I", dos, 60)
        if offset < 64:
            raise ValueError("Invalid OMP native PE offset")
        stream.seek(offset)
        header = stream.read(26)
    if len(header) != 26 or header[:4] != b"PE\0\0":
        raise ValueError("Invalid OMP native PE header")
    machine, = struct.unpack_from("<H", header, 4)
    size, flags, magic = struct.unpack_from("<HHH", header, 20)
    if size < 112 or flags & 0x2002 != 0x2002 or magic != 0x20B:
        raise ValueError("OMP native dependency must be a PE32+ DLL")
    return verifier.MACHINES.get(machine)


def overlay(source, manifest):
    for name, expected in manifest["source_files"].items():
        digest(source / name, expected)
    for name, item in manifest["overlay"].items():
        digest(ASSETS / name, item["sha256"])
        target = source / item["destination"]
        if target.exists() or target.is_symlink():
            raise ValueError("OMP overlay cannot replace an existing source")
        shutil.copyfile(ASSETS / name, target)


def prepare(parent):
    architecture = verifier.host_architecture()
    import ctypes
    if ctypes.windll.shell32.IsUserAnAdmin():
        raise ValueError("OMP preparation requires a standard user")
    manifest = json.loads((ASSETS / "windows-source.json").read_text(encoding="utf-8"))
    target = manifest["targets"][architecture]
    root = verifier.create_private_root(parent)
    with tempfile.TemporaryDirectory(prefix="downloads-", dir=root) as temporary:
        downloads = Path(temporary)
        source_archive = downloads / "source.tgz"
        download(manifest["source_url"], source_archive, sha256=manifest["source_sha256"])
        extract_source(source_archive, root, manifest["source_root"])
        source = root / manifest["source_root"]
        overlay(source, manifest)
        for name in ("bun", "natives"):
            dependency = target[name]
            archive = downloads / (name + ".tgz")
            download(dependency["url"], archive, integrity=dependency["integrity"])
            extract_files(archive, root if name == "bun" else source, dependency["files"])
            for relative, expected in dependency.get("file_sha256", {}).items():
                digest((root if name == "bun" else source) / relative, expected)
        if verifier.pe_architecture(root / "bun.exe") != architecture:
            raise ValueError("OMP Bun architecture mismatch")
        for relative in target["natives"]["files"].values():
            if relative.endswith(".node") and addon_architecture(source / relative) != architecture:
                raise ValueError("OMP native dependency architecture mismatch")
        shutil.copyfile(source / "LICENSE", root / "LICENSE.omp")
        receipt = {key: manifest[key] for key in ("version", "source_commit", "source_sha256", "source_files", "overlay")}
        receipt.update(architecture=architecture, bun=target["bun"], natives=target["natives"],
                       candidate_only=True, built=False, cli_local=False, session_model=False)
        (root / "source-receipt.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    return root


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("parent", type=Path)
    print(prepare(parser.parse_args().parent.absolute()))
