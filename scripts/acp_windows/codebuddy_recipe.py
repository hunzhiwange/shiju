"""Compile reviewed official source bytes into CodeBuddy's production recipe.

This only reads archives. It never installs or executes supplier code or npm.
"""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import struct
import tarfile
import zipfile
from pathlib import PureWindowsPath

ROOT = Path(__file__).resolve().parents[2]
INPUTS = ROOT / "patches/acp-model-source/codebuddy/windows-sources.json"
PACKAGE = "@tencent-ai/codebuddy-code"
PREFIX = "node_modules/" + PACKAGE + "/"
SCRIPT = PREFIX + "bin/codebuddy.cjs"
SEARCH = PREFIX + "vendor/ripgrep/x64-win32/rg.exe"
VERSION = "2.179.3-windows-stock-v1"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def selected_package(package, arch):
    if package.startswith("@lydell/node-pty-win32-"):
        return package.endswith("-" + arch)
    if package == "@tencent-ai/sandbox-cli-win32-x64":
        return arch == "x64"
    if package == "@vscode/ripgrep-win32-arm64":
        return arch == "arm64"
    return True


def main_member(name, arch):
    # Web UI documentation is outside ACP and contains unsupported '%' names.
    if name.startswith("dist/web-ui/docs/"):
        return False
    if name.startswith("vendor/ripgrep/"):
        return name == "vendor/ripgrep/COPYING" or (
            arch == "x64" and name.startswith("vendor/ripgrep/x64-win32/"))
    if name.startswith("vendor/genie-trash/"):
        return arch == "x64" and name == "vendor/genie-trash/win32-x64.exe"
    if name.startswith("vendor/sandbox-center-runtime-kit/shim/native/"):
        return False  # this package contains only Darwin bindings here
    if name.startswith("bin/native/win32-"):
        return name.startswith(f"bin/native/win32-{arch}/")
    if name.startswith("bin/native/node-pty-win32/prebuilds/"):
        return name.startswith(f"bin/native/node-pty-win32/prebuilds/win32-{arch}/")
    return True


def output_path(package, name):
    if package == PACKAGE and name == "bin/codebuddy":
        # Preserve __dirname and every stock bootstrap side effect. No wrapper,
        # additional JS or direct bundle bypass is needed for the .cjs boundary.
        name += ".cjs"
    if package == "@vscode/ripgrep-win32-arm64" and name == "bin/rg.exe":
        # Stock CodeBuddy names this path x64 on *all* Windows architectures.
        return SEARCH
    return "node_modules/" + package + "/" + name


def machine(data):
    if data[:2] != b"MZ" or len(data) < 64:
        raise ValueError("Invalid native image")
    offset = struct.unpack_from("<I", data, 60)[0]
    if data[offset:offset + 4] != b"PE\0\0":
        raise ValueError("Invalid native image")
    return struct.unpack_from("<H", data, offset + 4)[0]


