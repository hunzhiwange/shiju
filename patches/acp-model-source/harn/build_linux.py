#!/usr/bin/env python3
"""Build the fixed GNU Linux Harn candidate into a private evidence directory."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shlex
import shutil
import struct
import subprocess
import tarfile
import tempfile
from urllib.request import urlopen


PATCHES = Path(__file__).resolve().parent
RECIPE_FIELDS = ("version", "source_revision", "source_sha256", "patch_sha256",
                 "launcher_patch_sha256", "unix_relay_patch_sha256", "cargo_lock_sha256",
                 "rust_toolchain", "build_recipe")
ELF_MACHINES = {"aarch64-unknown-linux-gnu": 183, "x86_64-unknown-linux-gnu": 62}
ELF_HEADER = struct.Struct("<16sHHIQQQIHHHHHH")
SECTION_HEADER = struct.Struct("<IIQQQQIIQQ")


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify(path, digest):
    if sha256(path) != digest:
        raise ValueError(f"Harn checksum mismatch for {path.name}")


def unpack(archive, directory, revision):
    with tarfile.open(archive) as package:
        for member in package:
            path = Path(member.name)
            if path.is_absolute() or ".." in path.parts or not path.parts or path.parts[0] != revision:
                raise ValueError("Unexpected Harn source path")
            if member.issym():
                continue  # Upstream development aliases are unused during the build.
            output = directory / path
            if member.isdir():
                output.mkdir(parents=True, exist_ok=True)
            elif member.isfile():
                output.parent.mkdir(parents=True, exist_ok=True)
                with package.extractfile(member) as source, output.open("xb") as target:
                    shutil.copyfileobj(source, target)
                output.chmod(0o700 if member.mode & 0o111 else 0o600)
            else:
                raise ValueError("Unexpected Harn source entry type")


def prepare(stage, contract, archive=None):
    """Materialize fixed build inputs without invoking Cargo or native executables."""
    for name, field in (("skills.patch", "patch_sha256"),
                        ("linux-unix-relay.patch", "unix_relay_patch_sha256")):
        verify(PATCHES / name, contract[field])
    if archive is None:
        archive = stage / "source.tar.gz"
        with urlopen(contract["source_url"], timeout=120) as response, archive.open("xb") as output:
            shutil.copyfileobj(response, output)
    verify(archive, contract["source_sha256"])
    source = stage / ("harn-" + contract["source_revision"])
    unpack(archive, stage, source.name)
    for name in ("skills.patch", "linux-unix-relay.patch"):
        subprocess.run(["/usr/bin/patch", "--batch", "--forward", "--fuzz=0", "-p1", "-i", str(PATCHES / name)],
                       cwd=source, stdin=subprocess.DEVNULL, check=True)
    verify(source / "Cargo.lock", contract["cargo_lock_sha256"])
    receipt = {key: contract[key] for key in RECIPE_FIELDS}
    receipt.update(prepared_only=True, compiled=False, production_supported=False)
    (stage / "prepare-receipt.json").write_text(json.dumps(receipt) + "\n")
    return source


def trusted_tool(path):
    if (any(item.stat().st_uid not in (0, os.geteuid()) or item.stat().st_mode & 0o022
            for item in (path, *path.parents)) or path.resolve(strict=True) != path
            or not path.is_file() or not os.access(path, os.X_OK)):
        raise ValueError("Untrusted Harn toolchain path")
    return path


def build_environment(stage, source, contract, target):
    import pwd

    # Cargo must neither load configuration from a caller-controlled ancestor
    # nor inherit wrappers, flags or a registry from another build.
    for parent in source.parents:
        if any(os.path.lexists(parent / ".cargo" / name) for name in ("config", "config.toml")):
            raise ValueError("Cargo configuration outside the pinned Harn source tree")

    version = contract["rust_toolchain"]
    account = Path(pwd.getpwuid(os.geteuid()).pw_dir).resolve(strict=True)
    bin_dir = account / ".rustup/toolchains" / f"{version}-{target}" / "bin"
    cargo, rustc = (trusted_tool(bin_dir / name) for name in ("cargo", "rustc"))
    home, cache, output, temp = (stage / name for name in ("home", "cargo-home", "cargo-target", "tmp"))
    for directory in (home, cache, output, temp):
        directory.mkdir(mode=0o700)
    mapping = f"{stage}=/build/shiju-harn"
    native_flags = f"-ffile-prefix-map={shlex.quote(mapping)}"
    env = {
        "PATH": "/usr/bin:/bin", "HOME": str(home), "CARGO_HOME": str(cache),
        "CARGO_TARGET_DIR": str(output), "CARGO_BUILD_BUILD_DIR": str(output), "TMPDIR": str(temp),
        "RUSTC": str(rustc), "CARGO_INCREMENTAL": "0",
        "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_DEV_STRIP": "debuginfo",
        "CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={mapping}",
        "CC": "/usr/bin/cc", "CXX": "/usr/bin/c++", "AR": "/usr/bin/ar",
        "CFLAGS": native_flags, "CXXFLAGS": native_flags, "CC_SHELL_ESCAPED_FLAGS": "1",
        "HARN_BUILD_REVISION": contract["source_revision"], "HARN_BUILD_FRESHNESS_ID": "",
        "LC_ALL": "C", "TZ": "UTC", "SOURCE_DATE_EPOCH": "0",
    }
    compiler = subprocess.check_output([rustc, "-vV"], env=env, text=True)
    if f"release: {version}" not in compiler.splitlines() or f"host: {target}" not in compiler.splitlines():
        raise ValueError("Harn Rust toolchain release or host mismatch")
    return cargo, output, env, {"rustc": sha256(rustc), "cargo": sha256(cargo)}


def verify_engine(binary, target):
    with binary.open("rb") as stream:
        header = stream.read(ELF_HEADER.size)
        if len(header) != ELF_HEADER.size:
            raise ValueError("Missing Harn ELF header")
        ident, kind, machine, version, _, _, offset, _, header_size, _, _, size, count, names = (
            ELF_HEADER.unpack(header)
        )
        if (ident[:7] != b"\x7fELF\x02\x01\x01" or kind != 3 or version != 1
                or machine != ELF_MACHINES.get(target) or header_size != ELF_HEADER.size):
            raise ValueError("Unexpected Harn ELF type or architecture")
        length = os.fstat(stream.fileno()).st_size
        if (offset < header_size or size != SECTION_HEADER.size or not 0 < names < count
                or offset + size * count > length):
            raise ValueError("Invalid Harn ELF section table")
        stream.seek(offset)
        sections = list(SECTION_HEADER.iter_unpack(stream.read(size * count)))
        _, table_type, _, _, table_offset, table_size, *_ = sections[names]
        if table_type != 3 or not table_size or table_offset + table_size > length:
            raise ValueError("Invalid Harn ELF section names")
        for section in sections:
            index = section[0]
            if index >= table_size:
                raise ValueError("Invalid Harn ELF section name")
            stream.seek(table_offset + index)
            name = stream.read(min(32, table_size - index)).split(b"\0", 1)[0]
            if name.startswith((b".debug_", b".zdebug_", b".gnu_debug", b".stab")) or name == b".gdb_index":
                raise ValueError("Debug sections remain in Harn ELF")


def reject_build_path(binary, stage):
    path = os.fsencode(stage)
    tail = b""
    with binary.open("rb") as stream:
        while block := stream.read(65536):
            data = tail + block
            if path in data:
                raise ValueError("Private build path remains in Harn ELF")
            tail = data[-(len(path) - 1):]


def build(destination, prepare_only=False, archive=None):
    contract = json.loads((PATCHES / "linux.json").read_text())
    target = f"{platform.machine()}-unknown-linux-gnu"
    if (platform.system() != "Linux" or os.geteuid() == 0 or target not in contract["targets"]
            or not (os.confstr("CS_GNU_LIBC_VERSION") or "").startswith("glibc ")):
        raise ValueError("Harn candidate requires a non-root x86_64 or aarch64 GNU Linux host")
    destination = destination.absolute()
    if os.path.lexists(destination):
        raise FileExistsError(destination)
    skills = PATCHES / "skills.patch"
    launcher = PATCHES / "linux-launcher.patch"
    verify(skills, contract["patch_sha256"])
    verify(launcher, contract["launcher_patch_sha256"])
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".harn-build-", dir=destination.parent) as directory:
        stage = Path(directory).resolve(strict=True)
        source = prepare(stage, contract, archive)
        if prepare_only:
            # No version probe, Cargo, test, or engine execution on this path.
            stage.rename(destination)
            return
        cargo, cargo_target, env, toolchain_sha256 = build_environment(stage, source, contract, target)
        subprocess.run([cargo, "build", "--locked", "-j", "1",
                        "--target", target, "-p", "harn-cli", "--bin", "harn"],
                       cwd=source, env=env, stdin=subprocess.DEVNULL, check=True)
        engine = cargo_target / target / "debug/harn"
        verify_engine(engine, target)
        reject_build_path(engine, stage)
        runtime = stage / "runtime"
        runtime.mkdir(mode=0o700)
        for source_file, name in (
            (PATCHES / "launcher.py", "harn"),
            (PATCHES / "agent.harn", "agent.harn"),
            (PATCHES / "shiju_stdio.py" if (PATCHES / "shiju_stdio.py").is_file()
             else PATCHES.parent / "cortex-code/mcp_bridge.py", "shiju_stdio.py"),
            (engine, "harn-native"),
            (source / "LICENSE-APACHE", "LICENSE-APACHE"),
            (source / "LICENSE-MIT", "LICENSE-MIT"),
        ):
            shutil.copyfile(source_file, runtime / name)
        subprocess.run(["/usr/bin/patch", "--batch", "--forward", "-p1", "-i", str(launcher)],
                       cwd=runtime, stdin=subprocess.DEVNULL, check=True)
        for name, digest in contract["files"].items():
            verify(runtime / name, digest)
        receipt = {key: contract[key] for key in RECIPE_FIELDS}
        receipt.update(target=target, engine_sha256=sha256(runtime / "harn-native"),
                       toolchain_sha256=toolchain_sha256)
        (runtime / "build-receipt.json").write_text(json.dumps(receipt) + "\n")
        for file in runtime.iterdir():
            file.chmod(0o700 if file.name in ("harn", "harn-native") else 0o600)
        runtime.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--prepare-only", action="store_true", help="prepare fixed source without Cargo")
    parser.add_argument("--source-archive", type=Path, help="use a checksum-verified local source archive")
    options = parser.parse_args()
    build(options.destination, options.prepare_only, options.source_archive)
