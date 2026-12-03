"""Preloading cannot promote unreviewed source files or a source-local bridge."""
import copy
import hashlib
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence.aionrs_linux_preloaded import stage


class PreloadedTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name).resolve()
        self.source = root / 'source'
        self.source.mkdir()
        engine = self.source / 'aionrs'
        engine.write_bytes(b'independently-reviewed-engine')
        (self.source / 'aionrs-acp').write_bytes(b'untrusted-old-source-bridge')
        bridge = root / 'aionrs-acp'
        bridge.write_bytes(b'packaged-current-bridge')
        self.context = SimpleNamespace(architecture='aarch64', aionrs_bin=bridge,
            env={'VIBEWINDOW_CONFIG_DIR': str(root / 'config')}, _candidate={})
        self.contract = {'revision': 'aionrs-test',
            'outputs': {'aionrs': True, 'aionrs-acp': True, 'build-receipt.json': False},
            'extra_libraries': {'aarch64-unknown-linux-gnu': []},
            'reviewed_files': {'aarch64-unknown-linux-gnu': {'aionrs': hashlib.sha256(engine.read_bytes()).hexdigest()}},
            'reviewed_receipts': {'aarch64-unknown-linux-gnu': {'sha256': None, 'files': {'aionrs-acp': {'sha256': None}}}}}

    def test_replaces_source_bridge_and_expands_only_trusted_template(self):
        original = copy.deepcopy(self.contract)
        runtime = stage(self.context, self.source, self.contract)
        self.assertEqual((runtime / 'aionrs-acp').read_bytes(), b'packaged-current-bridge')
        receipt = json.loads((runtime / 'build-receipt.json').read_text())
        self.assertEqual(receipt['sha256'], hashlib.sha256(b'packaged-current-bridge').hexdigest())
        self.assertEqual(receipt['files']['aionrs-acp']['sha256'], receipt['sha256'])
        self.assertEqual(original, self.contract)
        self.assertEqual(self.context._candidate['fresh_empty_install'], 'not_run')
        self.assertEqual((runtime / 'aionrs').stat().st_mode & 0o777, 0o700)
        self.assertEqual((runtime / 'build-receipt.json').stat().st_mode & 0o777, 0o600)

    def test_rejects_tampered_engine(self):
        (self.source / 'aionrs').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'differs'):
            stage(self.context, self.source, self.contract)

    def test_rejects_symlink_even_when_digest_matches(self):
        engine = self.source / 'aionrs'
        engine.rename(self.source / 'real-engine')
        engine.symlink_to('real-engine')
        with self.assertRaisesRegex(ValueError, 'differs'):
            stage(self.context, self.source, self.contract)

    def test_rejects_source_local_receipt_as_trust_anchor(self):
        self.contract['reviewed_receipts']['aarch64-unknown-linux-gnu']['sha256'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'Self-referential'):
            stage(self.context, self.source, self.contract)


class PreloadedScopeTests(unittest.TestCase):
    def test_loopback_success_does_not_claim_full_supplier_authorization(self):
        from verify_aionrs_linux_preloaded import mark_preloaded_scope
        report = {'exit_scope': 'offline', 'exit_code': 0, 'passed': True,
                  'offline': {'status': 'passed', 'passed': True},
                  'full': {'status': 'passed', 'passed': True}}
        mark_preloaded_scope(report)
        self.assertEqual(report['exit_code'], 0)
        self.assertTrue(report['offline']['passed'])
        self.assertFalse(report['passed'])
        self.assertFalse(report['full']['passed'])
        self.assertEqual(report['supplier_authorization'], 'not_run')
        self.assertEqual(report['fresh_empty_install'], 'not_run')

    def test_failed_offline_result_stays_failed(self):
        from verify_aionrs_linux_preloaded import mark_preloaded_scope
        report = {'exit_code': 1, 'offline': {'status': 'failed', 'passed': False}}
        mark_preloaded_scope(report)
        self.assertEqual(report['exit_code'], 1)
        self.assertEqual(report['offline']['status'], 'failed')


