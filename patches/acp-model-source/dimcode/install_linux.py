"""Stage DimCode's pinned GNU/Linux ACP executable for atomic publication."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from apply import apply, sha256


def install(runtime, architecture):
    contract = json.loads(Path(__file__).with_name("linux-artifacts.json").read_text())
    target = contract["targets"][architecture]
    archive = runtime.parent / "dimcode.tgz"
    subprocess.run(
        ["/usr/bin/curl", "--disable", "--fail", "--silent", "--show-error", "--location",
         "--proto", "=https", "--proto-redir", "=https", "--retry", "2", "--max-time", "120",
         "--output", str(archive), target["artifact_url"]],
        stdin=subprocess.DEVNULL, check=True,
    )
    if sha256(archive) != target["archive_sha256"]:
        raise RuntimeError("DimCode fixed archive checksum mismatch")

    native = runtime.parent / "dimcode-native"
    with tarfile.open(archive, "r:gz") as package:
        members = [member for member in package if member.name == contract["archive_member"]]
        if len(members) != 1 or not members[0].isfile():
            raise RuntimeError("Unexpected DimCode fixed archive layout")
        with package.extractfile(members[0]) as source, native.open("xb") as output:
            shutil.copyfileobj(source, output)

    runtime.mkdir(mode=0o700)
    apply(native, runtime / contract["bin"], architecture)


if __name__ == "__main__":
    install(Path(sys.argv[1]), sys.argv[2])
