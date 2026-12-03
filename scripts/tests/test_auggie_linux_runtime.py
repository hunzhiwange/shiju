"""Boundaries of the offline candidate assembler; no supplier process is executed."""
import hashlib
import importlib.util
from io import BytesIO
from pathlib import Path
import struct
import tarfile
import tempfile
import unittest

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/auggie"
spec = importlib.util.spec_from_file_location("auggie_linux_runtime", ASSETS / "prepare-linux.py")
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)


class CandidateArchiveTests(unittest.TestCase):
    def archive(self, data, *, duplicate=False, symlink=False):
        buffer = BytesIO()
        with tarfile.open(fileobj=buffer, mode="w") as archive:
            for _ in range(2 if duplicate else 1):
                member = tarfile.TarInfo("package/entry")
                if symlink:
                    member.type = tarfile.SYMTYPE
                    member.linkname = "/outside"
                    archive.addfile(member)
                else:
                    member.size = len(data)
                    archive.addfile(member, BytesIO(data))
        buffer.seek(0)
        return tarfile.open(fileobj=buffer)

    def test_rejects_modified_and_redirected_archives(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "input.tgz"
            archive.write_bytes(b"verified input")
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            self.assertEqual(runtime.checked_archive(archive, digest), b"verified input")
            archive.write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError, "digest mismatch"):
                runtime.checked_archive(archive, digest)
            linked = archive.with_name("linked.tgz")
            linked.symlink_to(archive)
            with self.assertRaisesRegex(ValueError, "regular bounded archive"):
                runtime.checked_archive(linked, digest)

    def test_duplicate_link_and_wrong_digest_members_are_not_written(self):
        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory) / "entry"
            for flags in [{"duplicate": True}, {"symlink": True}, {}]:
                with self.subTest(flags=flags), self.archive(b"entry", **flags) as archive:
                    with self.assertRaises(ValueError):
                        runtime.copy_member(archive, "package/entry", destination, "0" * 64)
                    self.assertFalse(destination.exists())

    def test_exact_elf_architecture_is_required_before_writing(self):
        entry = bytearray(64)
        entry[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", entry, 18, 62)
        digest = hashlib.sha256(entry).hexdigest()
        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory) / "node"
            with self.archive(entry) as archive:
                with self.assertRaisesRegex(ValueError, "ELF architecture mismatch"):
                    runtime.copy_member(archive, "package/entry", destination, digest, 183)
                self.assertFalse(destination.exists())
                runtime.copy_member(archive, "package/entry", destination, digest, 62)
            self.assertEqual(destination.read_bytes(), entry)
