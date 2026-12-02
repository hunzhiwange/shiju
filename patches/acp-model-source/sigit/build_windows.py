#!/usr/bin/env python3
"""Build a private native siGit engine candidate, without enabling managed launch."""

import argparse
import ctypes
import json
import os
from pathlib import Path, PureWindowsPath
import shutil
import subprocess
import sys
import tarfile
import tempfile

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import cargo_slot
import verify_acp_windows as verifier


def verify(path, digest):
    if verifier.sha256(path) != digest:
        raise ValueError(f"siGit Windows candidate digest mismatch for {path.name}")


def extract_source(archive, stage, root):
    # Validate the whole namespace before writing, including Windows aliases and ADS.
    with tarfile.open(archive) as package:
        members = package.getmembers()
        seen = set()
        for member in members:
            path = PureWindowsPath(member.name)
            key = str(path).casefold()
            if (path.is_absolute() or path.drive or "\\" in member.name or ":" in member.name
                    or ".." in path.parts or not path.parts or path.parts[0] != root
                    or key in seen or any(part.endswith((".", " "))
                                          or PureWindowsPath(part).is_reserved() for part in path.parts)
                    or not (member.isdir() or member.isfile() or member.issym())):
                raise ValueError("Unexpected siGit Windows source archive member")
            seen.add(key)
        # Upstream development symlink aliases are not build inputs. Never create links.
        for member in members:
            output = stage.joinpath(*PureWindowsPath(member.name).parts)
            if member.isdir():
                output.mkdir(parents=True, exist_ok=True)
            elif member.isfile():
                output.parent.mkdir(parents=True, exist_ok=True)
                with package.extractfile(member) as source, output.open("xb") as target:
                    shutil.copyfileobj(source, target)


def apply_boundary_patch(git, source, patch):
    # A source directory below the user's checkout must not inherit that repo or
    # an ambient GIT_DIR: git apply could otherwise silently skip every hunk.
    system = Path(os.environ["SystemRoot"])
    env = {
        "SystemRoot": str(system), "WINDIR": str(system),
        "PATH": os.pathsep.join(map(str, (Path(git).parent, system / "System32"))),
        "GIT_CEILING_DIRECTORIES": str(source.parent),
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
    }
    subprocess.run([git, "apply", "--", str(patch)], cwd=source,
                   env=env, check=True, timeout=15)


def verify_source(source, contract):
    for name, field in (("Cargo.lock", "lock_sha256"), ("LICENSE", "license_sha256"),
                        ("NOTICE", "notice_sha256")):
        verify(source / name, contract[field])


def verify_host(contract):
    architecture = verifier.host_architecture()
    if ctypes.windll.shell32.IsUserAnAdmin():
        raise ValueError("siGit Windows candidate build requires a standard user")
    target = contract["targets"][architecture]
    rustc = shutil.which("rustc.exe")
    if not rustc:
        raise ValueError("siGit Windows candidate build requires the pinned Rust toolchain")
    info = subprocess.check_output([rustc, "+" + contract["rust_toolchain"], "-vV"],
                                   timeout=15, text=True)
    if f"host: {target}" not in info.splitlines():
        raise ValueError("siGit Windows candidate Rust host is not native")
    return architecture, target


def save_candidate(entry, result, architecture, target, contract):
    if verifier.pe_architecture(entry) != architecture:
        raise ValueError("siGit Windows candidate PE architecture mismatch")
    result.mkdir()
    shutil.copyfile(entry, result / "sigit.exe")
    receipt = {key: contract[key] for key in (
        "version", "revision", "source_sha256", "patch_sha256", "lock_sha256",
        "license_sha256", "notice_sha256", "rust_toolchain")}
    receipt.update(target=target, architecture=architecture, candidate_only=True,
                   managed_launch=False, cli_local=False, session_model=False,
                   mcp=False, skills=False, sha256=verifier.sha256(result / "sigit.exe"))
    (result / "build-receipt.json").write_text(json.dumps(receipt) + "\n", encoding="utf-8")


def build(parent):
    contract = json.loads((ASSETS / "windows-candidate.json").read_text(encoding="utf-8"))
    architecture, target = verify_host(contract)
    verify(ASSETS / "host-boundary.patch", contract["patch_sha256"])
    git = shutil.which("git.exe")
    cargo = shutil.which("cargo.exe")
    if not git or not cargo:
        raise ValueError("siGit Windows candidate build requires Git and Cargo")
    root = verifier.create_private_root(parent)
    stage = Path(tempfile.mkdtemp(prefix="build-", dir=root))
    cleanup = True
    try:
        archive = stage / "source.tar.gz"
        curl = Path(os.environ["SystemRoot"]) / "System32/curl.exe"
        subprocess.run([str(curl), "--disable", "--fail", "--silent", "--show-error", "--location",
                        "--proto", "=https", "--proto-redir", "=https", "--max-time", "120",
                        "--output", str(archive), contract["source_url"]], check=True, timeout=130)
        verify(archive, contract["source_sha256"])
        source = stage / contract["source_root"]
        extract_source(archive, stage, source.name)
        verify_source(source, contract)
        apply_boundary_patch(git, source, ASSETS / "host-boundary.patch")
        # Keep both caches in one slot; await Job cleanup before copying under that slot.
        with cargo_slot.windows_interrupts() as check:
            with cargo_slot.slot(ROOT, check_interrupt=check) as env:
                # Preserve upstream static CRT linkage even with an ambient RUSTFLAGS.
                env.pop("CARGO_ENCODED_RUSTFLAGS", None)
                env["RUSTFLAGS"] = "-C target-feature=+crt-static"
                command = [cargo, "+" + contract["rust_toolchain"], "build", "--locked", "-j", "1",
                           "--target", target, "-p", "sigit", "--bin", "sigit"]
                with cargo_slot.windows_job(command, source, env, 10, check) as child:
                    status = child.wait()
                check()
                if status:
                    raise subprocess.CalledProcessError(status, command)
                entry = Path(env["CARGO_TARGET_DIR"]) / target / "debug/sigit.exe"
                verify_source(source, contract)
                result = root / "candidate"
                save_candidate(entry, result, architecture, target, contract)
                for name in ("LICENSE", "NOTICE"):
                    shutil.copyfile(source / name, result / name)
    except cargo_slot.SlotCleanupError:
        # A retained slot may still have children using this source tree.
        cleanup = False
        raise
    finally:
        if cleanup:
            shutil.rmtree(stage)
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("parent", type=Path, help="existing parent for an owner-only build directory")
    print(build(cli.parse_args().parent.absolute()))
