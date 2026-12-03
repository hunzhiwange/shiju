#!/usr/bin/env python3
"""Prepare the fixed, licensed Windows Stakpak candidate without invoking Cargo."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath, PureWindowsPath
import shutil
import subprocess
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(path, expected):
    if digest(path) != expected:
        raise ValueError("Stakpak candidate checksum mismatch: " + path.name)


def extract(archive, destination, root):
    # Inspect the whole archive before materializing any member, including
    # Windows aliases when preparation runs on a Unix host.
    with tarfile.open(archive, "r:gz") as bundle:
        names = {}
        members = bundle.getmembers()
        for member in members:
            path = PurePosixPath(member.name)
            if (not path.parts or path.parts[0] != root or path.is_absolute()
                    or member.name.rstrip("/") != str(path) or "\\" in member.name
                    or not (member.isfile() or member.isdir())
                    or any(part in (".", "..") or part.endswith((" ", "."))
                           or PureWindowsPath(part).is_reserved()
                           or any(ord(c) < 32 or c in '<>:"|?*' for c in part)
                           for part in path.parts)):
                raise ValueError("Unsafe Stakpak source archive member")
            key = str(path).casefold()
            if key in names:
                raise ValueError("Duplicate Stakpak source archive member")
            names[key] = member
        for key in names:
            for parent in PurePosixPath(key).parents:
                if str(parent) in names and not names[str(parent)].isdir():
                    raise ValueError("Stakpak source archive has a file as parent")
        for member in members:
            output = destination.joinpath(*PurePosixPath(member.name).parts)
            if member.isdir():
                output.mkdir(parents=True, exist_ok=True)
            else:
                output.parent.mkdir(parents=True, exist_ok=True)
                with bundle.extractfile(member) as source, output.open("xb") as target:
                    shutil.copyfileobj(source, target)


def apply(git, source, patch, *, pinned_zero_context=False):
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_CEILING_DIRECTORIES=str(source.parent))
    context = ("--unidiff-zero",) if pinned_zero_context else ()
    for options in (("--check",), ()):
        subprocess.run([git, "apply", *options, *context, "--", str(patch)], cwd=source,
                       env=env, stdin=subprocess.DEVNULL, check=True, timeout=30)


def apply_initialization(git, source):
    contract = json.loads((ASSETS / "windows-initialization.json").read_text(encoding="utf-8"))
    if contract["after"] != "windows-session-pipe.patch":
        raise ValueError("Stakpak private initialization requires the fixed session pipe")
    patch = ASSETS / "windows-initialization.patch"
    verify(patch, contract["patch_sha256"])
    for name, expected in contract["input_files"].items():
        verify(source / name, expected)
    apply(git, source, patch, pinned_zero_context=True)
    for name, expected in contract["output_files"].items():
        verify(source / name, expected)
    return contract


def prepare(archive, output):
    contract = json.loads((ASSETS / "windows-source.json").read_text(encoding="utf-8"))
    session_pipe = json.loads((ASSETS / "windows-session-pipe.json").read_text(encoding="utf-8"))
    patch = ASSETS / "windows-session-pipe.patch"
    if session_pipe["after"] not in contract["patches"]:
        raise ValueError("Stakpak model pipe requires the fixed source overlay")
    archive = archive.resolve(strict=True)
    output = output.absolute()
    if output.exists() or output.is_symlink():
        raise ValueError("Stakpak candidate output must not already exist")
    verify(archive, contract["source_sha256"])
    for name, expected in contract["patches"].items():
        verify(ASSETS / name, expected)
    verify(patch, session_pipe["patch_sha256"])
    git = shutil.which("git")
    if not git:
        raise ValueError("Stakpak source preparation requires Git")
    # Keep Git outside the caller's checkout; publish only a verified complete tree.
    with tempfile.TemporaryDirectory(prefix="shiju-stakpak-win-") as temporary:
        stage = Path(temporary)
        extract(archive, stage, contract["source_root"])
        source = stage / contract["source_root"]
        verify(source / "LICENSE", contract["license_sha256"])
        verify(source / "Cargo.lock", contract["upstream_lock_sha256"])
        verify(source / "rust-toolchain.toml", contract["toolchain_sha256"])
        for name in contract["patches"]:
            apply(git, source, ASSETS / name)
        for name, expected in contract["patched_files"].items():
            verify(source / name, expected)
        for name, expected in session_pipe["input_files"].items():
            verify(source / name, expected)
        apply(git, source, patch, pinned_zero_context=True)
        for name, expected in session_pipe["output_files"].items():
            verify(source / name, expected)
        initialization = apply_initialization(git, source)
        # No dependency resolution, Cargo, binary build, installation or support
        # advertising occurs here. A caller may build the pinned source later.
        receipt = {**contract, "session_pipe": session_pipe, "initialization": initialization, "prepared": True,
                   "built": False, "native_acceptance": False}
        output.parent.mkdir(parents=True, exist_ok=True)
        # copytree rejects a raced/preexisting destination and never merges trees.
        shutil.copytree(source, output)
        (output / "shiju-windows-candidate.json").write_text(
            json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-archive", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    result = prepare(args.source_archive, args.output)
    print(json.dumps({"prepared": True, "candidate_only": True,
                      "source": str(result), "built": False}))


if __name__ == "__main__":
    main()
