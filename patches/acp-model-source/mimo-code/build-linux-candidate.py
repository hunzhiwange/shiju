#!/usr/bin/env python3
"""Build a disposable MiMo ACP candidate for acceptance, outside the installed runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent
RECEIPT_FIELDS = ("version", "revision", "entry", "source_sha256", "patch_sha256",
                  "linux_patch_sha256", "lock_sha256")


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify(path, expected):
    if sha256(path) != expected:
        raise ValueError(f"MiMo candidate digest mismatch for {path.name}")


def download(url, path, expected):
    subprocess.run(["curl", "--disable", "--fail", "--silent", "--show-error", "--location",
                    "--proto", "=https", "--proto-redir", "=https", "--max-time", "120",
                    "--output", str(path), url], check=True, timeout=130)
    verify(path, expected)


def build(output):
    manifest = json.loads((ASSETS / "linux.json").read_text())
    target_name = f"{platform.machine()}-unknown-linux-gnu"
    target = manifest["targets"].get(target_name)
    if (platform.system() != "Linux" or not target or not os.confstr("CS_GNU_LIBC_VERSION")
            or os.geteuid() == 0):
        raise ValueError("MiMo candidate build requires an unprivileged, pinned GNU Linux target")
    patches = [ASSETS / name for name in ("stdio-only.patch", "linux-mcp-approval.patch")]
    for patch, field in zip(patches, ("patch_sha256", "linux_patch_sha256")):
        verify(patch, manifest[field])

    with tempfile.TemporaryDirectory(prefix=".mimo-candidate-", dir=output.parent) as temporary:
        stage = Path(temporary)
        download(manifest["source_url"], stage / "source.tar.gz", manifest["source_sha256"])
        download(target["bun_url"], stage / "bun.tgz", target["bun_sha256"])
        source = stage / ("XiaomiMiMo-MiMo-Code-" + manifest["source_commit"][:7])
        with tarfile.open(stage / "source.tar.gz") as archive:
            # The archive is pinned; refuse links and other special files in the build tree.
            members = archive.getmembers()
            for member in members:
                path = Path(member.name)
                if (path.is_absolute() or ".." in path.parts or not path.parts
                        or path.parts[0] != source.name or not (member.isfile() or member.isdir())):
                    raise ValueError("Unexpected MiMo source archive member")
                member.mode &= 0o700
            archive.extractall(stage, members=members)
        verify(source / "bun.lock", manifest["lock_sha256"])

        bun = stage / "bun"
        with tarfile.open(stage / "bun.tgz") as archive:
            entries = [member for member in archive.getmembers() if member.name == "package/bin/bun"]
            if len(entries) != 1 or not entries[0].isfile():
                raise ValueError("Unexpected Bun entry")
            with archive.extractfile(entries[0]) as stream, bun.open("xb") as target_file:
                shutil.copyfileobj(stream, target_file)
        bun.chmod(0o700)
        patch_env = {"PATH": "/usr/local/bin:/usr/bin:/bin", "GIT_CEILING_DIRECTORIES": str(stage)}
        subprocess.run(["git", "apply", "--unidiff-zero", str(patches[0])],
                       cwd=source, env=patch_env, check=True, timeout=15)
        subprocess.run(["git", "apply", str(patches[1])],
                       cwd=source, env=patch_env, check=True, timeout=15)

        home = stage / "home"
        home.mkdir(mode=0o700)
        models = stage / "models.json"
        models.write_text("{}")
        env = {
            "PATH": f"{stage}:/usr/local/bin:/usr/bin:/bin", "HOME": str(home), "CI": "true",
            "MIMOCODE_VERSION": manifest["version"], "MIMOCODE_CHANNEL": "latest",
            "MIMOCODE_COMMIT_SHA": manifest["source_commit"][:7], "MODELS_DEV_API_JSON": str(models),
        }
        version = subprocess.check_output([bun, "--version"], env=env, timeout=15).decode().strip()
        if version != manifest["bun_version"]:
            raise ValueError("Unexpected MiMo build tool version")
        subprocess.run([bun, "install", "--registry", "https://registry.npmjs.org",
                        "--frozen-lockfile", "--ignore-scripts"], cwd=source,
                       env=env, check=True, timeout=180)
        verify(source / "bun.lock", manifest["lock_sha256"])
        subprocess.run([bun, "run", "script/build.ts", *target["build_args"]],
                       cwd=source / "packages/cli", env=env, check=True, timeout=240)

        result = stage / "candidate"
        result.mkdir(mode=0o700)
        entry = result / manifest["entry"]
        shutil.copyfile(source / target["build_entry"], entry)
        entry.chmod(0o700)
        receipt = {field: manifest[field] for field in RECEIPT_FIELDS}
        receipt.update(target=target_name, bun_sha256=target["bun_sha256"], sha256=sha256(entry))
        (result / "build-receipt.json").write_text(json.dumps(receipt) + "\n")
        # The entry is used only by the candidate probe.
        output.mkdir(mode=0o700)
        for file in result.iterdir():
            file.rename(output / file.name)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path, help="new, private candidate directory")
    build(cli.parse_args().output.absolute())
