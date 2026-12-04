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


class AionrsCancellationBudgetsTests(unittest.TestCase):
    def context(self):
        from types import SimpleNamespace
        def check(phase, condition):
            if not condition:
                raise AssertionError('cancellation boundary failed')
        return SimpleNamespace(_candidate={}, check=check, effect=check)

    def test_default_and_qemu_startup_wait_do_not_request_stop_before_upstream(self):
        from types import SimpleNamespace
        from unittest.mock import Mock, patch
        for limit in (None, 300):
            context = self.context()
            if limit is not None:
                context.aionrs_cancellation_startup_timeout = limit
            probe = SimpleNamespace(started=Mock(), requests=0)
            probe.started.wait.return_value = False
            with patch.object(driver.time, 'monotonic', side_effect=[10, 12]), patch.object(driver, 'get') as request:
                with self.assertRaises(AssertionError):
                    driver.await_cancellation_upstream(context, probe)
                request.assert_not_called()
            probe.started.wait.assert_called_once_with(limit or 120)
            self.assertEqual(context._candidate['cancellation_timing']['startup_elapsed_seconds'], 2)
            self.assertFalse(context._candidate['cancellation_timing']['stop_requested'])
            self.assertFalse(context._candidate['cancellation_timing']['upstream_observed'])

    def test_stop_requires_observed_upstream(self):
        from unittest.mock import Mock, patch
        context = self.context()
        context._candidate['cancellation_timing'] = {'upstream_observed': False}
        with patch.object(driver, 'get') as request, self.assertRaises(AssertionError):
            driver.stop_cancellation_turn(context, '', 'current', Mock())
        request.assert_not_called()

    def test_extended_startup_does_not_extend_combined_stop_and_stream_deadline(self):
        from unittest.mock import Mock, patch
        context = self.context()
        context._candidate['cancellation_timing'] = {'startup_limit_seconds': 300,
            'upstream_observed': True, 'stop_requested': False, 'stop_limit_seconds': 15}
        pending = Mock()
        pending.result.return_value = 'data: {"type":"chat.error","error":"cancelled"}\n'
        with patch.object(driver.time, 'monotonic', side_effect=[100, 102, 104]):
            with patch.object(driver, 'get', return_value={'cancelled': True}) as request:
                driver.stop_cancellation_turn(context, '?directory=%2Fwork', 'current', pending)
        self.assertEqual(request.call_args.kwargs['timeout'], 15)
        pending.result.assert_called_once_with(timeout=13)
        self.assertEqual(context._candidate['cancellation_timing']['stop_elapsed_seconds'], 4)
        self.assertTrue(context._candidate['cancellation_timing']['stop_requested'])

    def test_slow_stop_response_cannot_receive_a_fresh_fifteen_second_stream_wait(self):
        from unittest.mock import Mock, patch
        context = self.context()
        context._candidate['cancellation_timing'] = {'upstream_observed': True}
        pending = Mock()
        with patch.object(driver.time, 'monotonic', side_effect=[100, 116, 116]):
            with patch.object(driver, 'get', return_value={'cancelled': True}), self.assertRaises(AssertionError):
                driver.stop_cancellation_turn(context, '', 'current', pending)
        pending.result.assert_not_called()
        self.assertEqual(context._candidate['cancellation_timing']['stop_elapsed_seconds'], 16)


    def test_deadline_uses_full_precision_even_when_display_rounds_to_fifteen(self):
        from unittest.mock import Mock, patch
        context = self.context()
        context._candidate['cancellation_timing'] = {'upstream_observed': True}
        pending = Mock()
        pending.result.return_value = 'data: {"type":"chat.error","error":"cancelled"}\n'
        with patch.object(driver.time, 'monotonic', side_effect=[100, 100.1, 115.0004]):
            with patch.object(driver, 'get', return_value={'cancelled': True}), self.assertRaises(AssertionError):
                driver.stop_cancellation_turn(context, '', 'current', pending)
        self.assertEqual(context._candidate['cancellation_timing']['stop_elapsed_seconds'], 15)