class PreloadedReadinessTests(unittest.TestCase):
    def test_rejects_unbounded_gateway_wait_before_creating_state(self):
        from contextlib import redirect_stderr
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        base = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', '/unused/runtime',
                '--output', '/unused/report']
        for value in ('0', 'nan', 'inf', '601'):
            with self.subTest(value=value), patch.object(sys, 'argv', base + ['--gateway-ready-timeout', value]):
                with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
                    runner.main()

    def test_gateway_wait_is_bound_to_this_run_and_restored_after_acceptance(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from unittest.mock import Mock, patch
        import verify_aionrs_linux_preloaded as runner
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                    '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', '/unused/runtime',
                    '--output', str(root / 'report'), '--gateway-ready-timeout', '180']
            original = Mock()
            def accept(_):
                runner.harness.gateway('fake', root, {})
                return {'exit_code': 0, 'offline': {'passed': True}}
            with patch.object(sys, 'argv', args), patch.object(runner.Path, 'home', return_value=root):
                with patch.object(runner.harness, 'gateway', original):
                    with patch.object(runner.harness, 'accept', side_effect=accept), patch.object(runner.harness, 'write_report') as write:
                        with patch.object(runner.signal, 'signal'), patch.object(runner.signal, 'setitimer'), redirect_stdout(StringIO()):
                            self.assertEqual(runner.main(), 0)
                    self.assertIs(runner.harness.gateway, original)
            self.assertEqual(original.call_args.kwargs['ready_timeout'], 180)
            self.assertEqual(write.call_args.args[1]['gateway_ready_timeout_seconds'], 180)
            self.assertTrue(write.call_args.args[1]['offline']['passed'])


    def test_first_http_error_boundary_excludes_queries_headers_and_payloads(self):
        from verify_aionrs_linux_preloaded import gateway_failure
        from verify_acp_approval import GatewayError
        error = GatewayError(408, '/global/config', 'sensitive response payload')
        result = gateway_failure('session_model', '/global/config?secret=hidden',
                                 {'key': 'sensitive request payload'}, 'PATCH', 30.1257, error)
        self.assertEqual(result['http_status'], 408)
        self.assertEqual(result['method'], 'PATCH')
        self.assertEqual(result['path'], '/global/config')
        self.assertEqual(result['elapsed_seconds'], 30.126)
        self.assertNotIn('sensitive', json.dumps(result))
        self.assertNotIn('hidden', json.dumps(result))

    def test_configuration_only_rejects_combined_tools_before_creating_state(self):
        from contextlib import redirect_stderr
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', '/unused/runtime',
                '--output', '/unused/report', '--configuration-only-diagnostic', '--tools-only-diagnostic']
        with patch.object(sys, 'argv', args), redirect_stderr(StringIO()), self.assertRaises(SystemExit):
            runner.main()

    def test_configuration_only_scope_remains_incomplete_without_model_calls(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runtime = root / 'runtime'
            runtime.mkdir()
            args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                    '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', str(runtime),
                    '--output', str(root / 'report'), '--configuration-only-diagnostic']
            def accept(_):
                context = runner.harness.Context('aionrs', 'x86_64', root, root,
                    {'HOME': str(root)}, {'gateway': root, 'acp': root, 'aionrs': root}, {})
                self.assertTrue(context.aionrs_configuration_only)
                self.assertFalse(context.aionrs_tools_only_diagnostic)
                self.assertFalse(context.aionrs_text_replay_diagnostic)
                return {'exit_code': 1, 'offline': {'passed': False, 'status': 'blocked'}}
            with patch.object(sys, 'argv', args), patch.object(runner.Path, 'home', return_value=root):
                with patch.object(runner.harness, 'accept', side_effect=accept), patch.object(runner.harness, 'write_report') as write:
                    with patch.object(runner.signal, 'signal'), patch.object(runner.signal, 'setitimer'), redirect_stdout(StringIO()):
                        self.assertEqual(runner.main(), 1)
            report = write.call_args.args[1]
            self.assertTrue(report['configuration_only_diagnostic'])
            self.assertFalse(report['offline']['passed'])
            self.assertFalse(report['full']['passed'])


    def test_timings_include_selection_and_stop_without_polling_or_payloads(self):
        from verify_aionrs_linux_preloaded import selected_timing
        row = selected_timing('session_model', '/session/generated/acp-model-source?secret=hidden',
                              {'key': 'sensitive'}, 'PUT', 12.3456)
        self.assertEqual(row['method'], 'PUT')
        self.assertEqual(row['elapsed_seconds'], 12.346)
        self.assertNotIn('hidden', json.dumps(row))
        self.assertNotIn('sensitive', json.dumps(row))
        self.assertIsNotNone(selected_timing('cancellation', '/chat/stream/generated/stop', {}, 'POST', .1))
        self.assertIsNone(selected_timing('approval', '/permission', None, None, .1))


