"""Archive and binary provenance checks for the production source installer."""
import hashlib
import importlib.util
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location('aionrs_installer', ROOT / 'patches/acp-model-source/aionrs/install_linux.py')
installer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(installer)


class AionrsLinuxInstallTest(unittest.TestCase):
    def prepare_archive(self, name, *, link=False):
        stream = io.BytesIO()
        with tarfile.open(fileobj=stream, mode='w:gz') as archive:
            member = tarfile.TarInfo(name)
            if link:
                member.type, member.linkname = tarfile.SYMTYPE, '/etc/passwd'
                archive.addfile(member)
            else:
                member.size = 1
                archive.addfile(member, io.BytesIO(b'x'))
        return stream.getvalue()

    def test_rejects_bad_checksum_before_extracting_or_applying_patches(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'prepared'
            contract = {**installer.manifest(), 'source_sha256': '0' * 64}
            with patch.object(installer, 'urlopen', return_value=io.BytesIO(b'untrusted archive')):
                with self.assertRaisesRegex(ValueError, 'checksum'):
                    installer.prepare(output, contract)
            self.assertFalse((output / 'source').exists())

    def test_rejects_escape_paths_and_symlink_sources(self):
        for name, link in [('../escape', False), ('/absolute', False), ('root/alias', True)]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                archive = self.prepare_archive(name, link=link)
                contract = {**installer.manifest(), 'source_sha256': hashlib.sha256(archive).hexdigest()}
                with patch.object(installer, 'urlopen', return_value=io.BytesIO(archive)):
                    with self.assertRaisesRegex(ValueError, 'Unsafe'):
                        installer.prepare(Path(directory) / 'prepared', contract)
                self.assertFalse((Path(directory) / 'escape').exists())

    def test_elf_must_match_the_native_target_and_must_not_be_redirected(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'engine'
            header = bytearray(64)
            header[:7] = b'\x7fELF\x02\x01\x01'
            header[16:18] = (2).to_bytes(2, 'little')
            header[18:20] = (62).to_bytes(2, 'little')
            path.write_bytes(header)
            path.chmod(0o700)
            installer.verify_elf(path, 62)
            with self.assertRaisesRegex(ValueError, 'target'):
                installer.verify_elf(path, 183)
            alias = path.with_name('alias')
            alias.symlink_to(path)
            with self.assertRaisesRegex(ValueError, 'executable'):
                installer.verify_elf(alias, 62)
