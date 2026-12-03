"""Fixed Harn source preparation; these tests never invoke Cargo."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'patches/acp-model-source/harn'
SPEC = importlib.util.spec_from_file_location('harn_linux_builder', ASSETS / 'build_linux.py')
builder = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(builder)


class HarnLinuxBuildTests(unittest.TestCase):
    def test_prepare_only_preserves_source_without_cargo_or_version_probes(self):
        contract = json.loads((ASSETS / 'linux.json').read_text())
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'prepared'
            def prepare(stage, manifest, archive):
                self.assertEqual(manifest, contract)
                (stage / 'prepare-receipt.json').write_text('{"compiled":false}')
                source = stage / ('harn-' + contract['source_revision'])
                source.mkdir()
                return source
            with (patch.object(builder.platform, 'system', return_value='Linux'),
                  patch.object(builder.platform, 'machine', return_value='aarch64'),
                  patch.object(builder.os, 'geteuid', return_value=1000),
                  patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
                  patch.object(builder, 'prepare', side_effect=prepare),
                  patch.object(builder.subprocess, 'run') as command):
                builder.build(output, prepare_only=True)
            command.assert_not_called()
            self.assertTrue((output / ('harn-' + contract['source_revision'])).is_dir())
            self.assertEqual(json.loads((output / 'prepare-receipt.json').read_text()), {'compiled': False})

    def test_changed_unix_patch_is_rejected_before_unpack_or_commands(self):
        contract = json.loads((ASSETS / 'linux.json').read_text())
        contract['unix_relay_patch_sha256'] = '0' * 64
        with (tempfile.TemporaryDirectory() as directory,
            patch.object(builder, 'unpack') as unpack,
            patch.object(builder.subprocess, 'run') as command,
        ):
            with self.assertRaisesRegex(ValueError, 'linux-unix-relay.patch'):
                builder.prepare(Path(directory), contract)
            unpack.assert_not_called()
            command.assert_not_called()

    def test_failed_patch_does_not_publish_a_prepared_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'prepared'
            with (patch.object(builder.platform, 'system', return_value='Linux'),
                  patch.object(builder.platform, 'machine', return_value='x86_64'),
                  patch.object(builder.os, 'geteuid', return_value=1000),
                  patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
                  patch.object(builder, 'prepare', side_effect=ValueError('patch mismatch'))):
                with self.assertRaisesRegex(ValueError, 'patch mismatch'):
                    builder.build(output, prepare_only=True)
            self.assertFalse(output.exists())
