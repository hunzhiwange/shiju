"""Stage the stock or candidate GNU Linux Droid executable."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
from tempfile import TemporaryDirectory

MANIFEST = Path(__file__).with_name("linux.json")


def install(runtime: Path, *, original: bool = False) -> Path:
    manifest = json.loads(MANIFEST.read_text())
    arch = platform.machine()
    target = manifest["targets"].get(arch)
    if platform.system() != "Linux" or target is None or not os.confstr("CS_GNU_LIBC_VERSION"):
        raise RuntimeError("Droid has no reviewed executable for this Linux target")

    with TemporaryDirectory(prefix=".droid-download-", dir=runtime.parent) as directory:
        scratch = Path(directory)
        supplier = scratch / "droid-original"
        subprocess.run(
            [
                "/usr/bin/curl", "--disable", "--fail", "--silent", "--show-error",
                "--location", "--proto", "=https", "--proto-redir", "=https",
                "--max-filesize", str(target["source_size"]), "--max-time", "240",
                "--output", str(supplier), target["artifact_url"],
            ],
            check=True,
            stdin=subprocess.DEVNULL,
        )
        if supplier.stat().st_size != target["source_size"]:
            raise ValueError("Droid Linux supplier executable size mismatch")
        entry_source = supplier
        if original:
            with supplier.open("rb") as stream:
                digest = hashlib.sha256()
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
            if digest.hexdigest() != target["source_sha256"]:
                raise ValueError("Droid Linux supplier executable checksum mismatch")
            supplier.chmod(0o700)
        else:
            from apply import apply

            entry_source = scratch / manifest["bin"]
            apply(supplier, entry_source, arch)

        # The caller owns a staging parent on the same filesystem as the final runtime.
        runtime.mkdir(mode=0o700)
        entry = runtime / manifest["bin"]
        try:
            os.link(entry_source, entry)
        except OSError:
            runtime.rmdir()
            raise
        return entry


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path, help="A fresh directory inside an installer staging root")
    parser.add_argument("--original", action="store_true", help="Stage the official executable")
    args = parser.parse_args()
    install(args.runtime, original=args.original)
