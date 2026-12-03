"""Positive composite extraction and immutable Windows Codex runtime contracts."""
import hashlib
import ast
import difflib
import re
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / 'crates/libs/acp-agent-registry/src/managed_runtime'
spec = importlib.util.spec_from_file_location('codex_components', RUNTIME / 'windows_archive_components.py')
components = importlib.util.module_from_spec(spec)
spec.loader.exec_module(components)


def archive_file(path, entries):
    with tarfile.open(path, 'w:gz') as archive:
        for name, data, link in entries:
            item = tarfile.TarInfo(name)
            if link:
                item.type, item.linkname = tarfile.SYMTYPE, data.decode()
                archive.addfile(item)
            else:
                item.size = len(data)
                archive.addfile(item, io.BytesIO(data))


class CodexWindowsComponentTests(unittest.TestCase):
    def test_component_extracts_only_pinned_regular_members_and_checks_full_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'input.tgz'
            data = b'fixed ACP bundle'
            archive_file(path, [('package/dist/index.js', data, False), ('../ignored', b'ignored', False)])
            inputs = {'dist/index.js': hashlib.sha256(data).hexdigest()}
            component = {'archive_size': path.stat().st_size, 'archive_sha256': components.digest(path),
                         'archive_format': 'tar_gz', 'members': {'package/dist/index.js': 'dist/index.js'}}
            runtime = root / 'private 中文 space'
            runtime.mkdir()
            components.extract_component(path, runtime, component, inputs)
            self.assertEqual((runtime / 'dist/index.js').read_bytes(), data)
            self.assertFalse((root / 'ignored').exists())
            with self.assertRaises(FileExistsError):
                components.extract_component(path, runtime, component, inputs)
            for update in [{'archive_sha256': '0' * 64}, {'archive_size': 1},
                           {'members': {'package/dist/index.js': '../escape'}}]:
                with self.assertRaises(RuntimeError):
                    components.extract_component(path, runtime, dict(component, **update), inputs)

    def test_selected_symlinks_duplicates_and_missing_members_are_rejected(self):
        for entries in [[('package/entry.js', b'target', True)],
                        [('package/entry.js', b'one', False), ('package/entry.js', b'one', False)],
                        [('package/other.js', b'one', False)]]:
            with self.subTest(entries=entries), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                path = root / 'input.tgz'
                archive_file(path, entries)
                runtime = root / 'runtime'
                runtime.mkdir()
                component = {'archive_size': path.stat().st_size, 'archive_sha256': components.digest(path),
                             'archive_format': 'tar_gz', 'members': {'package/entry.js': 'entry.js'}}
                with self.assertRaises(RuntimeError):
                    components.extract_component(path, runtime, component, {'entry.js': hashlib.sha256(b'one').hexdigest()})

    def test_both_installer_contracts_pin_every_component_and_keep_native_gates_closed(self):
        contract = json.loads((RUNTIME / 'windows/codex.json').read_text())
        patch = (RUNTIME / 'windows/codex.patch').read_bytes()
        for arch in ('x86_64', 'aarch64'):
            target = contract[arch]
            self.assertEqual(target['status'], 'reviewed')
            self.assertFalse(target['cli_local'] or target['session_model'])
            self.assertEqual(target['patch_sha256'], hashlib.sha256(patch).hexdigest())
            self.assertEqual(len(target['files']), 53)
            self.assertIn('LICENSE', target['files'])
            self.assertIn('engine/codex-resources/voice/NOTICE.md', target['files'])
            outputs = [path for item in target['archive_components'] for path in item['members'].values()]
            self.assertEqual(len(outputs), len(set(outputs)))
            self.assertEqual(set(outputs), set(target['files']) - {target['bin'], target['bin'].rsplit('/', 1)[0] + '/LICENSE'})
            self.assertNotIn('node_modules', '\n'.join(target['files']))

    def test_exact_patch_applies_zero_context_insertions_after_the_named_line(self):
        source = RUNTIME / 'install.py'
        tree = ast.parse(source.read_text())
        scope = {'re': re}
        exec(compile(ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                     and node.name == 'apply_reviewed_patch'], type_ignores=[]),
                     str(source), 'exec'), scope)
        before = '#!/usr/bin/env node\nconst version = 1;\n'
        after = '#!/usr/bin/env node\n// Changed by ShiJu\nconst version = 1;\n'
        patch = ''.join(difflib.unified_diff(before.splitlines(keepends=True), after.splitlines(keepends=True),
                                             fromfile='a/entry.js', tofile='b/entry.js', n=0))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'entry.js').write_text(before)
            (root / 'reviewed.patch').write_text(patch)
            scope['apply_reviewed_patch'](root, root / 'reviewed.patch', {'entry.js': 'reviewed'})
            self.assertEqual((root / 'entry.js').read_text(), after)
