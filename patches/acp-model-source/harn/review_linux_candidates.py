#!/usr/bin/env python3
"""Compare separately built Harn Linux bundles and print proposed file pins."""
import argparse
import json
import os
from pathlib import Path
import re
import stat
import struct

from build_linux import PATCHES, RECIPE_FIELDS, sha256


MACHINES = {
    "aarch64-unknown-linux-gnu": 183,
    "x86_64-unknown-linux-gnu": 62,
}
METADATA = {"LICENSE-APACHE", "LICENSE-MIT", "build-receipt.json"}


def inspect(root, contract):
    if root.is_symlink() or not root.is_dir() or stat.S_IMODE(root.stat().st_mode) != 0o700:
        raise ValueError("Harn review requires a real private bundle directory")
    expected = set(contract["files"]) | METADATA | {"harn-native"}
    if {path.name for path in root.iterdir()} != expected:
        raise ValueError("Unexpected Harn bundle members")
    files = {}
    for name in sorted(expected):
        path = root / name
        metadata = path.lstat()
        mode = 0o700 if name in ("harn", "harn-native") else 0o600
        if (
            not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1
            or metadata.st_uid != os.geteuid() or stat.S_IMODE(metadata.st_mode) != mode
        ):
            raise ValueError(f"Invalid Harn bundle file metadata for {name}")
        if name == "build-receipt.json" and metadata.st_size > 16384:
            raise ValueError("Oversized Harn build receipt")
        files[name] = sha256(path)
    if any(files[name] != digest for name, digest in contract["files"].items()):
        raise ValueError("Harn bundle differs from fixed launcher, pipeline or helper")
    receipt = json.loads((root / "build-receipt.json").read_bytes())
    if any(receipt.get(key) != contract[key] for key in RECIPE_FIELDS):
        raise ValueError("Harn bundle differs from the current fixed build recipe")
    toolchain = receipt.get("toolchain_sha256")
    if (
        not isinstance(toolchain, dict) or toolchain.keys() != {"cargo", "rustc"}
        or any(not isinstance(value, str) or not re.fullmatch(r"[a-f0-9]{64}", value)
               or value == "0" * 64 for value in toolchain.values())
    ):
        raise ValueError("Invalid Harn toolchain measurements")
    target = receipt.get("target")
    if target not in MACHINES or target not in contract["targets"]:
        raise ValueError("Unsupported Harn bundle target")
    with (root / "harn-native").open("rb") as engine:
        header = engine.read(64)
    if (
        len(header) != 64 or header[:7] != b"\x7fELF\x02\x01\x01"
        or struct.unpack_from("<HHI", header, 16) != (3, MACHINES[target], 1)
        or struct.unpack_from("<H", header, 52)[0] != 64
    ):
        raise ValueError("Unexpected Harn ELF type or architecture")
    if receipt.get("engine_sha256") != files["harn-native"]:
        raise ValueError("Harn receipt disagrees with measured engine bytes")
    return target, files


def review(first, second, contract):
    if first.is_symlink() or second.is_symlink():
        raise ValueError("Harn review forbids redirected bundle directories")
    first, second = first.resolve(strict=True), second.resolve(strict=True)
    if first.is_relative_to(second) or second.is_relative_to(first) or first.samefile(second):
        raise ValueError("Harn review requires two independent bundle directories")
    target, files = inspect(first, contract)
    if (target, files) != inspect(second, contract):
        raise ValueError("Independent Harn builds differ")
    # The caller supplies independent build and kernel evidence. This tool only
    # compares bytes and never edits the manifest or approves install/model use.
    return {
        "reviewed_engine_sha256": {target: files["harn-native"]},
        "reviewed_prebuilt_files": {target: {name: files[name] for name in sorted(METADATA)}},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--first", required=True, type=Path)
    parser.add_argument("--second", required=True, type=Path)
    args = parser.parse_args()
    contract = json.loads((PATCHES / "linux.json").read_text())
    print(json.dumps(review(args.first, args.second, contract), indent=2))
