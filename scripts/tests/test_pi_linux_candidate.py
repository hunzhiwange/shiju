"""Unit coverage for Pi candidate assembly. Execution is deferred to regression."""
import importlib.util
from io import BytesIO
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

ASSETS = Path(__file__).resolve().parents[2] / 'patches/acp-model-source/pi'
spec = importlib.util.spec_from_file_location('pi_prepare_linux', ASSETS / 'prepare_linux.py')
pi = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pi)


def archive(entries):
    stream = BytesIO()
    with tarfile.open(fileobj=stream, mode='w') as package:
        for name, data in entries:
            item = tarfile.TarInfo(name)
            item.size = len(data)
            package.addfile(item, BytesIO(data))
    return stream.getvalue()


class PiLinuxCandidateTests(unittest.TestCase):
    def test_archive_accepts_only_identical_normalized_duplicates(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            pi.unpack(archive([('package/./dist/index.js', b'one'),
                               ('package/dist/index.js', b'one')]), root)
            self.assertEqual((root / 'dist/index.js').read_bytes(), b'one')
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, 'Conflicting'):
                pi.unpack(archive([('package/a', b'one'), ('package/./a', b'two')]), Path(directory))

    def test_archive_rejects_escape_links_and_multiple_roots(self):
        for members in ([('package/../outside', b'x')], [('/package/file', b'x')],
                        [('package/a', b'a'), ('other/b', b'b')]):
            with self.subTest(members=members), tempfile.TemporaryDirectory() as directory:
                with self.assertRaisesRegex(ValueError, 'Unsafe'):
                    pi.unpack(archive(members), Path(directory))
        stream = BytesIO()
        with tarfile.open(fileobj=stream, mode='w') as package:
            item = tarfile.TarInfo('package/link'); item.type = tarfile.SYMTYPE
            item.linkname = '/private/secret'; package.addfile(item)
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, 'Unsafe'):
                pi.unpack(stream.getvalue(), Path(directory))

    def test_manifest_covers_nested_files_permissions_and_rejects_redirects(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'package').mkdir()
            node = root / 'package/node'; node.write_bytes(b'node'); node.chmod(0o700)
            library = root / 'library'; library.write_bytes(b'library'); library.chmod(0o600)
            measured = pi.files(root)
            self.assertEqual(set(measured), {'library', 'package/node'})
            self.assertTrue(measured['package/node']['executable'])
            self.assertFalse(measured['library']['executable'])
            library.write_bytes(b'changed')
            self.assertNotEqual(measured, pi.files(root))
            (root / 'redirect').symlink_to(node)
            with self.assertRaisesRegex(ValueError, 'Linked'):
                pi.files(root)

    def test_compiled_pins_keep_both_targets_and_exact_native_engine_family(self):
        pin = json.loads((ASSETS / 'linux-runtime.json').read_text())
        encoded = (ASSETS / 'linux-package-lock.json').read_bytes()
        self.assertEqual(pi.sha(encoded), pin['package_lock_sha256'])
        lock = json.loads(encoded)
        for name in ('pi-coding-agent', 'pi-agent-core', 'pi-ai', 'pi-tui'):
            self.assertEqual(lock['packages']['node_modules/@mariozechner/' + name]['version'], '0.73.1')
        for arch, target in [('x64', 'x86_64-unknown-linux-gnu'), ('arm64', 'aarch64-unknown-linux-gnu')]:
            self.assertEqual(pin['targets'][arch]['target'], target)
            self.assertRegex(pin['targets'][arch]['managed_files_sha256'], r'^[a-f0-9]{64}$')
        self.assertNotEqual(pin['targets']['x64']['managed_files_sha256'],
                            pin['targets']['arm64']['managed_files_sha256'])

    def test_patch_requires_exact_supplier_input_and_rejects_already_patched_entry(self):
        source = ('import { spawn } from "child_process";\nimage: true,\n'
                  'var PiAcpAgent = class {\n      authMethods: getAuthMethods({\n'
                  '        supportsTerminalAuthMeta: true\n      }),\n      agentCapabilities: {},\n'
                  '  async newSession(params) {\n}\n  async loadSession(params) {\n}\n};')
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / 'index.js'; entry.write_text(source)
            original = pi.sha(entry.read_bytes()); pi.patch_adapter(entry, original)
            result = entry.read_text()
            self.assertIn('spawnPiWorker as spawn', result)
            self.assertIn('authMethods: []', result)
            self.assertIn('image: false', result)
            self.assertEqual(result.count('Pi Linux candidate is model-only'), 2)
            with self.assertRaisesRegex(ValueError, 'checksum'):
                pi.patch_adapter(entry, original)


if __name__ == '__main__':
    unittest.main()
