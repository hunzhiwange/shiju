"""Cover Auggie's artifact and candidate patch boundaries without launching the CLI."""

import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import auggie

module_spec = importlib.util.spec_from_file_location("auggie_linux_patch", auggie.PATCH_DIR / "apply-linux.py")
linux_patch = importlib.util.module_from_spec(module_spec)
module_spec.loader.exec_module(linux_patch)


class PatchTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.package = Path(directory.name).resolve()
        self.entry = self.package / "augment.mjs"
        self.bridge = self.package / "session-model.mjs"
        self.anchor = linux_patch.CALL.encode("ascii")
        self.original = b"#!/usr/bin/env node\r\n" + self.anchor + b"\r\n"
        self.entry.write_bytes(self.original)
        self.bridge.write_bytes(b"model bridge\n")

    def hashes(self):
        return {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                for path in (self.entry, self.bridge)}

    def test_restricted_patch_preserves_surrounding_bytes(self):
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            linux_patch.apply(self.package)
        patched = self.entry.read_bytes()
        self.assertEqual(patched, self.original.replace(self.anchor, linux_patch.CALL_WITH_ID.encode("ascii")))
        self.assertIn(b'process.platform==="linux"&&process.env.SHIJU_AUGGIE_RESTRICTED==="1"', patched)
        self.assertIn(b'"shiju.auggie.toolCallId":n', patched)
        self.assertEqual(self.bridge.read_bytes(), b"model bridge\n")

    def test_wrong_bridge_does_not_change_entry(self):
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            self.bridge.write_bytes(b"modified bridge")
            with self.assertRaisesRegex(RuntimeError, "reviewed v2 files"):
                linux_patch.apply(self.package)
        self.assertEqual(self.entry.read_bytes(), self.original)

    def test_ambiguous_anchor_does_not_change_entry(self):
        duplicate = self.original + self.anchor
        self.entry.write_bytes(duplicate)
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            with self.assertRaisesRegex(RuntimeError, "anchor mismatch"):
                linux_patch.apply(self.package)
        self.assertEqual(self.entry.read_bytes(), duplicate)

    def test_native_discovery_requires_the_original_entry(self):
        self.entry.chmod(0o700)
        metadata = {"name": "@augmentcode/auggie", "version": "0.37.1"}
        (self.package / "package.json").write_text(json.dumps(metadata))
        launcher = self.package / "auggie"
        launcher.symlink_to(self.entry)
        contract = {"package": metadata["name"], "version": metadata["version"], "bin": self.entry.name,
                    "original": {self.entry.name: self.hashes()[self.entry.name]}, "files": self.hashes()}
        self.assertEqual(auggie.verify_package_entry(launcher, self.package, contract, original=True)[0],
                         self.entry)
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            linux_patch.apply(self.package)
        with self.assertRaisesRegex(AssertionError, "digest mismatch"):
            auggie.verify_package_entry(launcher, self.package, contract, original=True)
