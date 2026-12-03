"""Pinned OMP source overlay and Windows extraction boundaries (no build)."""
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/omp"
SPEC = importlib.util.spec_from_file_location("omp_prepare", ASSETS / "prepare_windows.py")
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)


class OmpSourceTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_overlay_preserves_stock_source_and_installs_only_fixed_entry(self):
        source = self.root / "source"
        source.mkdir()
        stock = source / "stock.ts"
        stock.write_bytes(b"stock")
        target = source / "entry.ts"
        manifest = {"source_files": {"stock.ts": hashlib.sha256(b"stock").hexdigest()},
                    "overlay": {"windows-entry.ts": {"destination": "entry.ts",
                        "sha256": hashlib.sha256((ASSETS / "windows-entry.ts").read_bytes()).hexdigest()}}}
        prepare.overlay(source, manifest)
        self.assertEqual(stock.read_bytes(), b"stock")
        self.assertEqual(target.read_bytes(), (ASSETS / "windows-entry.ts").read_bytes())
        with self.assertRaisesRegex(ValueError, "cannot replace"):
            prepare.overlay(source, manifest)

    def test_stock_source_mismatch_is_rejected_before_overlay(self):
        source = self.root
        (source / "stock.ts").write_bytes(b"tampered")
        with self.assertRaisesRegex(ValueError, "identity mismatch"):
            prepare.overlay(source, {"source_files": {"stock.ts": "0" * 64},
                                     "overlay": {"must-not-be-read": {}}})

    def test_archive_rejects_windows_aliases_links_and_traversal(self):
        for name in ["root/../escape", "root/file:ads", "root/CON", "root/file.",
                     "root\\file", "C:/root/file", "other/file", "root/link"]:
            with self.subTest(name=name):
                archive = self.root / "source.tgz"
                with tarfile.open(archive, "w:gz") as output:
                    member = tarfile.TarInfo(name)
                    if name == "root/link":
                        member.type = tarfile.SYMTYPE
                        member.linkname = "outside"
                    output.addfile(member, io.BytesIO())
                with self.assertRaisesRegex(ValueError, "source member"):
                    prepare.extract_source(archive, self.root, "root")
                self.assertFalse((self.root / "root").exists())

    def test_archive_extracts_regular_source_and_rejects_case_aliases(self):
        archive = self.root / "source.tgz"
        for names in [["root/file"], ["root/file", "root/FILE"]]:
            with self.subTest(names=names):
                with tarfile.open(archive, "w:gz") as output:
                    for name in names:
                        member = tarfile.TarInfo(name)
                        member.size = 2
                        output.addfile(member, io.BytesIO(b"ok"))
                if len(names) == 1:
                    prepare.extract_source(archive, self.root, "root")
                    self.assertEqual((self.root / "root/file").read_bytes(), b"ok")
                else:
                    with self.assertRaisesRegex(ValueError, "source member"):
                        prepare.extract_source(archive, self.root, "root")

    def test_download_checks_integrity_before_any_source_is_consumed(self):
        class Response(io.BytesIO):
            url = "https://example.invalid/pinned.tgz"
        payload = b"source bytes"
        sri = "sha512-" + prepare.base64.b64encode(hashlib.sha512(payload).digest()).decode()
        with patch.object(prepare, "urlopen", side_effect=lambda *a, **kw: Response(payload)):
            prepare.download(Response.url, self.root / "good", integrity=sri)
            with self.assertRaisesRegex(ValueError, "identity mismatch"):
                prepare.download(Response.url, self.root / "bad", integrity="sha512-wrong")

    def test_manifest_pins_overlay_bun_and_native_sources_for_each_architecture(self):
        manifest = json.loads((ASSETS / "windows-source.json").read_text())
        self.assertEqual(manifest["status"], "not_deployed")
        self.assertEqual(set(manifest["targets"]), {"x64", "arm64"})
        for name, item in manifest["overlay"].items():
            self.assertEqual(hashlib.sha256((ASSETS / name).read_bytes()).hexdigest(), item["sha256"])
        for target in manifest["targets"].values():
            self.assertEqual(target["bun"]["version"], "1.4.4")
            self.assertEqual(target["natives"]["version"], manifest["version"])
            self.assertEqual(set(target["natives"]["files"].values()),
                             set(target["natives"]["file_sha256"]))

    def test_native_addons_require_dll_identity_and_exact_machine(self):
        image = self.root / "native.node"
        for architecture, machine in [("x64", 0x8664), ("arm64", 0xAA64)]:
            with self.subTest(architecture=architecture):
                data = bytearray(256)
                data[:2] = b"MZ"
                data[60:64] = (128).to_bytes(4, "little")
                data[128:132] = b"PE\0\0"
                data[132:134] = machine.to_bytes(2, "little")
                data[148:150] = (112).to_bytes(2, "little")
                data[150:152] = (0x2002).to_bytes(2, "little")
                data[152:154] = (0x20B).to_bytes(2, "little")
                image.write_bytes(data)
                self.assertEqual(prepare.addon_architecture(image), architecture)
                data[150:152] = (2).to_bytes(2, "little")
                image.write_bytes(data)
                with self.assertRaisesRegex(ValueError, "must be a PE32\\+ DLL"):
                    prepare.addon_architecture(image)