class BoundaryTraceTests(unittest.TestCase):
    def test_live_installation_boundary_excludes_query_and_request_payload(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from verify_aionrs_linux_preloaded import selected_timing, trace_boundary
        stream = StringIO()
        timing = selected_timing('installation', '/desktop/acp-install/aionrs?private=query',
                                 {'key': 'private-payload'}, 'POST', 2.5)
        with redirect_stdout(stream):
            trace_boundary('started', timing)
            trace_boundary('completed', timing)
            trace_boundary('completed', None)
        rows = [json.loads(line)['aionrs_gateway_boundary'] for line in stream.getvalue().splitlines()]
        self.assertEqual([row['event'] for row in rows], ['started', 'completed'])
        self.assertEqual(rows[0]['path'], '/desktop/acp-install/aionrs')
        self.assertNotIn('private', stream.getvalue())
        self.assertEqual(rows[1]['elapsed_seconds'], 2.5)


class CancellationStartupArgumentsTests(unittest.TestCase):
    def test_rejects_unbounded_startup_and_total_wait_before_creating_state(self):
        from contextlib import redirect_stderr
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        base = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', '/unused/runtime',
                '--output', '/unused/report']
        for flag, values in [('--cancellation-startup-timeout', ('0', 'nan', 'inf', '601')),
                             ('--timeout', ('0', '7201'))]:
            for value in values:
                with self.subTest(flag=flag, value=value), patch.object(sys, 'argv', base + [flag, value]):
                    with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
                        runner.main()

    def test_qemu_override_is_explicit_and_default_arm_startup_is_preserved(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        for values, expected, total in [([], 120, 240),
                (['--cancellation-startup-timeout', '300', '--timeout', '3600'], 300, 3600)]:
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                runtime = root / 'runtime'
                runtime.mkdir()
                args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                    '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', str(runtime),
                    '--output', str(root / 'report')] + values
                def accept(_):
                    context = runner.harness.Context('aionrs', 'x86_64', root, root,
                        {'HOME': str(root)}, {'gateway': root, 'acp': root, 'aionrs': root}, {})
                    self.assertEqual(context.aionrs_cancellation_startup_timeout, expected)
                    return {'exit_code': 1, 'offline': {'passed': False}}
                with patch.object(sys, 'argv', args), patch.object(runner.Path, 'home', return_value=root):
                    with patch.object(runner.harness, 'accept', side_effect=accept), patch.object(runner.harness, 'write_report') as write:
                        with patch.object(runner.signal, 'signal'), patch.object(runner.signal, 'setitimer'), redirect_stdout(StringIO()):
                            runner.main()
                self.assertEqual(write.call_args.args[1]['cancellation_startup_timeout_seconds'], expected)
                self.assertEqual(write.call_args.args[1]['overall_timeout_seconds'], total)


