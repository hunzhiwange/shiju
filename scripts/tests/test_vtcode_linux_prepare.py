import importlib.util
import contextlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
import shlex
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[2] / 'patches/acp-model-source/vtcode/prepare_linux.py'
spec = importlib.util.spec_from_file_location('vtcode_linux_prepare', SCRIPT)
vtcode = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vtcode)


class VtcodeLinuxPreparation(unittest.TestCase):
    def test_unpack_rejects_parent_escape_and_symlinks(self):
        for name, kind in [('VTCode-0.183.0/../../escape', tarfile.REGTYPE),
                           ('VTCode-0.183.0/link', tarfile.SYMTYPE)]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                archive = root / 'source.tgz'
                with tarfile.open(archive, 'w:gz') as package:
                    member = tarfile.TarInfo(name)
                    member.type = kind
                    member.linkname = '/etc/passwd'
                    package.addfile(member, io.BytesIO(b''))
                with self.assertRaisesRegex(ValueError, 'archive member'):
                    vtcode.unpack(archive, root, 'VTCode-0.183.0')

    def test_prepare_rejects_bad_patch_before_downloading(self):
        manifest = vtcode.contract()
        manifest['managed_source_candidate']['patches_in_order'][0]['sha256'] = '0' * 64
        with tempfile.TemporaryDirectory() as temporary, mock.patch.object(vtcode, 'contract', return_value=manifest), mock.patch.object(vtcode.subprocess, 'run') as run:
            with self.assertRaisesRegex(ValueError, 'digest mismatch'):
                vtcode.prepare(Path(temporary) / 'prepared')
            run.assert_not_called()

    def test_build_rejects_source_changes_before_cargo(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            prepared = root / 'prepared'
            source = prepared / 'source'
            source.mkdir(parents=True)
            (source / 'Cargo.lock').write_text('tampered')
            manifest = vtcode.contract()
            receipt = {'version': manifest['version'], 'source': manifest['managed_source_candidate'],
                       'patched_tree_sha256': '0' * 64}
            (prepared / 'source-receipt.json').write_text(json.dumps(receipt))
            with mock.patch.object(vtcode.platform, 'system', return_value='Linux'), mock.patch.object(vtcode.platform, 'machine', return_value='x86_64'), mock.patch.object(vtcode.os, 'geteuid', return_value=1000), mock.patch.object(vtcode.os, 'confstr', return_value='glibc 2.35'), mock.patch.object(vtcode.subprocess, 'run') as run:
                with self.assertRaisesRegex(ValueError, 'source identity'):
                    vtcode.build(prepared, root / 'output')
                run.assert_not_called()

    def test_elf_architectures_are_distinct(self):
        with tempfile.TemporaryDirectory() as temporary:
            entry = Path(temporary) / 'vtcode'
            for target, machine in [('x86_64-unknown-linux-gnu', 62), ('aarch64-unknown-linux-gnu', 183)]:
                header = bytearray(20)
                header[:7] = b'\x7fELF\x02\x01\x01'
                header[16:18] = (2).to_bytes(2, 'little')
                header[18:20] = machine.to_bytes(2, 'little')
                entry.write_bytes(header)
                vtcode.verify_elf(entry, target)
                other = 'aarch64-unknown-linux-gnu' if machine == 62 else 'x86_64-unknown-linux-gnu'
                with self.assertRaisesRegex(ValueError, 'target mismatch'):
                    vtcode.verify_elf(entry, other)

    def test_build_emits_identity_receipt_inside_the_slot_lease(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            prepared = root / 'prepared'
            source = prepared / 'source'
            source.mkdir(parents=True)
            (source / 'Cargo.lock').write_text('locked fixture')
            manifest = vtcode.contract()
            pin = manifest['managed_source_candidate']
            pin['cargo_lock_sha256'] = vtcode.digest(source / 'Cargo.lock')
            pin['patched_tree_sha256'] = vtcode.tree_digest(source)
            receipt = {'version': manifest['version'], 'source': pin,
                       'patched_tree_sha256': pin['patched_tree_sha256']}
            (prepared / 'source-receipt.json').write_text(json.dumps(receipt))
            target = 'x86_64-unknown-linux-gnu'
            output = root / 'candidate'

            def fake_build(command, **kwargs):
                self.assertEqual(command[:2], ['python3', '-c'])
                self.assertEqual(command[3:8], [str(vtcode.REPO / 'scripts/cargo_slot.py'),
                                                str(root), '1', 'sh', '-c'])
                change_dir, cargo, copy = command[-1].split(' && ')
                self.assertEqual(shlex.split(change_dir), ['cd', str(source)])
                self.assertTrue(cargo.startswith('cargo +'))
                self.assertIn('build --locked -j 1 --release --target ' + target, command[-1])
                self.assertEqual(shlex.split(cargo)[-2:], ['--config', 'profile.release.lto="thin"'])
                self.assertEqual(kwargs['env']['GIT_CEILING_DIRECTORIES'], str(prepared))
                entry = Path(shlex.split(copy)[-1])
                header = bytearray(20)
                header[:7] = b'\x7fELF\x02\x01\x01'
                header[16:18] = (2).to_bytes(2, 'little')
                header[18:20] = (62).to_bytes(2, 'little')
                entry.write_bytes(header)

            with (mock.patch.object(vtcode, 'contract', return_value=manifest),
                  mock.patch.object(vtcode.platform, 'system', return_value='Linux'),
                  mock.patch.object(vtcode.platform, 'machine', return_value='x86_64'),
                  mock.patch.object(vtcode.os, 'geteuid', return_value=1000),
                  mock.patch.object(vtcode.os, 'confstr', return_value='glibc 2.35'),
                  mock.patch.object(vtcode.subprocess, 'check_output', return_value=f"host: {target}\nrelease: {pin['rust_toolchain']}\n"),
                  mock.patch.object(vtcode.subprocess, 'run', side_effect=fake_build) as run,
                  contextlib.redirect_stdout(io.StringIO()) as report):
                vtcode.build(prepared, output, slot_root=root, slot_number=1, thin_lto=True)
            run.assert_called_once()
            built = json.loads((output / 'build-receipt.json').read_text())
            self.assertEqual(built['target'], target)
            self.assertEqual(built['source'], pin)
            self.assertEqual(built['release_lto'], 'thin')
            self.assertEqual(built['executable_sha256'], vtcode.digest(output / 'vtcode'))
            summary = json.loads(report.getvalue())
            self.assertEqual(summary['build_receipt_sha256'], vtcode.digest(output / 'build-receipt.json'))
            self.assertIsNone(summary['isolation_receipt_sha256'])


if __name__ == '__main__':
    unittest.main()
