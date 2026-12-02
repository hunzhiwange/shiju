import sys
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import iflow_linux_acceptance as acceptance


class IFlowLinuxAcceptanceTests(unittest.TestCase):
    def test_title_request_never_counts_as_a_model_turn(self):
        probe = acceptance.TextProbe(acceptance.iflow.MODEL)
        probe.response({"messages": [{"role": "user", "content": f"Title for {probe.prompt}"}]})
        self.assertEqual(probe.requests, 0)
        self.assertFalse(probe.started.is_set())

    def test_local_and_managed_turns_require_their_own_streaming_model(self):
        local, managed = acceptance.LOCAL_MODEL, acceptance.iflow.MODEL
        for model, other in ((local, managed), (managed, local)):
            with self.subTest(model=model):
                probe = acceptance.TextProbe(model, previous="previous-answer", foreign="foreign-answer")
                body = {
                    "model": model, "stream": True,
                    "tools": [{"function": {"name": "read_file"}}],
                    "messages": [{"role": "user", "content": [{"type": "text", "text": probe.prompt}]}],
                }
                with self.assertRaisesRegex(AssertionError, "continuation history"):
                    probe.response(body)
                history = {"role": "assistant", "content": "previous-answer and foreign-answer"}
                body["messages"].insert(0, history)
                with self.assertRaisesRegex(AssertionError, "history crossed sessions"):
                    probe.response(body)
                history["content"] = "previous-answer"
                with self.assertRaisesRegex(AssertionError, "unexpected iFlow model"):
                    probe.response(dict(body, model=other))
                with self.assertRaisesRegex(AssertionError, "non-streaming request"):
                    probe.response(dict(body, stream=False))
                self.assertFalse(probe.started.is_set())
                self.assertEqual(probe.response(body), ({"content": probe.reply}, "stop"))
                self.assertEqual(probe.requests, 1)

    def test_runtime_environment_is_restored_when_a_specialist_probe_fails(self):
        env = {"IFLOW_COEXISTENCE_RUNTIME": "/previous"}
        with patch.dict(acceptance.os.environ, env, clear=True):
            with self.assertRaisesRegex(RuntimeError, "probe failure"):
                with acceptance.fixture_runtime(Path("/candidate")):
                    self.assertEqual(acceptance.os.environ["IFLOW_COEXISTENCE_RUNTIME"], "/candidate")
                    raise RuntimeError("probe failure")
            self.assertEqual(acceptance.os.environ["IFLOW_COEXISTENCE_RUNTIME"], "/previous")

    def test_missing_node_reports_blocked_installation(self):
        context = Mock(env={"PATH": "/fixture-bin"})
        with patch.object(acceptance.shutil, "which", return_value=None):
            results = acceptance.run(context)
        self.assertEqual(results["installation"], {"status": "blocked", "reason": "runtime_unavailable"})
        self.assertEqual(results["session_model"]["status"], "blocked")
        context.request.assert_not_called()
