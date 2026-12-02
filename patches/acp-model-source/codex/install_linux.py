"""Stage the reviewed Codex Linux npm layout without running package scripts."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(block)
    return result.hexdigest()


def verify_lock(packages, archives):
    for name, (version, integrity) in archives.items():
        metadata = packages.get("node_modules/" + name, {})
        if (metadata.get("version"), metadata.get("integrity")) != (version, integrity):
            raise ValueError("Codex npm lock differs from the reviewed archive: " + name)


def install(runtime, assets, contract, manifest, arch, env):
    target = manifest["targets"][arch + "-unknown-linux-gnu"]
    bridge = contract["package"]
    wrapper = contract["engine"]
    if (contract["version"] != manifest["bridge_version"]
            or contract["engine_version"] != manifest["engine_version"]):
        raise ValueError("Codex adapter and Linux release pins differ")
    archives = {
        bridge: (contract["version"], contract["integrity"]),
        wrapper: (manifest["engine_version"], manifest["wrapper_integrity"]),
        target["package"]: (target["version"], target["integrity"]),
    }
    runtime.mkdir(mode=0o700)
    subprocess.run(
        ["npm", "install", "--registry=https://registry.npmjs.org", "--global=false",
         "--package-lock=true", "--ignore-scripts", "--include=optional", "--save-exact",
         "--no-audit", "--no-fund", "--fetch-timeout=20000", "--fetch-retries=1",
         f"{bridge}@{contract['version']}", f"{wrapper}@{manifest['engine_version']}"],
        cwd=runtime, env=env, stdin=subprocess.DEVNULL, check=True,
    )
    lock = json.loads((runtime / "package-lock.json").read_text())["packages"]
    verify_lock(lock, archives)
    modules = runtime / "node_modules"
    package = modules / bridge
    entry = package / contract["bin"]
    expected = contract["original"][contract["bin"]]
    for filename, result in (
        ("codex-acp-2.5.0-model-source.patch", contract["files"][contract["bin"]]),
        ("codex-acp-2.5.0-linux-engine.patch", manifest["bridge_sha256"]),
    ):
        if entry.resolve(strict=True) != entry or digest(entry) != expected:
            raise ValueError("Codex bridge does not match the reviewed patch input")
        subprocess.run(["patch", "--batch", "--forward", "-p1", "-i", str(assets / filename)],
                       cwd=package, env=env, stdin=subprocess.DEVNULL, check=True)
        expected = result
    if digest(entry) != expected:
        raise ValueError("Codex bridge does not match the reviewed Linux output")
    platform = modules / target["package"]
    pinned_files = {platform / name: checksum for name, checksum in target["files"].items()}
    pinned_files[modules / wrapper / "bin/codex.js"] = manifest["wrapper_sha256"]
    for path, checksum in pinned_files.items():
        if path.resolve(strict=True) != path or digest(path) != checksum:
            raise ValueError("Codex engine does not match the reviewed Linux output")
    return entry


if __name__ == "__main__":
    import os
    import platform

    runtime, assets, contracts = (Path(arg).resolve() for arg in sys.argv[1:])
    if platform.system() != "Linux" or platform.machine() not in ("x86_64", "aarch64"):
        raise SystemExit("Codex requires a reviewed Linux architecture")
    manifest = json.loads((assets / "linux-engine.json").read_text())
    contract = json.loads(contracts.read_text())["codex"]
    install(runtime, assets, contract, manifest, platform.machine(), os.environ)