class AionrsHttpBoundaryTests(unittest.TestCase):
    def handler(self, path, authorization):
        from types import SimpleNamespace
        handler = object.__new__(driver.LinuxModelHandler)
        handler.command = 'POST'
        handler.path = path
        handler.headers = {'Authorization': authorization}
        handler.server = SimpleNamespace(key='private-key', aionrs_http_started=0,
                                         aionrs_http_observations=[])
        return handler

    def test_counts_post_before_strict_auth_and_body_validation_without_payloads(self):
        from unittest.mock import patch
        handler = self.handler('/unexpected?private-query', 'Bearer private-wrong-key')
        def strict_validation():
            self.assertEqual(len(handler.server.aionrs_http_observations), 1)
            self.assertFalse(handler.server.aionrs_http_observations[0]['authenticated'])
            raise AssertionError('strict validation unchanged')
        with patch.object(driver.aionrs.Handler, 'do_POST', side_effect=strict_validation):
            with self.assertRaisesRegex(AssertionError, 'strict validation unchanged'):
                handler.do_POST()
        row = handler.server.aionrs_http_observations[0]
        self.assertEqual(row['route'], 'other')
        self.assertNotIn('private', json.dumps(row))

    def test_records_authenticated_route_and_status_only(self):
        from unittest.mock import patch
        handler = self.handler('/v1/chat/completions', 'Bearer private-key')
        with patch.object(driver.aionrs.Handler, 'do_POST'):
            handler.do_POST()
        with patch.object(driver.aionrs.Handler, 'send_response') as send:
            handler.send_response(422, 'private-response')
        row = handler.server.aionrs_http_observations[0]
        self.assertEqual(row['route'], 'chat_completions')
        self.assertTrue(row['authenticated'])
        self.assertEqual(row['status'], 422)
        self.assertNotIn('private', json.dumps(row))
        send.assert_called_once_with(422, 'private-response')


class AionrsRevocationTrafficTests(unittest.TestCase):
    def revocation(self, response, new_request=None, *, phase='approval', scope='mcp_review',
                   allowed_statuses=(400, 403, 409)):
        from types import SimpleNamespace
        prior = {'method': 'GET', 'route': 'models', 'authenticated': True, 'status': 200}
        server = SimpleNamespace(probe=driver.ChatProbe(), aionrs_http_observations=[prior])
        context = SimpleNamespace(_candidate={}, workspace=Path('/work'), decisions=[])

        def request(called_phase, route, body):
            self.assertEqual((called_phase, route), (phase, '/chat/stream?directory=%2Fwork'))
            self.assertEqual(body['session_id'], 'original-session')
            if new_request is not None:
                server.aionrs_http_observations.append(new_request)
            if isinstance(response, Exception):
                raise response
            return response

        context.request = request
        context.rejection = lambda phase, result: context.decisions.append((phase, result))
        def attempt():
            driver.assert_revoked_turn(context, phase, scope, '?directory=%2Fwork',
                                      'original-session', server, allowed_statuses)

        return context, attempt

    def test_mcp_revocation_fails_if_a_directory_get_precedes_the_rejection(self):
        context, attempt = self.revocation('data: {"type":"chat.error"}\n',
            {'method': 'GET', 'route': 'models', 'authenticated': True, 'status': 200})
        attempt()
        self.assertEqual(context.decisions, [('approval', False)])
        evidence = context._candidate['revocation_upstream']['mcp_review']
        self.assertEqual((evidence['http_start_index'], evidence['http_end_index']), (1, 2))
        self.assertEqual(evidence['model_directory_gets'], 1)
        self.assertEqual(evidence['validated_chat_posts'], 0)
        self.assertTrue(evidence['gateway_rejected_turn'])

    def test_revoked_model_connection_rejects_even_an_unvalidated_post(self):
        context, attempt = self.revocation(driver.GatewayError(401, '/private', 'private'),
            {'method': 'POST', 'route': 'chat_completions', 'authenticated': False, 'status': 403},
            phase='session_model', scope='model_connection', allowed_statuses=(400, 401, 403))
        attempt()
        self.assertEqual(context.decisions, [('session_model', False)])
        evidence = context._candidate['revocation_upstream']['model_connection']
        self.assertEqual(evidence['chat_posts'], 1)
        self.assertEqual(evidence['validated_chat_posts'], 0)

    def test_accepts_a_clean_rejection_with_no_new_requests_and_preserves_an_unrelated_error(self):
        context, attempt = self.revocation(driver.GatewayError(409, '/private', 'private'))
        attempt()
        self.assertEqual(context.decisions, [('approval', True)])
        self.assertEqual(context._candidate['revocation_upstream']['mcp_review']['http_requests'], 0)
        error = driver.GatewayError(502, '/private', 'private')
        context, attempt = self.revocation(error)
        with self.assertRaises(driver.GatewayError) as raised:
            attempt()
        self.assertIs(raised.exception, error)
        self.assertEqual(context.decisions, [])
        self.assertNotIn('private', json.dumps(context._candidate))
