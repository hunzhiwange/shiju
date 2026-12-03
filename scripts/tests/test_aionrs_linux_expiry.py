"""No real waiting, sockets, credentials or database mutation in these tests."""
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import aionrs_linux_expiry as expiry


def get_row(at=0, authenticated=True):
    return {'method': 'GET', 'route': 'models', 'authenticated': authenticated,
            'status': 200, 'elapsed_seconds': at}


def post_row(at=1):
    return {'method': 'POST', 'route': 'chat_completions', 'authenticated': True,
            'status': 200, 'elapsed_seconds': at}


class Clock:
    def __init__(self, on_sleep=None):
        self.now = 0
        self.sleeps = []
        self.on_sleep = on_sleep

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.now += seconds
        if self.on_sleep:
            self.on_sleep(self)


def context(explicit=False):
    def check(phase, condition):
        if not condition:
            raise AssertionError('expiry observation failed')
    return SimpleNamespace(_candidate={}, aionrs_catalog_expiry_diagnostic=explicit,
                           check=check)


class ExpiryObservationTests(unittest.TestCase):
    def setUp(self):
        from contextlib import redirect_stdout
        from io import StringIO
        stream = redirect_stdout(StringIO())
        stream.__enter__()
        self.addCleanup(stream.__exit__, None, None, None)

    def test_default_tool_regression_never_waits_or_claims_independent_expiry(self):
        clock = Clock()
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        ctx = context()
        with patch.object(expiry, 'time', clock):
            report = expiry.begin(ctx, server)
            server.aionrs_http_observations.append(post_row())
            expiry.finish(ctx, server, report, turn_succeeded=True)
        self.assertEqual(clock.sleeps, [])
        self.assertEqual(report['status'], 'tools_regression_only')
        self.assertFalse(report['explicit_expiry_wait'])
        self.assertFalse(report['crossed_observed_get_window'])
        self.assertEqual(report['diagnostic_requests_sent'], 0)

    def test_explicit_probe_waits_after_normal_setup_then_requires_new_get_before_post(self):
        clock = Clock()
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        ctx = context(True)
        with patch.object(expiry, 'time', clock):
            report = expiry.begin(ctx, server)
            self.assertEqual(server.aionrs_http_observations, [get_row()])
            self.assertGreaterEqual(clock.now, 305)
            server.aionrs_http_observations.extend([get_row(clock.now), post_row(clock.now + 1)])
            expiry.finish(ctx, server, report, turn_succeeded=True)
        self.assertEqual(report['status'], 'passed')
        self.assertTrue(report['authorized_get_precedes_post'])
        self.assertTrue(report['crossed_observed_get_window'])
        self.assertEqual(report['quiet_after_setup_seconds'], 305)
        self.assertTrue(all(value <= 1 for value in clock.sleeps))

    def test_actual_background_refresh_resets_quiet_window(self):
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        def refresh(clock):
            if clock.now == 100:
                server.aionrs_http_observations.append(get_row(100))
        clock = Clock(refresh)
        with patch.object(expiry, 'time', clock):
            report = expiry.begin(context(True), server)
        self.assertEqual(report['background_get_resets'], 1)
        self.assertEqual(report['wait_seconds'], 405)
        self.assertEqual(report['quiet_after_setup_seconds'], 305)

    def test_continuous_refresh_has_a_finite_total_limit(self):
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        def refresh(clock):
            if clock.now % 100 == 0:
                server.aionrs_http_observations.append(get_row(clock.now))
        clock = Clock(refresh)
        ctx = context(True)
        with patch.object(expiry, 'time', clock), self.assertRaises(AssertionError):
            expiry.begin(ctx, server)
        self.assertEqual(clock.now, 660)
        self.assertEqual(ctx._candidate['catalog_expiry_probe']['status'], 'bounded_wait_exhausted')

    def test_post_without_successful_authorized_refresh_cannot_pass_expiry(self):
        clock = Clock()
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        ctx = context(True)
        with patch.object(expiry, 'time', clock):
            report = expiry.begin(ctx, server)
        server.aionrs_http_observations.extend([get_row(305, authenticated=False), post_row(306)])
        with self.assertRaises(AssertionError):
            expiry.finish(ctx, server, report, turn_succeeded=True)
        self.assertEqual(report['status'], 'renewal_not_observed')

    def test_failed_real_tool_turn_keeps_its_first_error_and_records_boundary(self):
        clock = Clock()
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        ctx = context(True)
        with patch.object(expiry, 'time', clock):
            report = expiry.begin(ctx, server)
        expiry.finish(ctx, server, report, turn_succeeded=False)
        self.assertEqual(report['status'], 'tool_turn_failed')
        self.assertEqual(report['authorized_model_posts'], 0)


    def test_a_model_post_before_renewal_cannot_be_repaired_by_a_later_get(self):
        clock = Clock()
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        ctx = context(True)
        with patch.object(expiry, 'time', clock):
            report = expiry.begin(ctx, server)
        server.aionrs_http_observations.extend([post_row(305), get_row(306), post_row(307)])
        with self.assertRaises(AssertionError):
            expiry.finish(ctx, server, report, turn_succeeded=True)
        self.assertFalse(report['authorized_get_precedes_post'])
        self.assertEqual(report['get_age_at_turn_entry_seconds'], 305)


    def test_scheduler_delay_cannot_escape_the_total_wait_limit(self):
        server = SimpleNamespace(aionrs_http_started=0, aionrs_http_observations=[get_row()])
        clock = Clock(lambda current: setattr(current, 'now', 700))
        ctx = context(True)
        with patch.object(expiry, 'time', clock), self.assertRaises(AssertionError):
            expiry.begin(ctx, server)
        self.assertEqual(ctx._candidate['catalog_expiry_probe']['status'], 'bounded_wait_exhausted')
