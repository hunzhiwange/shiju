"""Pinned private initialization preparation; no compilation or native execution."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/stakpak"
spec = importlib.util.spec_from_file_location("stakpak_initialization_prepare", ASSETS / "prepare_windows.py")
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)


class StakpakInitializationTests(unittest.TestCase):
    def fixture(self, root):
        assets = root / "assets"
        source = root / "source"
        assets.mkdir()
        source.mkdir()
        (source / "input.rs").write_bytes(b"before")
        patch = assets / "windows-initialization.patch"
        patch.write_bytes(b"fixed fixture patch")
        sha = lambda value: hashlib.sha256(value).hexdigest()
        contract = {
            "after": "windows-session-pipe.patch", "patch_sha256": prepare.digest(patch),
            "input_files": {"input.rs": sha(b"before")},
            "output_files": {"input.rs": sha(b"after")},
        }
        (assets / "windows-initialization.json").write_text(json.dumps(contract))
        return assets, source, contract

    def test_bad_input_is_rejected_before_the_patch_runs(self):
        with tempfile.TemporaryDirectory() as temporary:
            assets, source, _ = self.fixture(Path(temporary))
            (source / "input.rs").write_bytes(b"other source")
            with mock.patch.object(prepare, "ASSETS", assets), mock.patch.object(prepare, "apply") as apply:
                with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                    prepare.apply_initialization("git", source)
                apply.assert_not_called()

    def test_output_is_checked_after_applying_the_exact_layer(self):
        with tempfile.TemporaryDirectory() as temporary:
            assets, source, contract = self.fixture(Path(temporary))
            with mock.patch.object(prepare, "ASSETS", assets), mock.patch.object(prepare, "apply") as apply:
                with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                    prepare.apply_initialization("git", source)
                apply.assert_called_once_with("git", source, assets / "windows-initialization.patch", pinned_zero_context=True)
                apply.side_effect = lambda *_, **__: (source / "input.rs").write_bytes(b"after")
                self.assertEqual(prepare.apply_initialization("git", source), contract)

    def test_patch_tamper_is_rejected_without_touching_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            assets, source, _ = self.fixture(Path(temporary))
            (assets / "windows-initialization.patch").write_bytes(b"tampered")
            with mock.patch.object(prepare, "ASSETS", assets), mock.patch.object(prepare, "apply") as apply:
                with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                    prepare.apply_initialization("git", source)
                apply.assert_not_called()
                self.assertEqual((source / "input.rs").read_bytes(), b"before")


if __name__ == "__main__":
    unittest.main()
