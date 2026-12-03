"""Budget and cleanup tests use fake clocks/futures, never real processes or waiting."""
from pathlib import Path
import json
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from urllib.error import URLError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import aionrs_linux_tool_timing as timing
from acp_skill_coexistence import aionrs_linux_tools_acceptance as tools
from verify_acp_approval import GatewayError


class BudgetTests(unittest.TestCase):
    def setUp(self):
        self.now = 0
        self.probe = SimpleNamespace(first_post_at=None, requests=0, index=0)

    def budget(self, startup=None):
        return timing.Budget(startup, clock=lambda: self.now)

    def test_default_keeps_legacy_total_240(self):
        budget = self.budget()
        self.probe.first_post_at = 234.499
        self.now = 240
        with self.assertRaises(timing.BudgetExceeded) as caught:
            budget.check(self.probe)
        self.assertEqual(caught.exception.phase, 'legacy_total')

    def test_explicit_startup_never_extends_240_after_first_real_post(self):
        budget = self.budget(300)
        self.probe.first_post_at = 234.499
        self.now = 250
        budget.check(self.probe)
        self.now = 474.498
        budget.check(self.probe)
        self.now = 474.499
        with self.assertRaises(timing.BudgetExceeded) as caught:
            budget.check(self.probe)
        self.assertEqual(caught.exception.phase, 'tool_execution')

    def test_missing_and_late_post_both_fail_startup_without_rearming(self):
        budget = self.budget(300)
        for first in (None, 301):
            self.probe.first_post_at = first
            self.now = 301
            with self.assertRaises(timing.BudgetExceeded) as caught:
                budget.check(self.probe)
            self.assertEqual(caught.exception.phase, 'startup')

    def test_completed_reader_uses_actual_finish_not_delayed_poll_time(self):
        budget = self.budget(300)
        self.probe.first_post_at = 100
        budget.finished_at = 339
        self.now = 1000
        budget.check(self.probe, final=True)
        budget.finished_at = 340
        with self.assertRaises(timing.BudgetExceeded):
            budget.check(self.probe, final=True)

    def test_http_timeout_and_assertion_are_distinct_without_sensitive_message(self):
        budget = self.budget()
        cases = [(GatewayError(408, '/private?key=value', 'private-payload'), 'http_status', 408),
                 (TimeoutError('private-payload'), 'read_or_socket_timeout', None),
                 (URLError(TimeoutError('private-payload')), 'read_or_socket_timeout', None),
                 (AssertionError('private-payload'), 'tool_assertion', None),
                 (AssertionError('Unexpected AionRS approval identity'), 'approval_identity', None)]
        for error, kind, status in cases:
            result = timing.failure_observation(error, budget, self.probe, [])
            self.assertEqual(result['kind'], kind)
            self.assertEqual(result['http_status'], status)
            self.assertNotIn('private', json.dumps(result))


class FailureCleanupTests(unittest.TestCase):
    def run_turn(self, transport_error=None, cleanup_error=False):
        from contextlib import redirect_stdout
        from io import StringIO
        now = SimpleNamespace(value=0)
        future = SimpleNamespace(stopped=transport_error is not None)
        future.done = lambda: future.stopped
        def result():
            if transport_error:
                raise transport_error
            return ''
        future.result = result
        ctx = SimpleNamespace(workspace=Path('/work'), _candidate={}, closed=False)
        def close():
            ctx.closed = True
            future.stopped = True
            if cleanup_error:
                raise RuntimeError('private-cleanup-payload')
        ctx.close_gateway = close
        class Pool:
            def __init__(self, **_):
                pass
            def __enter__(self):
                return self
            def submit(self, _):
                now.value = 241
                return future
            def __exit__(pool, *_):
                # Waiting for the future before retiring its gateway caused the old delay.
                if transport_error is None:
                    self.assertTrue(ctx.closed)
                    self.assertTrue(future.done())
        real_budget = timing.Budget
        def budget(startup):
            return real_budget(startup, clock=lambda: now.value)
        with patch.object(tools, 'ThreadPoolExecutor', Pool), patch.object(timing, 'Budget', side_effect=budget):
            with redirect_stdout(StringIO()), self.assertRaises(type(transport_error) if transport_error else timing.BudgetExceeded):
                tools.turn(ctx, '', 'current', SimpleNamespace(), tools.ToolsProbe({}))
        return ctx

    def test_first_deadline_is_captured_before_executor_cleanup_wait(self):
        ctx = self.run_turn()
        self.assertEqual(ctx._candidate['first_tools_failure']['kind'], 'legacy_total_deadline')
        self.assertTrue(ctx.closed)

    def test_cleanup_error_never_replaces_the_first_deadline(self):
        ctx = self.run_turn(cleanup_error=True)
        failure = ctx._candidate['first_tools_failure']
        self.assertEqual(failure['kind'], 'legacy_total_deadline')
        self.assertTrue(failure['gateway_cleanup_error'])
        self.assertNotIn('private', json.dumps(failure))

    def test_a_real_socket_exception_wins_over_later_poll_deadline(self):
        ctx = self.run_turn(TimeoutError('private-payload'))
        self.assertEqual(ctx._candidate['first_tools_failure']['kind'], 'read_or_socket_timeout')
        self.assertFalse(ctx.closed)
        self.assertNotIn('private', json.dumps(ctx._candidate))


class FirstPostTests(unittest.TestCase):
    def test_first_post_timestamp_precedes_live_observation_work(self):
        fixtures = {kind: {'name': kind + '-name', 'body': kind + '-body', 'attachment': kind + '-reference'}
                    for kind in ('native', 'selected', 'unselected')}
        fixtures['graph_value'] = 'private-graph-source'
        probe = tools.ToolsProbe(fixtures)
        observed = []
        probe.observe = lambda: observed.append(probe.first_post_at)
        payload = {'model': tools.aionrs.MODEL, 'stream': True,
                   'messages': [{'role': 'user', 'content': 'native-name selected-name'}],
                   'tools': [{'function': {'name': 'Skill'}}]}
        with patch.object(tools.time, 'monotonic', return_value=10):
            probe.response(payload)
        self.assertEqual(observed, [10])
        self.assertEqual(probe.first_post_at, 10)
