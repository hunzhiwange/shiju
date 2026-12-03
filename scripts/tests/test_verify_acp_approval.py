"""Contract tests for the approval harness gateway startup timeout."""

from contextlib import ExitStack
from pathlib import Path
import signal
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_approval as approval


class GatewayStartupTests(unittest.TestCase):
    def setUp(self):
        resources = ExitStack()
        self.addCleanup(resources.close)
        self.root = Path(resources.enter_context(tempfile.TemporaryDirectory()))
        database = self.root / "database" / "vibe-window.sqlite3"
        database.parent.mkdir()
        database.touch()
        self.env = {"VIBEWINDOW_CONFIG_DIR": str(self.root)}
        self.now = 100
        self.sleep = Mock(side_effect=self.advance)
        resources.enter_context(patch.object(approval, "time", SimpleNamespace(
            monotonic=lambda: self.now, sleep=self.sleep)))
        listener = resources.enter_context(patch.object(approval.socket, "socket"))
        listener.return_value.__enter__.return_value.getsockname.return_value = ("127.0.0.1", 4567)
        self.child = Mock(pid=1234, returncode=0)
        self.child.poll.return_value = None
        self.child.wait.side_effect = self.exit_child
        resources.enter_context(patch.object(approval.subprocess, "Popen", return_value=self.child))
        self.request = resources.enter_context(patch.object(approval, "request"))
        self.killpg = resources.enter_context(patch.object(approval.os, "killpg"))
        self.stop_children = resources.enter_context(patch.object(approval, "stop_gateway_children"))

    def advance(self, elapsed):
        self.now += elapsed

    def exit_child(self, *, timeout):
        self.child.poll.return_value = 0
        return 0

    def test_default_health_wait_bounds_request_and_final_poll_sleep(self):
        def unavailable(_url, _path, *, timeout):
            self.advance(29.875)
            raise approval.URLError("connection refused")

        self.request.side_effect = unavailable
        with self.assertRaisesRegex(approval.Unavailable, "did not become ready"):
            with approval.gateway("shiju", self.root, self.env, reuse_database=True):
                self.fail("unhealthy gateway became ready")
        self.request.assert_called_once_with("http://127.0.0.1:4567/v1", "/global/health", timeout=30)
        self.sleep.assert_called_once_with(0.125)
        self.assertEqual(self.now, 130)
        self.killpg.assert_called_once_with(self.child.pid, signal.SIGINT)
        self.child.wait.assert_called_once_with(timeout=8)
        self.stop_children.assert_called_once_with(self.child.pid)

    def test_explicit_timeout_allows_readiness_after_default_window(self):
        def health(_url, _path, *, timeout):
            if timeout == 90:
                self.advance(36)
                raise TimeoutError("health response timed out")
            return "ready"

        self.request.side_effect = health
        on_started = Mock()
        with approval.gateway("shiju", self.root, self.env, reuse_database=True,
                              ready_timeout=90, on_started=on_started) as url:
            self.assertEqual(url, "http://127.0.0.1:4567/v1")
            on_started.assert_called_once_with(self.child.pid)
        self.assertEqual(self.request.call_args_list, [
            call(url, "/global/health", timeout=90),
            call(url, "/global/health", timeout=53.75),
        ])

    def test_health_response_at_deadline_does_not_mark_ready(self):
        def health(_url, _path, *, timeout):
            self.advance(timeout)
            return "late response"

        self.request.side_effect = health
        on_started = Mock()
        with self.assertRaisesRegex(approval.Unavailable, "did not become ready"):
            with approval.gateway("shiju", self.root, self.env, reuse_database=True, on_started=on_started):
                self.fail("late response marked gateway ready")
        on_started.assert_not_called()
        self.sleep.assert_not_called()


if __name__ == "__main__":
    unittest.main()
