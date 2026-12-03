#!/usr/bin/env python3
"""Build a private native Windows candidate; never install it or enable capabilities."""
import argparse
import base64
import ctypes
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import shutil
import subprocess
import sys
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent
sys.path.insert(0, str(ASSETS.parents[2] / "scripts"))
import verify_acp_windows as verifier


def verify(path, expected):
    if verifier.sha256(path) != expected:
        raise ValueError(f"MiMo candidate digest mismatch for {path.name}")


def verify_bun(path, integrity):
    digest = hashlib.sha512()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    actual = "sha512-" + base64.b64encode(digest.digest()).decode("ascii")
    if actual != integrity:
        raise ValueError("MiMo candidate Bun integrity mismatch")


def download(url, path):
    curl = Path(os.environ["SystemRoot"]) / "System32/curl.exe"
    subprocess.run([str(curl), "--disable", "--fail", "--silent", "--show-error", "--location",
                    "--proto", "=https", "--proto-redir", "=https", "--max-time", "120",
                    "--output", str(path), url], check=True, timeout=130)


def extract_source(archive_path, stage, root):
    with tarfile.open(archive_path) as archive:
        members = archive.getmembers()
        seen = set()
        for member in members:
            # Windows treats drive-relative paths, ADS and backslashes specially.
            path = PureWindowsPath(member.name)
            key = str(path).casefold()
            if (path.is_absolute() or path.drive or "\\" in member.name
                    or ":" in member.name or ".." in path.parts or not path.parts
                    or path.parts[0] != root or key in seen
                    or any(part.endswith((".", " ")) or PureWindowsPath(part).is_reserved()
                           for part in path.parts)
                    or not (member.isfile() or member.isdir())):
                raise ValueError("Unexpected MiMo Windows source archive member")
            seen.add(key)
        archive.extractall(stage, members=members)


def extract_bun(archive_path, destination):
    with tarfile.open(archive_path) as archive:
        entries = [member for member in archive.getmembers() if member.name == "package/bin/bun.exe"]
        if len(entries) != 1 or not entries[0].isfile():
            raise ValueError("Unexpected Windows Bun entry")
        with archive.extractfile(entries[0]) as source, destination.open("xb") as output:
            shutil.copyfileobj(source, output)


def build(parent):
    architecture = verifier.host_architecture()
    if ctypes.windll.shell32.IsUserAnAdmin():
        raise ValueError("MiMo Windows candidate build requires a standard user")
    manifest = json.loads((ASSETS / "windows-candidate.json").read_text(encoding="utf-8"))
    target = manifest["targets"][architecture]
    patches = [ASSETS / name for name in ("stdio-only.patch", "windows-mcp-approval.patch", "windows-session-pipe.patch")]
    for patch, field in zip(patches, ("patch_sha256", "windows_patch_sha256", "windows_pipe_patch_sha256")):
        verify(patch, manifest[field])
    bridge = ASSETS / "windows-session-pipe.ts"
    verify(bridge, manifest["windows_bridge_sha256"])
    tool_bridge = ASSETS / "windows-tool-channel.mjs"
    verify(tool_bridge, manifest["windows_tool_bridge_sha256"])
    git = shutil.which("git.exe")
    if not git:
        raise ValueError("MiMo Windows candidate build requires Git")
    root = verifier.create_private_root(parent)
    # Both build intermediates and the retained candidate inherit the owner-only DACL.
    with tempfile.TemporaryDirectory(prefix="build-", dir=root) as temporary:
        stage = Path(temporary)
        download(manifest["source_url"], stage / "source.tar.gz")
        verify(stage / "source.tar.gz", manifest["source_sha256"])
        download(target["bun_url"], stage / "bun.tgz")
        verify_bun(stage / "bun.tgz", target["bun_integrity"])
        source = stage / ("XiaomiMiMo-MiMo-Code-" + manifest["source_commit"][:7])
        extract_source(stage / "source.tar.gz", stage, source.name)
        verify(source / "bun.lock", manifest["lock_sha256"])
        bun = stage / "bun.exe"
        extract_bun(stage / "bun.tgz", bun)
        if verifier.pe_architecture(bun) != architecture:
            raise ValueError("MiMo Windows candidate Bun architecture mismatch")

        system = Path(os.environ["SystemRoot"])
        env = {"SystemRoot": str(system), "WINDIR": str(system),
               "PATH": os.pathsep.join(map(str, (stage, Path(git).parent, system / "System32"))),
               "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
               "GIT_CEILING_DIRECTORIES": str(stage), "CI": "true"}
        for patch, flags in zip(patches, (["--unidiff-zero"], [], [])):
            subprocess.run([git, "apply", *flags, str(patch)], cwd=source, env=env,
                           check=True, timeout=15)
        shutil.copyfile(bridge, source / "packages/cli/src/cli/cmd/shiju-windows-session.ts")
        shutil.copyfile(tool_bridge, source / "packages/cli/src/cli/cmd/shiju-windows-tools.mjs")
        home = stage / "home"
        home.mkdir()
        temporary_files = stage / "tmp"
        temporary_files.mkdir()
        models = stage / "models.json"
        models.write_text("{}", encoding="utf-8")
        env.update(HOME=str(home), USERPROFILE=str(home), APPDATA=str(home / "roaming"),
                   LOCALAPPDATA=str(home / "local"), TEMP=str(temporary_files), TMP=str(temporary_files),
                   MIMOCODE_VERSION=manifest["version"], MIMOCODE_CHANNEL="latest",
                   MIMOCODE_COMMIT_SHA=manifest["source_commit"][:7], MODELS_DEV_API_JSON=str(models))
        version = subprocess.check_output([str(bun), "--version"], env=env, timeout=15).decode().strip()
        if version != manifest["bun_version"]:
            raise ValueError("Unexpected MiMo Windows build tool version")
        subprocess.run([str(bun), "install", "--registry", "https://registry.npmjs.org",
                        "--frozen-lockfile", "--ignore-scripts"], cwd=source, env=env,
                       check=True, timeout=180)
        verify(source / "bun.lock", manifest["lock_sha256"])
        subprocess.run([str(bun), "run", "script/build.ts", "--single", "--skip-install"],
                       cwd=source / "packages/cli", env=env, check=True, timeout=240)
        entry = source / target["build_entry"]
        if verifier.pe_architecture(entry) != architecture:
            raise ValueError("MiMo Windows candidate PE architecture mismatch")
        result = root / "candidate"
        result.mkdir()
        shutil.copyfile(entry, result / manifest["entry"])
        fields = ("version", "revision", "entry", "source_commit", "source_sha256", "lock_sha256",
                  "patch_sha256", "windows_patch_sha256", "windows_pipe_patch_sha256",
                  "windows_bridge_sha256", "windows_tool_bridge_sha256", "bun_version")
        receipt = {key: manifest[key] for key in fields}
        receipt.update(architecture=architecture, bun_integrity=target["bun_integrity"],
                       sha256=verifier.sha256(result / manifest["entry"]), candidate_only=True,
                       cli_local=False, session_model=False)
        (result / "build-receipt.json").write_text(json.dumps(receipt) + "\n", encoding="utf-8")
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("parent", type=Path, help="existing parent for a new owner-only build directory")
    print(build(cli.parse_args().parent.absolute()))