def compile_target(sources, archives, arch, assembly=None):
    source = next(row for row in sources["node"] if row["arch"] == arch)
    node_name = source["url"].rsplit("/", 1)[1]
    node_bytes = (archives / node_name).read_bytes()
    if len(node_bytes) != source["size"] or sha(node_bytes) != source["sha256"]:
        raise ValueError("Node archive identity mismatch")
    node_root = node_name.removesuffix(".zip")
    with zipfile.ZipFile(archives / node_name) as archive:
        node = archive.read(node_root + "/node.exe")
        license_bytes = archive.read(node_root + "/LICENSE")
    files = {node_root + "/node.exe": sha(node), node_root + "/LICENSE": sha(license_bytes)}
    if assembly is not None:
        assembly.mkdir(parents=True, exist_ok=False)
        (assembly / node_root).mkdir()
        (assembly / node_root / "node.exe").write_bytes(node)
        (assembly / node_root / "LICENSE").write_bytes(license_bytes)
    expected_machine = {"x64": 0x8664, "arm64": 0xAA64}[arch]
    if machine(node) != expected_machine:
        raise ValueError("Node machine mismatch")
    native = {node_root + "/node.exe": hex(expected_machine)}
    components, packages, excluded = [], {}, {}
    for row in sources["npm"]:
        package = row["package"]
        if not selected_package(package, arch):
            continue
        path = archives / row["url"].rsplit("/", 1)[1]
        # Support the historic candidate cache name without changing identity.
        if package == PACKAGE and not path.exists():
            path = archives / "codebuddy.tgz"
        if not path.exists():
            path = archives / (package.replace("/", "_") + ".tgz")
        raw = path.read_bytes()
        if (len(raw) != row["size"] or sha(raw) != row["sha256"]
                or "sha512-" + base64.b64encode(hashlib.sha512(raw).digest()).decode() != row["integrity"]):
            raise ValueError("npm archive identity mismatch: " + package)
        members, omitted, seen = {}, [], set()
        with tarfile.open(path) as archive:
            identity = json.load(archive.extractfile("package/package.json"))
            if (identity["name"], identity["version"]) != (package, row["version"]):
                raise ValueError("npm package identity mismatch")
            for entry in archive:
                if entry.isdir():
                    continue
                if not entry.isfile() or entry.name in seen or not entry.name.startswith("package/"):
                    raise ValueError("Unreviewed npm member type or duplicate")
                seen.add(entry.name)
                relative = entry.name.removeprefix("package/")
                if package == PACKAGE and not main_member(relative, arch):
                    omitted.append(relative)
                    continue
                if not re.fullmatch(r"[A-Za-z0-9_./@-]+", relative):
                    raise ValueError("Unreviewed Windows source path: " + relative)
                name = output_path(package, relative)
                parent = ""
                for part in name.split("/"):
                    plain = part.removeprefix("@") if parent == "node_modules" else part
                    if (not re.fullmatch(r"[A-Za-z0-9_.-]+", plain) or plain in (".", "..")
                            or plain.endswith(".") or PureWindowsPath(plain).is_reserved()):
                        raise ValueError("Unsupported Windows output path: " + name)
                    parent = part
                if name in files or name.casefold() in {p.casefold() for p in files}:
                    raise ValueError("Overlapping Windows component output")
                payload = archive.extractfile(entry).read()
                files[name] = sha(payload)
                members[entry.name] = name
                if assembly is not None:
                    output = assembly / name
                    output.parent.mkdir(parents=True, exist_ok=True)
                    with output.open("xb") as stream:
                        stream.write(payload)
                if name.endswith((".exe", ".dll", ".node")):
                    actual = machine(payload)
                    # The vendor x64 sandbox intentionally ships two x86 DLLs
                    # for injection into x86 children; retain their exact identity.
                    x86_shim = package.endswith("sandbox-cli-win32-x64") and relative in (
                        "bin/tsbx_x86.dll", "bin/tsbxldr_x86.dll")
                    if actual != (0x14c if x86_shim else expected_machine):
                        raise ValueError("Foreign native runtime member: " + name)
                    native[name] = hex(actual)
        components.append({"archive_url": row["url"], "archive_sha256": row["sha256"],
                           "archive_size": row["size"], "archive_format": "tar_gz", "members": members})
        packages[package] = {k: row[k] for k in (
            "version", "integrity", "license", "dependencies", "peer_dependencies", "optional_peers")}
        if omitted:
            excluded[package] = omitted
    for package, info in packages.items():
        required = set(info["dependencies"]) | (set(info["peer_dependencies"]) - set(info["optional_peers"]))
        if required - packages.keys():
            raise ValueError("Incomplete runtime dependency closure: " + package)
    if assembly is not None:
        actual = {path.relative_to(assembly).as_posix(): sha(path.read_bytes())
                  for path in assembly.rglob("*") if path.is_file()}
        if actual != files:
            raise ValueError("Assembled source tree differs from production identity")
    return {"status": "reviewed", "layout": "standalone", "package": PACKAGE, "version": VERSION,
            "bin": node_root + "/node.exe", "script": SCRIPT, "args": ["--acp"],
            "archive_format": "zip", "archive_url": source["url"], "archive_sha256": source["sha256"],
            "archive_size": source["size"], "archive_components": components, "files": dict(sorted(files.items())),
            "cli_local": False, "session_model": False,
            "recipe": {"packages": packages, "native_files": native, "excluded": excluded,
                       "search": {"path": SEARCH, "sha256": files[SEARCH], "machine": hex(expected_machine),
                                  "package": "@vscode/ripgrep-win32-arm64" if arch == "arm64" else PACKAGE}}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--assembly-directory", type=Path,
                        help="Optional private directory for source-byte assembly; no supplier code is executed")
    args = parser.parse_args()
    sources = json.loads(INPUTS.read_text(encoding="utf-8"))
    contract = {"key": "codebuddy", **{key: compile_target(sources, args.archives, arch,
                    args.assembly_directory / arch if args.assembly_directory else None)
                for key, arch in (("x86_64", "x64"), ("aarch64", "arm64"))}}
    args.output.write_text(json.dumps(contract, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
