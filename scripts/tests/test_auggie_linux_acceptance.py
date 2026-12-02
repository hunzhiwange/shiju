"""Cover Auggie's artifact and candidate patch boundaries without launching the CLI."""

from base64 import b64encode
import hashlib
import importlib.util
from io import BytesIO
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import auggie, auggie_linux_acceptance as acceptance
from verify_acp_approval import GatewayError

module_spec = importlib.util.spec_from_file_location("auggie_linux_patch", auggie.PATCH_DIR / "apply-linux.py")
linux_patch = importlib.util.module_from_spec(module_spec)
module_spec.loader.exec_module(linux_patch)


class StagingTests(unittest.TestCase):
    def archive(self, *, symlink=False):
        entry = b"native Auggie fixture"
        manifest = {"name": "@augmentcode/auggie", "version": "0.37.1"}
        archive_bytes = BytesIO()
        with tarfile.open(fileobj=archive_bytes, mode="w:gz") as archive:
            for name, contents in (("package.json", json.dumps(manifest).encode()), ("augment.mjs", entry)):
                member = tarfile.TarInfo("package/" + name)
                if symlink and name == "augment.mjs":
                    member.type = tarfile.SYMTYPE
                    member.linkname = "/outside"
                    archive.addfile(member)
                else:
                    member.size = len(contents)
                    archive.addfile(member, BytesIO(contents))
        payload = archive_bytes.getvalue()
        contract = {"package": manifest["name"], "version": manifest["version"], "bin": "augment.mjs",
                    "integrity": "sha512-" + b64encode(hashlib.sha512(payload).digest()).decode("ascii"),
                    "original": {"augment.mjs": hashlib.sha256(entry).hexdigest()}}
        return payload, contract, entry

    def test_stages_only_the_verified_native_package(self):
        payload, contract, content = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            entry = acceptance.stage_native(payload, package, contract)
            self.assertEqual(entry.read_bytes(), content)
            self.assertEqual({file.name for file in package.iterdir()}, {"package.json", "augment.mjs"})

    def test_rejects_a_modified_archive_before_staging(self):
        payload, contract, _ = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            with self.assertRaisesRegex(ValueError, "integrity mismatch"):
                acceptance.stage_native(payload + b"modified", package, contract)
            self.assertFalse(package.exists())

    def test_rejects_a_link_even_with_a_matching_archive_digest(self):
        payload, contract, _ = self.archive(symlink=True)
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            with self.assertRaisesRegex(ValueError, "archive layout"):
                acceptance.stage_native(payload, package, contract)
            self.assertFalse(package.exists())

    def test_gateway_records_the_exact_install_refusal(self):
        from unittest.mock import Mock

        context = Mock()
        context.request.side_effect = [
            json.dumps({"supported": False, "commands": []}),
            GatewayError(400, acceptance.INSTALL_ROUTE, "该 ACP 暂无一键安装命令，请使用官方安装器"),
        ]
        acceptance.check_install_gate(context)
        context.check.assert_called_once_with("installation", True)
        context.rejection.assert_called_once_with("installation", True)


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
