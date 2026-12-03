"""Empty-install observations must retain failures and never trust progress alone."""
import json
from pathlib import Path
import sys
import tempfile
from threading import Event
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_aionrs_linux_empty_install as probe


class EmptyInstallTests(unittest.TestCase):
    def test_progress_and_wrong_id_cancel_cannot_promote_failed_post(self):
        release = Event()
        calls = []
        def call(path, *, method=None, timeout=None):
            calls.append((path, method))
            if method == 'POST':
                if not release.wait(1):
                    raise AssertionError('Observer failed to poll scoped progress')
                return {'success': False, 'message': 'fixed-source download failed'}
            if method == 'DELETE':
                self.assertIn('job-foreign', path)
                release.set()
                return False
            return None if 'foreign' in path else {'stage': 'Build pinned AionRS Linux runtime'}
        snapshots = []
        result, observed, scoped = probe.install_once(call, 'job', timeout=2,
            remember=snapshots.append, poll_seconds=0.001)
        self.assertFalse(result['success'])
        self.assertTrue(observed and scoped)
        self.assertTrue(snapshots)
        self.assertIn((probe.INSTALL + '?install_id=job&report=true', 'POST'), calls)

    def test_transport_failure_tries_matching_cancel_and_propagates(self):
        calls = []
        def call(path, *, method=None, timeout=None):
            calls.append((path, method))
            if method == 'POST':
                raise TimeoutError('bounded HTTP wait expired')
            return True
        with self.assertRaises(TimeoutError):
            probe.install_once(call, 'retry', timeout=2, remember=lambda _: None,
                               poll_seconds=0.001)
        self.assertEqual(calls[-1], (probe.INSTALL + '?install_id=retry', 'DELETE'))

    def test_failed_retry_is_checkpointed_without_erasing_previous_attempt(self):
        previous = {'status': 'failed', 'error_type': 'TimeoutError', 'progress': [{'stage': 'old'}]}
        current = {'status': 'running', 'progress': []}
        report = {'attempts': [previous, current], 'current_attempt': current,
                  'initial_runtime_absent': True, 'initial_empty_http_observation': True,
                  'initial_disk_empty_http_observation': True}
        checkpoints = []
        with patch.object(probe, 'install_once', return_value=({'success': False}, True, True)):
            with self.assertRaisesRegex(ValueError, 'retained state'):
                probe.exercise(lambda *_, **__: {'aionrs': False}, Path('/unused/runtime'), {},
                    'aarch64', Path('/unused/bridge'), report,
                    lambda: checkpoints.append(json.loads(json.dumps(report))))
        self.assertEqual(report['attempts'][0], previous)
        self.assertFalse(checkpoints[-1]['current_attempt']['post_report']['success'])

    def test_success_requires_public_discovery_and_two_unchanged_repeats(self):
        current = {'status': 'running', 'progress': []}
        report = {'attempts': [current], 'current_attempt': current, 'initial_runtime_absent': True}
        discovery = iter((False, True))
        def call(path, **_):
            if path.endswith('/installed'):
                return {'aionrs': next(discovery)}
            return {'aionrs': {'command': '/unused/runtime/aionrs-acp', 'args': []}}
        files = {'aionrs': 'reviewed-digest'}
        with patch.object(probe, 'install_once', side_effect=[
            ({'success': True, 'steps': ['install_linux.py --bridge /unused/bridge']}, True, True),
            ({'success': True, 'steps': []}, False, False),
            ({'success': True, 'steps': []}, False, False)]) as install:
            with patch.object(probe, 'measured_runtime', return_value=files):
                result = probe.exercise(call, Path('/unused/runtime'), {}, 'aarch64',
                                       Path('/unused/bridge'), report, lambda: None)
        self.assertEqual(install.call_count, 3)
        self.assertEqual(result, files)
        self.assertEqual(len(current['idempotent_repeats']), 2)
        self.assertEqual(current['status'], 'passed')

    def test_report_writes_are_private_and_keep_history(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'report.json'
            value = {'attempts': [{'status': 'failed'}, {'status': 'passed'}]}
            probe.save(path, value)
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            self.assertEqual(json.loads(path.read_text()), value)

    def test_three_formal_pins_reject_duplicate_names(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'binaries.sha256'
            path.write_text(('a' * 64 + '  shiju\n') * 3)
            with self.assertRaisesRegex(ValueError, 'duplicate'):
                probe.binary_pins(path)


    def test_retry_archives_previous_gateway_log_before_new_launch(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            log = root / 'gateway.log'
            log.write_text('original download failure evidence')
            previous = {'status': 'failed', 'gateway_log': 'gateway.log'}
            current = {'status': 'running'}
            report = {'attempts': [previous, current]}
            probe.prepare_gateway_log(root, report, current)
            self.assertEqual((root / previous['gateway_log']).read_text(),
                             'original download failure evidence')
            self.assertEqual(log.read_text(), '')
            self.assertEqual(log.stat().st_mode & 0o777, 0o600)
            self.assertEqual(current['gateway_log'], 'gateway.log')


    def test_installed_bridge_with_empty_disk_is_recorded_and_refused_by_default(self):
        current = {'progress': []}
        report = {'attempts': [current], 'current_attempt': current, 'initial_runtime_absent': True}
        def call(path, **_):
            return {'aionrs': True} if path.endswith('/installed') else {'aionrs': {'command': 'aionrs-acp'}}
        with patch.object(probe, 'install_once') as post:
            with self.assertRaisesRegex(ValueError, 'installed=false'):
                probe.exercise(call, Path('/unused/runtime'), {}, 'aarch64',
                               Path('/unused/bridge'), report, lambda: None)
        post.assert_not_called()
        self.assertTrue(current['before_install']['public_installed'])
        self.assertFalse(current['before_install']['runtime_exists'])

    def test_initial_api_mismatch_cold_diagnostic_cannot_be_reported_as_passed(self):
        current = {'progress': []}
        report = {'attempts': [current], 'current_attempt': current, 'initial_runtime_absent': True,
                  'bridge_installed_diagnostic': True}
        def call(path, **_):
            if path.endswith('/installed'):
                return {'aionrs': True}
            return {'aionrs': {'command': '/unused/runtime/aionrs-acp', 'args': []}}
        with patch.object(probe, 'install_once', side_effect=[
            ({'success': True, 'steps': ['install_linux.py --bridge /unused/bridge']}, True, True),
            ({'success': True, 'steps': []}, False, False),
            ({'success': True, 'steps': []}, False, False)]):
            with patch.object(probe, 'measured_runtime', return_value={'aionrs': 'reviewed'}):
                probe.exercise(call, Path('/unused/runtime'), {}, 'aarch64',
                               Path('/unused/bridge'), report, lambda: None)
        probe.complete_scope(report)
        self.assertEqual(report['cold_installation_effects'], 'passed')
        self.assertFalse(report['passed'])
        self.assertEqual(report['exit_code'], 1)
        self.assertFalse(report['initial_empty_http_observation'])
