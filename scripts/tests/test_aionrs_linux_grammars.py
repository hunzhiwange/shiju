"""Reject unreviewed grammar inputs before extraction or code generation."""
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import shutil
import subprocess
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


class AionrsGraphPrepareTests(unittest.TestCase):
    def graph_fixture(self, root):
        spec = importlib.util.spec_from_file_location('aionrs_graph_prepare', ASSETS / 'prepare_graph_linux.py')
        graph = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(graph)
        assets = root / 'assets'
        assets.mkdir()
        lock, patch_bytes = b'reviewed lock', b'reviewed patch'
        stream = io.BytesIO()
        with tarfile.open(fileobj=stream, mode='w:gz') as archive:
            member = tarfile.TarInfo('rustcodegraph-review/Cargo.lock')
            member.size = len(lock)
            archive.addfile(member, io.BytesIO(lock))
        payload = stream.getvalue()
        contract = {'source_revision': 'review', 'source_url': 'https://example.invalid/fixed',
                    'source_sha256': hashlib.sha256(payload).hexdigest(),
                    'lock_sha256': hashlib.sha256(lock).hexdigest(),
                    'patched_lock_sha256': hashlib.sha256(lock).hexdigest(),
                    'patch_sha256': hashlib.sha256(patch_bytes).hexdigest(),
                    'patched_tree_sha256': 'a' * 64, 'prepared_tree_sha256': 'b' * 64}
        (assets / 'linux-rustcodegraph.json').write_text(json.dumps(contract))
        (assets / 'linux-rustcodegraph.patch').write_bytes(patch_bytes)
        graph.HERE = assets
        return graph, payload, contract

    def test_archive_paths_do_not_replace_the_native_grammar_target(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            graph, payload, contract = self.graph_fixture(root)
            with patch.object(graph, 'urlopen', return_value=io.BytesIO(payload)), patch.object(graph.subprocess, 'run'), patch.object(graph, 'tree_digest', side_effect=['a' * 64, 'b' * 64]), patch.object(graph, 'prepare_grammars') as prepare:
                source, receipt = graph.prepare(root / 'prepared', 'aarch64-unknown-linux-gnu')
            prepare.assert_called_once_with(source, root / 'prepared/grammar-tools', 'aarch64-unknown-linux-gnu', contract)
            self.assertEqual(receipt['prepared_tree_sha256'], 'b' * 64)

    def test_source_tree_drift_is_rejected_before_running_any_grammar_tool(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            graph, payload, _ = self.graph_fixture(root)
            with patch.object(graph, 'urlopen', return_value=io.BytesIO(payload)), patch.object(graph.subprocess, 'run'), patch.object(graph, 'tree_digest', return_value='0' * 64), patch.object(graph, 'prepare_grammars') as prepare:
                with self.assertRaisesRegex(ValueError, 'patched source tree'):
                    graph.prepare(root / 'prepared', 'aarch64-unknown-linux-gnu')
            prepare.assert_not_called()


class AionrsGraphPatchSyntaxTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which('rustfmt'), 'Rust formatter is not installed')
    def test_all_added_exec_sources_are_complete_rust_items(self):
        files = {}
        current = None
        for line in (ASSETS / 'linux-rustcodegraph.patch').read_text().splitlines(keepends=True):
            if line.startswith('+++ b/'):
                name = line[6:].strip()
                current = name if Path(name).name.startswith('shiju_exec') else None
                if current:
                    files[current] = []
            elif line.startswith('--- '):
                current = None
            elif current and line.startswith('+'):
                files[current].append(line[1:])
        self.assertEqual({Path(name).name for name in files}, {'shiju_exec.rs', 'shiju_exec_native.rs', 'shiju_exec_tests.rs'})
        with tempfile.TemporaryDirectory() as temporary:
            for name, lines in files.items():
                path = Path(temporary) / Path(name).name
                path.write_text(''.join(lines))
                result = subprocess.run([shutil.which('rustfmt'), '--edition', '2024', '--config', 'skip_children=true', '--emit', 'stdout', str(path)], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
                self.assertEqual(result.returncode, 0, name + ': ' + result.stderr)
