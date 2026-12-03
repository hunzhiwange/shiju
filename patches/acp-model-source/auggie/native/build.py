"""Cross-build the fixed no-libc Node exec guard. Never load the generated DSO."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent
TARGETS = {"x64": ("x86_64-linux-gnu", 62), "arm64": ("aarch64-linux-gnu", 183)}
NAPI_IMPORTS = {
    "napi_create_function", "napi_set_named_property", "napi_create_int32",
    "napi_throw_error", "napi_fatal_error",
}
NAPI_EXPORTS = {"napi_register_module_v1", "node_api_module_get_api_version_v1"}


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def inspect_elf(data):
    """Read the ELF64 tables only; no external loader or target process runs."""
    if len(data) < 64 or data[:6] != b"\x7fELF\x02\x01":
        raise ValueError("guard must be a little-endian ELF64 object")
    kind, machine = struct.unpack_from("<HH", data, 16)
    if kind != 3:
        raise ValueError("guard must be an ELF shared object")
    phoff, shoff = struct.unpack_from("<QQ", data, 32)
    phentsize, phnum, shentsize, shnum = struct.unpack_from("<HHHH", data, 54)
    tags = []
    writable_executable = False
    stack_executable = None
    for n in range(phnum):
        entry = struct.unpack_from("<IIQQQQQQ", data, phoff + n * phentsize)
        ptype, flags, offset, _, _, size, _, _ = entry
        writable_executable |= ptype == 1 and flags & 3 == 3
        if ptype == 0x6474e551:
            stack_executable = bool(flags & 1)
        if ptype == 2:
            for pos in range(offset, offset + size, 16):
                tag, _ = struct.unpack_from("<qQ", data, pos)
                if tag == 0:
                    break
                tags.append(tag)
    imports, exports = set(), set()
    for n in range(shnum):
        section = struct.unpack_from("<IIQQQQIIQQ", data, shoff + n * shentsize)
        if section[1] != 11:
            continue
        _, _, _, _, offset, size, link, _, _, entsize = section
        strings = struct.unpack_from("<IIQQQQIIQQ", data, shoff + link * shentsize)
        base = strings[4]
        for pos in range(offset, offset + size, entsize):
            name, info, _, index, _, _ = struct.unpack_from("<IBBHQQ", data, pos)
            if not name:
                continue
            end = data.index(b"\0", base + name)
            symbol = data[base + name:end].decode("ascii")
            if index == 0:
                imports.add(symbol)
            elif info >> 4 in (1, 2):
                exports.add(symbol)
    return {"elf_machine": machine, "imports": sorted(imports), "exports": sorted(exports),
            "dynamic_tags": sorted(set(tags)), "stack_executable": stack_executable,
            "writable_executable_segment": writable_executable}


def validate_elf(data, machine):
    info = inspect_elf(data)
    if info["elf_machine"] != machine or set(info["imports"]) != NAPI_IMPORTS \
            or set(info["exports"]) != NAPI_EXPORTS:
        raise ValueError("guard ELF architecture or Node-API symbols differ")
    # DT_NEEDED, DT_INIT, DT_FINI, DT_INIT_ARRAY, DT_FINI_ARRAY, DT_TEXTREL,
    # DT_PREINIT_ARRAY: no external dependency or load-time initializer allowed.
    if set(info["dynamic_tags"]) & {1, 12, 13, 22, 25, 26, 32} \
            or info["stack_executable"] is not False or info["writable_executable_segment"]:
        raise ValueError("guard has external dependencies, initializers, or writable code")
    return info


def build(clang, linker):
    headers = json.loads((ROOT / "headers.json").read_text())
    for name, pin in headers["files"].items():
        if sha256(ROOT / "include" / name) != pin["sha256"]:
            raise ValueError("guard Node-API header digest mismatch")
    if sha256(ROOT / headers["license"]["path"]) != headers["license"]["sha256"]:
        raise ValueError("guard Node-API license digest mismatch")
    clang_version = subprocess.check_output([clang, "--version"], text=True).splitlines()[0]
    linker_version = subprocess.check_output([linker, "--version"], text=True).splitlines()[0]
    manifest = {"version": 1, "node_version": "24.22.3", "napi_version": 8,
                "api": "lock(): number; returns exactly 0 after TSYNC, otherwise throws",
                "inherited_policy_required": {"no_new_privs": 1, "seccomp": 2},
                "source_sha256": sha256(ROOT / "exec-lock.c"),
                "builder_sha256": sha256(Path(__file__)),
                "header_manifest_sha256": sha256(ROOT / "headers.json"),
                "clang": clang_version, "linker": linker_version, "targets": {}}
    with tempfile.TemporaryDirectory(prefix="auggie-node-guard-") as temporary:
        for arch, (target, machine) in TARGETS.items():
            output = Path(temporary) / (arch + ".node")
            flags = ["--target=" + target, "-std=c11", "-O2", "-fPIC", "-ffreestanding",
                     "-fno-builtin", "-fno-stack-protector", "-fno-ident", "-fvisibility=hidden",
                     "-DNAPI_VERSION=8", "-nostdlib", "-shared", "-fuse-ld=" + linker,
                     "-Wl,--build-id=none,--hash-style=gnu,-z,relro,-z,now,-z,noexecstack,--strip-all",
                     "-I", str(ROOT / "include"), str(ROOT / "exec-lock.c"), "-o", str(output)]
            env = os.environ.copy()
            env["SOURCE_DATE_EPOCH"] = "0"
            subprocess.run([clang, *flags], check=True, env=env)
            info = validate_elf(output.read_bytes(), machine)
            destination = ROOT / arch / "exec-lock.node"
            destination.parent.mkdir(mode=0o700, exist_ok=True)
            shutil.copyfile(output, destination)
            destination.chmod(0o644)
            manifest["targets"][arch] = {
                "target": target, "path": f"native/{arch}/exec-lock.node",
                "package_path": "native/exec-lock.node", "sha256": sha256(destination),
                "size": destination.stat().st_size, "elf": info,
                "build_flags": [flag.replace(str(ROOT), "native").replace(linker, "<ld.lld>")
                                for flag in flags[:-2]],
            }
    (ROOT.parent / "guard-artifacts.json").write_text(json.dumps(manifest, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--linker", default="ld.lld")
    args = parser.parse_args()
    build(args.clang, args.linker)


if __name__ == "__main__":
    main()
