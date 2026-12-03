"""Deterministic CodeBuddy patch bytes and preflight failures on every host."""

import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "codebuddy_patch", ROOT / "patches/acp-model-source/codebuddy/apply.py",
)
codebuddy_patch = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(codebuddy_patch)


class CodeBuddyPatchTests(unittest.TestCase):
    def fixture(self, root):
        (root / "package.json").write_bytes(json.dumps({
            "name": "@tencent-ai/codebuddy-code", "version": "2.179.3",
            "description": "中文包",
        }, ensure_ascii=False).encode("utf-8"))
        manifest = {"version": "2.179.3", "files": []}
        for name in ("headless.js", "interactive.js"):
            source = "// 中文\nconst value = 'before';\n".encode("utf-8")
            (root / name).write_bytes(source)
            manifest["files"].append({
                "path": name, "sha256": hashlib.sha256(source).hexdigest(),
                "replacements": [["'before'", "'修改后'"]],
            })
        return manifest

    def test_patch_preserves_utf8_and_lf_without_text_io(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = self.fixture(root)
            # Text IO would use Windows locale/newline defaults; prohibit that path.
            with (patch.object(Path, "write_text", side_effect=AssertionError("text output")),
                  patch.object(Path, "read_text", side_effect=AssertionError("text input"))):
                codebuddy_patch.apply(root, manifest)
            for row in manifest["files"]:
                self.assertEqual((root / row["path"]).read_bytes(),
                                 "// 中文\nconst value = '修改后';\n".encode("utf-8"))

    def test_all_bundles_are_checked_before_any_write(self):
        for failure in ("checksum", "context"):
            with self.subTest(failure=failure), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                manifest = self.fixture(root)
                originals = {row["path"]: (root / row["path"]).read_bytes()
                             for row in manifest["files"]}
                row = manifest["files"][-1]
                if failure == "checksum":
                    row["sha256"] = "0" * 64
                else:
                    row["replacements"] = [["missing", "replacement"]]
                with self.assertRaisesRegex(SystemExit, failure + " mismatch"):
                    codebuddy_patch.apply(root, manifest)
                for name, original in originals.items():
                    self.assertEqual((root / name).read_bytes(), original)

    def test_package_identity_mismatch_does_not_write(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = self.fixture(root)
            manifest["version"] = "unexpected"
            with self.assertRaisesRegex(SystemExit, "package identity mismatch"):
                codebuddy_patch.apply(root, manifest)
            self.assertIn(b"'before'", (root / "headless.js").read_bytes())
