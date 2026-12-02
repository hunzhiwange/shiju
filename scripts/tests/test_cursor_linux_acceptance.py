"""Unit coverage for Cursor's archive boundary, without a real CLI."""

import hashlib
from io import BytesIO
import json
from pathlib import Path
import runpy
import tarfile
import tempfile
import unittest

PATCH = Path(__file__).resolve().parents[2] / "patches/acp-model-source/cursor/install_linux.py"


def digest(data):
    return hashlib.sha256(data).hexdigest()


class CursorLinuxArchiveTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        script = self.root / PATCH.name
        script.write_bytes(PATCH.read_bytes())
        self.install = runpy.run_path(str(script))["install"]
        self.archive = self.root / "cursor.tar.gz"
        self.runtime = self.root / "runtime"
        self.entry = "dist-package/cursor-agent"
        self.index = "dist-package/index.js"
        self.bridge = "dist-package/session-model.cjs"

    def fixture(self, entries, *, wrong_archive=False):
        with tarfile.open(self.archive, "w:gz") as archive:
            for name, data in entries:
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                entry.mode = 0o755 if name == self.entry else 0o644
                archive.addfile(entry, BytesIO(data))
        contract = {"version": "fixture", "files": {
            self.entry: digest(b"launcher"), self.index: digest(b"patched"), self.bridge: digest(b"bridge"),
        }, "original": {"index.js": digest(b"original")},
            "archive_sha256": "0" * 64 if wrong_archive else digest(self.archive.read_bytes())}
        (self.root / "linux-artifacts.json").write_text(json.dumps(
            {"version": "fixture", "targets": {"x86_64": contract}}))

    def test_extracts_only_original_reviewed_files(self):
        self.fixture([(self.entry, b"launcher"), (self.index, b"original"), (self.bridge, b"bridge")])
        self.install(self.archive, self.runtime, "x86_64")
        self.assertEqual((self.runtime / self.index).read_bytes(), b"original")
        self.assertEqual((self.runtime / self.entry).stat().st_mode & 0o777, 0o700)
        self.assertFalse((self.runtime / self.bridge).exists())

    def test_rejects_wrong_archive_before_creating_runtime(self):
        self.fixture([(self.entry, b"launcher"), (self.index, b"original")], wrong_archive=True)
        with self.assertRaisesRegex(RuntimeError, "archive checksum"):
            self.install(self.archive, self.runtime, "x86_64")
        self.assertFalse(self.runtime.exists())

    def test_rejects_patched_files_in_native_archive(self):
        self.fixture([(self.entry, b"launcher"), (self.index, b"patched")])
        with self.assertRaisesRegex(RuntimeError, "runtime checksum"):
            self.install(self.archive, self.runtime, "x86_64")

    def test_rejects_duplicate_reviewed_entries(self):
        self.fixture([(self.entry, b"launcher"), (self.entry, b"launcher"), (self.index, b"original")])
        with self.assertRaisesRegex(RuntimeError, "duplicate"):
            self.install(self.archive, self.runtime, "x86_64")

    def test_rejects_traversal(self):
        self.fixture([("dist-package/../../outside.txt", b"unexpected")])
        with self.assertRaisesRegex(RuntimeError, "Unsafe Cursor"):
            self.install(self.archive, self.runtime, "x86_64")
        self.assertFalse((self.root / "outside.txt").exists())
