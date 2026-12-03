"""Reject unreviewed grammar inputs before extraction or code generation."""
import gzip
import hashlib
import importlib.util
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ASSETS = Path(__file__).resolve().parents[2] / 'patches/acp-model-source/aionrs'
SPEC = importlib.util.spec_from_file_location('aionrs_grammars', ASSETS / 'prepare_graph_grammars.py')
grammars = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(grammars)


class AionrsLinuxGrammarTests(unittest.TestCase):
    def test_rejects_wrong_source_checksum_before_extracting(self):
        with tempfile.TemporaryDirectory() as temporary, patch.object(grammars, 'urlopen', return_value=io.BytesIO(b'wrong source')):
            with self.assertRaisesRegex(ValueError, 'checksum'):
                grammars.download({'url': 'https://example.invalid/fixed', 'sha256': '0' * 64}, Path(temporary) / 'source')

    def test_rejects_escape_and_link_archive_entries(self):
        for name, linked in (('../escape', False), ('/absolute', False), ('root/link', True)):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                with tarfile.open(root / 'source.tar', 'w') as archive:
                    entry = tarfile.TarInfo(name)
                    entry.type = tarfile.SYMTYPE if linked else tarfile.REGTYPE
                    entry.linkname = '/etc/passwd' if linked else ''
                    archive.addfile(entry)
                with self.assertRaisesRegex(ValueError, 'Unsafe'):
                    grammars.extract_source(root / 'source.tar', root / 'output')
                self.assertFalse((root / 'escape').exists())

    def test_rejects_an_inherited_grammar_cache(self):
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary) / 'source'
            (source / '.grammar-build').mkdir(parents=True)
            with self.assertRaisesRegex(ValueError, 'inherited'):
                grammars.prepare(source, Path(temporary) / 'tools', 'aarch64-unknown-linux-gnu', {})

    def test_measures_executable_bytes_and_rejects_foreign_abi(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            header = bytearray(20)
            header[:7] = b'\x7fELF\x02\x01\x01'
            header[16:18] = (2).to_bytes(2, 'little')
            header[18:20] = (183).to_bytes(2, 'little')
            (root / 'tool.gz').write_bytes(gzip.compress(header))
            record = {'executable_sha256': hashlib.sha256(header).hexdigest()}
            grammars.stage_tool(root / 'tool.gz', record, root / 'tool', True)
            grammars.verify_tool(root / 'tool', 'aarch64-unknown-linux-gnu')
            with self.assertRaisesRegex(ValueError, 'target'):
                grammars.verify_tool(root / 'tool', 'x86_64-unknown-linux-gnu')
            with self.assertRaisesRegex(ValueError, 'checksum'):
                grammars.stage_tool(root / 'tool.gz', {'executable_sha256': '0' * 64}, root / 'other', True)
            self.assertFalse((root / 'other').exists())
