"""Check the pinned npm archive and patch only its native entry."""
import base64
import hashlib
import hmac
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile


def install(platform, archive, entry):
    assets = Path(__file__).resolve().parent
    manifest = json.loads((assets / "linux.json").read_text())
    target = manifest["targets"][platform]
    digest = hashlib.sha512()
    with archive.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    integrity = b"sha512-" + base64.b64encode(digest.digest())
    if not hmac.compare_digest(integrity, target["integrity"].encode("ascii")):
        raise ValueError("Kilocode npm archive integrity mismatch")

    entry.parent.mkdir(parents=True, mode=0o700)
    with tempfile.TemporaryDirectory(dir=archive.parent) as directory:
        elf = Path(directory) / "kilo"
        with tarfile.open(archive, "r:gz") as package:
            members = [member for member in package if member.name == "package/bin/kilo"]
            if len(members) != 1 or not members[0].isfile():
                raise ValueError("Invalid Kilocode npm archive executable")
            with package.extractfile(members[0]) as source, elf.open("xb") as output:
                shutil.copyfileobj(source, output)
        subprocess.run([sys.executable, "-I", str(assets / "apply_linux.py"), platform,
                        str(elf), str(entry)], check=True)


if __name__ == "__main__":
    platform, archive, entry = sys.argv[1:]
    install(platform, Path(archive), Path(entry))
