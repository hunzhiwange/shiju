"""Source recipe checks; no upstream build, native OpenCode or network is required."""

import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

RECIPE = Path(__file__).resolve().parents[2] / "patches/acp-model-source/opencode/prepare-windows.py"
spec = importlib.util.spec_from_file_location("opencode_windows_source", RECIPE)
recipe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recipe)


def digest(data):
    return hashlib.sha256(data).hexdigest()


class OpenCodeWindowsSourceTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "upstream"
        self.source.mkdir()
        self.output = self.root / "prepared"
        self.here = self.root / "recipe"
        self.here.mkdir()
        self.path = "packages/opencode/src/server/auth.ts"
        file = self.source / self.path
        file.parent.mkdir(parents=True)
        file.write_bytes(b"original\n")
        tests = self.source / "packages/opencode/test/server"
        tests.mkdir(parents=True)
        (tests / "keep").write_bytes(b"fixture\n")
        self.git("init", "-q")
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "-c", "commit.gpgsign=false", "-c", f"core.hooksPath={self.root / 'no-hooks'}",
                 "commit", "-qm", "fixture")
        commit = self.git("rev-parse", "HEAD").strip()
        patch_bytes = (f"--- a/{self.path}\n+++ b/{self.path}\n@@ -1 +1 @@\n"
                       "-original\n+prepared\n").encode()
        (self.here / "windows-auth.patch").write_bytes(patch_bytes)
        (self.here / "windows-auth.test.ts").write_bytes(b"// fixture test\n")
        self.review = {
            "revision": "fixture", "source_commit": commit,
            "patch_sha256": digest(patch_bytes), "test_sha256": digest(b"// fixture test\n"),
            "files": [{"path": self.path, "original_sha256": digest(b"original\n"),
                       "prepared_sha256": digest(b"prepared\n")}],
        }
        self.save_review()
        self.mock_here = patch.object(recipe, "HERE", self.here)
        self.mock_here.start()
        self.addCleanup(self.mock_here.stop)

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.source), *args], text=True)

    def save_review(self):
        (self.here / "windows-source.json").write_text(json.dumps(self.review), encoding="utf-8")

    def test_prepares_committed_source_and_excludes_local_edits(self):
        (self.source / self.path).write_bytes(b"local edit\n")
        (self.source / "untracked-secret").write_bytes(b"private fixture\n")
        recipe.prepare(self.source, self.output)
        self.assertEqual((self.output / self.path).read_bytes(), b"prepared\n")
        self.assertEqual((self.source / self.path).read_bytes(), b"local edit\n")
        self.assertFalse((self.output / "untracked-secret").exists())
        self.assertFalse((self.output / ".git").exists())
        self.assertEqual((self.output / "packages/opencode/test/server/shiju-windows-auth.test.ts")
                         .read_bytes(), b"// fixture test\n")

    def test_corrupt_patch_is_rejected_before_export(self):
        (self.here / "windows-auth.patch").write_bytes(b"tampered")
        with self.assertRaisesRegex(ValueError, "patch checksum mismatch"):
            recipe.prepare(self.source, self.output)
        self.assertFalse(self.output.exists())

    def test_corrupt_auth_test_is_rejected_before_export(self):
        (self.here / "windows-auth.test.ts").write_bytes(b"tampered")
        with self.assertRaisesRegex(ValueError, "test checksum mismatch"):
            recipe.prepare(self.source, self.output)
        self.assertFalse(self.output.exists())

    def test_wrong_original_source_checksum_cleans_only_new_export(self):
        self.review["files"][0]["original_sha256"] = "0" * 64
        self.save_review()
        with self.assertRaisesRegex(ValueError, "fixed source checksum mismatch"):
            recipe.prepare(self.source, self.output)
        self.assertFalse(self.output.exists())
        self.assertEqual((self.source / self.path).read_bytes(), b"original\n")

    def test_wrong_prepared_source_checksum_cleans_only_new_export(self):
        self.review["files"][0]["prepared_sha256"] = "0" * 64
        self.save_review()
        with self.assertRaisesRegex(ValueError, "prepared source checksum mismatch"):
            recipe.prepare(self.source, self.output)
        self.assertFalse(self.output.exists())
        self.assertEqual((self.source / self.path).read_bytes(), b"original\n")

    def test_existing_directory_and_output_inside_checkout_are_preserved(self):
        self.output.mkdir()
        marker = self.output / "keep"
        marker.write_bytes(b"keep")
        with self.assertRaisesRegex(ValueError, "fresh output"):
            recipe.prepare(self.source, self.output)
        self.assertEqual(marker.read_bytes(), b"keep")
        with self.assertRaisesRegex(ValueError, "outside the upstream checkout"):
            recipe.prepare(self.source, self.source / "child")
        self.assertFalse((self.source / "child").exists())


if __name__ == "__main__":
    unittest.main()
