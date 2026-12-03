"""Candidate packaging boundary; no compilation or native execution."""
import importlib.util
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest import mock

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/stakpak"
spec = importlib.util.spec_from_file_location("stakpak_packaging_prepare", ASSETS / "prepare_windows.py")
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)
with mock.patch.dict(sys.modules, {"prepare_windows": prepare}):
    spec = importlib.util.spec_from_file_location("stakpak_windows_package", ASSETS / "package_windows_chat.py")
    packaging = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(packaging)


class StakpakWindowsChatPackageTests(unittest.TestCase):
    def test_pe_machine_must_match_the_requested_architecture(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "candidate.exe"
            for machine, expected in ((0x8664, "x86_64"), (0xaa64, "aarch64"), (0x14c, None)):
                data = bytearray(128)
                data[:2] = b"MZ"
                data[0x3c:0x40] = struct.pack("<I", 64)
                data[64:68] = b"PE\0\0"
                data[68:70] = struct.pack("<H", machine)
                path.write_bytes(data)
                self.assertEqual(packaging.pe_target(path), expected)
            path.write_bytes(b"MZ")
            with self.assertRaises(ValueError):
                packaging.pe_target(path)

    def test_stale_source_receipt_cannot_produce_an_install_contract(self):
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary) / "source"
            source.mkdir()
            (source / "shiju-windows-candidate.json").write_text(json.dumps({"prepared": True}))
            output = Path(temporary) / "output"
            with self.assertRaises(ValueError):
                packaging.package(source, Path(temporary) / "missing.exe", output, "x86_64")
            self.assertFalse(output.exists())

    def test_package_exports_only_pending_native_identity_and_preserves_license(self):
        import hashlib
        import zipfile
        contract = json.loads((ASSETS / "windows-source.json").read_text())
        pipe = json.loads((ASSETS / "windows-session-pipe.json").read_text())
        initialization = json.loads((ASSETS / "windows-initialization.json").read_text())
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "source"
            source.mkdir()
            (source / "LICENSE").write_bytes(b"fixture license")
            (source / "shiju-windows-candidate.json").write_text(json.dumps({
                "initialization": initialization, "session_pipe": pipe,
                "source_sha256": contract["source_sha256"], "revision": contract["revision"],
                "rust_toolchain": contract["rust_toolchain"], "prepared": True, "built": False,
            }))
            executable = root / "stakpak-windows-chat.exe"
            data = bytearray(128)
            data[:2] = b"MZ"
            data[0x3c:0x40] = struct.pack("<I", 64)
            data[64:68] = b"PE\0\0"
            data[68:70] = struct.pack("<H", 0x8664)
            executable.write_bytes(data)
            with mock.patch.object(packaging, "verify"):
                with self.assertRaises(ValueError):
                    packaging.package(source, executable, root / "wrong-architecture", "aarch64")
                self.assertFalse((root / "wrong-architecture").exists())
                first = packaging.package(source, executable, root / "first", "x86_64")
                second = packaging.package(source, executable, root / "second", "x86_64")
            identity = json.loads((first / "contract-target.json").read_text())
            self.assertEqual(identity["status"], "pending")
            self.assertFalse(identity["native_acceptance"])
            self.assertFalse(identity["candidate"]["session_model"])
            self.assertFalse(identity["candidate"]["cli_local"])
            self.assertEqual(identity["candidate"]["bin"], "stakpak-windows-chat.exe")
            self.assertEqual(identity["candidate"]["args"], ["acp"])
            archives = [next(directory.glob("*.zip")) for directory in (first, second)]
            self.assertEqual(archives[0].read_bytes(), archives[1].read_bytes())
            self.assertEqual(identity["candidate"]["archive_sha256"], hashlib.sha256(archives[0].read_bytes()).hexdigest())
            with zipfile.ZipFile(archives[0]) as archive:
                self.assertEqual(set(archive.namelist()), {"stakpak-windows-chat.exe", "LICENSE", "build-receipt.json"})
                self.assertEqual(archive.read("LICENSE"), b"fixture license")
                self.assertEqual(hashlib.sha256(archive.read("stakpak-windows-chat.exe")).hexdigest(), identity["candidate"]["files"]["stakpak-windows-chat.exe"])
