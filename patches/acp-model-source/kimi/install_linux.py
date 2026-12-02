"""Install the official pinned Kimi binary in the private Linux staging directory."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def install(stage, arch, runtime_name):
    manifest = json.loads((stage / "linux.json").read_text())
    target = manifest["targets"][arch]
    archive = stage / target["archive"]
    subprocess.run(
        ["/usr/bin/curl", "--disable", "--fail", "--silent", "--show-error",
         "--location", "--proto", "=https", "--proto-redir", "=https",
         "--retry", "2", "--max-time", "240", "--output", str(archive),
         manifest["base_url"] + target["archive"]],
        stdin=subprocess.DEVNULL, check=True,
    )
    if sha256(archive) != target["archive_sha256"]:
        raise ValueError("Kimi archive checksum mismatch")
    runtime = stage / runtime_name
    runtime.mkdir(mode=0o700)
    executable = runtime / "kimi"
    with executable.open("xb") as stream:
        subprocess.run(["/usr/bin/zstd", "--decompress", "--stdout", "--", str(archive)],
                       stdin=subprocess.DEVNULL, stdout=stream, timeout=120, check=True)
    if sha256(executable) != target["sha256"]:
        raise ValueError("Kimi executable checksum mismatch")
    executable.chmod(0o700)


if __name__ == "__main__":
    try:
        install(Path(__file__).resolve().parent, sys.argv[1], sys.argv[2])
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"Kimi Linux installation failed: {error}")
