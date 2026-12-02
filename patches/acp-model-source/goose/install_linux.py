"""Build the Goose Linux patched candidate for the isolated acceptance driver."""

import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import shutil
import subprocess
import sys
import tarfile
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[3]
CONTRACTS = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json"
PATCHES = ROOT / "docs/shiju/acp-model-source/evidence/goose"
LINUX_PATCH_SHA256 = "9a53c37e15cdf8eb9ee6b4b83dbe83ae273f47be400e988f5db1d4374947fb5d"

def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def install(stage, target):
    contract = json.loads(CONTRACTS.read_text())["goose"]
    version = contract["version"]
    if target not in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"):
        raise ValueError("Unsupported Goose Linux target")
    base_patch = PATCHES / "v1.57.0-model-lock-skill-coexistence.patch"
    linux_patch = Path(__file__).with_name("linux-session.patch").resolve()
    if (sha256(base_patch) != contract["patch_sha256"]
            or sha256(linux_patch) != LINUX_PATCH_SHA256):
        raise ValueError("Goose patch checksum mismatch")
    archive = stage / "goose.tar.gz"
    with urlopen(contract["source_url"], timeout=60) as source, archive.open("xb") as output:
        shutil.copyfileobj(source, output)
    if sha256(archive) != contract["source_sha256"]:
        raise ValueError("Goose source checksum mismatch")

    source_name = "goose-" + version.removeprefix("v")
    with tarfile.open(archive, "r:gz") as bundle:
        members = []
        for member in bundle.getmembers():
            path = PurePosixPath(member.name)
            if path.is_absolute() or ".." in path.parts or path.parts[:1] != (source_name,):
                raise ValueError("Unexpected Goose source archive path")
            # The upstream bin directory contains Hermit shims for developers.
            if member.issym() and path.parts[:2] == (source_name, "bin"):
                continue
            if not (member.isfile() or member.isdir()):
                raise ValueError("Unexpected Goose source archive type")
            members.append(member)
        bundle.extractall(stage, members=members)
    source = stage / source_name
    for patch in (base_patch, linux_patch):
        subprocess.run(["patch", "--batch", "--forward", "--fuzz=0", "-p1", "-i", str(patch)],
                       cwd=source, stdin=subprocess.DEVNULL, check=True)

    build = stage / "build"
    env = dict(os.environ, CARGO_BUILD_BUILD_DIR=str(build))
    subprocess.run(["cargo", "build", "--locked", "--jobs", "1", "--target", target,
                    "--target-dir", str(build), "-p", "goose-cli", "--bin", "goose",
                    "--no-default-features", "--features", "rustls-tls,bundled-mcp"],
                   cwd=source, env=env, stdin=subprocess.DEVNULL, check=True)
    entry = contract["bin"]
    runtime = stage / "runtime"
    runtime.mkdir(mode=0o700)
    executable = runtime / entry
    shutil.copyfile(build / target / "debug" / entry, executable)
    executable.chmod(0o700)
    receipt = runtime / "build-receipt.json"
    receipt.write_text(json.dumps({
        "version": version, "target": target, "entry": entry, "sha256": sha256(executable),
        "source_sha256": contract["source_sha256"], "patch_sha256": contract["patch_sha256"],
        "linux_patch_sha256": LINUX_PATCH_SHA256,
    }), encoding="utf-8")
    receipt.chmod(0o600)


if __name__ == "__main__":
    destination, = sys.argv[1:]
    if platform.system() != "Linux" or os.geteuid() == 0:
        raise SystemExit("Goose candidate requires a non-root Linux host")
    libc = os.confstr("CS_GNU_LIBC_VERSION")
    if not libc or not libc.startswith("glibc "):
        raise SystemExit("Goose candidate requires GNU libc")
    stage = Path(destination).resolve()
    stage.mkdir(parents=True, mode=0o700)
    install(stage, f"{platform.machine()}-unknown-linux-gnu")
