"""Exercise the session reservation and model-selection HTTP ordering."""
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import aionrs_linux_acceptance as driver


class Context:
    def __init__(self, wrong_model=False):
        self.calls = []
        self.timeouts = []
        self.wrong_model = wrong_model

    def request(self, phase, route, body=None, *, method=None, timeout=None):
        self.calls.append((phase, route, body, method))
        self.timeouts.append(timeout)
        if len(self.calls) == 1:
            if body != {}:
                raise AssertionError('A title commits the reservation before source selection')
            return json.dumps({'id': 'reserved', 'projectID': 'project'})
        return json.dumps({'selected_model': {'source': 'session_model',
            'model': 'wrong' if self.wrong_model else f'{driver.PROVIDER}/{driver.aionrs.MODEL}'}})

    def check(self, phase, condition):
        if not condition:
            raise AssertionError('Model selection did not persist')


class AionrsLinuxSessionSelectionTests(unittest.TestCase):
    def test_chat_and_mounted_sessions_reserve_without_title_before_selecting(self):
        for phase in ('session_model', 'mounts', 'approval'):
            with self.subTest(phase=phase):
                context = Context()
                session = driver.select_session(context, phase, '?directory=%2Fwork')
                self.assertEqual(session['projectID'], 'project')
                self.assertEqual(len(context.calls), 2)
                self.assertEqual(context.calls[0], (phase, '/session?directory=%2Fwork', {}, None))
                self.assertEqual(context.calls[1][1], '/session/reserved/acp-model-source?directory=%2Fwork')
                self.assertEqual(context.calls[1][2]['agent'], 'aionrs')
                self.assertEqual(context.calls[1][3], 'PUT')
                self.assertEqual(context.timeouts, [None, 180])

    def test_rejects_an_unpersisted_model_before_the_first_turn(self):
        with self.assertRaisesRegex(AssertionError, 'did not persist'):
            driver.select_session(Context(wrong_model=True), 'session_model', '?directory=%2Fwork')


class AionrsLiveObservationTests(unittest.TestCase):
    def test_observes_the_supplier_during_the_real_model_request(self):
        probe = driver.ChatProbe()
        observed = []
        probe.observe = lambda: observed.append('live')
        answer, reason = probe.response({'model': driver.aionrs.MODEL, 'stream': True,
            'messages': [{'role': 'user', 'content': probe.prompt}]})
        self.assertEqual(observed, ['live'])
        self.assertIsNone(probe.observe)
        self.assertIsNone(probe.observation_error)
        self.assertEqual(answer['content'], probe.reply)
        self.assertEqual(reason, 'stop')

    def test_keeps_a_failed_live_observation_for_the_acceptance_caller(self):
        probe = driver.ChatProbe()
        def reject():
            raise ValueError('missing current isolated process')
        probe.observe = reject
        probe.response({'model': driver.aionrs.MODEL, 'stream': True,
            'messages': [{'role': 'user', 'content': probe.prompt}]})
        self.assertIsInstance(probe.observation_error, ValueError)
        self.assertEqual(probe.requests, 1)


class AionrsFreshReadTests(unittest.TestCase):
    def test_post_edit_verification_forces_a_new_range_and_rejects_a_cache_stub(self):
        from acp_skill_coexistence.aionrs_linux_tools_acceptance import ToolsProbe
        probe = ToolsProbe({'after': 'ACTUAL_NEW_CONTENT', 'written': 'NEW_FILE'})
        probe.index = probe.steps.index('edit')
        probe.pending = ('edit', 'Edit', {}, 'approved-edit')
        payload = {'model': driver.aionrs.MODEL, 'stream': True,
            'tools': [{'function': {'name': 'Read'}}, {'function': {'name': 'Write'}}],
            'messages': [{'role': 'tool', 'tool_call_id': 'approved-edit', 'content': 'Workspace file updated'}]}
        answer, _ = probe.response(payload)
        arguments = json.loads(answer['tool_calls'][0]['function']['arguments'])
        self.assertEqual(arguments, {'file_path': '/tmp/work/edited.txt', 'offset': 0, 'limit': 1})
        call_id = answer['tool_calls'][0]['id']
        payload['messages'] = [{'role': 'tool', 'tool_call_id': call_id,
                                'content': 'File unchanged since last read'}]
        with self.assertRaisesRegex(AssertionError, 'result missing'):
            probe.response(payload)
        payload['messages'][0]['content'] = '1\tACTUAL_NEW_CONTENT'
        probe.response(payload)
