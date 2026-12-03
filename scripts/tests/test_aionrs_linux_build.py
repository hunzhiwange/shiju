"""Source build isolation and independent receipt review; never invoke Cargo."""
import copy
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'patches/acp-model-source/aionrs'
SPEC = importlib.util.spec_from_file_location('aionrs_build_installer', ASSETS / 'install_linux.py')
installer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(installer)
import build_linux_common as common
SPEC = importlib.util.spec_from_file_location('aionrs_build_review', ASSETS / 'review_linux_candidates.py')
reviewer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(reviewer)


class AionrsLinuxBuildTests(unittest.TestCase):
    def test_private_build_ignores_ambient_executables_cache_and_wrappers(self):
        target = 'x86_64-unknown-linux-gnu'
        with tempfile.TemporaryDirectory() as temporary:
            private = Path(temporary) / 'build'
            version = f'release: {common.TOOLCHAIN}\nhost: {target}\n'
            with patch.dict(os.environ, {'PATH': '/attacker', 'CARGO_TARGET_DIR': '/attacker', 'RUSTC_WRAPPER': '/attacker', 'CFLAGS': '-include /attacker', 'CXXFLAGS': '-include /attacker', 'TMPDIR': '/attacker'}), patch.object(common.os, 'geteuid', return_value=1000), patch.object(common.pwd, 'getpwuid', return_value=SimpleNamespace(pw_dir='/trusted/home')), patch.object(common, 'trusted', side_effect=lambda path: path), patch.object(common, 'digest', return_value='a' * 64), patch.object(common.subprocess, 'check_output', return_value=version):
                cargo, env, compiler = common.toolchain(target, private)
            self.assertTrue(str(cargo).endswith(f'{common.TOOLCHAIN}-{target}/bin/cargo'))
            self.assertEqual(env['PATH'], '/usr/bin:/bin')
            self.assertEqual(env['CARGO_TARGET_DIR'], str(private / 'target'))
            self.assertEqual(env['RUSTC_WRAPPER'], '')
            self.assertEqual(env['CFLAGS'], f'-ffile-prefix-map={private.parent}=/build/shiju-aionrs')
            self.assertEqual(env['CXXFLAGS'], env['CFLAGS'])
            self.assertEqual(env['TMPDIR'], str(private / 'tmp'))
            self.assertEqual(env['CARGO_HOME'], str(private / 'cargo-home'))
            self.assertEqual(compiler['release'], common.TOOLCHAIN)
            self.assertEqual(private.stat().st_mode & 0o777, 0o700)

    def test_wrong_toolchain_release_or_host_is_rejected(self):
        for version in ('release: 1.0.0\nhost: x86_64-unknown-linux-gnu\n', f'release: {common.TOOLCHAIN}\nhost: aarch64-unknown-linux-gnu\n'):
            with tempfile.TemporaryDirectory() as temporary, patch.object(common.os, 'geteuid', return_value=1000), patch.object(common.pwd, 'getpwuid', return_value=SimpleNamespace(pw_dir='/trusted/home')), patch.object(common, 'trusted', side_effect=lambda path: path), patch.object(common.subprocess, 'check_output', return_value=version):
                with self.assertRaisesRegex(ValueError, 'release or host'):
                    common.toolchain('x86_64-unknown-linux-gnu', Path(temporary) / 'build')

    def test_review_data_has_no_self_digest_loop(self):
        contract = installer.manifest()
        before = installer.recipe_digest(contract)
        actual = {'aionrs': {'sha256': 'e' * 64}, 'aionrs-acp': {'sha256': 'b' * 64}, 'build-receipt.json': {'sha256': 'r' * 64}}
        receipt = {'sha256': 'b' * 64, 'files': {'aionrs-acp': {'sha256': 'b' * 64}}}
        review = installer.review_record(receipt, actual, 'native')
        self.assertEqual(review['reviewed_files']['native'], {'aionrs': 'e' * 64})
        self.assertIsNone(review['reviewed_receipts']['native']['sha256'])
        self.assertIsNone(review['reviewed_receipts']['native']['files']['aionrs-acp']['sha256'])
        contract.update(review)
        self.assertEqual(installer.recipe_digest(contract), before)
        contract['source_sha256'] = 'f' * 64
        self.assertNotEqual(installer.recipe_digest(contract), before)

    def test_review_rejects_one_build_and_differing_native_outputs(self):
        with tempfile.TemporaryDirectory() as temporary:
            first, second = (Path(temporary) / name for name in ('first', 'second'))
            first.mkdir(); second.mkdir()
            contract = {'reviewed_files': {}, 'reviewed_receipts': {}}
            with self.assertRaisesRegex(ValueError, 'independent'):
                reviewer.review(first, first, contract)
            left = {'reviewed_files': {'native': {'aionrs': 'e' * 64}}, 'reviewed_receipts': {'native': {}}}
            right = copy.deepcopy(left)
            right['reviewed_files']['native']['aionrs'] = 'f' * 64
            with patch.object(reviewer, 'inspect', side_effect=[('native', left), ('native', right)]):
                with self.assertRaisesRegex(ValueError, 'not reproducible'):
                    reviewer.review(first, second, contract)

    def test_extra_parent_cargo_configuration_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            parent = Path(temporary)
            (parent / '.cargo').mkdir()
            (parent / '.cargo/config.toml').write_text('[build]\nrustc-wrapper="/attacker"')
            with self.assertRaisesRegex(ValueError, 'outside'):
                common.reject_ambient_config(parent / 'source')


