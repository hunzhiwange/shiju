#!/usr/bin/env python3
"""Build the source-pinned, exec-locked graph worker; never adopt a host index.

Called serially by the AionRS release recipe with an isolated build cache. This is a build tool,
not a production subprocess launcher or a session-supplied contract loader.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.request import urlopen
sys.path.insert(0, str(Path(__file__).resolve().parent))
from prepare_graph_grammars import prepare as prepare_grammars
from build_linux_common import (
    toolchain, dependencies, reject_ambient_config, reject_build_paths, require_private_build_stage,
)

HERE = Path(__file__).resolve().parent


def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(65536), b""):
            value.update(block)
    return value.hexdigest()


def tree_digest(root):
    value = hashlib.sha256()
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            raise ValueError("Graph source contains a link")
        if path.is_file():
            value.update(path.relative_to(root).as_posix().encode() + b"\0")
            value.update(bytes.fromhex(digest(path)))
    return value.hexdigest()


def prepare(output, target):
    contract = json.loads((HERE / "linux-rustcodegraph.json").read_text())
    output.mkdir(mode=0o700, parents=True, exist_ok=False)
    archive = output / "source.tar.gz"
    with urlopen(contract["source_url"], timeout=60) as source, archive.open("xb") as destination:
        remaining = 64 * 1024 * 1024
        while block := source.read(min(65536, remaining + 1)):
            remaining -= len(block)
            if remaining < 0:
                raise ValueError("Oversized graph archive")
            destination.write(block)
    if digest(archive) != contract["source_sha256"]:
        raise ValueError("Graph source digest mismatch")
    source = output / ("rustcodegraph-" + contract["source_revision"])
    with tarfile.open(archive) as package:
        size = 0
        for member in package:
            path = Path(member.name)
            if (path.is_absolute() or ".." in path.parts or not path.parts
                    or path.parts[0] != source.name or not (member.isfile() or member.isdir())):
                raise ValueError("Unsafe graph source member")
            size += member.size
            if size > 256 * 1024 * 1024:
                raise ValueError("Oversized graph source")
            extracted = output / path
            if member.isdir():
                extracted.mkdir(mode=0o700, parents=True, exist_ok=True)
            else:
                extracted.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                with package.extractfile(member) as reader, extracted.open("xb") as writer:
                    shutil.copyfileobj(reader, writer)
                extracted.chmod(0o600)
    if digest(source / "Cargo.lock") != contract["lock_sha256"]:
        raise ValueError("Graph lockfile mismatch")
    patch = HERE / "linux-rustcodegraph.patch"
    if digest(patch) != contract["patch_sha256"]:
        raise ValueError("Graph patch mismatch")
    subprocess.run(["/usr/bin/patch", "--batch", "--forward", "--fuzz=0", "-p1", "-i", str(patch)],
                   cwd=source, stdin=subprocess.DEVNULL, check=True)
    if digest(source / "Cargo.lock") != contract["patched_lock_sha256"]:
        raise ValueError("Patched graph lockfile mismatch")
    if tree_digest(source) != contract["patched_tree_sha256"]:
        raise ValueError("Graph patched source tree mismatch")
    prepare_grammars(source, output / "grammar-tools", target, contract)
    receipt = {**contract, "prepared_tree_sha256": tree_digest(source)}
    if receipt["prepared_tree_sha256"] != contract["prepared_tree_sha256"]:
        raise ValueError("Graph prepared source tree mismatch")
    return source, receipt


def build(output, target, *, scratch_parent=None):
    if platform.system() != "Linux" or f"{platform.machine()}-unknown-linux-gnu" != target:
        raise ValueError("Graph worker requires its native GNU Linux host")
    if target not in json.loads((HERE / "linux-rustcodegraph.json").read_text())["targets"]:
        raise ValueError("Unreviewed graph target")
    destination = output
    if os.path.lexists(destination):
        raise FileExistsError(destination)
    if scratch_parent is None:
        destination.parent.mkdir(parents=True, exist_ok=True)
        scratch_parent = Path("/tmp")
    else:
        require_private_build_stage(scratch_parent)
        if destination.parent != scratch_parent:
            raise ValueError("Managed graph output must stay in its private build stage")
    with tempfile.TemporaryDirectory(prefix="shiju-graph-build-", dir=scratch_parent) as stage:
        stage = Path(stage)
        output = stage / "runtime"
        output.mkdir(mode=0o700)
        source, receipt = prepare(stage / "prepared", target)
        reject_ambient_config(source)
        cargo, env, compiler = toolchain(target, stage / "build")
        subprocess.run([str(cargo), "build", "--locked", "-j", "1", "--release",
                        "--target", target, "--bin", "rustcodegraph"], cwd=source,
                       env=env, stdin=subprocess.DEVNULL, check=True)
        binary = Path(env["CARGO_TARGET_DIR"]) / target / "release/rustcodegraph"
        with binary.open("rb") as stream:
            header = stream.read(20)
        machine = {"x86_64-unknown-linux-gnu": 62, "aarch64-unknown-linux-gnu": 183}[target]
        if (header[:7] != b"\x7fELF\x02\x01\x01" or len(header) != 20
                or int.from_bytes(header[16:18], "little") not in (2, 3)
                or int.from_bytes(header[18:20], "little") != machine):
            raise ValueError("Graph output ABI mismatch")
        reject_build_paths(binary, stage)
        shutil.copyfile(binary, output / "rustcodegraph")
        (output / "rustcodegraph").chmod(0o700)
        linkage = dependencies(output / "rustcodegraph", output, env)
        shutil.copyfile(source / "LICENSE", output / "rustcodegraph.LICENSE")
        receipt.update(target=target, compiler=compiler, linkage=linkage,
                       sha256=digest(output / "rustcodegraph"))
        (output / "rustcodegraph-receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
        for name in ("rustcodegraph.LICENSE", "rustcodegraph-receipt.json"):
            (output / name).chmod(0o600)
        # Atomic on the installer's filesystem, even when /tmp is another mount.
        with tempfile.TemporaryDirectory(prefix=".graph-publish-", dir=destination.parent) as publish:
            staged = Path(publish) / "runtime"
            shutil.copytree(output, staged)
            staged.rename(destination)
    return receipt


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--output", required=True, type=Path)
    cli.add_argument("--target", required=True, choices=("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"))
    args = cli.parse_args()
    build(args.output.absolute(), args.target)


if __name__ == "__main__":
    main()
