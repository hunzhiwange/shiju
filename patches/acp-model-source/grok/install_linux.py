"""Unpack the pinned Grok Build Linux npm binary without running package scripts."""

import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile


DECOMPRESS = """
const fs = require('node:fs');
const zlib = require('node:zlib');
const { pipeline } = require('node:stream/promises');
pipeline(fs.createReadStream(process.argv[1]), zlib.createBrotliDecompress(),
         fs.createWriteStream(process.argv[2], { flags: 'wx', mode: 0o700 }))
  .catch(() => { process.exitCode = 1; });
"""


def digest(path, algorithm):
    with path.open("rb") as file:
        result = hashlib.new(algorithm)
        for block in iter(lambda: file.read(65536), b""):
            result.update(block)
    return result


def extract_member(archive, name, output):
    with tarfile.open(archive, "r:gz") as package:
        members = [member for member in package if member.name == name]
        if len(members) != 1 or not members[0].isreg():
            raise ValueError("Invalid Grok Build npm member")
        with package.extractfile(members[0]) as data, output.open("xb") as target:
            for block in iter(lambda: data.read(65536), b""):
                target.write(block)


def verify_entry(path, architecture, expected):
    machine = {"x86_64": 62, "aarch64": 183}[architecture]
    with path.open("rb") as file:
        header = file.read(20)
    if (header[:7] != b"\x7fELF\x02\x01\x01" or len(header) != 20
            or int.from_bytes(header[18:20], "little") != machine
            or digest(path, "sha256").hexdigest() != expected):
        raise ValueError("Unexpected Grok Build Linux artifact")


def install(stage, architecture):
    manifest = json.loads((stage / "linux-artifacts.json").read_text())
    target = manifest["targets"][architecture]
    archive = stage / "grok.tgz"
    subprocess.run(["/usr/bin/curl", "--disable", "--fail", "--silent", "--show-error",
                    "--location", "--proto", "=https", "--proto-redir", "=https",
                    "--retry", "2", "--max-time", "240", "--output", str(archive), target["url"]],
                   check=True)
    integrity = base64.b64encode(digest(archive, "sha512").digest()).decode("ascii")
    if target["integrity"] != "sha512-" + integrity:
        raise ValueError("Grok Build npm archive integrity mismatch")
    compressed = stage / "grok.br"
    extract_member(archive, manifest["archive_member"], compressed)
    runtime = stage / manifest["directory"]
    runtime.mkdir(mode=0o700)
    entry = runtime / manifest["bin"]
    entry.parent.mkdir(mode=0o700)
    env = {key: value for key, value in os.environ.items() if key not in ("NODE_OPTIONS", "NODE_PATH")}
    subprocess.run(["node", "-e", DECOMPRESS, str(compressed), str(entry)], env=env,
                   timeout=120, check=True)
    verify_entry(entry, architecture, target["sha256"])


if __name__ == "__main__":
    try:
        install(Path(__file__).resolve().parent, sys.argv[1])
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError):
        sys.exit("Grok Build Linux installation failed")
