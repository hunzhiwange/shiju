"""Check failure classification and rollback in the Windows Copilot probe."""

import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import copilot
import verify_acp_windows as verifier


def session_model_rejection(reason=copilot.NO_MODEL_SOURCE):
    body = io.BytesIO(json.dumps({"error": reason}).encode())
    return HTTPError("", 400, "", {}, body)


def context_with_selection_response(response):
    context = verifier.Context.__new__(verifier.Context)
    context.query = "?directory=fixture"
    context.model = "loopback"
    context.new_session = Mock(return_value="fixture")
    options = {
        "model_source_capabilities": [
            {"source": "cli_local", "status": "supported"},
            {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"},
        ],
    }
    context.request = Mock(side_effect=[
        json.dumps(options), json.dumps({"selected_model": {"source": "cli_local"}}), response,
    ])
    return context


class CopilotWindowsProbeTests(unittest.TestCase):
    def test_cli_local_readback_and_session_model_rejection_still_fail_deep(self):
        context = context_with_selection_response(session_model_rejection())
        with patch.object(copilot, "verify_install") as verify_install, \
                patch.object(copilot, "verify_native_chat") as verify_native_chat:
            with self.assertRaisesRegex(verifier.Failure, f"^{copilot.DEEP_BLOCKER}$"):
                copilot.run(context)
        verify_install.assert_called_once_with(context, verifier)
        verify_native_chat.assert_called_once_with(context, verifier, verify_install.return_value, "fixture")
        for source in ("cli_local", "session_model"):
            context.request.assert_any_call(
                "/session/fixture/acp-model-source" + context.query,
                {"agent": copilot.AGENT, "selection": {"source": source}},
                method="PUT",
            )

    def test_unadvertised_session_model_cannot_be_accepted(self):
        context = context_with_selection_response("{}")
        with self.assertRaisesRegex(verifier.Failure, "^copilot_session_model_not_rejected$"):
            copilot.verify_sources(context, verifier.check)

    def test_session_model_rejection_must_identify_the_capability_gate(self):
        context = context_with_selection_response(session_model_rejection("directory missing"))
        with self.assertRaisesRegex(verifier.Failure, "^copilot_session_model_wrong_rejection$"):
            copilot.verify_sources(context, verifier.check)

    def test_native_chat_requires_the_same_tool_result_in_the_second_turn(self):
        probe = copilot.NativeChatProbe("probe.txt", "fixture-marker")
        first_user = {"role": "user", "content": probe.prompts[0]}
        request = {"model": copilot.chat_fixture.MODEL, "stream": True, "messages": [first_user],
                   "tools": [{"function": {"name": "view", "parameters": {
                       "required": ["path"], "properties": {"path": {}},
                   }}}]}
        delta, finish = probe.response(request)
        self.assertEqual(finish, "tool_calls")
        call, = delta["tool_calls"]
        self.assertEqual(json.loads(call["function"]["arguments"]), {"path": "probe.txt"})
        result = {"role": "tool", "tool_call_id": call["id"], "content": "fixture-marker"}
        request["messages"].append(result)
        self.assertEqual(probe.response(request), ({"content": probe.replies[0]}, "stop"))
        request["messages"].extend([
            {"role": "assistant", "content": probe.replies[0]},
            {"role": "user", "content": probe.prompts[1]},
        ])
        result["tool_call_id"] = "other-call"
        with self.assertRaisesRegex(AssertionError, "result missing or ambiguous"):
            probe.response(request)
        result["tool_call_id"] = call["id"]
        self.assertEqual(probe.response(request), ({"content": probe.replies[1]}, "stop"))
        self.assertEqual(probe.observed_turns, {0, 1})

    def test_tamper_is_visible_until_restored(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / copilot.ENTRY
            original = b"fixed binary"
            entry.write_bytes(original)

            def request(route, method=None):
                if route == copilot.INSTALL_REPORT:
                    self.assertEqual(method, "POST")
                    self.assertNotEqual(entry.read_bytes(), original)
                    return json.dumps({
                        "success": False, "message": "Windows ACP artifact checksum mismatch",
                    })
                self.assertEqual(route, copilot.INSTALLED)
                return json.dumps({copilot.AGENT: entry.read_bytes() == original})

            copilot.verify_tamper_rejection(Mock(request=request), entry, verifier.check)
            self.assertEqual(entry.read_bytes(), original)

    def test_failed_tamper_assertion_still_restores_entry(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / copilot.ENTRY
            original = b"fixed binary"
            entry.write_bytes(original)
            context = Mock(request=Mock(return_value=json.dumps({copilot.AGENT: True})))

            with self.assertRaisesRegex(verifier.Failure, "^copilot_tampered_install_discovered$"):
                copilot.verify_tamper_rejection(context, entry, verifier.check)
            self.assertEqual(entry.read_bytes(), original)