class ExpiryDiagnosticArgumentsTests(unittest.TestCase):
    def test_expiry_wait_requires_explicit_tools_only_before_creating_state(self):
        from contextlib import redirect_stderr
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', '/unused/runtime',
                '--output', '/unused/report', '--catalog-expiry-diagnostic']
        with patch.object(sys, 'argv', args), redirect_stderr(StringIO()), self.assertRaises(SystemExit):
            runner.main()

    def test_tools_result_and_expiry_flag_never_promote_complete_acceptance(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        for explicit in (False, True):
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                runtime = root / 'runtime'
                runtime.mkdir()
                args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                    '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', str(runtime),
                    '--output', str(root / 'report'), '--tools-only-diagnostic']
                if explicit:
                    args.append('--catalog-expiry-diagnostic')
                def accept(_):
                    context = runner.harness.Context('aionrs', 'x86_64', root, root,
                        {'HOME': str(root)}, {'gateway': root, 'acp': root, 'aionrs': root}, {})
                    self.assertEqual(context.aionrs_catalog_expiry_diagnostic, explicit)
                    return {'exit_code': 1, 'offline': {'passed': False}, 'gateway_cleanup': 'passed',
                            'phases': {phase: {'status': 'passed'} for phase in ('mounts', 'approval', 'cleanup')}}
                with patch.object(sys, 'argv', args), patch.object(runner.Path, 'home', return_value=root):
                    with patch.object(runner.harness, 'accept', side_effect=accept), patch.object(runner.harness, 'write_report') as write:
                        with patch.object(runner.signal, 'signal'), patch.object(runner.signal, 'setitimer'), redirect_stdout(StringIO()):
                            runner.main()
                report = write.call_args.args[1]
                self.assertTrue(report['tools_diagnostic']['passed'])
                self.assertFalse(report['tools_diagnostic']['complete_backend_acceptance'])
                self.assertFalse(report['full']['passed'])
                self.assertFalse(report['passed'])
                self.assertEqual(report['exit_code'], 1)
                self.assertEqual(report['catalog_expiry_diagnostic'], explicit)


class ToolStartupArgumentsTests(unittest.TestCase):
    def test_unbounded_tool_startup_is_rejected_before_state_creation(self):
        from contextlib import redirect_stderr
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        base = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', '/unused/runtime',
                '--output', '/unused/report', '--tools-startup-timeout']
        for value in ('0', 'nan', 'inf', '601'):
            with self.subTest(value=value), patch.object(sys, 'argv', base + [value]):
                with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
                    runner.main()

    def test_startup_override_does_not_change_tool_or_cancellation_limits(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from unittest.mock import patch
        import verify_aionrs_linux_preloaded as runner
        for value in (None, 300):
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                runtime = root / 'runtime'
                runtime.mkdir()
                args = ['probe', '--gateway-bin', '/unused/gateway', '--acp-bin', '/unused/acp',
                    '--aionrs-bin', '/unused/aionrs', '--reviewed-runtime', str(runtime),
                    '--output', str(root / 'report')]
                if value is not None:
                    args.extend(['--tools-startup-timeout', str(value)])
                def accept(_):
                    context = runner.harness.Context('aionrs', 'x86_64', root, root,
                        {'HOME': str(root)}, {'gateway': root, 'acp': root, 'aionrs': root}, {})
                    self.assertEqual(context.aionrs_tools_startup_timeout, value)
                    self.assertEqual(context.aionrs_cancellation_startup_timeout, 120)
                    return {'exit_code': 1, 'offline': {'passed': False}}
                with patch.object(sys, 'argv', args), patch.object(runner.Path, 'home', return_value=root):
                    with patch.object(runner.harness, 'accept', side_effect=accept), patch.object(runner.harness, 'write_report') as write:
                        with patch.object(runner.signal, 'signal'), patch.object(runner.signal, 'setitimer'), redirect_stdout(StringIO()):
                            runner.main()
                report = write.call_args.args[1]
                self.assertEqual(report['tools_startup_timeout_seconds'], value)
                self.assertEqual(report['tools_execution_timeout_seconds'], 240)
                self.assertEqual(report['cancellation_startup_timeout_seconds'], 120)
                self.assertEqual(report['overall_timeout_seconds'], 240)
