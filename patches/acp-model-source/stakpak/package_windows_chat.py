#!/usr/bin/env python3
"""Package an already-built native chat candidate; never build or enable support."""
import argparse
import json
from pathlib import Path
import shutil
import struct
import zipfile
from prepare_windows import ASSETS, digest, verify

ENTRY = "stakpak-windows-chat.exe"


def pe_target(path):
    with path.open("rb") as source:
        if source.read(2) != b"MZ":
            raise ValueError("Stakpak candidate is not a PE")
        source.seek(0x3c)
        offset = source.read(4)
        if len(offset) != 4:
            raise ValueError("Stakpak candidate has no PE header offset")
        source.seek(struct.unpack("<I", offset)[0])
        if source.read(4) != b"PE\0\0":
            raise ValueError("Stakpak candidate has an invalid PE header")
        machine = source.read(2)
        if len(machine) != 2:
            raise ValueError("Stakpak candidate has no PE machine")
        return {0x8664: "x86_64", 0xaa64: "aarch64"}.get(struct.unpack("<H", machine)[0])


def package(source, executable, output, target):
    contract = json.loads((ASSETS / "windows-source.json").read_text(encoding="utf-8"))
    pipe = json.loads((ASSETS / "windows-session-pipe.json").read_text(encoding="utf-8"))
    chat = json.loads((ASSETS / "windows-initialization.json").read_text(encoding="utf-8"))
    if "cli/src/bin/stakpak-windows-chat.rs" not in chat["output_files"]:
        raise ValueError("Stakpak package requires the standalone private chat entry")
    source = source.resolve(strict=True)
    receipt = json.loads((source / "shiju-windows-candidate.json").read_text(encoding="utf-8"))
    if (receipt.get("initialization") != chat or receipt.get("session_pipe") != pipe
            or receipt.get("source_sha256") != contract["source_sha256"]
            or receipt.get("revision") != contract["revision"]
            or receipt.get("rust_toolchain") != contract["rust_toolchain"]
            or not receipt.get("prepared") or receipt.get("built") is not False):
        raise ValueError("Stakpak candidate requires the current prepared source receipt")
    verify(ASSETS / "windows-initialization.patch", chat["patch_sha256"])
    verify(source / "LICENSE", contract["license_sha256"])
    verify(source / "Cargo.lock", contract["upstream_lock_sha256"])
    verify(source / "rust-toolchain.toml", contract["toolchain_sha256"])
    # Verify all prior outputs, superseding only files explicitly changed by
    # later overlays. A stale model pipe or chat entry is never packaged.
    files = {**contract["patched_files"], **pipe["output_files"], **chat["output_files"]}
    for name, expected in files.items():
        verify(source / name, expected)
    executable = executable.resolve(strict=True)
    if executable.name != ENTRY or pe_target(executable) != target:
        raise ValueError("Stakpak candidate PE does not match the requested native target")
    output = output.absolute()
    if output.exists() or output.is_symlink():
        raise ValueError("Stakpak package destination must not exist")
    output.mkdir(parents=True)
    runtime = output / "runtime"
    runtime.mkdir()
    entry = runtime / ENTRY
    shutil.copyfile(executable, entry)
    shutil.copyfile(source / "LICENSE", runtime / "LICENSE")
    build = {
        "candidate_only": True, "native_acceptance": False,
        "source_sha256": contract["source_sha256"], "revision": contract["revision"],
        "rust_toolchain": contract["rust_toolchain"], "target": {"x86_64":"x86_64-pc-windows-msvc", "aarch64":"aarch64-pc-windows-msvc"}[target],
        "entry_sha256": digest(entry), "windows_initialization_patch_sha256": chat["patch_sha256"],
        "session_pipe_patch_sha256": pipe["patch_sha256"], "source_patches": contract["patches"],
        "args": ["acp"],
        "tools": False, "mcp": False, "skills": False,
    }
    (runtime / "build-receipt.json").write_text(json.dumps(build, indent=2) + "\n", encoding="utf-8")
    archive = output / ("stakpak-windows-chat" + "-" + target + ".zip")
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_STORED) as bundle:
        for path in sorted(runtime.iterdir()):
            info = zipfile.ZipInfo(path.name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 0
            info.external_attr = 0x20
            bundle.writestr(info, path.read_bytes())
    # The standard native installer artifact shape, deliberately kept pending.
    # A native reviewer supplies the reviewed HTTPS origin and acceptance before
    # adopting it into managed_runtime/windows/stakpak.json.
    artifact = {
        "layout": "standalone", "package": "stakpak",
        "version": contract["version"] + "-shiju-chat-" + chat["patch_sha256"][:12],
        "bin": ENTRY, "args": ["acp"], "archive_sha256": digest(archive),
        "files": {p.name: digest(p) for p in sorted(runtime.iterdir())},
        "cli_local": False, "session_model": False,
    }
    (output / "contract-target.json").write_text(json.dumps({
        "status": "pending", "candidate": artifact, "candidate_only": True,
        "rust_host": build["target"], "native_acceptance": False,
    }, indent=2) + "\n", encoding="utf-8")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--executable", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--target", required=True, choices=("x86_64", "aarch64"))
    args = parser.parse_args()
    result = package(args.source, args.executable, args.output, args.target)
    print(json.dumps({"packaged": True, "candidate_only": True, "output": str(result)}))


if __name__ == "__main__":
    main()
