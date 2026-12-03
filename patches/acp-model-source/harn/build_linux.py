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


def prepare(stage, contract, archive=None):
    """Materialize fixed build inputs without invoking Cargo or native executables."""
    for name, field in (("skills.patch", "patch_sha256"),
                        ("linux-unix-relay.patch", "unix_relay_patch_sha256")):
        verify(PATCHES / name, contract[field])
    if archive is None:
        archive = stage / "source.tar.gz"
        with urlopen(contract["source_url"], timeout=120) as response, archive.open("xb") as output:
            shutil.copyfileobj(response, output)
    verify(archive, contract["source_sha256"])
    source = stage / ("harn-" + contract["source_revision"])
    unpack(archive, stage, source.name)
    for name in ("skills.patch", "linux-unix-relay.patch"):
        subprocess.run(["patch", "--batch", "--forward", "--fuzz=0", "-p1", "-i", str(PATCHES / name)],
                       cwd=source, stdin=subprocess.DEVNULL, check=True)
    verify(source / "Cargo.lock", contract["cargo_lock_sha256"])
    receipt = {key: contract[key] for key in ("version", "source_revision", "source_sha256",
               "patch_sha256", "unix_relay_patch_sha256", "cargo_lock_sha256", "rust_toolchain")}
    receipt.update(prepared_only=True, compiled=False, production_supported=False)
    (stage / "prepare-receipt.json").write_text(json.dumps(receipt) + "\n")
    return source


def build(destination, prepare_only=False, archive=None):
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
        source = prepare(stage, contract, archive)
        if prepare_only:
            # No version probe, Cargo, test, or engine execution on this path.
            stage.rename(destination)
            return
        revision = contract["source_revision"]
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
            (PATCHES / "shiju_stdio.py" if (PATCHES / "shiju_stdio.py").is_file()
             else PATCHES.parent / "cortex-code/mcp_bridge.py", "shiju_stdio.py"),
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
                   "patch_sha256", "launcher_patch_sha256", "unix_relay_patch_sha256",
                   "cargo_lock_sha256", "rust_toolchain")}
        receipt.update(target=target, engine_sha256=sha256(runtime / "harn-native"))
        (runtime / "build-receipt.json").write_text(json.dumps(receipt) + "\n")
        runtime.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--prepare-only", action="store_true", help="prepare fixed source without Cargo")
    parser.add_argument("--source-archive", type=Path, help="use a checksum-verified local source archive")
    options = parser.parse_args()
    build(options.destination, options.prepare_only, options.source_archive)
