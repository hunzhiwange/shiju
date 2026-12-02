"""Stage the pinned Kiro CLI and its embedded engine for the gateway installer."""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import urllib.request
import zipfile


def sha256(path):
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
        return digest.hexdigest()


def verify_binary(path, digest, machine):
    with path.open("rb") as stream:
        header = stream.read(64)
    if (len(header) != 64 or header[:7] != b"\x7fELF\x02\x01\x01"
            or struct.unpack_from("<HHI", header, 16) not in ((2, machine, 1), (3, machine, 1))
            or struct.unpack_from("<H", header, 52)[0] != 64
            or sha256(path) != digest):
        raise RuntimeError("Kiro Linux binary identity mismatch")


def install(stage):
    os.umask(0o077)
    manifest = json.loads((stage / "linux.json").read_text())
    target = manifest["targets"].get(platform.machine())
    if platform.system() != "Linux" or not target or not os.confstr("CS_GNU_LIBC_VERSION"):
        raise RuntimeError("No fixed Kiro artifact for this Linux target")

    archive = stage / "kiro.zip"
    with urllib.request.urlopen(target["artifact_url"], timeout=30) as response, archive.open("xb") as output:
        shutil.copyfileobj(response, output)
    if sha256(archive) != target["archive_sha256"]:
        raise RuntimeError("Kiro Linux archive checksum mismatch")

    runtime = stage / manifest["revision"]
    native = runtime / manifest["native_entry"]
    native.parent.mkdir(parents=True)
    with zipfile.ZipFile(archive) as package, native.open("xb") as output:
        with package.open(manifest["archive_entry"]) as source:
            shutil.copyfileobj(source, output)
    verify_binary(native, target["native_sha256"], target["elf_machine"])
    native.chmod(0o700)

    extracted = stage / "extracted"
    home = stage / "home"
    home.mkdir()
    subprocess.run([str(native), "_", "extract-runtime", "--dir", str(extracted)],
                   cwd=stage, env={"HOME": str(home), "PATH": os.defpath, "LANG": "C.UTF-8"},
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                   check=True, timeout=120)
    node_relative = Path(manifest["node_entry"]).relative_to("engine")
    server_relative = Path(manifest["server_entry"]).relative_to("engine")
    candidates = [path for path in extracted.iterdir() if (path / server_relative).is_file()]
    if len(candidates) != 1:
        raise RuntimeError("Kiro Linux engine layout mismatch")
    engine, = candidates
    for path in (engine / node_relative, engine / server_relative):
        if path.resolve(strict=True) != path:
            raise RuntimeError("Kiro Linux engine is redirected")
    verify_binary(engine / node_relative, target["node_sha256"], target["elf_machine"])
    server = engine / server_relative
    if sha256(server) != manifest["original_server_sha256"]:
        raise RuntimeError("Kiro Linux source checksum mismatch")
    for patch in ("apply.py", "apply_linux.py"):
        subprocess.run([sys.executable, "-I", str(stage / patch), str(server)], check=True)

    engine.rename(runtime / "engine")
    launcher = stage / "launcher_linux.py"
    if sha256(launcher) != manifest["launcher_sha256"]:
        raise RuntimeError("Kiro Linux launcher checksum mismatch")
    entry = runtime / manifest["bin"]
    shutil.copyfile(launcher, entry)
    entry.chmod(0o700)


if __name__ == "__main__":
    install(Path(sys.argv[1]).resolve(strict=True))
