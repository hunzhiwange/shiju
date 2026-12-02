"""Extract the fixed unmodified Cursor Linux runtime from a private staging archive."""

import hashlib
import json
from pathlib import Path
import shutil
import sys
import tarfile


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def native_files(contract):
    files = dict(contract["files"])
    del files["dist-package/session-model.cjs"]
    files.update({"dist-package/" + name: digest for name, digest in contract["original"].items()})
    return files


def install(archive, runtime, architecture):
    assets = Path(__file__).parent
    manifest = json.loads((assets / "linux-artifacts.json").read_text())
    contract = manifest["targets"][architecture]
    if contract["version"] != manifest["version"] or sha256(archive) != contract["archive_sha256"]:
        raise RuntimeError("Cursor Linux archive checksum or version mismatch")

    files = native_files(contract)
    found = set()
    runtime.mkdir(mode=0o700)
    with tarfile.open(archive, "r:gz") as package:
        for member in package:
            relative = Path(member.name)
            if (not relative.parts or relative.parts[0] != "dist-package"
                    or ".." in relative.parts or not (member.isfile() or member.isdir())):
                raise RuntimeError("Unsafe Cursor Linux archive entry")
            name = relative.as_posix()
            if name not in files:
                continue
            if not member.isfile() or name in found:
                raise RuntimeError("Unexpected duplicate or non-file Cursor runtime entry")
            destination = runtime / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            with package.extractfile(member) as source, destination.open("xb") as output:
                shutil.copyfileobj(source, output)
            if sha256(destination) != files[name]:
                raise RuntimeError("Cursor Linux runtime checksum mismatch")
            destination.chmod(0o700 if member.mode & 0o100 else 0o600)
            found.add(name)
    if found != files.keys():
        raise RuntimeError("Cursor Linux archive is missing reviewed runtime files")


if __name__ == "__main__":
    install(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
