"""Exercise only the download boundary and ownership of the installer scratch."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

ASSETS = Path(__file__).resolve().parents[2] / 'patches/acp-model-source/aionrs'
sys.path.insert(0, str(ASSETS))
import install_linux as installer
import prepare_graph_linux as graph


class AionrsBuildStageTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.stage = self.root / 'registry-stage'
        self.stage.mkdir(mode=0o700)
        self.unused_tmp = self.root / 'ambient'
        self.unused_tmp.mkdir(mode=0o700)

    def test_both_scratch_directories_are_removable_by_the_owner_after_sigkill(self):
        # Stop in the actual nested graph build before download, rustc or Cargo.
        program = """
import json, pathlib, sys, time
sys.path.insert(0, sys.argv[1])
import install_linux as install
import prepare_graph_linux as graph
stage, ready = map(pathlib.Path, sys.argv[2:])
install.platform.system = lambda: 'Linux'
install.platform.machine = lambda: 'aarch64'
install.verify_elf = lambda *_: None
def blocked_graph(output, _target):
    graph_scratch = output.parent
    engine_scratch = graph_scratch.parent
    if engine_scratch.parent != stage:
        raise RuntimeError('scratch escaped the registry stage')
    (graph_scratch / 'incomplete').write_text('download is held')
    pending = ready.with_suffix('.pending')
    pending.write_text(json.dumps([str(engine_scratch), str(graph_scratch)]))
    pending.replace(ready)
    while True:
        time.sleep(1)
graph.prepare = blocked_graph
install.install(stage, stage / 'bridge', install.manifest())
"""
        ready = self.root / 'ready.json'
        env = {**os.environ, 'PYTHONDONTWRITEBYTECODE': '1', 'TMPDIR': str(self.unused_tmp)}
        with subprocess.Popen([sys.executable, '-c', program, str(ASSETS), str(self.stage), str(ready)],
                              stderr=subprocess.PIPE, env=env) as process:
            try:
                deadline = time.monotonic() + 5
                while not ready.exists() and process.poll() is None and time.monotonic() < deadline:
                    time.sleep(0.01)
                if not ready.exists():
                    self.fail('installer did not enter stage: ' + str(
                        process.stderr.read() if process.poll() is not None else b'timed out'))
                process.kill()
                self.assertEqual(process.wait(timeout=5), -signal.SIGKILL)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
        engine, worker = map(Path, json.loads(ready.read_text()))
        self.assertEqual(engine.parent, self.stage)
        self.assertEqual(worker.parent, engine)
        self.assertEqual(engine.stat().st_mode & 0o777, 0o700)
        self.assertEqual(worker.stat().st_mode & 0o777, 0o700)
        self.assertTrue((worker / 'incomplete').is_file())
        self.assertFalse((self.stage / installer.manifest()['revision']).exists())
        shutil.rmtree(self.stage)  # same owner cleanup as the registry Stage
        self.assertFalse(engine.exists())
        self.assertFalse(worker.exists())
        self.assertEqual(list(self.unused_tmp.iterdir()), [])

    def test_natural_graph_failure_cleans_scratch_before_any_engine_work(self):
        with patch.object(installer.platform, 'system', return_value='Linux'), \
                patch.object(installer.platform, 'machine', return_value='aarch64'), \
                patch.object(installer, 'verify_elf'), \
                patch.object(graph, 'prepare', side_effect=OSError('source unavailable')) as graph_prepare, \
                patch.object(installer, 'prepare') as engine_prepare, \
                patch.object(graph, 'toolchain') as compiler:
            with self.assertRaisesRegex(OSError, 'source unavailable'):
                installer.install(self.stage, self.stage / 'bridge', installer.manifest())
        scratch = graph_prepare.call_args.args[0].parent
        self.assertEqual(scratch.parent.parent, self.stage)
        self.assertFalse(scratch.exists())
        self.assertEqual(list(self.stage.iterdir()), [])
        engine_prepare.assert_not_called()
        compiler.assert_not_called()

    def test_redirected_and_writable_stages_fail_before_build(self):
        alias = self.root / 'indirect'
        alias.symlink_to(self.stage, target_is_directory=True)
        writable = self.root / 'writable'
        writable.mkdir(mode=0o700)
        writable.chmod(0o770)
        for path in (alias, writable, self.stage / '..' / self.stage.name):
            with self.subTest(path=path), patch.object(installer.platform, 'system', return_value='Linux'), \
                    patch.object(installer.platform, 'machine', return_value='aarch64'), \
                    patch.object(installer, 'verify_elf'), patch.object(installer, 'build_graph') as build:
                with self.assertRaisesRegex(ValueError, 'canonical private directory'):
                    installer.install(path, self.stage / 'bridge', installer.manifest())
                build.assert_not_called()
        self.assertEqual(list(self.stage.iterdir()), [])
        self.assertEqual(list(writable.iterdir()), [])

    def test_managed_graph_rejects_destination_outside_its_stage(self):
        outside = self.root / 'not-created' / 'graph'
        with patch.object(graph.platform, 'system', return_value='Linux'), \
                patch.object(graph.platform, 'machine', return_value='aarch64'), \
                patch.object(graph, 'prepare') as download:
            with self.assertRaisesRegex(ValueError, 'private build stage'):
                graph.build(outside, 'aarch64-unknown-linux-gnu', scratch_parent=self.stage)
        download.assert_not_called()
        self.assertFalse(outside.parent.exists())

    def test_pinned_helpers_and_both_expected_receipts_match_the_current_recipe(self):
        contract = installer.manifest()
        for name, expected in contract['helpers'].items():
            self.assertEqual(hashlib.sha256((ASSETS / name).read_bytes()).hexdigest(), expected, name)
        recipe = installer.recipe_digest(contract)
        for target, receipt in contract['reviewed_receipts'].items():
            self.assertEqual(receipt['recipe_sha256'], recipe)
            self.assertIsNone(receipt['sha256'])
            self.assertIsNone(receipt['files']['aionrs-acp']['sha256'])
            for name, digest in contract['reviewed_files'][target].items():
                self.assertEqual(receipt['files'][name]['sha256'], digest)
