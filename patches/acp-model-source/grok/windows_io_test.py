"""Run on native Windows alongside the Grok projection tests; no supplier credentials."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest

if sys.platform == 'win32':
    import windows_io as win


@unittest.skipUnless(sys.platform == 'win32', 'native Windows file semantics required')
class WindowsPrivateIoTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / '中文私有目录'
        win.mkdir(self.root)

    def test_private_directory_is_reused_without_erasing_history(self):
        path = self.root / 'history'
        path.write_bytes(b'native history')
        win.mkdir(self.root)
        with win.private_file(path) as file:
            self.assertEqual(file.read(), b'native history')

    def test_inherited_directory_and_hard_linked_file_are_rejected(self):
        inherited = self.root / 'inherited'
        inherited.mkdir()
        with self.assertRaises(OSError):
            win.mkdir(inherited)
        path = self.root / 'policy'
        path.write_bytes(b'private')
        os.link(path, self.root / 'alias')
        with self.assertRaises(OSError):
            with win.private_file(path):
                self.fail('hard linked file was opened')
        self.assertEqual(path.read_bytes(), b'private')

    def test_reparse_directory_and_device_or_stream_paths_are_rejected(self):
        target = self.root / 'target'
        win.mkdir(target)
        junction = self.root / 'junction'
        subprocess.run([os.environ['COMSPEC'], '/d', '/c', 'mklink', '/J', str(junction), str(target)],
                       check=True, capture_output=True)
        self.addCleanup(lambda: junction.rmdir())
        for path in (junction / 'file', self.root / 'NUL', self.root / 'file:stream', self.root / 'file.'):
            with self.subTest(path=path), self.assertRaises(OSError):
                with win.private_file(path, create=True):
                    self.fail('unsafe path was opened')
        self.assertEqual(list(target.iterdir()), [])

    def test_parent_cannot_be_renamed_while_a_file_is_open(self):
        path = self.root / 'file'
        path.write_bytes(b'contents')
        with win.private_file(path):
            with self.assertRaises(OSError):
                self.root.rename(self.root.with_name('moved'))

    def test_exclusive_session_lock_rejects_second_owner_then_releases(self):
        path = self.root / 'session.lock'
        with win.locked_file(path, exclusive=True, nonblocking=True, create=True):
            with self.assertRaises(OSError):
                with win.locked_file(path, exclusive=True, nonblocking=True):
                    self.fail('concurrent session lock was granted')
        with win.locked_file(path, exclusive=True, nonblocking=True):
            pass

    def test_revocation_waits_for_dispatch_and_later_dispatch_reads_tombstone(self):
        path = self.root / 'tools.policy'
        path.write_text(json.dumps({'active': True, 'server': 'fixture', 'policy': {}}))
        started, finished = threading.Event(), threading.Event()
        errors = []

        def revoke():
            started.set()
            try:
                win.revoke(path)
            except BaseException as error:
                errors.append(error)
            finally:
                finished.set()

        with win.locked_file(path) as policy:
            self.assertTrue(win.active(policy))
            thread = threading.Thread(target=revoke)
            thread.start()
            self.assertTrue(started.wait(2))
            self.assertFalse(finished.wait(.1))
        thread.join(3)
        self.assertFalse(thread.is_alive())
        self.assertEqual(errors, [])
        with win.locked_file(path) as policy:
            self.assertFalse(win.active(policy))
        self.assertTrue(path.exists())


if __name__ == '__main__':
    unittest.main()
