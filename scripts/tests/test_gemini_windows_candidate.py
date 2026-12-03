"""Offline fixtures for the Gemini ZIP preparer; no vendor process or npm runs."""

import base64
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import struct
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from acp_windows import gemini
import verify_acp_windows as verifier

spec = importlib.util.spec_from_file_location(
    "gemini_prepare_windows", ROOT / "patches/acp-model-source/gemini/prepare_windows.py")
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)


def pe(machine, dll=False):
    data = bytearray(200)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 64)
    struct.pack_into("<4sH", data, 64, b"PE\0\0", machine)
    struct.pack_into("<HHH", data, 84, 112, 0x2002 if dll else 2, 0x20b)
    return bytes(data)


def archive(root, name, entries):
    path = root / name
    with tarfile.open(path, "w:gz") as stream:
        for relative, payload in entries.items():
            info = tarfile.TarInfo("package/" + relative)
            info.size = len(payload)
            stream.addfile(info, io.BytesIO(payload))
    payload = path.read_bytes()
    return {"url": "https://fixture.invalid/" + name, "size": len(payload),
            "sha256": hashlib.sha256(payload).hexdigest(),
            "integrity": "sha512-" + base64.b64encode(hashlib.sha512(payload).digest()).decode(),
            "members": {relative: hashlib.sha256(data).hexdigest() for relative, data in entries.items()}}


def fixture(root, architecture):
    machine = gemini.TARGETS[architecture][1]
    node = root / "node.exe"
    node.write_bytes(pe(machine))
    patch_bytes = (b"--- a/bundle/chunk.js\n+++ b/bundle/chunk.js\n"
                   b"@@ -1,1 +1,1 @@\n-stock\n+managed\n")
    candidate = {
        "node": {"size": node.stat().st_size, "sha256": verifier.sha256(node)},
        "npm": {
            gemini.CLI: archive(root, "gemini.tgz", {
                "bundle/gemini.js": b"entry\n", "bundle/chunk.js": b"stock\n",
                "LICENSE": b"fixture license\n", "bundle/extra.js": b"full dependency\n"}),
            gemini.LOADER: archive(root, "loader.tgz", {"index.js": b"loader\n"}),
            f"{gemini.LOADER}-win32-{architecture}": archive(root, "addon.tgz", {
                "conpty.node": pe(machine, dll=True)}),
        },
        "history_patch": {
            "sha256": hashlib.sha256(patch_bytes).hexdigest(),
            "reference_outputs": {"bundle/chunk.js": hashlib.sha256(b"managed\n").hexdigest()},
        },
        "args": ["--experimental-acp"],
        "packaging": {"bin": "node.exe", "script": f"node_modules/{gemini.CLI}/bundle/gemini.js"},
    }
    return candidate, patch_bytes


class GeminiWindowsCandidateTests(unittest.TestCase):
    def test_real_contract_wires_both_architectures_without_enabling_capabilities(self):
        for architecture in gemini.TARGETS:
            candidate, _ = gemini.load_candidate(verifier, architecture)
            self.assertEqual(candidate["packaging"]["archive_format"], "zip")
            self.assertFalse(candidate["packaging"]["capabilities_enabled"])
            self.assertTrue(prepare.runtime_path(candidate["packaging"]["script"]))

    def test_stock_and_managed_zip_are_deterministic_complete_and_closed(self):
        for architecture in gemini.TARGETS:
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                inputs = root / "inputs"
                inputs.mkdir()
                candidate = fixture(inputs, architecture)
                with patch.object(gemini, "load_candidate", return_value=candidate):
                    for variant in ("stock", "managed"):
                        results = []
                        for repeat in range(2):
                            private = root / f"{variant}-{repeat}"
                            private.mkdir()
                            result = prepare.prepare(inputs, private, architecture, variant)
                            results.append(result)
                        self.assertEqual((results[0] / "candidate.json").read_bytes(),
                                         (results[1] / "candidate.json").read_bytes())
                        first, second = (next(result.glob("*.zip")) for result in results)
                        self.assertEqual(first.read_bytes(), second.read_bytes())
                        receipt = json.loads((results[0] / "candidate.json").read_text())
                        artifact = receipt["artifact"]
                        self.assertEqual(receipt["status"], "pending")
                        self.assertNotIn("archive_url", artifact)
                        self.assertFalse(artifact["cli_local"] or artifact["session_model"])
                        self.assertEqual(artifact["archive_sha256"], verifier.sha256(first))
                        with zipfile.ZipFile(first) as stream:
                            self.assertEqual(set(stream.namelist()), set(artifact["files"]))
                            for name, digest in artifact["files"].items():
                                self.assertEqual(hashlib.sha256(stream.read(name)).hexdigest(), digest)
                            prefix = "node_modules/" + gemini.CLI + "/bundle/"
                            self.assertEqual(stream.read(prefix + "extra.js"), b"full dependency\n")
                            self.assertEqual(stream.read(prefix + "chunk.js"),
                                             b"managed\n" if variant == "managed" else b"stock\n")
                            self.assertTrue(all(info.date_time == (1980, 1, 1, 0, 0, 0)
                                                for info in stream.infolist()))
                        with self.assertRaises(FileExistsError):
                            prepare.prepare(inputs, results[0].parent, architecture, variant)
                        self.assertFalse(list(results[0].parent.glob("gemini-prepare-*")))

    def test_tamper_and_wrong_architecture_never_publish(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            inputs = root / "inputs"
            inputs.mkdir()
            candidate, patch_bytes = fixture(inputs, "x64")
            private = root / "private"
            private.mkdir()
            addon = inputs / "addon.tgz"
            addon.write_bytes(b"tampered")
            with patch.object(gemini, "load_candidate", return_value=(candidate, patch_bytes)), \
                    self.assertRaisesRegex(verifier.Failure, "gemini_stock_input_size_mismatch"):
                prepare.prepare(inputs, private, "x64", "stock")
            self.assertEqual(list(private.iterdir()), [])
            candidate, patch_bytes = fixture(inputs, "x64")
            (inputs / "node.exe").write_bytes(pe(0xaa64))
            candidate["node"]["sha256"] = verifier.sha256(inputs / "node.exe")
            with patch.object(gemini, "load_candidate", return_value=(candidate, patch_bytes)), \
                    self.assertRaisesRegex(verifier.Failure, "gemini_node_wrong_architecture"):
                prepare.prepare(inputs, private, "x64", "stock")
            self.assertEqual(list(private.iterdir()), [])

    def test_runtime_paths_match_shared_scope_and_device_constraints(self):
        self.assertTrue(prepare.runtime_path("node_modules/@google/gemini-cli/bundle/gemini.js"))
        for name in ("../escape.js", "bundle/COM1.js", "bundle/com0.js", "bundle/a:b.js",
                     "bundle/AUX.js", "bundle/@other/a.js", "bundle/name.", "bundle//a.js"):
            with self.subTest(name=name):
                self.assertFalse(prepare.runtime_path(name))

    def test_native_helper_must_match_architecture_even_outside_sampled_members(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            helper = root / "OpenConsole.exe"
            helper.write_bytes(pe(0xaa64))
            with self.assertRaisesRegex(verifier.Failure, "gemini_zip_native_wrong_architecture"):
                prepare.verify_native_files(root, "x64")
            self.assertEqual(prepare.verify_native_files(root, "arm64"), ["OpenConsole.exe"])
