"""Install the fixed Gemini JavaScript bundle into a private staging directory."""

import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys

NPM_ARCH = {"x86_64": "x64", "aarch64": "arm64"}


def npm_arch(system, machine, libc):
    if system != "Linux" or machine not in NPM_ARCH or libc != "glibc":
        raise RuntimeError("Gemini installer requires Linux GNU x86_64 or aarch64")
    return NPM_ARCH[machine]


def check_files(package, hashes):
    for name, expected in hashes.items():
        path = package / name
        if (path.resolve(strict=True) != path or not path.is_file()
                or hashlib.sha256(path.read_bytes()).hexdigest() != expected):
            raise RuntimeError(f"Gemini file does not match the reviewed bundle: {name}")


def install(runtime, assets):
    arch = npm_arch(platform.system(), platform.machine(), platform.libc_ver()[0])
    contract = json.loads((assets / "contracts.json").read_text())["gemini"]
    linux_hashes = json.loads((assets / "linux-hashes.json").read_text())
    runtime.mkdir(mode=0o700)
    runtime = runtime.resolve(strict=True)
    name, version = contract["package"], contract["version"]
    # Command-line options override ambient npm settings that would change the layout.
    subprocess.run([
        "npm", "install", "--prefix", str(runtime), "--registry=https://registry.npmjs.org",
        "--global=false", "--package-lock=true", "--bin-links=true", "--ignore-scripts", "--omit=optional",
        "--no-audit", "--no-fund", "--save-exact", "--os=linux", f"--cpu={arch}",
        "--libc=glibc", f"{name}@{version}",
    ], cwd=runtime, check=True, stdin=subprocess.DEVNULL)
    lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
    if lock[f"node_modules/{name}"]["integrity"] != contract["integrity"]:
        raise RuntimeError("Gemini npm archive integrity differs from the reviewed release")

    package = runtime / "node_modules" / name
    metadata = json.loads((package / "package.json").read_text())
    if (metadata["name"], metadata["version"]) != (name, version):
        raise RuntimeError("Gemini package identity differs from the reviewed release")
    if any(os.path.lexists(modules / dependency)
           for dependency in metadata.get("optionalDependencies", {})
           for modules in (package / "node_modules", runtime / "node_modules")):
        raise RuntimeError("Gemini optional native modules are outside the reviewed contract")
    check_files(package, contract["original"])
    for patch, expected in (
        ("history.patch", contract["files"]),
        ("linux-mcp.patch", contract["files"] | linux_hashes),
    ):
        subprocess.run(["patch", "--batch", "--forward", "--fuzz=0", "-p1",
                        "-d", str(package), "-i", str(assets / patch)],
                       check=True, stdin=subprocess.DEVNULL)
        check_files(package, expected)


if __name__ == "__main__":
    install(Path(sys.argv[1]), Path(__file__).resolve().parent)
