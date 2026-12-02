"""Install the pinned Hermes Linux wheels and overlays in a private staging directory."""

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import urllib.request


def install(runtime, uv):
    assets = Path(__file__).resolve().parent
    manifest = json.loads((assets / "linux.json").read_text())
    wheels = []
    for name in ("hermes", "mcp", "acp_sdk"):
        package = manifest[name]
        wheel = assets / package["url"].rsplit("/", 1)[1]
        with urllib.request.urlopen(package["url"], timeout=60) as response:
            wheel.write_bytes(response.read())
        if hashlib.sha256(wheel.read_bytes()).hexdigest() != package["sha256"]:
            raise RuntimeError("Hermes Linux wheel checksum mismatch: " + name)
        wheels.append(str(wheel))

    def run(*args):
        subprocess.run(args, check=True, stdin=subprocess.DEVNULL)

    run(uv, "--no-config", "venv", "--python", manifest["python"], "--relocatable", str(runtime))
    python = runtime / "bin/python"
    extras = ",".join(manifest["extras"])
    run(uv, "--no-config", "pip", "install", "--python", str(python), "--link-mode", "copy",
        "--index-url", "https://pypi.org/simple", f"{wheels[0]}[{extras}]", *wheels[1:])
    site = runtime / f"lib/python{manifest['python']}/site-packages"
    for overlay in ("state", "coexistence", "linux"):
        run(str(python), "-IB", str(assets / overlay / "apply_patch.py"),
            "--package-dir", str(site))

    # The generated console script can contain the staging path. Publish a
    # fixed relocatable launcher and verify its bytes before discovery.
    entry = runtime / manifest["entry"]
    entry.unlink()
    shutil.copyfile(assets / "linux-entry.sh", entry)
    entry.chmod(0o700)


if __name__ == "__main__":
    install(Path(sys.argv[1]), sys.argv[2])
