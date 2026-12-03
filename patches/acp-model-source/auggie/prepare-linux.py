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
import importlib.util
import urllib.request

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parents[2]


def download(url, digest, cache):
    cache.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = cache / digest
    if path.exists() or path.is_symlink():
        checked_archive(path, digest)
        return path
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as temporary:
        temporary_path = Path(temporary.name)
        try:
            with urllib.request.urlopen(url, timeout=45) as response:
                total = 0
                while chunk := response.read(1024 * 1024):
                    total += len(chunk)
                    if total > 70 * 1024 * 1024:
                        raise ValueError("Auggie archive exceeds size limit")
                    temporary.write(chunk)
            temporary.flush()
            checked_archive(temporary_path, digest)
            temporary_path.rename(path)
        finally:
            temporary_path.unlink(missing_ok=True)
    return path


def runtime_files(stage):
    return {str(path.relative_to(stage)): {
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "executable": bool(path.stat().st_mode & 0o111),
    } for path in sorted(stage.rglob("*")) if path.is_file()}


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


def prepare(auggie_archive, node_archive, pty_archive, arch, output, *, cache=None):
    manifest = json.loads((ASSETS / "linux-runtime.json").read_text())
    target = manifest["targets"][arch]
    contract_file = ASSETS / "auggie-supplier.json"
    contract = (json.loads(contract_file.read_text()) if contract_file.exists() else
                json.loads((ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/contracts.json")
                           .read_text())["auggie"])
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
        stage.mkdir(mode=0o700)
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
            copy_member(archive, f"node-v{manifest['node_version']}-linux-{arch}/LICENSE", stage / "licenses/node.txt")
        (stage / "node").chmod(0o700)
        # The fixed loader maps this copy without consulting a host interpreter.
        (package / "node").write_bytes((stage / "node").read_bytes())
        (package / "node").chmod(0o700)
        with tarfile.open(fileobj=BytesIO(pty_source), mode="r:*") as archive:
            dependency = package / "node_modules/node-pty"
            copy_member(archive, "package/LICENSE", dependency / "LICENSE")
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
        guard = json.loads((ASSETS / "guard-artifacts.json").read_text())["targets"][arch]
        copy = checked_archive(ASSETS / guard["path"], guard["sha256"])
        native = package / guard["package_path"]
        native.parent.mkdir(mode=0o700)
        native.write_bytes(copy)
        native.chmod(0o600)
        spec = importlib.util.spec_from_file_location("auggie_ubuntu_closure", ASSETS / "ubuntu-closure.py")
        closure = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(closure)
        closure.stage_libraries(arch, cache or output.parent / ".auggie-cache", stage / "libraries",
            manifest=manifest, programs={"node": (stage / "node").read_bytes(),
                "pty.node": (package / "node_modules/node-pty" / target["pty_file"]).read_bytes()})
        guard_elf = closure.Elf(copy)
        if guard_elf.needed or guard_elf.imports - closure.Elf((stage / "node").read_bytes()).default_exports:
            raise ValueError("Auggie exec guard ABI is not provided by the reviewed Node")
        library_contract = json.loads((ASSETS / "ubuntu-closure.json").read_text())["targets"][arch]
        loader = library_contract["loader"]
        if isinstance(loader, dict):
            loader = loader.get("soname", loader.get("name"))
        loader = Path(loader).name
        launcher = ('#!/bin/sh\nset -eu\ncase "$0" in /*) runtime=${0%/*};; *) exit 64;; esac\n'
                    f'exec "$runtime/libraries/{loader}" --inhibit-cache --library-path "$runtime/libraries" '
                    '"$runtime/node" "$runtime/package/augment.mjs" "$@"\n')
        (stage / "auggie").write_text(launcher)
        (stage / "auggie").chmod(0o700)
        # Patching/copy2 must not inherit the operator's umask or asset mode.
        # Source executability is explicit; every directory remains private.
        for path in stage.rglob("*"):
            path.chmod(0o700 if path.is_dir() or path.stat().st_mode & 0o111 else 0o600)
        expected = target.get("files")
        if expected is not None and runtime_files(stage) != expected:
            raise ValueError("Auggie assembled runtime differs from reviewed file contract")
        stage.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auggie-archive", type=Path)
    parser.add_argument("--node-archive", type=Path)
    parser.add_argument("--pty-archive", type=Path)
    parser.add_argument("--arch", choices=("x64", "arm64"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cache", type=Path)
    parser.add_argument("--emit-files", type=Path, help="Authoring output; never a runtime trust input")
    args = parser.parse_args()
    manifest = json.loads((ASSETS / "linux-runtime.json").read_text())
    target = manifest["targets"][args.arch]
    cache = args.cache or args.output.parent / ".auggie-cache"
    supplier = args.auggie_archive or download(
        f"https://registry.npmjs.org/@augmentcode/auggie/-/auggie-{manifest['auggie_version']}.tgz",
        manifest["auggie_archive_sha256"], cache)
    node = args.node_archive or download(target["node"]["archive_url"], target["node"]["archive_sha256"], cache)
    pty = args.pty_archive or download(manifest["pty"]["archive_url"], manifest["pty"]["archive_sha256"], cache)
    prepare(supplier, node, pty, args.arch, args.output, cache=cache)
    if args.emit_files:
        args.emit_files.write_text(json.dumps(runtime_files(args.output), indent=2) + "\n")


if __name__ == "__main__":
    main()
