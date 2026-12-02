"""Build the reviewed OpenCode 1.19.5 GNU/Linux ELF from a fixed native npm package.

Fixed-length edits change only embedded JavaScript. Padding preserves Bun
module offsets. The output is published after
both the source and the complete patched artifact match the review manifest.
"""

import argparse
import base64
import hashlib
import hmac
import json
import mmap
import os
from pathlib import Path
import platform
import shutil
import tarfile
import tempfile


def digest(file):
    file.seek(0)
    sha256 = hashlib.sha256()
    for chunk in iter(lambda: file.read(1024 * 1024), b""):
        sha256.update(chunk)
    return sha256.hexdigest()


def apply(source, output, review):
    if source.resolve(strict=True) == output.resolve():
        raise ValueError("OpenCode output must be separate from the native package")

    with tempfile.NamedTemporaryFile(dir=output.parent, prefix=".opencode-") as artifact:
        with source.open("rb") as original:
            shutil.copyfileobj(original, artifact)
        artifact.flush()
        if digest(artifact) != review["original_sha256"]:
            raise ValueError("OpenCode original executable checksum mismatch")

        with mmap.mmap(artifact.fileno(), 0) as binary:
            previous_end = 0
            for edit in review["edits"]:
                start = edit["offset"]
                before, after = edit["before"].encode(), edit["after"].encode()
                end = start + len(before)
                if (start < previous_end or end > len(binary)
                        or binary[start:end] != before or len(after) > len(before)):
                    raise ValueError("OpenCode reviewed Linux source anchor mismatch")
                binary[start:end] = after.ljust(len(before))
                previous_end = end
            binary.flush()
        if digest(artifact) != review["patched_sha256"]:
            raise ValueError("OpenCode reviewed Linux executable checksum mismatch")

        os.fchmod(artifact.fileno(), 0o755)
        # Keep the temporary file automatically cleaned up on validation failure.
        os.link(artifact.name, output)


def apply_archive(archive, output, review):
    sha512 = hashlib.sha512()
    with archive.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            sha512.update(chunk)
    integrity = b"sha512-" + base64.b64encode(sha512.digest())
    if not hmac.compare_digest(integrity, review["integrity"].encode("ascii")):
        raise ValueError("OpenCode npm archive integrity mismatch")

    with tempfile.TemporaryDirectory(dir=archive.parent) as directory:
        binary = Path(directory) / "opencode"
        with tarfile.open(archive, "r:gz") as package:
            entries = [entry for entry in package if entry.name == "package/bin/opencode"]
            if len(entries) != 1 or not entries[0].isfile():
                raise ValueError("Invalid OpenCode npm archive executable")
            with package.extractfile(entries[0]) as source, binary.open("xb") as native:
                shutil.copyfileobj(source, native)
        output.parent.mkdir(parents=True, mode=0o700)
        apply(binary, output, review)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", action="store_true", help="verify and read a native npm tarball")
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    target = {"x86_64": "x64", "aarch64": "arm64"}.get(platform.machine())
    if platform.system() != "Linux" or target is None:
        parser.error("OpenCode requires Linux GNU x64 or ARM64")
    contract = json.loads(Path(__file__).with_name("linux.json").read_text())
    review = contract["targets"][target]
    if args.archive:
        apply_archive(args.source, args.output, review)
    else:
        apply(args.source, args.output, review)


if __name__ == "__main__":
    main()
