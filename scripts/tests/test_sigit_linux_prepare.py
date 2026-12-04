"""siGit source and identity boundaries. No native process or Cargo is required."""
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'patches/acp-model-source/sigit'
SPEC = importlib.util.spec_from_file_location('sigit_linux_prepare', ASSETS / 'prepare_linux.py')
builder = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(builder)


class SigitLinuxPrepareTests(unittest.TestCase):
    def archive(self, path, names):
        with tarfile.open(path, 'w') as package:
            for name, kind in names:
                item = tarfile.TarInfo(name)
                if kind == 'symlink':
                    item.type = tarfile.SYMTYPE
                    item.linkname = '/outside'
                    package.addfile(item)
                else:
                    item.size = 1
                    package.addfile(item, io.BytesIO(b'x'))

    def test_namespace_is_checked_before_any_write(self):
        for name in ['/absolute', 'root/../escape', 'other/file', 'root/back\\slash']:
            with tempfile.TemporaryDirectory() as temporary:
                stage = Path(temporary)
                archive = stage / 'source.tar'
                self.archive(archive, [('root/good', 'file'), (name, 'file')])
                with self.assertRaisesRegex(ValueError, 'namespace'):
                    builder.unpack(archive, stage, 'root')
                self.assertFalse((stage / 'root').exists())

    def test_source_aliases_are_never_materialized(self):
        with tempfile.TemporaryDirectory() as temporary:
            stage = Path(temporary)
            archive = stage / 'source.tar'
            self.archive(archive, [('root/alias', 'symlink'), ('root/file', 'file')])
            builder.unpack(archive, stage, 'root')
            self.assertFalse((stage / 'root/alias').exists())
            self.assertEqual((stage / 'root/file').read_bytes(), b'x')

    def test_patch_change_fails_before_downloading_or_publishing(self):
        contract = builder.manifest()
        contract['patches'][0]['sha256'] = '0' * 64
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / 'prepared'
            with patch.object(builder, 'manifest', return_value=contract), patch.object(builder.subprocess, 'run') as run:
                with self.assertRaisesRegex(ValueError, 'digest'):
                    builder.prepare(output)
                run.assert_not_called()
                self.assertFalse(output.exists())

    def test_tree_identity_covers_executable_modes_and_rejects_links(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / 'input'
            path.write_text('source'); path.chmod(0o600)
            original = builder.tree_digest(root)
            path.chmod(0o700)
            self.assertNotEqual(builder.tree_digest(root), original)
            (root / 'alias').symlink_to(path)
            with self.assertRaisesRegex(ValueError, 'Linked'):
                builder.tree_digest(root)

    def test_readonly_recipe_does_not_approve_candidate_output(self):
        contract = builder.manifest()
        self.assertEqual(contract['reviewed_runtimes'], {})
        self.assertEqual(set(contract['targets']), {'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'})
        self.assertEqual(len(contract['prepared_tree_sha256']), 64)

    def test_v6_source_uses_the_three_pinned_patches_and_no_runtime_approval(self):
        v6 = builder.v6_source_manifest()
        v7 = builder.manifest()
        self.assertEqual(v6['revision'], 'sigit-1.7.10-model-source-v6')
        self.assertEqual(v6['patches'], v7['patches'][:3])
        self.assertEqual(v6['source_sha256'], v7['source_sha256'])
        self.assertNotEqual(v6['prepared_tree_sha256'], v7['prepared_tree_sha256'])
        self.assertNotIn('reviewed_runtimes', v6)
        for source_patch in v6['patches']:
            builder.verify(ASSETS / source_patch['file'], source_patch['sha256'])

    def test_v6_source_rejects_mismatched_release(self):
        v7 = builder.manifest()
        v7['source_sha256'] = '0' * 64
        with patch.object(builder, 'manifest', return_value=v7):
            with self.assertRaisesRegex(ValueError, 'source release differs'):
                builder.v6_source_manifest()

    def test_v6_unix_mcp_candidate_pins_a_separate_tree_and_no_approval(self):
        candidate = builder.v6_source_manifest(unix_mcp=True)
        standalone = builder.v6_source_manifest()
        readonly = builder.manifest()
        self.assertEqual(candidate['revision'], 'sigit-1.7.10-model-source-v6-unix-mcp')
        self.assertEqual(candidate['patches'][:-1], readonly['patches'])
        self.assertEqual(candidate['patches'][-1]['file'], 'linux-unix-mcp.patch')
        self.assertEqual(candidate['patches'][:3], standalone['patches'])
        extra = candidate['patches'][-1]
        builder.verify(ASSETS / extra['file'], extra['sha256'])
        self.assertNotIn(candidate['prepared_tree_sha256'],
                         [standalone['prepared_tree_sha256'], readonly['prepared_tree_sha256']])
        self.assertNotIn('reviewed_runtimes', candidate)
        self.assertEqual(candidate['targets'], readonly['targets'])
        self.assertEqual(candidate['rust_toolchain'], readonly['rust_toolchain'])

    def test_unix_mcp_build_seals_its_own_tree_before_any_compilation(self):
        with (patch.object(builder.platform, 'system', return_value='Linux'),
              patch.object(builder.platform, 'machine', return_value='aarch64'),
              patch.object(builder.os, 'geteuid', return_value=1000),
              patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
              patch.object(builder, 'check_source', side_effect=ValueError('wrong tree')) as check,
              patch.object(builder.subprocess, 'run') as run):
            with self.assertRaisesRegex(ValueError, 'wrong tree'):
                builder.build(Path('/not-a-tree'), Path('/not-an-output'), unix_mcp=True)
            self.assertEqual(check.call_args.args[1]['revision'], 'sigit-1.7.10-model-source-v6-unix-mcp')
            run.assert_not_called()

    def test_skill_snapshot_has_its_own_pinned_source_and_no_runtime_approval(self):
        skill = builder.skill_snapshot_manifest()
        mcp = builder.v6_source_manifest(unix_mcp=True)
        readonly = builder.manifest()
        self.assertEqual(skill['revision'], 'sigit-1.7.10-model-source-v6-skill-snapshot')
        self.assertEqual(skill['patches'][:-1], mcp['patches'])
        self.assertEqual(skill['patches'][-1]['file'], 'linux-skill-snapshot.patch')
        self.assertEqual(skill['source_sha256'], mcp['source_sha256'])
        self.assertNotIn(skill['prepared_tree_sha256'],
                         [mcp['prepared_tree_sha256'], readonly['prepared_tree_sha256']])
        self.assertNotIn('reviewed_runtimes', skill)
        for source_patch in skill['patches']:
            builder.verify(ASSETS / source_patch['file'], source_patch['sha256'])

    def test_skill_snapshot_rejects_a_different_v6_tree(self):
        base = builder.v6_source_manifest(unix_mcp=True)
        base['prepared_tree_sha256'] = '0' * 64
        with patch.object(builder, 'v6_source_manifest', return_value=base):
            with self.assertRaisesRegex(ValueError, 'Skill snapshot base differs'):
                builder.skill_snapshot_manifest()

    def test_skill_snapshot_build_checks_its_fixed_tree_before_any_process(self):
        with (patch.object(builder.platform, 'system', return_value='Linux'),
              patch.object(builder.platform, 'machine', return_value='x86_64'),
              patch.object(builder.os, 'geteuid', return_value=1000),
              patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
              patch.object(builder, 'check_source', side_effect=ValueError('wrong tree')) as check_source,
              patch.object(builder.subprocess, 'run') as run):
            with self.assertRaisesRegex(ValueError, 'wrong tree'):
                builder.build(Path('/not-a-tree'), Path('/not-an-output'), skill_snapshot=True)
            self.assertEqual(check_source.call_args.args[1], builder.skill_snapshot_manifest())
            with self.assertRaisesRegex(ValueError, 'Select one'):
                builder.build(Path('/not-a-tree'), Path('/not-an-output'),
                              unix_mcp=True, skill_snapshot=True)
            run.assert_not_called()

    def test_readonly_build_accepts_a_private_cache_and_checks_its_own_source_first(self):
        with (patch.object(builder.platform, 'system', return_value='Linux'),
              patch.object(builder.platform, 'machine', return_value='x86_64'),
              patch.object(builder.os, 'geteuid', return_value=1000),
              patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
              patch.object(builder, 'check_source', side_effect=ValueError('wrong tree')) as source,
              patch.object(builder, 'checked_cargo_cache') as cache,
              patch.object(builder.subprocess, 'run') as run):
            with self.assertRaisesRegex(ValueError, 'wrong tree'):
                builder.build(Path('/not-a-tree'), Path('/not-an-output'),
                              reuse_cargo_home=Path('/private/cargo-home'))
            self.assertEqual(source.call_args.args[1], builder.manifest())
            cache.assert_not_called()
            run.assert_not_called()

    def test_retry_reuses_only_owned_private_unconfigured_cargo_cache(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name).resolve()
            scratch = root / '.sigit-build-recovery'
            scratch.mkdir(mode=0o700)
            cargo = scratch / 'cargo-home'
            cargo.mkdir(mode=0o700)
            for name in ['cache', 'index', 'src']:
                (cargo / 'registry' / name).mkdir(parents=True)
            (cargo / '.package-cache').touch()
            self.assertEqual(builder.checked_cargo_cache(cargo, root), cargo)
            config = cargo / 'config.toml'
            config.touch()
            with self.assertRaisesRegex(ValueError, 'unexpected content'):
                builder.checked_cargo_cache(cargo, root)
            config.unlink()
            cargo.chmod(0o755)
            with self.assertRaisesRegex(ValueError, 'cache directory'):
                builder.checked_cargo_cache(cargo, root)

    def test_retry_rejects_an_aliased_registry_directory(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name).resolve()
            scratch = root / '.sigit-build-recovery'
            scratch.mkdir(mode=0o700)
            cargo = scratch / 'cargo-home'
            cargo.mkdir(mode=0o700)
            registry = cargo / 'registry'
            registry.mkdir()
            (registry / 'cache').symlink_to(root)
            with self.assertRaisesRegex(ValueError, 'retry registry'):
                builder.checked_cargo_cache(cargo, root)

    def test_library_inspection_never_executes_elf_and_rejects_search_overrides(self):
        with patch.object(builder.subprocess, 'check_output', return_value=' (RUNPATH) [/tmp/injected]') as inspect:
            with self.assertRaisesRegex(ValueError, 'search path'):
                builder.needed(Path('/candidate/sigit'), {})
            self.assertEqual(inspect.call_args.args[0][:2], ['/usr/bin/readelf', '-d'])

    def test_build_refuses_non_native_host_before_any_process(self):
        with patch.object(builder.platform, 'system', return_value='Darwin'), patch.object(builder.subprocess, 'run') as run:
            with self.assertRaisesRegex(ValueError, 'native GNU'):
                builder.build(Path('/prepared'), Path('/output'))
            run.assert_not_called()

    def test_prepared_source_rejects_ambient_cargo_config(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            prepared = root / 'prepared'
            source = prepared / 'source'
            source.mkdir(parents=True)
            contract = {}
            for name, key in [('Cargo.lock', 'lock_sha256'), ('LICENSE', 'license_sha256'),
                              ('NOTICE', 'notice_sha256')]:
                path = source / name
                path.write_text(name)
                contract[key] = builder.digest(path)
            contract['prepared_tree_sha256'] = builder.tree_digest(source)
            self.assertEqual(builder.check_source(prepared, contract), source)
            (root / '.cargo').mkdir()
            (root / '.cargo' / 'config.toml').touch()
            with self.assertRaisesRegex(ValueError, 'Ambient Cargo configuration'):
                builder.check_source(prepared, contract)
