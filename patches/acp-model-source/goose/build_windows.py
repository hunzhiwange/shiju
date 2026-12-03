#!/usr/bin/env python3
"""Build a pinned Goose Windows candidate on its native standard-user MSVC host."""

import argparse
import ctypes
import json
import os
from pathlib import Path, PurePosixPath, PureWindowsPath
import re
import shutil
import subprocess
import sys
import tarfile
import zipfile

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import cargo_slot
import verify_acp_windows as verifier


def verify_digest(path, expected):
    if verifier.sha256(path) != expected:
        raise ValueError("Goose Windows input checksum mismatch: " + path.name)


def unsafe_component(part):
    stem = part.split(".")[0].rstrip(" ").upper()
    device = stem in ("CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$") or (
        stem.startswith(("COM", "LPT")) and stem[3:] in "0123456789¹²³" and len(stem) == 4)
    return (part in (".", "..") or part.endswith((".", " ")) or device
            or any(ord(c) < 32 or c in '<>:"|?*' for c in part)
            or PureWindowsPath(part).is_reserved())


def extract_source(archive, stage, source_root):
    # Validate every name before writing. Windows case folding, ADS, devices,
    # trailing dots/spaces and file-as-parent aliases are unsafe even on Unix.
    with tarfile.open(archive, "r:gz") as bundle:
        members = bundle.getmembers()
        names = {}
        for member in members:
            path = PurePosixPath(member.name)
            parts = path.parts
            if (not parts or parts[0] != source_root or path.is_absolute()
                    or "\\" in member.name or any(unsafe_component(part) for part in parts)
                    or member.name.rstrip("/") != str(path)
                    or not (member.isfile() or member.isdir()
                            or (member.issym() and parts[:2] == (source_root, "bin")))):
                raise ValueError("Unsafe Goose Windows source member")
            key = str(path).casefold()
            if key in names:
                raise ValueError("Duplicate Goose Windows source member")
            names[key] = member
        for key, member in names.items():
            for parent in PurePosixPath(key).parents:
                if str(parent) in names and not names[str(parent)].isdir():
                    raise ValueError("Goose Windows source member has a non-directory parent")
        for member in members:
            output = stage.joinpath(*PurePosixPath(member.name).parts)
            if member.isdir():
                output.mkdir(parents=True, exist_ok=True)
            elif member.isfile():
                output.parent.mkdir(parents=True, exist_ok=True)
                with bundle.extractfile(member) as source, output.open("xb") as destination:
                    shutil.copyfileobj(source, destination)
            # Never materialize the upstream Hermit developer symlinks.


def verify_source(source, contract, *, patched):
    verify_digest(source / "LICENSE", contract["license_sha256"])
    verify_digest(source / "Cargo.lock", contract["lock_sha256" if patched else "upstream_lock_sha256"])
    if patched:
        for name, expected in contract["patched_files"].items():
            verify_digest(source / name, expected)


def apply_patch(git, source, patch):
    # Do not inherit a parent checkout or GIT_DIR; otherwise git apply can skip
    # the entire patch and still return success. Input/output hashes are checked too.
    system = Path(os.environ["SystemRoot"])
    env = {"SystemRoot": str(system), "WINDIR": str(system),
           "PATH": os.pathsep.join(map(str, (Path(git).parent, system / "System32"))),
           "GIT_CEILING_DIRECTORIES": str(source.parent),
           "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
    subprocess.run([git, "apply", "--check", "--", str(patch)], cwd=source,
                   env=env, stdin=subprocess.DEVNULL, check=True, timeout=30)
    subprocess.run([git, "apply", "--", str(patch)], cwd=source,
                   env=env, stdin=subprocess.DEVNULL, check=True, timeout=30)


def verify_host(contract):
    architecture = verifier.host_architecture()
    if ctypes.windll.shell32.IsUserAnAdmin():
        raise ValueError("Goose Windows build requires a standard user")
    target = contract["targets"][architecture]
    rustc = shutil.which("rustc.exe")
    if not rustc:
        raise ValueError("Goose Windows build requires the pinned Rust toolchain")
    version = subprocess.check_output([rustc, "+" + contract["rust_toolchain"], "-vV"],
                                      timeout=15, text=True)
    if f"host: {target}" not in version.splitlines():
        raise ValueError("Goose Windows Rust host must match the native architecture")
    expected = "x64" if architecture == "x64" else "arm64"
    if os.environ.get("VSCMD_ARG_TGT_ARCH", "").lower() != expected:
        raise ValueError("Goose Windows build requires the native MSVC developer environment")
    versions = {}
    for key in ("VCToolsVersion", "WindowsSDKVersion"):
        value = os.environ.get(key, "").rstrip("\\/")
        if not re.fullmatch(r"[0-9]+(?:\.[0-9]+)+", value):
            raise ValueError("Goose Windows compiler/SDK version is missing")
        versions[key] = value
    tools = {}
    for name in ("cl.exe", "link.exe", "cmake.exe", "protoc.exe", "nasm.exe"):
        path = shutil.which(name)
        if path:
            tools[name] = verifier.sha256(Path(path))
        elif name in ("cl.exe", "link.exe"):
            raise ValueError("Goose Windows MSVC compiler/linker is missing")
    return architecture, target, {"versions": versions, "tool_sha256": tools}


def build_command(cargo, contract, target):
    return [cargo, "+" + contract["rust_toolchain"], "build", "--locked", "-j", "1",
            "--release", "--target", target, "-p", "goose-cli", "--bin", "goose",
            "--no-default-features", "--features", ",".join(contract["features"])]


def build_environment(slot_env, target):
    env = dict(slot_env)
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER",
                "RUSTC_WORKSPACE_WRAPPER", "RUSTC", "RUSTDOC", "CARGO_BUILD_RUSTC",
                "CARGO_BUILD_RUSTFLAGS", "CARGO_TARGET_" + target.upper().replace("-", "_") + "_RUSTFLAGS"):
        env.pop(key, None)
    # Keep upstream Windows stack/link settings and remove dynamic VC runtime dependencies.
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
        "-C", "target-feature=+crt-static", "-C", "link-args=/FORCE:MULTIPLE /STACK:8388608"])
    return env


