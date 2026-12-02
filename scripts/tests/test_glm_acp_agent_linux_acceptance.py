import sys
import unittest
from pathlib import Path
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import glm_acp_agent_linux_acceptance as acceptance


class GlmLinuxAcceptanceTests(unittest.TestCase):
    def test_unrelated_request_does_not_count_as_an_acp_turn(self):
        probe = acceptance.ChatProbe()
        probe.response({"messages": [{"role": "user", "content": f"Title for {probe.prompt}"}]})
        self.assertEqual(probe.requests, 0)
        self.assertFalse(probe.started.is_set())

    def test_streaming_turn_requires_the_selected_model_and_prior_answer(self):
        probe = acceptance.ChatProbe(previous="previous-answer")
        body = {"model": acceptance.glm.MODEL, "stream": True,
                "tools": [{"function": {"name": "read_file"}}],
                "messages": [{"role": "user", "content": probe.prompt}]}
        with self.assertRaisesRegex(AssertionError, "continuation history"):
            probe.response(body)
        body["messages"].insert(0, {"role": "assistant", "content": "previous-answer"})
        with self.assertRaisesRegex(AssertionError, "unexpected GLM model"):
            probe.response(dict(body, model="another-model"))
        self.assertEqual(probe.response(body), ({"content": probe.reply}, "stop"))
        self.assertEqual(probe.requests, 1)

    def test_new_session_rejects_a_previous_sessions_answer(self):
        probe = acceptance.ChatProbe(foreign="foreign-answer")
        body = {"model": acceptance.glm.MODEL, "stream": True,
                "tools": [{"function": {"name": "read_file"}}],
                "messages": [{"role": "assistant", "content": "foreign-answer"},
                             {"role": "user", "content": probe.prompt}]}
        with self.assertRaisesRegex(AssertionError, "history crossed sessions"):
            probe.response(body)
        self.assertFalse(probe.started.is_set())

    def test_stream_requires_a_visible_reply_and_single_success_terminal(self):
        context = Mock()
        reply = 'data: {"type":"chat.delta","delta":"GLM_ACK"}\n'
        done = 'data: {"type":"chat.done"}\n'
        error = 'data: {"type":"chat.error"}\n'
        for stream, accepted in ((reply + done, True), (reply, False), (reply + done * 2, False),
                                 (reply + done + error, False), (done, False)):
            with self.subTest(stream=stream):
                acceptance.completed(context, "launch", stream, "GLM_ACK")
                context.effect.assert_called_with("launch", accepted)
