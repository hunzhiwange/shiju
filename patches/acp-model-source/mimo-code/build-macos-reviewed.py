#!/usr/bin/env python3
"""Assemble the production-reviewed MiMo inputs in a new private staging tree.

This builds the CLI only. It neither installs into the user's configuration nor
runs ACP, Cargo, model requests, or native acceptance.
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

ROOT = Path(__file__).resolve().parents[3]
REGISTRY = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
REVISION = "mimo-code-0.1.17-model-source-v1"
LOCK_SHA256 = "5d28aa8cb809436d83dfa503d3dd48ca299b835a23d2e91adf255c87136baa18"


def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            value.update(block)
    return value.hexdigest()


def verify_receipt(runtime, contract):
    receipt = json.loads((runtime / "build-receipt.json").read_text())
    for field in ("version", "source_sha256", "patch_sha256"):
        if receipt.get(field) != contract[field]:
            raise ValueError(f"MiMo receipt mismatch: {field}")
    if receipt.get("sha256") != digest(runtime / "mimo"):
        raise ValueError("MiMo receipt executable mismatch")
    # Mach-O 64-bit little endian, CPU_TYPE_ARM64. Do not launch the artifact.
    with (runtime / "mimo").open("rb") as stream:
        if stream.read(8) != bytes.fromhex("cffaedfe0c000001"):
            raise ValueError("MiMo artifact is not native Darwin arm64")
    return receipt


def build(output):
    if (platform.system(), platform.machine()) != ("Darwin", "arm64") or os.geteuid() == 0:
        raise ValueError("MiMo build requires an unprivileged native Darwin arm64 host")
    output = output.absolute()
    parent = output.parent.resolve(strict=True)
    if parent == ROOT or ROOT in parent.parents:
        raise ValueError("MiMo staging must be outside the repository")
    contract = json.loads((REGISTRY / "contracts.json").read_text())["mimo-code"]
    if contract["version"] != "0.1.17":
        raise ValueError("MiMo reviewed version changed; review this builder")
    patch = Path(__file__).with_name("stdio-only.patch")
    if digest(patch) != contract["patch_sha256"]:
        raise ValueError("MiMo patch checksum mismatch")
    output = parent / output.name
    output.mkdir(mode=0o700)  # Refuse any existing path, including symlinks.
    assets = output / "inputs"
    (assets / "mimo-code").mkdir(parents=True, mode=0o700)
    (assets / "contracts.json").write_text(json.dumps({"mimo-code": contract}))
    shutil.copyfile(patch, assets / "mimo-code/stdio-only.patch")
    home = output / "build-home"
    home.mkdir(mode=0o700)
    runtime = output / "config/acp-runtime" / REVISION
    runtime.parent.mkdir(parents=True, mode=0o700)
    # Reuse the exact production source/patch/toolchain and locked install steps.
    subprocess.run([sys.executable, str(REGISTRY / "install.py"), str(assets),
                    str(runtime), "mimo-code"], check=True,
                   env={"PATH": "/usr/bin:/bin", "HOME": str(home), "CI": "true"},
                   stdin=subprocess.DEVNULL)
    source = assets / "mimo-code-source/XiaomiMiMo-MiMo-Code-3704f8d"
    for path, expected in ((assets / "mimo-code-source.tar.gz", contract["source_sha256"]),
                           (assets / "mimo-code-bun.tgz", contract["bun_sha256"]),
                           (source / "bun.lock", LOCK_SHA256)):
        if digest(path) != expected:
            raise ValueError(f"MiMo build input mismatch: {path.name}")
    receipt = verify_receipt(runtime, contract)
    receipt.update(bun_sha256=contract["bun_sha256"], lock_sha256=LOCK_SHA256,
                   host="aarch64-apple-darwin", native_acceptance=False)
    (runtime / "build-receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps({"runtime_root": str(output), "entry": str(runtime / "mimo"),
                      "sha256": receipt["sha256"], "native_acceptance": False}), flush=True)
    return runtime


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new directory outside the repository")
    build(parser.parse_args().output)