class AionrsLinuxDependencyTests(unittest.TestCase):
    def test_records_aarch64_loader_needed_without_bundling_a_second_interpreter(self):
        outputs = ['[Requesting program interpreter: /lib/ld-linux-aarch64.so.1]',
                   '(NEEDED) Shared library: [libc.so.6]\n(NEEDED) Shared library: [ld-linux-aarch64.so.1]',
                   'libc.so.6 => /lib/aarch64-linux-gnu/libc.so.6 (0x123)\n/lib/ld-linux-aarch64.so.1 (0x456)']
        with tempfile.TemporaryDirectory() as temporary, patch.object(common.subprocess, 'check_output', side_effect=outputs), patch.object(common, 'trusted', side_effect=lambda path, **_: path), patch.object(common, 'digest', return_value='a' * 64), patch.object(common.Path, 'resolve', side_effect=lambda *args, **kwargs: Path('/usr/lib/aarch64-linux-gnu/libc.so.6')):
            result = common.dependencies(Path('/reviewed/entry'), Path(temporary), {})
            self.assertEqual(set(result['needed']), set(result['system_libraries']))
            self.assertEqual(list((Path(temporary) / 'libraries').iterdir()), [])

    def test_rejects_an_unreviewed_direct_loader_line(self):
        outputs = ['[Requesting program interpreter: /lib/ld-linux-aarch64.so.1]',
                   '(NEEDED) Shared library: [ld-linux-aarch64.so.1]',
                   '/attacker/ld-linux-aarch64.so.1 (0x456)']
        with tempfile.TemporaryDirectory() as temporary, patch.object(common.subprocess, 'check_output', side_effect=outputs):
            with self.assertRaisesRegex(ValueError, 'direct ELF loader'):
                common.dependencies(Path('/reviewed/entry'), Path(temporary), {})


class AionrsLinuxReproduciblePathTests(unittest.TestCase):
    def test_rejects_a_random_build_path_across_stream_boundaries(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / 'engine'
            binary.write_bytes(b'x' * 65530 + str(root).encode() + b'/native/parser.c\0')
            with self.assertRaisesRegex(ValueError, 'Private build path'):
                common.reject_build_paths(binary, root)
            binary.write_bytes(b'/build/shiju-aionrs/native/parser.c\0')
            common.reject_build_paths(binary, root)
