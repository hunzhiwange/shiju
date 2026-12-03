"""Exercise candidate input boundaries without downloads or subprocesses."""
import base64
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
SPEC = importlib.util.spec_from_file_location(
    "mimo_windows_candidate",
    ROOT / "patches/acp-model-source/mimo-code/build-windows-candidate.py",
)
candidate = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(candidate)


def archive(path, names):
    with tarfile.open(path, "w:gz") as output:
        for name, kind in names:
            member = tarfile.TarInfo(name)
            member.type = kind
            member.linkname = "outside"
            member.size = 1 if kind == tarfile.REGTYPE else 0
            output.addfile(member, io.BytesIO(b"x") if member.size else None)


class MiMoWindowsCandidateTests(unittest.TestCase):
    def test_native_build_keeps_candidate_separate_and_binds_receipt(self):
        from contextlib import ExitStack
        from types import SimpleNamespace
        manifest = json.loads((candidate.ASSETS / "windows-candidate.json").read_text())
        windll = SimpleNamespace(shell32=SimpleNamespace(IsUserAnAdmin=lambda: False))
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)

                def source_fixture(archive_path, stage, name):
                    source = stage / name
                    entry = source / manifest["targets"][architecture]["build_entry"]
                    entry.parent.mkdir(parents=True)
                    entry.write_bytes(b"candidate-pe")
                    (source / "packages/cli/src/cli/cmd").mkdir(parents=True)

                with ExitStack() as stack:
                    for target, name, value in (
                        (candidate.verifier, "host_architecture", architecture),
                        (candidate.verifier, "create_private_root", root),
                        (candidate.verifier, "pe_architecture", architecture),
                        (candidate.shutil, "which", str(root / "git.exe")),
                        (candidate.subprocess, "check_output", b"1.3.14\n"),
                    ):
                        stack.enter_context(patch.object(target, name, return_value=value))
                    stack.enter_context(patch.object(candidate.ctypes, "windll", windll, create=True))
                    stack.enter_context(patch.dict(candidate.os.environ, {"SystemRoot": str(root)}))
                    stack.enter_context(patch.object(candidate, "extract_source", side_effect=source_fixture))
                    for name in ("download", "verify", "verify_bun", "extract_bun"):
                        stack.enter_context(patch.object(candidate, name))
                    run = stack.enter_context(patch.object(candidate.subprocess, "run"))
                    result = candidate.build(root)
                self.assertEqual(result, root / "candidate")
                self.assertEqual((result / "mimo.exe").read_bytes(), b"candidate-pe")
                receipt = json.loads((result / "build-receipt.json").read_text())
                self.assertEqual(receipt["architecture"], architecture)
                self.assertEqual(receipt["sha256"], hashlib.sha256(b"candidate-pe").hexdigest())
                self.assertEqual(receipt["windows_patch_sha256"], manifest["windows_patch_sha256"])
                self.assertEqual(receipt["windows_tool_bridge_sha256"], manifest["windows_tool_bridge_sha256"])
                self.assertEqual(receipt["bun_integrity"], manifest["targets"][architecture]["bun_integrity"])
                self.assertIs(receipt["candidate_only"], True)
                self.assertIs(receipt["cli_local"], False)
                self.assertIs(receipt["session_model"], False)
                install = run.call_args_list[3].args[0]
                self.assertIn("--frozen-lockfile", install)
                self.assertIn("--ignore-scripts", install)
                self.assertEqual(run.call_args_list[4].args[0][-2:], ["--single", "--skip-install"])
                self.assertEqual(set(root.iterdir()), {result})

    def test_source_extracts_regular_files_in_fixed_root(self):
        with tempfile.TemporaryDirectory() as temporary:
            stage = Path(temporary)
            source = stage / "source.tgz"
            archive(source, [("source/src/index.ts", tarfile.REGTYPE)])
            candidate.extract_source(source, stage, "source")
            self.assertEqual((stage / "source/src/index.ts").read_bytes(), b"x")

    def test_source_rejects_windows_aliases_links_and_wrong_roots(self):
        names = ("../escape", "/escape", "C:escape", "source/../escape",
                 "source\\escape", "source/file:stream", "other/file", "source/CON",
                 "source/file.", "source/file ")
        cases = [[(name, tarfile.REGTYPE)] for name in names]
        cases += [[("source/link", kind)] for kind in
                  (tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.FIFOTYPE)]
        cases += [[("source/FILE", tarfile.REGTYPE), ("source/file", tarfile.REGTYPE)]]
        for members in cases:
            with self.subTest(members=members), tempfile.TemporaryDirectory() as temporary:
                stage = Path(temporary)
                source = stage / "source.tgz"
                archive(source, [("source/good", tarfile.REGTYPE), *members])
                with self.assertRaisesRegex(ValueError, "source archive member"):
                    candidate.extract_source(source, stage, "source")
                self.assertFalse((stage / "source").exists())

    def test_bun_integrity_rejects_appended_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary) / "bun.tgz"
            source.write_bytes(b"pinned-tool")
            integrity = "sha512-" + base64.b64encode(hashlib.sha512(source.read_bytes()).digest()).decode()
            candidate.verify_bun(source, integrity)
            source.write_bytes(source.read_bytes() + b"tampered")
            with self.assertRaisesRegex(ValueError, "Bun integrity mismatch"):
                candidate.verify_bun(source, integrity)

    def test_bun_extract_rejects_duplicate_and_linked_entry(self):
        for members in (
            [("package/bin/bun.exe", tarfile.SYMTYPE)],
            [("package/bin/bun.exe", tarfile.REGTYPE)] * 2,
            [("package/bin/bun", tarfile.REGTYPE)],
        ):
            with self.subTest(members=members), tempfile.TemporaryDirectory() as temporary:
                stage = Path(temporary)
                source = stage / "bun.tgz"
                archive(source, members)
                with self.assertRaisesRegex(ValueError, "Unexpected Windows Bun entry"):
                    candidate.extract_bun(source, stage / "bun.exe")
                self.assertFalse((stage / "bun.exe").exists())

    def test_rejects_non_native_host_before_creating_private_directory(self):
        with patch.object(candidate.verifier, "host_architecture", side_effect=ValueError("not native")), \
                patch.object(candidate.verifier, "create_private_root") as create:
            with self.assertRaisesRegex(ValueError, "not native"):
                candidate.build(Path("unused"))
            create.assert_not_called()

    def test_rejects_elevated_user_before_creating_private_directory(self):
        from types import SimpleNamespace
        windll = SimpleNamespace(shell32=SimpleNamespace(IsUserAnAdmin=lambda: True))
        with patch.object(candidate.verifier, "host_architecture", return_value="arm64"), \
                patch.object(candidate.ctypes, "windll", windll, create=True), \
                patch.object(candidate.verifier, "create_private_root") as create:
            with self.assertRaisesRegex(ValueError, "standard user"):
                candidate.build(Path("unused"))
            create.assert_not_called()
