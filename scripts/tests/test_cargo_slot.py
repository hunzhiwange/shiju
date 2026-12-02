import importlib.util
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location('cargo_slot', Path(__file__).parents[1] / 'cargo_slot.py')
slots = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(slots)
WINDOWS = os.name == 'nt'
SLOT_ENV = ('CARGO_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR',
            'SHIJU_CARGO_SLOT_TOKEN', 'SHIJU_CARGO_SLOT_ACTIVE')


def clean_env():
    return {key: value for key, value in os.environ.items() if key not in SLOT_ENV}


class CargoSlotTests(unittest.TestCase):
    def test_nested_commands_reuse_owned_cache_and_release_on_failure(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, clean_env(), clear=True):
            root = Path(folder).resolve()
            locks = root / 'target/rust-slot-locks'
            locks.mkdir(parents=True)
            (locks / 'slot-1.lock').mkdir()
            with self.assertRaisesRegex(RuntimeError, 'command failed'):
                with slots.slot(root) as env:
                    expected = str(root / 'target/rust-slot-2')
                    self.assertEqual(env['CARGO_TARGET_DIR'], expected)
                    self.assertEqual(env['CARGO_BUILD_BUILD_DIR'], expected)
                    with patch.dict(os.environ, env, clear=True), slots.slot(root) as nested:
                        self.assertEqual(nested, env)
                    self.assertTrue((locks / 'slot-2.lock/owner.json').is_file())
                    raise RuntimeError('command failed')
            self.assertFalse((locks / 'slot-2.lock').exists())
            self.assertTrue((locks / 'slot-1.lock').is_dir())
            with slots.slot(root) as again:
                self.assertEqual(again['CARGO_TARGET_DIR'], expected)

    def test_manual_task_slot_is_reused_only_by_owner_process(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, clean_env(), clear=True):
            root = Path(folder).resolve()
            lock = root / 'target/rust-slot-locks/slot-4.lock'
            lock.mkdir(parents=True)
            (lock / 'owner').write_text(f'plan=voice PID={os.getpid()}')
            with patch.dict(os.environ, {'CARGO_TARGET_DIR': str(root / 'target/rust-slot-4')}):
                with slots.slot(root) as env:
                    self.assertEqual(env['CARGO_BUILD_BUILD_DIR'], env['CARGO_TARGET_DIR'])
                self.assertTrue(lock.exists())
                (lock / 'owner').write_text('pid=1')
                with self.assertRaisesRegex(RuntimeError, 'not owned'):
                    with slots.slot(root):
                        self.fail('joined another owner')

    def test_wrong_owner_cannot_join_slot(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, clean_env(), clear=True):
            root = Path(folder).resolve()
            with slots.slot(root) as env:
                env['SHIJU_CARGO_SLOT_TOKEN'] = 'wrong'
                with patch.dict(os.environ, env, clear=True), self.assertRaisesRegex(RuntimeError, 'owner'):
                    with slots.slot(root):
                        self.fail('joined wrong owner')

    def test_real_child_receives_paths_and_exit_status(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, clean_env(), clear=True):
            root = Path(folder).resolve()
            code = 'import os,json; open("env.json","w").write(json.dumps(dict(os.environ))); exit(7)'
            self.assertEqual(slots.run([sys.executable, '-c', code], root), 7)
            env = json.loads((root / 'env.json').read_text())
            self.assertEqual(env['CARGO_TARGET_DIR'], env['CARGO_BUILD_BUILD_DIR'])
            self.assertFalse(list((root / 'target/rust-slot-locks').iterdir()))

    @unittest.skipUnless(os.name == 'posix', 'POSIX process group')
    def test_exited_leader_does_not_leave_descendant_using_released_slot(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, clean_env(), clear=True):
            root = Path(folder).resolve()
            code = ('import subprocess,sys,pathlib; '
                    'p=subprocess.Popen([sys.executable,"-c","import time; time.sleep(60)"]); '
                    'pathlib.Path("descendant.pid").write_text(str(p.pid))')
            self.assertEqual(slots.run([sys.executable, '-c', code], root), 0)
            pid = int((root / 'descendant.pid').read_text())
            status = subprocess.run(['ps', '-o', 'stat=', '-p', str(pid)], capture_output=True, text=True)
            self.assertTrue(not status.stdout.strip() or status.stdout.strip().startswith('Z'))
            self.assertFalse(list((root / 'target/rust-slot-locks').iterdir()))

    @unittest.skipUnless(os.name == 'posix', 'POSIX process group')
    def test_permission_denied_during_exit_waits_until_group_disappears(self):
        with patch.object(slots.os, 'killpg', side_effect=PermissionError), \
                patch.object(slots, 'group_alive', side_effect=[True, False]), \
                patch.object(slots.time, 'sleep'):
            slots.signal_group(123, slots.signal.SIGKILL)

    @unittest.skipUnless(os.name == 'posix', 'POSIX process group')
    def test_persistent_permission_denied_for_live_group_is_reported(self):
        with patch.object(slots.os, 'killpg', side_effect=PermissionError), \
                patch.object(slots, 'group_alive', return_value=True), \
                patch.object(slots.time, 'sleep'), self.assertRaises(PermissionError):
            slots.signal_group(123, slots.signal.SIGKILL)

    @unittest.skipUnless(os.name == 'posix', 'POSIX signal handling')
    def test_stop_during_group_cleanup_cancels_successful_return(self):
        def check_group(_pid):
            signal.raise_signal(signal.SIGTERM)
            return False

        with patch.object(slots.subprocess, 'Popen') as spawn, \
                patch.object(slots, 'signal_group') as send, \
                patch.object(slots, 'group_alive', side_effect=check_group):
            spawn.return_value.wait.return_value = 0
            with self.assertRaises(KeyboardInterrupt):
                slots.run_foreground(['command'], Path('/run'), {})
            self.assertEqual(send.call_count, 2)

    @unittest.skipUnless(os.name == 'posix', 'POSIX signal handling')
    def test_sigterm_releases_lock_after_child_ends(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            script = ('import importlib.util,sys; from pathlib import Path; '
                      f's=importlib.util.spec_from_file_location("slots",{str(Path(slots.__file__))!r}); '
                      'm=importlib.util.module_from_spec(s); s.loader.exec_module(m); '
                      'sys.exit(m.run([sys.executable,"-c",'
                      '"import pathlib,time; pathlib.Path(\'ready\').touch(); time.sleep(60)"],Path(sys.argv[1])))')
            child = subprocess.Popen([sys.executable, '-c', script, str(root)], env=clean_env())
            try:
                deadline = time.monotonic() + 10
                while not (root / 'ready').exists() and time.monotonic() < deadline:
                    time.sleep(.02)
                self.assertTrue((root / 'ready').exists())
                child.terminate()
                child.wait(timeout=15)
                self.assertFalse(list((root / 'target/rust-slot-locks').iterdir()))
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait()


@unittest.skipUnless(WINDOWS, 'native Windows process handling')
class WindowsCargoSlotTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.locks = self.root / 'target/rust-slot-locks'
        environment = patch.dict(os.environ, clean_env(), clear=True)
        environment.start()
        self.addCleanup(environment.stop)

    def spawn(self, code, **kwargs):
        child = subprocess.Popen([sys.executable, '-c', code], cwd=self.root, **kwargs)
        self.addCleanup(self.stop_process, child)
        return child

    @staticmethod
    def stop_process(child):
        if child.poll() is None:
            child.kill()
        child.communicate(timeout=15)

    def wait_for_file(self, name):
        path = self.root / name
        deadline = time.monotonic() + 15
        while not path.exists() and time.monotonic() < deadline:
            time.sleep(.02)
        self.assertTrue(path.is_file(), name)
        return path

    def runner(self, body):
        source = (
            'import sys\n'
            'from pathlib import Path\n'
            f'sys.path.insert(0, {str(Path(slots.__file__).parent)!r})\n'
            'import cargo_slot\n'
            + body
        )
        return source

    def test_tree_is_drained_after_leader_exits_and_external_process_survives(self):
        outsider = self.spawn('import time; time.sleep(60)')
        leaf = ('from pathlib import Path; import os,time; '
                'Path("leaf.pid").write_text(str(os.getpid())); time.sleep(60)')
        branch = ('import subprocess,sys; from pathlib import Path; import os,time; '
                  'Path("branch.pid").write_text(str(os.getpid())); '
                  f'subprocess.Popen([sys.executable,"-c",{leaf!r}]); time.sleep(60)')
        leader = (
            'import subprocess,sys,time\n'
            'from pathlib import Path\n'
            f'subprocess.Popen([sys.executable,"-c",{branch!r}])\n'
            'for _ in range(500):\n'
            '    if Path("leaf.pid").exists() and Path("leaf.pid").stat().st_size:\n'
            '        sys.exit(7)\n'
            '    time.sleep(.02)\n'
            'sys.exit(1)\n'
        )
        self.assertEqual(slots.run([sys.executable, '-c', leader], self.root), 7)
        for name in ('branch.pid', 'leaf.pid'):
            with self.assertRaises(ProcessLookupError):
                slots.windows_process_start(int((self.root / name).read_text()))
        self.assertIsNone(outsider.poll())
        self.assertFalse(list(self.locks.iterdir()))

    def test_ctrl_c_cancels_runner_and_drains_its_job(self):
        payload = ('from pathlib import Path; import os,time; '
                   'Path("ready").write_text(str(os.getpid())); time.sleep(60)')
        runner = self.runner(
            'import ctypes,threading,time\n'
            'def interrupt():\n'
            '    while not Path("ready").exists() or not Path("ready").stat().st_size:\n'
            '        time.sleep(.02)\n'
            '    if not ctypes.windll.kernel32.GenerateConsoleCtrlEvent(0, 0):\n'
            '        raise ctypes.WinError()\n'
            'threading.Thread(target=interrupt, daemon=True).start()\n'
            'try:\n'
            f'    sys.exit(cargo_slot.run([sys.executable,"-c",{payload!r}], Path.cwd()))\n'
            'except KeyboardInterrupt:\n'
            '    sys.exit(130)\n'
        )
        # Broadcast Ctrl+C only inside the helper's own console.
        child = self.spawn(runner, creationflags=subprocess.CREATE_NEW_CONSOLE)
        self.assertEqual(child.wait(timeout=20), 130)
        with self.assertRaises(ProcessLookupError):
            slots.windows_process_start(int((self.root / 'ready').read_text()))
        self.assertFalse(list(self.locks.iterdir()))

    def test_concurrent_claims_do_not_share_a_slot(self):
        payload = (
            'from pathlib import Path; import os,sys,time\n'
            'Path(sys.argv[1]).write_text(os.environ["CARGO_TARGET_DIR"], encoding="utf-8")\n'
            'for _ in range(500):\n'
            '    if Path("release").exists():\n'
            '        sys.exit(0)\n'
            '    time.sleep(.02)\n'
            'sys.exit(1)\n'
        )
        names = ('first', 'second')
        first, second = [
            self.spawn(self.runner(
                f'sys.exit(cargo_slot.run([sys.executable,"-c",{payload!r},{name!r}], Path.cwd()))'))
            for name in names
        ]
        self.wait_for_file('first')
        self.wait_for_file('second')
        self.assertTrue((self.locks / 'slot-1.lock/owner.json').is_file())
        self.assertTrue((self.locks / 'slot-2.lock/owner.json').is_file())
        (self.root / 'release').touch()
        self.assertEqual((first.wait(timeout=15), second.wait(timeout=15)), (0, 0))
        paths = {(self.root / name).read_text(encoding='utf-8') for name in names}
        self.assertEqual(paths, {str(self.root / f'target/rust-slot-{n}') for n in (1, 2)})
        self.assertFalse(list(self.locks.iterdir()))

    def test_nested_runner_reuses_the_live_ancestor_slot(self):
        payload = ('from pathlib import Path; import os; '
                   'Path("target-dir").write_text(os.environ["CARGO_TARGET_DIR"], encoding="utf-8"); '
                   'assert os.environ["CARGO_BUILD_BUILD_DIR"] == os.environ["CARGO_TARGET_DIR"]; '
                   'print("nested stdout")')
        nested = self.runner(
            'import os\n'
            'lock = Path("target/rust-slot-locks/slot-4.lock/owner.json")\n'
            'receipt = lock.read_bytes()\n'
            f'assert cargo_slot.run([sys.executable,"-c",{payload!r}], Path.cwd()) == 0\n'
            'assert lock.read_bytes() == receipt\n'
            'del os.environ["SHIJU_CARGO_SLOT_TOKEN"]\n'
            'with cargo_slot.slot(Path.cwd()) as env:\n'
            '    assert env["CARGO_TARGET_DIR"] == os.environ["CARGO_TARGET_DIR"]\n'
        )
        runner = self.runner(
            f'sys.exit(cargo_slot.run([sys.executable,"-c",{nested!r}], Path.cwd(), number=4))')
        child = self.spawn(runner, stdout=subprocess.PIPE, text=True)
        stdout, _ = child.communicate(timeout=20)
        self.assertEqual(child.returncode, 0)
        self.assertIn('nested stdout', stdout)
        self.assertEqual((self.root / 'target-dir').read_text(encoding='utf-8'),
                         str(self.root / 'target/rust-slot-4'))
        self.assertFalse(list(self.locks.iterdir()))

    def test_inherited_slot_rejects_unrelated_or_mismatched_owner(self):
        outsider = self.spawn('import time; time.sleep(60)')
        lock = self.locks / 'slot-4.lock'
        lock.mkdir(parents=True)
        owner = lock / 'owner.json'
        with patch.dict(os.environ, {'CARGO_TARGET_DIR': str(self.root / 'target/rust-slot-4'),
                                     'SHIJU_CARGO_SLOT_TOKEN': 'matching-token'}):
            for pid, started in ((outsider.pid, slots.windows_process_start(outsider.pid)),
                                 (os.getpid(), slots.windows_process_start(os.getpid()) - 1)):
                with self.subTest(pid=pid, started=started):
                    owner.write_text(json.dumps(dict(pid=pid, started=started, token='matching-token')))
                    with self.assertRaisesRegex(RuntimeError, 'not owned'), slots.slot(self.root):
                        self.fail('joined an unverified slot')
        self.assertIsNone(outsider.poll())
        self.assertTrue(owner.is_file())

    def test_dead_owner_leaves_old_lock_and_selects_a_free_slot(self):
        exited = self.spawn('pass')
        self.assertEqual(exited.wait(timeout=10), 0)
        lock = self.locks / 'slot-4.lock'
        lock.mkdir(parents=True)
        owner = lock / 'owner.json'
        owner.write_text(json.dumps(dict(pid=exited.pid)))
        with slots.slot(self.root, number=4) as env:
            self.assertEqual(env['CARGO_TARGET_DIR'], str(self.root / 'target/rust-slot-1'))
        self.assertTrue(owner.is_file())

    def test_unconfirmed_owner_is_not_treated_as_exited(self):
        lock = self.locks / 'slot-4.lock'
        lock.mkdir(parents=True)
        owner = lock / 'owner.json'
        owner.write_text(json.dumps(dict(pid=os.getpid())))
        with patch.object(slots, 'windows_process_start', side_effect=PermissionError), \
                patch.object(slots.time, 'sleep', side_effect=KeyboardInterrupt):
            with self.assertRaises(KeyboardInterrupt), slots.slot(self.root, number=4):
                self.fail('reused a slot without confirming its owner')
        self.assertEqual(list(self.locks.iterdir()), [lock])
        self.assertTrue(owner.is_file())

    def test_failed_job_confirmation_retains_lock(self):
        with patch.object(slots, 'windows_drain_job', side_effect=TimeoutError):
            with self.assertRaisesRegex(slots.SlotCleanupError, 'confirm Windows Cargo job exit'):
                slots.run([sys.executable, '-c', 'pass'], self.root, number=4)
        self.assertTrue((self.locks / 'slot-4.lock/owner.json').is_file())
