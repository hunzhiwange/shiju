#!/usr/bin/env python3
"""Build the fixed GNU Linux Harn candidate into a private evidence directory."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile
from urllib.request import urlopen


PATCHES = Path(__file__).resolve().parent


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify(path, digest):
    if sha256(path) != digest:
        raise ValueError(f"Harn checksum mismatch for {path.name}")


def unpack(archive, directory, revision):
    with tarfile.open(archive) as package:
        for member in package:
            path = Path(member.name)
            if path.is_absolute() or ".." in path.parts or not path.parts or path.parts[0] != revision:
                raise ValueError("Unexpected Harn source path")
            if member.issym():
                continue  # Upstream development aliases are unused during the build.
            output = directory / path
            if member.isdir():
                output.mkdir(parents=True, exist_ok=True)
            elif member.isfile():
                output.parent.mkdir(parents=True, exist_ok=True)
                with package.extractfile(member) as source, output.open("xb") as target:
                    shutil.copyfileobj(source, target)
                output.chmod(0o700 if member.mode & 0o111 else 0o600)
            else:
                raise ValueError("Unexpected Harn source entry type")


def build(destination):
    contract = json.loads((PATCHES / "linux.json").read_text())
    target = f"{platform.machine()}-unknown-linux-gnu"
    if (platform.system() != "Linux" or os.geteuid() == 0 or target not in contract["targets"]
            or not (os.confstr("CS_GNU_LIBC_VERSION") or "").startswith("glibc ")):
        raise ValueError("Harn candidate requires a non-root x86_64 or aarch64 GNU Linux host")
    destination = destination.absolute()
    if os.path.lexists(destination):
        raise FileExistsError(destination)
    skills = PATCHES / "skills.patch"
    launcher = PATCHES / "linux-launcher.patch"
    verify(skills, contract["patch_sha256"])
    verify(launcher, contract["launcher_patch_sha256"])
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".harn-build-", dir=destination.parent) as directory:
        stage = Path(directory)
        archive = stage / "source.tar.gz"
        with urlopen(contract["source_url"], timeout=120) as response, archive.open("xb") as output:
            shutil.copyfileobj(response, output)
        verify(archive, contract["source_sha256"])
        revision = contract["source_revision"]
        unpack(archive, stage, f"harn-{revision}")
        source = stage / f"harn-{revision}"
        subprocess.run(["patch", "--batch", "--forward", "-p1", "-i", str(skills)],
                       cwd=source, stdin=subprocess.DEVNULL, check=True)
        cargo_target = stage / "cargo-target"
        env = dict(os.environ, CARGO_TARGET_DIR=str(cargo_target),
                   CARGO_BUILD_BUILD_DIR=str(cargo_target), HARN_BUILD_REVISION=revision,
                   HARN_BUILD_FRESHNESS_ID="")
        subprocess.run(["cargo", "+" + contract["rust_toolchain"], "build", "--locked", "-j", "1",
                        "--target", target, "-p", "harn-cli", "--bin", "harn"],
                       cwd=source, env=env, stdin=subprocess.DEVNULL, check=True)
        runtime = stage / "runtime"
        runtime.mkdir(mode=0o700)
        for source_file, name in (
            (PATCHES / "launcher.py", "harn"),
            (PATCHES / "agent.harn", "agent.harn"),
            (PATCHES.parent / "cortex-code/mcp_bridge.py", "shiju_stdio.py"),
            (cargo_target / target / "debug/harn", "harn-native"),
            (source / "LICENSE-APACHE", "LICENSE-APACHE"),
            (source / "LICENSE-MIT", "LICENSE-MIT"),
        ):
            shutil.copyfile(source_file, runtime / name)
        subprocess.run(["patch", "--batch", "--forward", "-p1", "-i", str(launcher)],
                       cwd=runtime, stdin=subprocess.DEVNULL, check=True)
        for name, digest in contract["files"].items():
            verify(runtime / name, digest)
        for name in ("harn", "harn-native"):
            (runtime / name).chmod(0o700)
        receipt = {key: contract[key] for key in ("version", "source_revision", "source_sha256",
                   "patch_sha256", "launcher_patch_sha256", "rust_toolchain")}
        receipt.update(target=target, engine_sha256=sha256(runtime / "harn-native"))
        (runtime / "build-receipt.json").write_text(json.dumps(receipt) + "\n")
        runtime.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    build(parser.parse_args().destination)
