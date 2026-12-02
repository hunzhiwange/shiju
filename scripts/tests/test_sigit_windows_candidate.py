"""Candidate preparation boundaries; these tests never invoke Cargo or a gateway."""

import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import struct
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
spec = importlib.util.spec_from_file_location(
    "sigit_windows_candidate", ROOT / "patches/acp-model-source/sigit/build_windows.py")
candidate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(candidate)


class SigitWindowsCandidateTests(unittest.TestCase):
    def archive(self, directory, entries):
        archive = directory / "source.tar.gz"
        with tarfile.open(archive, "w:gz") as package:
            for name, kind in entries:
                member = tarfile.TarInfo(name)
                member.type = kind
                member.size = 4 if kind == tarfile.REGTYPE else 0
                member.linkname = "../../outside" if kind in (tarfile.SYMTYPE, tarfile.LNKTYPE) else ""
                package.addfile(member, io.BytesIO(b"data") if member.isfile() else None)
        return archive

    def test_windows_path_aliases_and_hardlinks_are_rejected_before_writes(self):
        for name, kind in [
            ("../outside", tarfile.REGTYPE), ("/root/file", tarfile.REGTYPE),
            ("C:outside", tarfile.REGTYPE), ("root/file:stream", tarfile.REGTYPE),
            ("root/../outside", tarfile.REGTYPE), ("root\\file", tarfile.REGTYPE),
            ("root/file.", tarfile.REGTYPE), ("root/file ", tarfile.REGTYPE),
            ("root/NUL", tarfile.REGTYPE), ("other/file", tarfile.REGTYPE),
            ("root/link", tarfile.LNKTYPE), ("root/FILE", tarfile.REGTYPE),
        ]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                archive = self.archive(directory, [("root/file", tarfile.REGTYPE), (name, kind)])
                stage = directory / "stage"
                stage.mkdir()
                with self.assertRaisesRegex(ValueError, "Unexpected siGit Windows source"):
                    candidate.extract_source(archive, stage, "root")
                self.assertEqual(list(stage.iterdir()), [])

    def test_upstream_development_alias_is_never_materialized(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            archive = self.archive(directory, [("root/src/main.rs", tarfile.REGTYPE),
                                                ("root/alias", tarfile.SYMTYPE)])
            candidate.extract_source(archive, directory, "root")
            self.assertEqual((directory / "root/src/main.rs").read_bytes(), b"data")
            self.assertFalse((directory / "root/alias").is_symlink())
            self.assertFalse((directory / "root/alias").exists())

    def test_rust_host_must_match_native_windows_architecture(self):
        contract = {"rust_toolchain": "1.99.1", "targets": {
            "arm64": "aarch64-pc-windows-msvc", "x64": "x86_64-pc-windows-msvc"}}
        for native in ("x64", "arm64"):
            for rust_host in contract["targets"].values():
                with self.subTest(native=native, rust_host=rust_host):
                    windows = Mock()
                    windows.shell32.IsUserAnAdmin.return_value = False
                    with patch.object(candidate.verifier, "host_architecture", return_value=native), \
                            patch.object(candidate.ctypes, "windll", windows, create=True), \
                            patch.object(candidate.shutil, "which", return_value="rustc.exe"), \
                            patch.object(candidate.subprocess, "check_output", return_value=f"host: {rust_host}\n"):
                        if rust_host == contract["targets"][native]:
                            self.assertEqual(candidate.verify_host(contract), (native, rust_host))
                        else:
                            with self.assertRaisesRegex(ValueError, "Rust host is not native"):
                                candidate.verify_host(contract)

    def test_pe_identity_is_required_before_emitting_candidate_receipt(self):
        contract = json.loads((candidate.ASSETS / "windows-candidate.json").read_text())
        for architecture, machine in (("x64", 0x8664), ("arm64", 0xAA64)):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                entry = directory / "sigit.exe"
                engine = bytearray(90)
                engine[:2] = b"MZ"
                struct.pack_into("<I", engine, 60, 64)
                struct.pack_into("<4sH14xHHH", engine, 64, b"PE\0\0", machine, 112, 2, 0x20B)
                entry.write_bytes(engine)
                result = directory / "candidate"
                other = "arm64" if architecture == "x64" else "x64"
                with self.assertRaisesRegex(ValueError, "PE architecture mismatch"):
                    candidate.save_candidate(entry, result, other, contract["targets"][other], contract)
                self.assertFalse(result.exists())
                candidate.save_candidate(entry, result, architecture, contract["targets"][architecture], contract)
                receipt = json.loads((result / "build-receipt.json").read_text())
                self.assertEqual(receipt["sha256"], hashlib.sha256(engine).hexdigest())
                self.assertTrue(receipt["candidate_only"])
                self.assertFalse(receipt["managed_launch"])
                self.assertFalse(receipt["cli_local"])
                self.assertFalse(receipt["session_model"])
                self.assertFalse(receipt["mcp"])
                self.assertFalse(receipt["skills"])

    def test_tampered_patch_stops_before_creating_private_build_directory(self):
        with patch.object(candidate, "verify_host", return_value=("x64", "x86_64-pc-windows-msvc")), \
                patch.object(candidate.verifier, "sha256", return_value="wrong"), \
                patch.object(candidate.verifier, "create_private_root") as create:
            with self.assertRaisesRegex(ValueError, "digest mismatch for host-boundary.patch"):
                candidate.build(Path("unused"))
            create.assert_not_called()

    def test_source_lock_and_attribution_tampering_is_rejected(self):
        files = (("Cargo.lock", "lock_sha256"), ("LICENSE", "license_sha256"),
                 ("NOTICE", "notice_sha256"))
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary)
            contract = {}
            for name, field in files:
                data = name.encode()
                (source / name).write_bytes(data)
                contract[field] = hashlib.sha256(data).hexdigest()
            candidate.verify_source(source, contract)
            for name, _ in files:
                with self.subTest(name=name):
                    (source / name).write_bytes(b"tampered")
                    with self.assertRaisesRegex(ValueError, "digest mismatch"):
                        candidate.verify_source(source, contract)
                    (source / name).write_bytes(name.encode())

    def test_elevated_build_is_rejected_before_reading_rust_host(self):
        windows = Mock()
        windows.shell32.IsUserAnAdmin.return_value = True
        with patch.object(candidate.verifier, "host_architecture", return_value="x64"), \
                patch.object(candidate.ctypes, "windll", windows, create=True), \
                patch.object(candidate.subprocess, "check_output") as rustc:
            with self.assertRaisesRegex(ValueError, "requires a standard user"):
                candidate.verify_host({})
            rustc.assert_not_called()

    def test_patch_ignores_ambient_git_repository_and_config_injection(self):
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary) / "source"
            source.mkdir()
            poisoned = {"SystemRoot": str(Path(temporary) / "windows"),
                        "GIT_DIR": "wrong-repository", "GIT_WORK_TREE": "wrong-worktree",
                        "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "apply.ignoreWhitespace",
                        "GIT_CONFIG_VALUE_0": "change", "MODEL_SECRET": "must-not-inherit"}
            with patch.dict(os.environ, poisoned), \
                    patch.object(candidate.subprocess, "run") as apply:
                candidate.apply_boundary_patch("git.exe", source, Path("boundary.patch"))
            env = apply.call_args.kwargs["env"]
            for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_CONFIG_COUNT", "MODEL_SECRET"):
                self.assertNotIn(key, env)
            self.assertEqual(env["GIT_CEILING_DIRECTORIES"], str(source.parent))
            self.assertEqual(env["GIT_CONFIG_GLOBAL"], os.devnull)
            self.assertEqual(env["GIT_CONFIG_NOSYSTEM"], "1")
            self.assertTrue(apply.call_args.kwargs["check"])
