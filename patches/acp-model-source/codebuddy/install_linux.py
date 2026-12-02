"""Stage the reviewed CodeBuddy Linux npm packages without lifecycle scripts."""

import json
from pathlib import Path
import platform
import subprocess
import sys


def main(runtime):
    assets = Path(__file__).resolve().parent
    manifest = json.loads((assets / "linux-artifacts.json").read_text())
    target = manifest["targets"].get(platform.machine())
    if sys.platform != "linux" or target is None:
        raise SystemExit("Unsupported CodeBuddy Linux architecture")
    packages = [manifest, *manifest["common_dependencies"], *target["dependencies"]]
    runtime.mkdir(mode=0o700)
    (runtime / "package.json").write_text(json.dumps({
        "private": True,
        "dependencies": {package["package"]: package["tarball"] for package in packages},
    }))
    subprocess.run([
        "npm", "install", "--registry=https://registry.npmjs.org", "--global=false",
        "--package-lock=true", "--ignore-scripts", "--no-audit", "--no-fund",
        "--fetch-timeout=20000", "--fetch-retries=2",
    ], cwd=runtime, stdin=subprocess.DEVNULL, check=True)
    lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
    for package in packages:
        installed = lock["node_modules/" + package["package"]]
        if (installed.get("version"), installed.get("integrity")) != (
                package["version"], package["integrity"]):
            raise SystemExit("CodeBuddy npm package differs from reviewed manifest")
    subprocess.run([
        sys.executable, "-I", str(assets / "apply.py"),
        str(runtime / "node_modules" / manifest["package"]),
    ], cwd=runtime, stdin=subprocess.DEVNULL, check=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
