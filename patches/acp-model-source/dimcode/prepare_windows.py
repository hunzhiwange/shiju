"""Prepare a private fixed x64 ZIP candidate; never install or enable DimCode."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import sys
import tempfile
import zipfile

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import verify_acp_windows as verifier
from acp_windows import dimcode

CONTRACT = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/windows/dimcode.json"


def prepare(archive, root):
    """root is a newly created owner-only directory, never a published runtime."""
    candidate = json.loads(CONTRACT.read_text(encoding="utf-8"))["x86_64"]["candidate"]
    patch = ASSETS / "apply.py"
    verifier.check(hashlib.sha256(patch.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
                   == candidate["patch_sha256"], "dimcode_patch_digest_mismatch")
    stage = Path(tempfile.mkdtemp(prefix="prepare-", dir=root))
    try:
        source = stage / "stock.exe"
        dimcode.check_archive(verifier, archive, candidate, source)
        verifier.check(verifier.pe_architecture(source) == "x64", "dimcode_candidate_pe_mismatch")
        spec = importlib.util.spec_from_file_location("dimcode_windows_patch", patch)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        entry = stage / "dimcode.exe"
        module.apply(source, entry, windows_contract=CONTRACT)
        verifier.check(verifier.sha256(entry) == candidate["managed_sha256"]
                       and verifier.pe_architecture(entry) == "x64", "dimcode_candidate_output_mismatch")
        bundle = stage / "dimcode-windows-x64.zip"
        # Fixed metadata makes the reviewed ZIP reproducible across host clocks.
        info = zipfile.ZipInfo("dimcode.exe", date_time=(1980, 1, 1, 0, 0, 0))
        info.create_system = 0
        info.external_attr = 0x20
        with zipfile.ZipFile(bundle, "x", compression=zipfile.ZIP_STORED) as output:
            output.writestr(info, entry.read_bytes())
        receipt = {key: candidate[key] for key in (
            "version", "archive_sha256", "source_sha256", "managed_sha256", "patch_sha256")}
        receipt.update(candidate_only=True, architecture="x64", managed_launch=False,
                       cli_local=False, session_model=False, mcp=False, skills=False,
                       zip_sha256=verifier.sha256(bundle), zip_size=bundle.stat().st_size)
        (stage / "prepare-receipt.json").write_text(
            json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
        # Exclusive publication: an existing candidate must never be replaced.
        result = root / "candidate"
        result.mkdir()
        try:
            for name in (bundle.name, "prepare-receipt.json"):
                shutil.copyfile(stage / name, result / name)
        except BaseException:
            shutil.rmtree(result)
            raise
        return result
    finally:
        shutil.rmtree(stage)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("archive", type=Path, help="absolute path to the fixed upstream npm TGZ")
    cli.add_argument("parent", type=Path, help="existing parent for a new owner-only directory")
    args = cli.parse_args()
    verifier.check(verifier.host_architecture() == "x64", "dimcode_candidate_requires_native_x64")
    root = verifier.create_private_root(args.parent.absolute())
    try:
        result = prepare(args.archive, root)
    except BaseException:
        shutil.rmtree(root)
        raise
    print(result)
