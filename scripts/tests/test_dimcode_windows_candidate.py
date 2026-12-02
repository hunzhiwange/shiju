"""Offline candidate preparation boundaries; no vendor process is executed."""

import hashlib
import importlib.util
import io
import json
from pathlib import Path
import struct
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import ANY, Mock, patch
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "prepare_dimcode_windows", ROOT / "patches/acp-model-source/dimcode/prepare_windows.py")
candidate = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(candidate)


def pe(machine):
    data = bytearray(160)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 64)
    data[64:68] = b"PE\0\0"
    struct.pack_into("<H", data, 68, machine)
    struct.pack_into("<HHH", data, 84, 112, 2, 0x20B)
    return bytes(data)


class DimcodeWindowsCandidateTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.archive = self.root / "fixture.tgz"
        self.source = pe(0x8664)
        self.managed = self.source + b"patched"
        metadata = json.dumps(dict(name=candidate.dimcode.PACKAGE, version=candidate.dimcode.VERSION,
                                   os=["win32"], cpu=["x64"])).encode()
        with tarfile.open(self.archive, "w:gz") as package:
            for name, payload in [("package/package.json", metadata),
                                  (candidate.dimcode.MEMBER, self.source)]:
                member = tarfile.TarInfo(name)
                member.size = len(payload)
                package.addfile(member, io.BytesIO(payload))
        self.contract = self.root / "contract.json"
        self.pins = dict(version=candidate.dimcode.VERSION,
                         archive_size=self.archive.stat().st_size,
                         archive_sha256=candidate.verifier.sha256(self.archive),
                         source_sha256=hashlib.sha256(self.source).hexdigest(),
                         managed_sha256=hashlib.sha256(self.managed).hexdigest(),
                         patch_sha256=hashlib.sha256(
                             (candidate.ASSETS / "apply.py").read_bytes().replace(b"\r\n", b"\n")).hexdigest())
        self.write_contract()
        self.apply = Mock(side_effect=lambda source, target, **kwargs: target.write_bytes(self.managed))
        loader = Mock()
        for replacement in (
            patch.object(candidate, "CONTRACT", self.contract),
            patch.object(candidate.importlib.util, "spec_from_file_location",
                         return_value=SimpleNamespace(loader=loader)),
            patch.object(candidate.importlib.util, "module_from_spec",
                         return_value=SimpleNamespace(apply=self.apply)),
        ):
            replacement.start()
            self.addCleanup(replacement.stop)

    def write_contract(self):
        self.contract.write_text(json.dumps({"x86_64": {"candidate": self.pins}}), encoding="utf-8")

    def prepare(self, name):
        root = self.root / name
        root.mkdir()
        return root, candidate.prepare(self.archive, root)

    def test_reproducible_zip_retains_closed_capabilities_and_provenance(self):
        root, result = self.prepare("one")
        _, other = self.prepare("two")
        bundle = result / "dimcode-windows-x64.zip"
        self.assertEqual(bundle.read_bytes(), (other / bundle.name).read_bytes())
        with zipfile.ZipFile(bundle) as package:
            self.assertEqual(package.namelist(), ["dimcode.exe"])
            self.assertEqual(package.read("dimcode.exe"), self.managed)
        receipt = json.loads((result / "prepare-receipt.json").read_text())
        self.assertTrue(receipt["candidate_only"])
        for key in ("managed_launch", "cli_local", "session_model", "mcp", "skills"):
            self.assertIs(receipt[key], False)
        self.assertEqual(receipt["zip_sha256"], candidate.verifier.sha256(bundle))
        self.assertEqual(receipt["source_sha256"], self.pins["source_sha256"])
        self.assertEqual(list(root.iterdir()), [result])
        self.apply.assert_called_with(ANY, ANY,
                                      windows_contract=self.contract)

    def test_rejects_archive_and_patch_tampering_before_patching(self):
        for field, reason in [("archive_sha256", "dimcode_archive_digest_mismatch"),
                              ("patch_sha256", "dimcode_patch_digest_mismatch")]:
            with self.subTest(field=field):
                saved = self.pins[field]
                self.pins[field] = "0" * 64
                self.write_contract()
                root = self.root / field
                root.mkdir()
                with self.assertRaisesRegex(candidate.verifier.Failure, reason):
                    candidate.prepare(self.archive, root)
                self.assertEqual(list(root.iterdir()), [])
                self.pins[field] = saved
        self.apply.assert_not_called()

    def test_rejects_wrong_output_and_cleans_staging(self):
        self.managed = pe(0xAA64)
        self.pins["managed_sha256"] = hashlib.sha256(self.managed).hexdigest()
        self.write_contract()
        root = self.root / "bad-output"
        root.mkdir()
        with self.assertRaisesRegex(candidate.verifier.Failure, "dimcode_candidate_output_mismatch"):
            candidate.prepare(self.archive, root)
        self.assertEqual(list(root.iterdir()), [])

    def test_rejects_output_digest_mismatch(self):
        self.managed += b"unexpected"
        root = self.root / "bad-digest"
        root.mkdir()
        with self.assertRaisesRegex(candidate.verifier.Failure, "dimcode_candidate_output_mismatch"):
            candidate.prepare(self.archive, root)
        self.assertEqual(list(root.iterdir()), [])

    def test_existing_candidate_is_never_overwritten(self):
        root, result = self.prepare("existing")
        receipt = (result / "prepare-receipt.json").read_bytes()
        with self.assertRaises(FileExistsError):
            candidate.prepare(self.archive, root)
        self.assertEqual((result / "prepare-receipt.json").read_bytes(), receipt)
        self.assertEqual(list(root.iterdir()), [result])
