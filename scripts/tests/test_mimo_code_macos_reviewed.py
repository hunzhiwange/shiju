"""MiMo build provenance and private assembly boundaries; no native CLI launches."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "mimo_macos_reviewed", ROOT / "patches/acp-model-source/mimo-code/build-macos-reviewed.py"
)
builder = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(builder)
CONTRACT = json.loads((builder.REGISTRY / "contracts.json").read_text())["mimo-code"]


def artifact(runtime, data=bytes.fromhex("cffaedfe0c000001") + b"fixture"):
    runtime.mkdir(parents=True)
    (runtime / "mimo").write_bytes(data)
    receipt = {field: CONTRACT[field] for field in ("version", "source_sha256", "patch_sha256")}
    receipt["sha256"] = hashlib.sha256(data).hexdigest()
    (runtime / "build-receipt.json").write_text(json.dumps(receipt))
    return receipt


class MiMoMacosReviewedTests(unittest.TestCase):
    def test_accepts_matching_provenance_and_native_header(self):
        with tempfile.TemporaryDirectory() as temporary:
            runtime = Path(temporary) / "runtime"
            receipt = artifact(runtime)
            self.assertEqual(builder.verify_receipt(runtime, CONTRACT), receipt)

    def test_rejects_modified_source_patch_version_or_executable(self):
        for field in ("version", "source_sha256", "patch_sha256", "sha256"):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                runtime = Path(temporary) / "runtime"
                receipt = artifact(runtime)
                receipt[field] = "wrong"
                (runtime / "build-receipt.json").write_text(json.dumps(receipt))
                with self.assertRaisesRegex(ValueError, "mismatch"):
                    builder.verify_receipt(runtime, CONTRACT)

    def test_rejects_wrong_native_target_even_with_matching_digest(self):
        with tempfile.TemporaryDirectory() as temporary:
            runtime = Path(temporary) / "runtime"
            artifact(runtime, bytes.fromhex("cffaedfe07000001") + b"intel")
            with self.assertRaisesRegex(ValueError, "Darwin arm64"):
                builder.verify_receipt(runtime, CONTRACT)

    def test_host_rejected_before_any_assembly(self):
        for host in (("Darwin", "x86_64"), ("Linux", "arm64")):
            with self.subTest(host=host), patch.object(builder.platform, "system", return_value=host[0]), \
                    patch.object(builder.platform, "machine", return_value=host[1]), \
                    patch.object(builder.subprocess, "run") as run:
                with self.assertRaisesRegex(ValueError, "native Darwin arm64"):
                    builder.build(Path("unused"))
                run.assert_not_called()

    def test_assembly_uses_production_installer_and_keeps_private_runtime(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary).resolve() / "new-build"

            def install(command, **kwargs):
                assets, runtime = Path(command[2]), Path(command[3])
                self.assertEqual(command[1], str(builder.REGISTRY / "install.py"))
                self.assertEqual(command[4:], ["mimo-code"])
                self.assertEqual(set(kwargs["env"]), {"PATH", "HOME", "CI"})
                self.assertNotEqual(kwargs["env"]["HOME"], str(Path.home()))
                artifact(runtime)
                source = assets / "mimo-code-source/XiaomiMiMo-MiMo-Code-3704f8d"
                source.mkdir(parents=True)
                (source / "bun.lock").write_bytes(b"lock")
                (assets / "mimo-code-source.tar.gz").write_bytes(b"source")
                (assets / "mimo-code-bun.tgz").write_bytes(b"bun")

            original_digest = builder.digest

            def pinned_digest(path):
                return {"bun.lock": builder.LOCK_SHA256,
                        "mimo-code-source.tar.gz": CONTRACT["source_sha256"],
                        "mimo-code-bun.tgz": CONTRACT["bun_sha256"]}.get(path.name) or original_digest(path)

            with patch.object(builder.platform, "system", return_value="Darwin"), \
                    patch.object(builder.platform, "machine", return_value="arm64"), \
                    patch.object(builder.os, "geteuid", return_value=501), \
                    patch.object(builder.subprocess, "run", side_effect=install) as run, \
                    patch.object(builder, "digest", side_effect=pinned_digest):
                runtime = builder.build(output)
            self.assertEqual(runtime, output / "config/acp-runtime" / builder.REVISION)
            self.assertEqual(output.stat().st_mode & 0o777, 0o700)
            receipt = json.loads((runtime / "build-receipt.json").read_text())
            self.assertEqual(receipt["bun_sha256"], CONTRACT["bun_sha256"])
            self.assertEqual(receipt["lock_sha256"], builder.LOCK_SHA256)
            self.assertIs(receipt["native_acceptance"], False)
            self.assertEqual(run.call_count, 1)

    def test_existing_output_or_repository_output_is_never_overwritten(self):
        with tempfile.TemporaryDirectory() as temporary, \
                patch.object(builder.platform, "system", return_value="Darwin"), \
                patch.object(builder.platform, "machine", return_value="arm64"), \
                patch.object(builder.os, "geteuid", return_value=501), \
                patch.object(builder.subprocess, "run") as run:
            with self.assertRaises(FileExistsError):
                builder.build(Path(temporary))
            with self.assertRaisesRegex(ValueError, "outside the repository"):
                builder.build(ROOT / "unused-task13-build")
            run.assert_not_called()
