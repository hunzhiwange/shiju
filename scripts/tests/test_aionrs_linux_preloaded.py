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
