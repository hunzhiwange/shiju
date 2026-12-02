import hashlib
import io
from pathlib import Path
import tarfile
import tempfile
import unittest

from install_linux import extract_member, verify_entry


class GrokLinuxInstallerTests(unittest.TestCase):
    def test_extracts_only_the_fixed_regular_member(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            archive = root / "package.tgz"
            output = root / "artifact.br"
            name = "package/bin/grok.br"
            with tarfile.open(archive, "w:gz") as package:
                data = b"fixture archive contents"
                item = tarfile.TarInfo(name)
                item.size = len(data)
                package.addfile(item, io.BytesIO(data))
                link = tarfile.TarInfo("package/bin/redirected.br")
                link.type = tarfile.SYMTYPE
                link.linkname = "grok.br"
                package.addfile(link)
            extract_member(archive, name, output)
            self.assertEqual(output.read_bytes(), data)
            with self.assertRaises(ValueError):
                extract_member(archive, link.name, root / "redirected.br")

    def test_rejects_wrong_architecture_or_checksum_before_publication(self):
        with tempfile.TemporaryDirectory() as folder:
            entry = Path(folder) / "grok"
            header = bytearray(20)
            header[:7] = b"\x7fELF\x02\x01\x01"
            header[18:20] = (62).to_bytes(2, "little")
            entry.write_bytes(header)
            digest = hashlib.sha256(header).hexdigest()
            verify_entry(entry, "x86_64", digest)
            with self.assertRaises(ValueError):
                verify_entry(entry, "aarch64", digest)
            with self.assertRaises(ValueError):
                verify_entry(entry, "x86_64", "0" * 64)
