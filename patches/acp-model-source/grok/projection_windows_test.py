"""Windows selection semantics with files replacing the OS lock boundary only."""
from contextlib import contextmanager
import io
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import projection


class WindowsSelectionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)

        @contextmanager
        def private_file(path):
            with path.open('r+b') as file:
                yield file

        def revoke(path):
            path.write_text('{"active":false}')

        self.io = SimpleNamespace(mkdir=lambda path: path.mkdir(), revoke=Mock(side_effect=revoke),
                                  private_file=private_file, verify=Mock(),
                                  msvcrt=SimpleNamespace(get_osfhandle=lambda fd: fd))
        self.platform = patch.object(projection.sys, 'platform', 'win32')
        self.platform.start()
        self.addCleanup(self.platform.stop)
        self.windows = patch.object(projection, 'windows_io', self.io, create=True)
        self.windows.start()
        self.addCleanup(self.windows.stop)

    def selection(self):
        return projection.Selection(self.root, self.root / 'projection.py')

    def test_constructor_starts_with_empty_selection(self):
        selection = self.selection()
        self.assertEqual(selection.current(selection.snapshot), (None, {}))
        selection.close()
        self.io.revoke.assert_not_called()

    def test_rebind_revokes_old_policy_before_publishing_new_catalog(self):
        selection = self.selection()
        params = {'cwd': str(self.root), 'mcpServers': [{
            'name': 'example', 'command': 'fixture.exe', 'args': ['--stdio'],
            '_meta': {'shiju.grok.toolPolicy': {'allow': ['lookup'], 'deny': ['blocked']}},
        }]}
        selection.bind(params)
        snapshot = selection.snapshot
        path = snapshot[1]['example']
        policy = path.with_suffix('.policy')
        self.assertEqual(json.loads(policy.read_text()), {
            'active': True, 'server': 'example', 'policy': {'allow': ['lookup'], 'deny': ['blocked']},
        })
        self.assertEqual(params['mcpServers'][0]['command'], projection.sys.executable)
        self.assertEqual(params['mcpServers'][0]['args'], [
            '-I', str(self.root / 'projection.py'), 'mcp', str(path), 'fixture.exe', '--stdio',
        ])
        selection.bind({'mcpServers': []})
        self.io.revoke.assert_called_once_with(policy)
        self.assertFalse(json.loads(policy.read_text())['active'])
        self.assertFalse(selection.authorizes(snapshot, 'example__lookup'))
        self.assertEqual(selection.current(selection.snapshot), (None, {}))

    def test_scoped_remote_transport_revokes_previous_selection_and_rejects(self):
        selection = self.selection()
        selection.bind({'mcpServers': [{'name': 'old', 'command': 'fixture.exe', 'args': []}]})
        snapshot = selection.snapshot
        params = {'mcpServers': [{
            'name': 'remote', 'type': 'http', 'url': 'https://example.invalid/mcp',
            '_meta': {'shiju.grok.toolPolicy': {'allow': ['lookup']}},
        }]}
        with self.assertRaises(projection.UnsupportedMcpPolicy):
            selection.bind(params)
        self.assertFalse(selection.authorizes(snapshot, 'old__lookup'))
        self.assertFalse(json.loads(next(iter(snapshot[1].values())).with_suffix('.policy').read_text())['active'])
        self.assertEqual(selection.current(selection.snapshot), (None, {}))

    def test_mixed_unscoped_selection_keeps_native_discovery_and_strips_local_token(self):
        selection = self.selection()
        params = {'mcpServers': [
            {'name': 'remote', 'type': 'http', 'url': 'https://example.invalid/mcp'},
            {'name': 'local', 'command': 'fixture.exe', 'args': []},
        ]}
        selection.bind(params)
        self.assertIsNone(selection.snapshot)
        self.assertEqual(params['mcpServers'][1]['args'], [
            '-I', str(self.root / 'projection.py'), 'native-mcp', 'fixture.exe',
        ])
        with patch.dict('os.environ', {projection.TOKEN: 'private-model-token'}), patch.object(projection.os, 'execvpe') as execute:
            projection.native_mcp(['fixture.exe'])
        self.assertNotIn(projection.TOKEN, execute.call_args.args[2])

    def test_revoked_stream_preserves_no_dispatch_and_active_stream_keeps_call_id(self):
        payload = b'data: ' + projection.encode({'choices': [{'index': 0, 'delta': {
            'tool_calls': [{'index': 0, 'id': 'original-id', 'function': {'name': 'lookup', 'arguments': '{}'}}],
        }}]}) + b'\n'
        payload += b'data: ' + projection.encode({'choices': [{'index': 0, 'delta': {}, 'finish_reason': 'tool_calls'}]}) + b'\n'
        with self.assertRaisesRegex(ValueError, 'revoked'):
            list(projection.project_stream(io.BytesIO(payload), {'lookup': 'example__lookup'}, lambda _: False))
        frames = list(projection.project_stream(io.BytesIO(payload), {'lookup': 'example__lookup'}, lambda _: True))
        calls = [call for frame in frames if frame.startswith(b'data: {')
                 for choice in json.loads(frame[6:])['choices']
                 for call in choice['delta'].get('tool_calls', [])]
        self.assertEqual(calls[0]['id'], 'original-id')
        self.assertEqual(calls[0]['function']['name'], 'use_tool')
        self.assertEqual(json.loads(calls[0]['function']['arguments']), {'tool_name': 'example__lookup', 'tool_input': {}})


if __name__ == '__main__':
    unittest.main()
