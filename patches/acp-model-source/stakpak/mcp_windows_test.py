"""Windows pipe transport coverage; does not assert sandbox or model support."""

import io
import json
import subprocess
import sys
import unittest
from unittest.mock import patch

import windows_stdio as pipes


class StakpakWindowsPipeTests(unittest.TestCase):
    def reader(self):
        return pipes.PipeReader(io.BytesIO())

    def test_fragmented_and_coalesced_frames_preserve_original_ids(self):
        reader = self.reader()
        chunks = iter((b'{"id":', b'1}\n{"id":2}\n'))
        with patch.object(pipes, 'available', return_value=30), patch.object(
            pipes.os, 'read', side_effect=lambda *_: next(chunks)
        ), patch.object(reader.stream, 'fileno', return_value=9):
            self.assertIs(reader.poll(), pipes.WAIT)
            self.assertEqual(reader.poll(), {'id': 1})
            self.assertEqual(reader.poll(), {'id': 2})

    def test_partial_frame_cannot_extend_initialization_deadline(self):
        reader = self.reader()
        reader.buffer.extend(b'{"id":')
        with patch.object(pipes, 'available', return_value=0), patch.object(
            pipes, 'monotonic', side_effect=[0, 1, 16]
        ), patch.object(pipes, 'sleep'):
            with self.assertRaisesRegex(ValueError, 'initialization timed out'):
                reader.read(15)

    def test_broken_pipe_is_eof_but_truncated_frame_is_an_error(self):
        reader = self.reader()
        with patch.object(pipes, 'available', side_effect=EOFError):
            with self.assertRaises(EOFError):
                reader.poll()
            reader.buffer.extend(b'{')
            with self.assertRaisesRegex(ValueError, 'truncated'):
                reader.poll()

    def test_rejects_oversized_and_non_object_frames(self):
        for payload, reason in ((b'xxxxx\n', 'exceeds limit'), (b'[]\n', 'must be an object')):
            reader = self.reader()
            reader.buffer.extend(payload)
            with patch.object(pipes, 'LIMIT', 4):
                with self.assertRaisesRegex(ValueError, reason):
                    reader.poll()

    def test_relay_keeps_both_sources_and_exits_on_eof(self):
        child = type('Child', (), {})()
        child._stakpak_reader = self.reader()
        child._stakpak_reader.buffer.extend(b'{"id":2}\n')
        with patch.object(pipes, 'available', side_effect=[0, 0, EOFError]):
            self.assertEqual(list(pipes.frames(child, io.BytesIO())), [('native', {'id': 2})])

    def test_restart_has_a_fresh_reader_and_rejects_changed_handshake(self):
        child = type('Child', (), {'stdin': io.BytesIO(), 'stdout': io.BytesIO()})()
        previous = self.reader()
        previous.buffer.extend(b'{"id":"stale"}\n')
        child._stakpak_reader = previous
        with patch.object(pipes.PipeReader, 'read', return_value={'id': 2}):
            with self.assertRaisesRegex(ValueError, 'response is invalid'):
                pipes.initialize(child, {'id': 1}, lambda *_: None)
        self.assertIsNot(child._stakpak_reader, previous)

    @unittest.skipUnless(sys.platform == 'win32', 'requires Windows anonymous pipes')
    def test_real_windows_pipe_retains_frame_after_handshake(self):
        code = ('import sys; sys.stdin.buffer.readline(); '
                'sys.stdout.buffer.write(b\'{"id":1,"result":{}}\\n{"id":2}\\n\'); '
                'sys.stdout.buffer.flush()')
        child = subprocess.Popen([sys.executable, '-c', code], stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, bufsize=0)
        try:
            def send(stream, frame):
                stream.write(json.dumps(frame).encode() + b'\n')
                stream.flush()
            self.assertEqual(pipes.initialize(child, {'id': 1}, send), {'id': 1, 'result': {}})
            self.assertEqual(child._stakpak_reader.read(2), {'id': 2})
        finally:
            if child.poll() is None:
                child.terminate()
            child.wait(timeout=5)
            child.stdin.close()
            child.stdout.close()


if __name__ == '__main__':
    unittest.main()