def save_candidate(entry, source, result, architecture, target, contract, toolchain):
    if verifier.linked(entry) or verifier.pe_architecture(entry) != architecture:
        raise ValueError("Goose candidate is not a native ordinary PE")
    result.mkdir()
    runtime = result / "runtime"
    runtime.mkdir()
    shutil.copyfile(entry, runtime / "goose.exe")
    for original, name in ((source / "LICENSE", "LICENSE"),
                           (source / "crates/goose/src/config/windows-managed-history-LICENSE", "LICENSE.shiju-windows")):
        shutil.copyfile(original, runtime / name)
    receipt = {key: contract[key] for key in (
        "version", "revision", "source_sha256", "patch_sha256", "lock_sha256", "rust_toolchain")}
    receipt.update(target=target, architecture=architecture, toolchain=toolchain,
                   candidate_only=True, cli_local=False, session_model=False,
                   sha256=verifier.sha256(runtime / "goose.exe"))
    (runtime / "build-receipt.json").write_text(json.dumps(receipt, sort_keys=True) + "\n", encoding="utf-8")
    # Stable container metadata; binary reproducibility still depends on matching
    # the recorded native compiler/SDK/tool hashes and the pinned Cargo graph.
    archive = result / f"goose-{contract['version']}-{target}-shiju.zip"
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_STORED) as package:
        for path in sorted(runtime.iterdir()):
            info = zipfile.ZipInfo(path.name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 0
            info.external_attr = 0x20
            package.writestr(info, path.read_bytes())
    candidate = {
        "status": "pending", "candidate": {
            "layout": "standalone", "package": "goose",
            "version": contract["version"] + "-shiju-windows-" + contract["patch_sha256"][:12],
            "bin": "goose.exe", "args": ["acp"],
            "archive_sha256": verifier.sha256(archive),
            "files": {path.name: verifier.sha256(path) for path in sorted(runtime.iterdir())},
            "cli_local": False, "session_model": False,
            "managed_args": ["acp", "--shiju-managed"],
            "session_model_args": ["acp", "--shiju-model-source"],
        },
    }
    (result / "contract-target.json").write_text(json.dumps(candidate, indent=2) + "\n", encoding="utf-8")
    return result


def build(parent, source_archive=None, *, prepare_only=False):
    contract = json.loads((ASSETS / "windows-source.json").read_text(encoding="utf-8"))
    architecture, target, toolchain = verify_host(contract)
    patch = ASSETS / "windows-host.patch"
    verify_digest(patch, contract["patch_sha256"])
    git, cargo = shutil.which("git.exe"), shutil.which("cargo.exe")
    if not git or not cargo:
        raise ValueError("Goose Windows build requires Git and Cargo")
    root = verifier.create_private_root(parent)
    stage = root / "source"
    stage.mkdir()
    cleanup = True
    try:
        archive = stage / "source.tar.gz"
        if source_archive:
            shutil.copyfile(source_archive, archive)
        else:
            curl = Path(os.environ["SystemRoot"]) / "System32/curl.exe"
            subprocess.run([str(curl), "--disable", "--fail", "--silent", "--show-error", "--location",
                            "--proto", "=https", "--proto-redir", "=https", "--max-time", "180",
                            "--output", str(archive), contract["source_url"]],
                           stdin=subprocess.DEVNULL, check=True, timeout=190)
        verify_digest(archive, contract["source_sha256"])
        extract_source(archive, stage, contract["source_root"])
        source = stage / contract["source_root"]
        verify_source(source, contract, patched=False)
        apply_patch(git, source, patch)
        verify_source(source, contract, patched=True)
        if prepare_only:
            cleanup = False
            return source
        with cargo_slot.windows_interrupts() as check:
            with cargo_slot.slot(ROOT, check_interrupt=check) as slot_env:
                env = build_environment(slot_env, target)
                command = build_command(cargo, contract, target)
                with cargo_slot.windows_job(command, source, env, 10, check) as child:
                    status = child.wait()
                check()
                if status:
                    raise subprocess.CalledProcessError(status, command)
                verify_source(source, contract, patched=True)
                entry = Path(env["CARGO_TARGET_DIR"]) / target / "release/goose.exe"
                # Copy only after the Job has drained and while the slot is still held.
                return save_candidate(entry, source, root / "candidate", architecture,
                                      target, contract, toolchain)
    except cargo_slot.SlotCleanupError:
        # The slot owner retains its lock. Keep sources used by any surviving children.
        cleanup = False
        raise
    finally:
        if cleanup:
            shutil.rmtree(stage)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("parent", type=Path, help="existing local parent for a private build directory")
    cli.add_argument("--source-archive", type=Path, help="optional offline fixed v1.57.0 source archive")
    cli.add_argument("--prepare-only", action="store_true", help="retain verified patched sources without building")
    args = cli.parse_args()
    print(build(args.parent.absolute(), args.source_archive, prepare_only=args.prepare_only))
