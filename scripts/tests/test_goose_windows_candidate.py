"""Offline unit coverage for Goose's Windows source/candidate boundaries."""

from contextlib import contextmanager, nullcontext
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
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "goose_windows_candidate", ROOT / "patches/acp-model-source/goose/build_windows.py")
goose = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(goose)


def source_archive(path, entries):
    with tarfile.open(path, "w:gz") as bundle:
        for name, kind in entries:
            member = tarfile.TarInfo(name)
            if kind == "directory":
                member.type = tarfile.DIRTYPE
                bundle.addfile(member)
            elif kind == "symlink":
                member.type, member.linkname = tarfile.SYMTYPE, "hermit"
                bundle.addfile(member)
            else:
                member.size = 7
                bundle.addfile(member, io.BytesIO(b"fixture"))


def pe(path, machine=0x8664):
    data = bytearray(90)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 64)
    data[64:68] = b"PE\0\0"
    struct.pack_into("<H", data, 68, machine)
    struct.pack_into("<HHH", data, 84, 112, 2, 0x20B)
    path.write_bytes(data)


class GooseWindowsCandidateTests(unittest.TestCase):
    def test_source_extraction_rejects_windows_aliases_before_writing(self):
        for name in ("../escape", "goose-1.57.0/../escape", "goose-1.57.0/CON.txt",
                     "goose-1.57.0/a:stream", "goose-1.57.0/name.",
                     "goose-1.57.0/a\\escape", "C:/escape", "goose-1.57.0/./file",
                     "goose-1.57.0/COM¹.txt", "goose-1.57.0/NUL .txt"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                archive = root / "source.tar.gz"
                source_archive(archive, [("goose-1.57.0/safe", "file"), (name, "file")])
                stage = root / "stage"
                stage.mkdir()
                with self.assertRaisesRegex(ValueError, "Unsafe Goose Windows source member"):
                    goose.extract_source(archive, stage, "goose-1.57.0")
                self.assertEqual(list(stage.iterdir()), [])

    def test_source_extraction_rejects_collisions_and_link_ancestors(self):
        cases = [
            [("goose-1.57.0/File", "file"), ("goose-1.57.0/file", "file")],
            [("goose-1.57.0/file", "file"), ("goose-1.57.0/file/child", "file")],
            [("goose-1.57.0/bin/tool", "symlink"), ("goose-1.57.0/bin/tool/child", "file")],
            [("goose-1.57.0/src/link", "symlink")],
        ]
        for entries in cases:
            with self.subTest(entries=entries), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                archive = root / "source.tar.gz"
                source_archive(archive, entries)
                stage = root / "stage"
                stage.mkdir()
                with self.assertRaises(ValueError):
                    goose.extract_source(archive, stage, "goose-1.57.0")
                self.assertEqual(list(stage.iterdir()), [])

    def test_developer_links_are_skipped_without_removing_regular_build_inputs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "source.tar.gz"
            source_archive(archive, [("goose-1.57.0/bin/cargo", "symlink"),
                                    ("goose-1.57.0/Cargo.lock", "file")])
            stage = root / "stage"
            stage.mkdir()
            goose.extract_source(archive, stage, "goose-1.57.0")
            self.assertFalse((stage / "goose-1.57.0/bin/cargo").exists())
            self.assertEqual((stage / "goose-1.57.0/Cargo.lock").read_bytes(), b"fixture")

    def test_source_hashes_detect_patch_skip_and_post_build_modification(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "LICENSE").write_bytes(b"license")
            (root / "Cargo.lock").write_bytes(b"before")
            (root / "code.rs").write_bytes(b"patched")
            digest = lambda value: hashlib.sha256(value).hexdigest()
            contract = {"license_sha256": digest(b"license"), "upstream_lock_sha256": digest(b"before"),
                        "lock_sha256": digest(b"after"), "patched_files": {"code.rs": digest(b"patched")}}
            goose.verify_source(root, contract, patched=False)
            with self.assertRaisesRegex(ValueError, "checksum mismatch: Cargo.lock"):
                goose.verify_source(root, contract, patched=True)
            (root / "Cargo.lock").write_bytes(b"after")
            goose.verify_source(root, contract, patched=True)
            (root / "code.rs").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "checksum mismatch: code.rs"):
                goose.verify_source(root, contract, patched=True)

    def test_both_native_builds_use_the_fixed_graph_and_preserve_slot_caches(self):
        contract = json.loads((goose.ASSETS / "windows-source.json").read_text(encoding="utf-8"))
        for target in contract["targets"].values():
            command = goose.build_command("cargo.exe", contract, target)
            self.assertIn("--locked", command)
            self.assertEqual(command[command.index("--target") + 1], target)
            self.assertEqual(command[command.index("-p") + 1], "goose-cli")
            self.assertEqual(command[command.index("--features") + 1], "rustls-tls,bundled-mcp")
            slot = {"CARGO_TARGET_DIR": "slot", "CARGO_BUILD_BUILD_DIR": "slot",
                    "SHIJU_CARGO_SLOT_TOKEN": "owned", "RUSTFLAGS": "unsafe",
                    "CARGO_ENCODED_RUSTFLAGS": "unsafe", "RUSTC_WRAPPER": "foreign"}
            env = goose.build_environment(slot, target)
            self.assertEqual(env["CARGO_TARGET_DIR"], env["CARGO_BUILD_BUILD_DIR"])
            self.assertEqual(env["SHIJU_CARGO_SLOT_TOKEN"], "owned")
            self.assertNotIn("RUSTFLAGS", env)
            self.assertNotIn("RUSTC_WRAPPER", env)
            self.assertIn("target-feature=+crt-static", env["CARGO_ENCODED_RUSTFLAGS"])
            self.assertEqual(slot["RUSTFLAGS"], "unsafe")

    def test_cross_host_toolchain_is_rejected_before_any_build(self):
        contract = {"targets": {"arm64": "aarch64-pc-windows-msvc"}, "rust_toolchain": "1.99.0"}
        windll = SimpleNamespace(shell32=SimpleNamespace(IsUserAnAdmin=lambda: False))
        with patch.object(goose.verifier, "host_architecture", return_value="arm64"), \
                patch.object(goose.ctypes, "windll", windll, create=True), \
                patch.object(goose.shutil, "which", return_value="rustc.exe"), \
                patch.object(goose.subprocess, "check_output", return_value="host: x86_64-pc-windows-msvc\n"):
            with self.assertRaisesRegex(ValueError, "Rust host must match"):
                goose.verify_host(contract)

    def test_candidate_zip_and_contract_keep_all_model_sources_closed(self):
        contract = json.loads((goose.ASSETS / "windows-source.json").read_text(encoding="utf-8"))
        for architecture, machine in (("x64", 0x8664), ("arm64", 0xaa64)):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                entry = root / "goose.exe"
                pe(entry, machine)
                (root / "LICENSE").write_bytes(b"upstream")
                license = root / "crates/goose/src/config/windows-managed-history-LICENSE"
                license.parent.mkdir(parents=True)
                license.write_bytes(b"MIT")
                target = contract["targets"][architecture]
                result = goose.save_candidate(entry, root, root / "candidate", architecture,
                                              target, contract, {"versions": {}, "tool_sha256": {}})
                fragment = json.loads((result / "contract-target.json").read_text())
                self.assertEqual(fragment["status"], "pending")
                candidate = fragment["candidate"]
                self.assertIs(candidate["cli_local"], False)
                self.assertIs(candidate["session_model"], False)
                self.assertNotIn("archive_url", candidate)
                archive, = result.glob("*.zip")
                self.assertEqual(candidate["archive_sha256"], goose.verifier.sha256(archive))
                with zipfile.ZipFile(archive) as bundle:
                    self.assertEqual(set(bundle.namelist()), set(candidate["files"]))
                    for name in bundle.namelist():
                        self.assertEqual(hashlib.sha256(bundle.read(name)).hexdigest(), candidate["files"][name])
                        self.assertEqual(bundle.getinfo(name).date_time, (1980, 1, 1, 0, 0, 0))
                receipt = json.loads((result / "runtime/build-receipt.json").read_text())
                self.assertTrue(receipt["candidate_only"])
                self.assertEqual(receipt["architecture"], architecture)
                self.assertNotIn(str(root), json.dumps(receipt))

    def test_wrong_architecture_never_produces_an_installation_candidate(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            entry = root / "goose.exe"
            pe(entry)
            result = root / "candidate"
            with self.assertRaisesRegex(ValueError, "native ordinary PE"):
                goose.save_candidate(entry, root, result, "arm64", "aarch64-pc-windows-msvc", {}, {})
            self.assertFalse(result.exists())

    def test_patch_application_does_not_inherit_a_parent_git_repository(self):
        source = Path("fixture/source")
        with patch.dict(os.environ, {"SystemRoot": "windows", "GIT_DIR": "foreign", "GIT_WORK_TREE": "foreign"}), \
                patch.object(goose.subprocess, "run") as run:
            goose.apply_patch("tools/git.exe", source, Path("windows-host.patch"))
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            env = call.kwargs["env"]
            self.assertNotIn("GIT_DIR", env)
            self.assertNotIn("GIT_WORK_TREE", env)
            self.assertEqual(env["GIT_CEILING_DIRECTORIES"], str(source.parent))
        self.assertIn("--check", run.call_args_list[0].args[0])

    def test_build_copies_only_after_job_drain_while_owning_the_slot(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            events = []
            archive = root / "source.tar.gz"
            archive.write_bytes(b"fixture")
            contract = json.loads((goose.ASSETS / "windows-source.json").read_text())

            @contextmanager
            def slot(*args, **kwargs):
                events.append("slot-enter")
                yield {"CARGO_TARGET_DIR": str(root / "slot"), "CARGO_BUILD_BUILD_DIR": str(root / "slot")}
                events.append("slot-exit")

            @contextmanager
            def job(*args):
                events.append("job-enter")
                yield Mock(wait=lambda: 0)
                events.append("job-drained")

            def save(*args):
                self.assertEqual(events, ["slot-enter", "job-enter", "job-drained"])
                events.append("copy")
                return root / "candidate"

            with patch.object(goose, "verify_host", return_value=("x64", contract["targets"]["x64"], {})), \
                    patch.object(goose.verifier, "create_private_root", return_value=root), \
                    patch.object(goose, "verify_digest"), patch.object(goose, "extract_source"), \
                    patch.object(goose, "verify_source"), patch.object(goose, "apply_patch"), \
                    patch.object(goose.shutil, "which", return_value="tool.exe"), \
                    patch.object(goose.cargo_slot, "windows_interrupts", return_value=nullcontext(lambda: None), create=True), \
                    patch.object(goose.cargo_slot, "slot", slot), \
                    patch.object(goose.cargo_slot, "windows_job", job), \
                    patch.object(goose, "save_candidate", side_effect=save):
                self.assertEqual(goose.build(root, archive), root / "candidate")
            self.assertEqual(events, ["slot-enter", "job-enter", "job-drained", "copy", "slot-exit"])
            self.assertFalse((root / "source").exists())

    def test_failed_job_cleanup_retains_sources_and_never_copies_an_artifact(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "source.tar.gz"
            archive.write_bytes(b"fixture")
            with patch.object(goose, "verify_host", return_value=("x64", "x86_64-pc-windows-msvc", {})), \
                    patch.object(goose.verifier, "create_private_root", return_value=root), \
                    patch.object(goose, "verify_digest"), patch.object(goose, "extract_source"), \
                    patch.object(goose, "verify_source"), patch.object(goose, "apply_patch"), \
                    patch.object(goose.shutil, "which", return_value="tool.exe"), \
                    patch.object(goose.cargo_slot, "windows_interrupts", return_value=nullcontext(lambda: None), create=True), \
                    patch.object(goose.cargo_slot, "slot", return_value=nullcontext({})), \
                    patch.object(goose.cargo_slot, "windows_job", side_effect=goose.cargo_slot.SlotCleanupError("owned job cleanup failed")), \
                    patch.object(goose, "save_candidate") as save:
                with self.assertRaises(goose.cargo_slot.SlotCleanupError):
                    goose.build(root, archive)
                save.assert_not_called()
            self.assertTrue((root / "source").is_dir())

    def test_prepare_only_keeps_patched_sources_without_claiming_a_cargo_slot(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "source.tar.gz"
            archive.write_bytes(b"fixture")
            with patch.object(goose, "verify_host", return_value=("x64", "x86_64-pc-windows-msvc", {})), \
                    patch.object(goose.verifier, "create_private_root", return_value=root), \
                    patch.object(goose, "verify_digest"), patch.object(goose, "extract_source"), \
                    patch.object(goose, "verify_source"), patch.object(goose, "apply_patch"), \
                    patch.object(goose.shutil, "which", return_value="tool.exe"), \
                    patch.object(goose.cargo_slot, "slot") as slot, \
                    patch.object(goose, "save_candidate") as save:
                source = goose.build(root, archive, prepare_only=True)
                self.assertEqual(source.parent, root / "source")
                slot.assert_not_called()
                save.assert_not_called()
            self.assertTrue((root / "source").is_dir())
