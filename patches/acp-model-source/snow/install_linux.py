"""Stage Snow's pinned Linux package and projection without npm lifecycle scripts."""

import json
from pathlib import Path
import subprocess
import sys


def install(runtime, arch):
    assets = Path(__file__).resolve().parent
    source = json.loads((assets / "contracts.json").read_text())["snow"]
    pin = json.loads((assets / "linux.json").read_text())
    if arch not in ("x86_64", "aarch64"):
        raise ValueError("Unsupported Snow Linux architecture")

    ripgrep = pin["ripgrep"]
    helper = ripgrep[arch]
    runtime.mkdir(mode=0o700)
    (runtime / "package.json").write_text('{"private": true}')
    subprocess.run([
        "npm", "install", "--global=false", "--package-lock=true", "--registry=https://registry.npmjs.org",
        f"--userconfig={assets / 'npm-user.conf'}", f"--globalconfig={assets / 'npm-global.conf'}",
        "--ignore-scripts", "--include=optional",
        "--no-audit", "--no-fund", "--save-exact", "--fetch-timeout=20000", "--fetch-retries=2",
        f"{source['package']}@{source['version']}", f"@vscode/ripgrep@{ripgrep['version']}",
        f"{helper['package']}@{ripgrep['version']}",
    ], cwd=runtime, check=True, stdin=subprocess.DEVNULL)

    lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
    for name, version, integrity in (
        (source["package"], source["version"], source["integrity"]),
        ("@vscode/ripgrep", ripgrep["version"], ripgrep["integrity"]),
        (helper["package"], ripgrep["version"], helper["integrity"]),
    ):
        recorded = lock["node_modules/" + name]
        if (recorded["version"], recorded["integrity"]) != (version, integrity):
            raise ValueError("Snow Linux source archive does not match the pinned release")
    package = runtime / "node_modules" / source["package"]
    subprocess.run([sys.executable, "-I", str(assets / "apply.py"), str(package), "--linux"],
                   check=True, stdin=subprocess.DEVNULL)
    # npm runs no dependency scripts. The helper's binary is part of the fixed archive.
    (runtime / "node_modules" / helper["package"] / "bin/rg").chmod(0o700)


if __name__ == "__main__":
    install(Path(sys.argv[1]), sys.argv[2])
