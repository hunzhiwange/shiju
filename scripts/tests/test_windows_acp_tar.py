"""Fixtures for the production Windows TAR.GZ staging code."""

import gzip
import importlib.util
import io
from pathlib import Path
import tarfile
import tempfile
import unittest


INSTALLER = (Path(__file__).resolve().parents[2] /
             "crates/libs/acp-agent-registry/src/managed_runtime/windows_tar.py")
SPEC = importlib.util.spec_from_file_location("windows_tar", INSTALLER)
TAR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TAR)


def tar_bytes(entries):
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, kind, content in entries:
            member = tarfile.TarInfo(name)
            member.type = kind
            if kind in (tarfile.REGTYPE, tarfile.AREGTYPE):
                member.size = len(content)
                archive.addfile(member, io.BytesIO(content))
            else:
                member.linkname = "elsewhere" if kind in (tarfile.LNKTYPE, tarfile.SYMTYPE) else ""
                archive.addfile(member)
    return output.getvalue()


class WindowsAcpTarTests(unittest.TestCase):
    def stage(self, data, files, *, root=None, size=None):
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        archive = directory / "artifact"
        archive.write_bytes(gzip.compress(data))
        runtime = directory / "runtime"
        runtime.mkdir()
        TAR.extract(archive, runtime, files, root, len(data) if size is None else size)
        return runtime

    def test_exact_flat_and_vendor_root_files(self):
        exe = ("pool-windows-arm64.exe", tarfile.REGTYPE, b"exe")
        runtime = self.stage(tar_bytes([exe]), {"pool-windows-arm64.exe": "sha256"})
        self.assertEqual((runtime / exe[0]).read_bytes(), b"exe")

        root = "coco-1.2.46+123-windows-arm64"
        entries = [
            (root, tarfile.DIRTYPE, b""),
            (root + "/cortex.exe", tarfile.REGTYPE, b"launcher"),
            (root + "/resources", tarfile.DIRTYPE, b""),
            (root + "/resources/Extra Help.txt", tarfile.REGTYPE, b"manual"),
        ]
        runtime = self.stage(tar_bytes(entries), {"cortex.exe": "", "resources/Extra Help.txt": ""},
                             root=root)
        self.assertEqual((runtime / "cortex.exe").read_bytes(), b"launcher")
        self.assertEqual((runtime / "resources" / "Extra Help.txt").read_bytes(), b"manual")

    def test_rejects_aliases_duplicates_and_undeclared_members(self):
        main = ("root/cortex.exe", tarfile.REGTYPE, b"exe")
        for addition in [
            main,
            ("root/CORTEX.EXE", tarfile.REGTYPE, b""),
            ("./root/cortex.exe", tarfile.REGTYPE, b""),
            ("root/../cortex.exe", tarfile.REGTYPE, b""),
            ("/root/cortex.exe", tarfile.REGTYPE, b""),
            ("root/cortex.exe:stream", tarfile.REGTYPE, b""),
            ("root\\cortex.exe", tarfile.REGTYPE, b""),
            ("root/cortex.exe ", tarfile.REGTYPE, b""),
            ("root/extra.exe", tarfile.REGTYPE, b""),
            ("root/extra", tarfile.DIRTYPE, b""),
        ]:
            with self.subTest(addition=addition), self.assertRaises(RuntimeError):
                self.stage(tar_bytes([main, addition]), {"cortex.exe": ""}, root="root")
        with self.assertRaisesRegex(RuntimeError, "missing a reviewed file"):
            self.stage(tar_bytes([main]), {"cortex.exe": "", "version.txt": ""}, root="root")

    def test_rejects_links_sparse_and_pax_even_at_declared_paths(self):
        for kind in (tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.GNUTYPE_SPARSE, tarfile.XHDTYPE):
            with self.subTest(kind=kind), self.assertRaisesRegex(RuntimeError, "member type"):
                data = tar_bytes([("cortex.exe", kind, b"")])
                self.stage(data, {"cortex.exe": ""})

    def test_bounds_payload_and_rejects_truncation_or_trailing_data(self):
        data = tar_bytes([("cortex.exe", tarfile.REGTYPE, b"X" * 513)])
        with self.assertRaisesRegex(RuntimeError, "exceeds the reviewed unpacked size"):
            self.stage(data, {"cortex.exe": ""}, size=1024)
        with self.assertRaisesRegex(RuntimeError, "exceeds the reviewed unpacked size"):
            self.stage(data + bytes(512), {"cortex.exe": ""}, size=len(data))
        with self.assertRaisesRegex(RuntimeError, "Truncated"):
            self.stage(data[:1024], {"cortex.exe": ""}, size=len(data))
        with self.assertRaisesRegex(RuntimeError, "Unexpected data"):
            self.stage(data + b"x" + bytes(511), {"cortex.exe": ""})


if __name__ == "__main__":
    unittest.main()
