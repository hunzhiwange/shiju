"""Build a private Auggie Linux candidate from pinned archives, without running Node/npm."""

import argparse
from base64 import b64encode
import hashlib
from io import BytesIO
import json
from pathlib import Path
import struct
import subprocess
import sys
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parents[2]


def checked_archive(path, digest):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 70 * 1024 * 1024:
        raise ValueError("Auggie candidate requires a regular bounded archive")
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("Auggie candidate archive digest mismatch")
    return data


def copy_member(archive, name, destination, digest=None, machine=None):
    members = [member for member in archive.getmembers() if member.name == name]
    if len(members) != 1 or not members[0].isfile():
        raise ValueError("Auggie candidate requires a unique regular archive member")
    with archive.extractfile(members[0]) as source:
        data = source.read()
    if digest is not None and hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("Auggie candidate member digest mismatch")
    if machine is not None and (data[:6] != b"\x7fELF\x02\x01" or len(data) < 64
                                or struct.unpack_from("<H", data, 18)[0] != machine):
        raise ValueError("Auggie candidate ELF architecture mismatch")
    destination.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    destination.write_bytes(data)
    destination.chmod(0o600)


def prepare(auggie_archive, node_archive, pty_archive, arch, output):
    manifest = json.loads((ASSETS / "linux-runtime.json").read_text())
    target = manifest["targets"][arch]
    contract = json.loads((ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json")
                          .read_text())["auggie"]
    source = checked_archive(auggie_archive, manifest["auggie_archive_sha256"])
    if "sha512-" + b64encode(hashlib.sha512(source).digest()).decode() != contract["integrity"]:
        raise ValueError("Auggie supplier archive integrity mismatch")
    node_source = checked_archive(node_archive, target["node"]["archive_sha256"])
    pty_source = checked_archive(pty_archive, manifest["pty"]["archive_sha256"])
    if output.exists() or output.is_symlink():
        raise ValueError("Auggie candidate output already exists")
    output.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.TemporaryDirectory(prefix=".auggie-linux-", dir=output.parent) as temporary:
        stage = Path(temporary) / "runtime"
        package = stage / "package"
        with tarfile.open(fileobj=BytesIO(source), mode="r:*") as archive:
            copy_member(archive, "package/augment.mjs", package / "augment.mjs",
                        contract["original"]["augment.mjs"])
            for name in ("package.json", "LICENSE.md", "README.md"):
                copy_member(archive, "package/" + name, package / name)
        metadata = json.loads((package / "package.json").read_text())
        if (metadata.get("name"), metadata.get("version"), metadata.get("optionalDependencies")) != (
                contract["package"], contract["version"], {"node-pty": manifest["pty"]["version"]}):
            raise ValueError("Unexpected Auggie supplier package contract")
        with tarfile.open(fileobj=BytesIO(node_source), mode="r:*") as archive:
            copy_member(archive, f"node-v{manifest['node_version']}-linux-{arch}/bin/node", stage / "node",
                        target["node"]["entry_sha256"], target["node"]["elf"]["elf_machine"])
        (stage / "node").chmod(0o700)
        with tarfile.open(fileobj=BytesIO(pty_source), mode="r:*") as archive:
            dependency = package / "node_modules/node-pty"
            for name, digest in manifest["pty"]["common_files"].items():
                copy_member(archive, "package/" + name, dependency / name, digest)
            name = target["pty_file"]
            copy_member(archive, "package/" + name, dependency / name, target["pty_sha256"],
                        target["pty_elf"]["elf_machine"])
        # These are repository-owned deterministic asset transformations, not
        # vendor install/lifecycle scripts or a supplier/runtime execution.
        for script in ("apply.py", "apply-linux.py"):
            subprocess.run([sys.executable, "-I", str(ASSETS / script), str(package)],
                           check=True, timeout=30, stdin=subprocess.DEVNULL)
        files = {str(path.relative_to(stage)): hashlib.sha256(path.read_bytes()).hexdigest()
                 for path in sorted(stage.rglob("*")) if path.is_file()}
        (stage / "candidate.json").write_text(json.dumps({
            "status": "not_installable_pending_libraries_and_gateway_integration",
            "architecture": arch, "files": files,
            "required_libraries": sorted(set(target["node"]["elf"]["needed"]
                                             + target["pty_elf"]["needed"])),
            "verification": "static_archives_only_no_runtime_execution",
        }, indent=2) + "\n")
        stage.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auggie-archive", type=Path, required=True)
    parser.add_argument("--node-archive", type=Path, required=True)
    parser.add_argument("--pty-archive", type=Path, required=True)
    parser.add_argument("--arch", choices=("x64", "arm64"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    prepare(args.auggie_archive, args.node_archive, args.pty_archive, args.arch, args.output)


if __name__ == "__main__":
    main()
