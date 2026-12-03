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
        self.wrong_model = wrong_model

    def request(self, phase, route, body=None, *, method=None):
        self.calls.append((phase, route, body, method))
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

    def test_rejects_an_unpersisted_model_before_the_first_turn(self):
        with self.assertRaisesRegex(AssertionError, 'did not persist'):
            driver.select_session(Context(wrong_model=True), 'session_model', '?directory=%2Fwork')
