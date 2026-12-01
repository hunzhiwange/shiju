"""Focused checks for installer integrity and live-launch routing."""
from contextlib import contextmanager
import importlib.util
import io
import json
from pathlib import Path
import signal
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch

SPEC = importlib.util.spec_from_file_location('relax_dev', Path(__file__).parents[1] / 'relax_dev.py')
dev = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(dev)
ORIGINAL_PREFIX = dev.relax_environment_prefix


class RelaxDevTests(unittest.TestCase):
    def setUp(self):
        prefix = patch.object(dev, 'relax_environment_prefix', return_value='RELAX_')
        prefix.start()
        self.addCleanup(prefix.stop)

    def test_environment_supports_new_and_pinned_runner_interfaces(self):
        for prefix in ('RELAX_', 'MAKEPAD_RUN_'):
            with self.subTest(prefix=prefix), tempfile.TemporaryDirectory() as folder:
                tool = Path(folder)
                source = tool / 'libs/relax/compiler/src/run.rs'
                source.parent.mkdir(parents=True)
                source.write_text('std::env::var_os("' + prefix + 'STD")')
                # Exercise the source detection rather than the launch fixture.
                self.assertEqual(ORIGINAL_PREFIX(tool), prefix)
                with patch.object(dev, 'relax_environment_prefix', return_value=prefix), \
                        patch.dict(dev.os.environ, {'MAKEPAD_RUN_O3': '1', 'RELAX_O3': '0',
                                                    'MAKEPAD_RUN_AHEAD': 'balanced'}, clear=True):
                    env, actual = dev.relax_environment(tool)
                    self.assertEqual(actual, prefix)
                    self.assertEqual(env[prefix + 'O3'], '0')
                    self.assertEqual(env[prefix + 'AHEAD'], 'balanced')
                    self.assertEqual(env[prefix + 'STD'], str(tool / 'libs/relax/compiler/std'))
                    other = 'MAKEPAD_RUN_' if prefix == 'RELAX_' else 'RELAX_'
                    self.assertFalse(any(key.startswith(other) for key in env))

    def test_local_build_bypasses_installer_and_uses_matching_std(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            state = root / 'state'
            state.mkdir()
            binary = root / 'relax/target/release/relax'
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b'runner')
            binary.chmod(0o755)
            std = root / 'relax/libs/relax/compiler/std/std/lib.rs'
            std.parent.mkdir(parents=True)
            std.touch()
            (state / 'local.json').write_text(json.dumps({'binary': str(binary)}))
            with patch.object(dev, 'STATE', state), patch.object(dev, 'prepare_pinned') as pinned, \
                    patch.object(dev, 'prepare_launch_dir', return_value=state / 'run'):
                self.assertEqual(dev.prepare_locked(),
                                 (binary.resolve(), binary.resolve().parents[2], state / 'run'))
                binary.write_bytes(b'new runner')
                self.assertEqual(dev.prepare_locked()[0].read_bytes(), b'new runner')
                pinned.assert_not_called()

    def test_invalid_local_build_fails_without_pinned_fallback(self):
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            (state / 'local.json').write_text('{"binary": "/missing/relax"}')
            with patch.object(dev, 'STATE', state), patch.object(dev, 'prepare_pinned') as pinned:
                with self.assertRaisesRegex(RuntimeError, '绝对路径'):
                    dev.prepare_locked()
                pinned.assert_not_called()

    def test_environment_preserves_slot_and_unifies_intermediates(self):
        with patch.dict(dev.os.environ, {'CARGO_TARGET_DIR': '/repo/target/rust-slot-3',
                                         'CARGO_BUILD_BUILD_DIR': '/old/shared'}, clear=True):
            env = dev.environment()
            self.assertEqual(env['CARGO_TARGET_DIR'], '/repo/target/rust-slot-3')
            self.assertEqual(env['CARGO_BUILD_BUILD_DIR'], env['CARGO_TARGET_DIR'])

    def test_corrupt_cached_binary_is_rejected(self):
        key = dev.hashlib.sha256(('unpatched-v1:' + dev.RELAX_COMMIT + 'rustc').encode()).hexdigest()[:20]
        with tempfile.TemporaryDirectory() as folder:
            state = Path(folder)
            install = state / 'tools' / key
            install.mkdir(parents=True)
            (install / 'receipt.json').write_text('{"sha256":"expected"}')
            with patch.object(dev, 'STATE', state), patch.object(dev, 'run') as run:
                run.return_value.stdout = 'rustc'
                with self.assertRaisesRegex(RuntimeError, '安装损坏'):
                    dev.prepare_pinned()
                self.assertEqual(run.call_count, 1)

    def test_vendor_keeps_git_and_registry_duplicates_separate(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / 'registry-package'
            source.mkdir()
            (source / 'Cargo.toml').write_text('[package]\nname="same"\nversion="1.0.0"')
            (root / 'Cargo.lock').write_text('[[package]]\nname = "same"\nversion = "1.0.0"\nsource = "registry+https://example.test/index"\nchecksum = "package-digest"\n')
            metadata = {'packages': [
                {'name': 'same', 'version': '1.0.0', 'source': 'registry+https://example.test/index', 'manifest_path': str(source / 'Cargo.toml')},
                {'name': 'same', 'version': '1.0.0', 'source': 'git+https://example.test/repo', 'manifest_path': '/git/Cargo.toml'}]}
            with patch.object(dev, 'ROOT', root), patch.object(dev, 'run') as run:
                run.return_value.stdout = json.dumps(metadata)
                dev.prepare_vendor(root / 'vendor')
            checksum = json.loads((root / 'vendor/same-1.0.0/.cargo-checksum.json').read_text())
            self.assertEqual(checksum['package'], 'package-digest')
            self.assertEqual(checksum['files']['Cargo.toml'], dev.digest(source / 'Cargo.toml'))

    def test_font_macro_vendor_preserves_original_source(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / 'registry' / 'iced_fonts_macros-0.3.0'
            (source / 'src').mkdir(parents=True)
            original = ('        doc_link,\n'
                        '    } = parse_macro_input!(input as Input);\n\n'
                        '    let font_path_str = font_path.value();\n'
                        '    let font_data = std::fs::read(&font_path_str).expect("Failed to read font file");\n'
                        '    let face = Face::parse(&font_data, 0).expect("Failed to parse font");\n\n'
                        '    let mut all_codepoints: Vec<char> = Vec::new();\n')
            (source / 'src/lib.rs').write_text(original)
            (root / 'Cargo.lock').write_text('[[package]]\nname = "iced_fonts_macros"\nversion = "0.3.0"\nsource = "registry+https://example.test/index"\nchecksum = "package-digest"\n')
            metadata = {'packages': [{'name': 'iced_fonts_macros', 'version': '0.3.0',
                        'source': 'registry+https://example.test/index',
                        'manifest_path': str(source / 'Cargo.toml')}]}
            real_run = dev.run

            def run(args, **kwargs):
                if args[:2] == ['cargo', 'metadata']:
                    return SimpleNamespace(stdout=json.dumps(metadata))
                return real_run(args, **kwargs)

            with patch.object(dev, 'ROOT', root), patch.object(dev, 'run', side_effect=run):
                dev.prepare_vendor(root / 'vendor')
            dest = root / 'vendor/iced_fonts_macros-0.3.0'
            self.assertEqual((dest / 'src/lib.rs').read_text(), original)
            checksum = json.loads((dest / '.cargo-checksum.json').read_text())
            self.assertEqual(checksum['files']['src/lib.rs'], dev.digest(dest / 'src/lib.rs'))
            self.assertEqual((source / 'src/lib.rs').read_text(), original)

    def test_gateway_launch_keeps_live_mode_and_forwards_arguments(self):
        with patch.dict(dev.os.environ, {}, clear=True), \
                patch.object(dev, 'prepare', return_value=(Path('/tool/relax'), Path('/tool/source'), Path('/run'))), \
                patch.object(dev, 'run_live') as execute:
            dev.main(['gateway', '--port', '54771'])
            args, cwd, env = execute.call_args.args
            self.assertEqual(args[0], '/tool/relax')
            self.assertEqual(args[-4:], ['--', 'gateway', '--port', '54771'])
            self.assertNotIn('--unattended', args)
            self.assertEqual(env['RELAX_STD'], '/tool/source/libs/relax/compiler/std')
            self.assertEqual(env['RELAX_AUTO_RESTART'], '1')
            self.assertEqual(cwd, Path('/run'))

    def test_pinned_runner_enables_launcher_restart_for_both_entries(self):
        for mode in ('desktop', 'gateway'):
            with self.subTest(mode=mode), patch.dict(dev.os.environ, {}, clear=True), \
                    patch.object(dev, 'relax_environment_prefix', return_value='MAKEPAD_RUN_'), \
                    patch.object(dev, 'prepare', return_value=(Path('/tool/relax'), Path('/tool/source'), Path('/run'))), \
                    patch.object(dev, 'desktop_bundle', return_value=Path('/tool/relax')), \
                    patch.object(dev, 'run_live') as execute:
                dev.main([mode])
                self.assertEqual(execute.call_args.args[2]['MAKEPAD_RUN_AUTO_RESTART'], '1')

    def test_restart_log_ignores_applied_patches_and_waits_for_complete_records(self):
        log = io.BytesIO(b'{"event":"edit","rung":"patch"}\n'
                         b'{"event":"restart_off')
        self.assertEqual(dev.restart_requests(log), (False, False))
        start = log.tell()
        log.seek(0, 2)
        log.write(b'ered"}\n')
        log.seek(start)
        self.assertEqual(dev.restart_requests(log), (True, False))
        self.assertEqual(dev.restart_requests(log), (False, False))
        self.assertEqual(dev.restart_requests(io.BytesIO(b'{"restart_required":true}\n')),
                         (True, False))

    def test_restart_log_distinguishes_runner_rebuilds_from_application_edits(self):
        for event in (
                {'event': 'restart_offered', 'why': "1 file changed: Relax's own sources changed"},
                {'event': 'restart_offered', 'why': "1 file changed: makepad run's own sources changed"},
                {'restart_required': True, 'message': '1 file changed; needs a JIT rebuild: restart through cargo'},
        ):
            with self.subTest(event=event):
                record = json.dumps(event).encode() + b'\n'
                self.assertEqual(dev.restart_requests(io.BytesIO(record)), (False, True))
                app_edit = b'{"event":"restart_offered","why":"a type layout changed"}\n'
                self.assertEqual(dev.restart_requests(io.BytesIO(record + app_edit)), (True, True))

    def test_source_restart_waits_for_a_successful_check_of_the_latest_save(self):
        with tempfile.TemporaryDirectory() as folder:
            cwd = Path(folder)
            log = cwd / 'live.jsonl'
            env = {'RELAX_LIVE_LOG': str(log), 'RELAX_AUTO_RESTART': '0'}
            args = ['/tool/relax', 'run', 'vw-cli', '--bin', 'shiju', '--', 'gateway']
            child = Mock()
            child.poll.return_value = None
            child.wait.side_effect = dev.subprocess.TimeoutExpired(args, 1)
            check = Mock(side_effect=[1, 0, 0])
            order = []

            @contextmanager
            def foreground(*_args, **_kwargs):
                log.write_bytes(b'{"restart_required":true}\n')
                yield child
                order.append('old group stopped')

            with patch.dict('sys.modules', cargo_slot=SimpleNamespace(
                    foreground_process=foreground, run_foreground=check)), \
                    patch.object(dev, 'restart_inputs', side_effect=[
                        'broken', 'broken', 'saving', 'saved', 'saved', 'saved']), \
                    patch('builtins.print'):
                self.assertIsNone(dev.run_with_source_restart(args, cwd, env, 'RELAX_LIVE_LOG'))
            check_args = ['/tool/relax', 'run', '--check', '--no-live', *args[2:]]
            self.assertEqual(check.call_args_list, [
                call(check_args, cwd, {'RELAX_AUTO_RESTART': '0'}, shutdown_timeout=3)] * 3)
            self.assertEqual(order, ['old group stopped'])

    def test_restart_relaunches_desktop_without_treating_it_as_a_crash(self):
        launch = Mock(side_effect=[None, 0])
        with patch.object(dev, 'run_with_source_restart', launch), \
                patch.object(dev.time, 'sleep') as sleep:
            self.assertEqual(dev.run_live(['/tool/relax', 'run'], Path('/run'),
                                          {'RELAX_AUTO_RESTART': '1'}, restart_on_error=False), 0)
        self.assertEqual(launch.call_count, 2)
        self.assertEqual(launch.call_args.args[2]['RELAX_AUTO_RESTART'], '0')
        sleep.assert_not_called()

    def test_live_run_restarts_after_crash_and_nonzero_exit(self):
        launch = Mock(side_effect=[-signal.SIGILL, 1, 0])
        args, cwd, env = ['/tool/relax', 'run'], Path('/run'), {'CARGO_TARGET_DIR': '/slot'}
        with patch.dict('sys.modules', cargo_slot=SimpleNamespace(run_foreground=launch)), \
                patch.object(dev.time, 'sleep') as sleep, patch('builtins.print'):
            self.assertEqual(dev.run_live(args, cwd, env), 0)
        self.assertEqual(launch.call_args_list, [call(args, cwd, env, shutdown_timeout=3)] * 3)
        self.assertEqual(sleep.call_args_list, [call(3), call(3)])

    def test_live_run_stops_after_an_interrupt(self):
        for status in (-signal.SIGINT, -signal.SIGTERM):
            launch = Mock(return_value=status)
            with self.subTest(status=status), \
                    patch.dict('sys.modules', cargo_slot=SimpleNamespace(run_foreground=launch)), \
                    patch.object(dev.time, 'sleep') as sleep:
                self.assertEqual(dev.run_live(['/tool/relax', 'run'], Path('/run'), {}), 128 - status)
            launch.assert_called_once()
            sleep.assert_not_called()

    def test_gateway_port_conflict_exits_without_retrying(self):
        launch = Mock(return_value=dev.GATEWAY_PORT_CONFLICT)
        with patch.object(dev, 'run_with_source_restart', launch), \
                patch.dict('sys.modules', cargo_slot=SimpleNamespace(run_foreground=Mock())), \
                patch.object(dev.time, 'sleep') as sleep, patch('builtins.print') as output:
            self.assertEqual(dev.run_live(['/tool/relax', 'run'], Path('/run'),
                                          {'RELAX_AUTO_RESTART': '1', 'SHIJU_RELAX_GATEWAY': '1'}),
                             dev.GATEWAY_PORT_CONFLICT)
        launch.assert_called_once()
        sleep.assert_not_called()
        self.assertIn('cargo dev-gateway --port 0', output.call_args.args[0])

    def test_desktop_exits_after_a_failed_run(self):
        args, cwd, env = ['/tool/relax', 'run'], Path('/run'), {}
        for status, expected in [(1, 1), (-signal.SIGILL, 128 + signal.SIGILL)]:
            launch = Mock(return_value=status)
            with self.subTest(status=status), \
                    patch.dict('sys.modules', cargo_slot=SimpleNamespace(run_foreground=launch)), \
                    patch.object(dev.time, 'sleep') as sleep:
                self.assertEqual(dev.run_live(args, cwd, env, restart_on_error=False), expected)
            launch.assert_called_once_with(args, cwd, env, shutdown_timeout=3)
            sleep.assert_not_called()

    def test_macos_bundle_has_independent_identity_and_updates_runner(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / 'runner'
            source.write_bytes(b'first runner')
            source.chmod(0o755)
            with patch.object(dev, 'STATE', root / 'state'):
                executable = dev.desktop_bundle(source)
                info = dev.plistlib.loads((executable.parents[1] / 'Info.plist').read_bytes())
                self.assertTrue(info['CFBundleIdentifier'].startswith('cloud.shiju.relax-dev.'))
                self.assertEqual(info['CFBundleExecutable'], executable.name)
                self.assertEqual(executable.read_bytes(), b'first runner')
                self.assertTrue(executable.stat().st_mode & 0o111)
                source.write_bytes(b'updated runner')
                self.assertEqual(dev.desktop_bundle(source).read_bytes(), b'updated runner')

    def test_live_test_launch_preserves_filter_and_shared_slot(self):
        with patch.dict(dev.os.environ, {}, clear=True), \
                patch.object(dev, 'prepare', return_value=(Path('/tool/relax'), Path('/tool/source'), Path('/run'))), \
                patch.object(dev, 'desktop_bundle') as bundle, \
                patch.object(dev.os, 'chdir'), patch.object(dev.os, 'execve') as execute:
            self.assertIsNone(dev.main(['test', 'vw-desktop', 'voice_task_11_']))
            _, args, env = execute.call_args.args
            self.assertEqual(env['RELAX_AHEAD'], 'minimal')
            self.assertEqual(args, ['/tool/relax', 'test', '--live', '--allow-c', '--cfg',
                                    'debug_assertions', 'vw-desktop', '--lib', '--',
                                    'voice_task_11_', '--nocapture', '--test-threads=1'])
            bundle.assert_not_called()

    def test_live_test_honors_explicit_ahead_policy(self):
        with patch.dict(dev.os.environ, {'MAKEPAD_RUN_AHEAD': 'balanced'}, clear=True), \
                patch.object(dev, 'prepare', return_value=(Path('/tool/relax'), Path('/tool/source'), Path('/run'))), \
                patch.object(dev.os, 'chdir'), patch.object(dev.os, 'execve') as execute:
            dev.main(['test', 'vw-desktop', 'voice_task_11_'])
            self.assertEqual(execute.call_args.args[2]['RELAX_AHEAD'], 'balanced')

    def test_live_test_rejects_missing_or_ambiguous_selection_before_setup(self):
        for args in [['test'], ['test', 'vw-desktop'], ['test', 'vw-desktop', ''],
                     ['test', 'vw-desktop', '   '], ['test', '--all', 'voice_'],
                     ['test', 'vw-desktop', '--ignored'],
                     ['test', 'vw-desktop', 'voice_', 'unexpected']]:
            with self.subTest(args=args), patch.object(dev, 'prepare') as prepare:
                self.assertEqual(dev.main(args), 2)
                prepare.assert_not_called()

    def test_desktop_launch_uses_actual_binary_name(self):
        with patch.dict(dev.os.environ, {}, clear=True), \
                patch.object(dev, 'prepare', return_value=(Path('/tool/relax'), Path('/tool/source'), Path('/run'))), \
                patch.object(dev, 'desktop_bundle', return_value=Path('/tool/relax')), \
                patch.object(dev, 'run_live') as execute:
            dev.main(['desktop'])
            self.assertEqual(execute.call_args.args[0][-3:], ['vw-desktop', '--bin', 'shi-ju'])
            self.assertEqual(execute.call_args.kwargs, {'restart_on_error': False})
            self.assertNotIn('RELAX_O3', execute.call_args.args[2])
            self.assertNotIn('--unattended', execute.call_args.args[0])

    def test_desktop_honors_explicit_o3_override(self):
        with patch.dict(dev.os.environ, {'RELAX_O3': '0'}, clear=True), \
                patch.object(dev, 'prepare', return_value=(Path('/tool/relax'), Path('/tool/source'), Path('/run'))), \
                patch.object(dev, 'desktop_bundle', return_value=Path('/tool/relax')), \
                patch.object(dev, 'run_live') as execute:
            dev.main(['desktop'])
            self.assertEqual(execute.call_args.args[2]['RELAX_O3'], '0')


if __name__ == '__main__':
    unittest.main()
