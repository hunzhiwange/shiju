import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import qwen, qwen_linux_acceptance as linux


def body(probe, *extra):
    return {
        "model": qwen.MODEL, "stream": True,
        "messages": [{"role": "user", "content": probe.prompt}, *extra],
        "tools": [{"function": {"name": "write_file", "parameters": {
            "required": ["file_path", "content"], "properties": {"file_path": {}, "content": {}},
        }}}],
    }


class QwenLinuxAcceptanceTests(unittest.TestCase):
    def test_native_continuation_requires_real_history(self):
        probe = linux.NativeProbe(["earlier turn"])
        with self.assertRaisesRegex(AssertionError, "missing Qwen conversation history"):
            probe.response(body(probe))
        response, finish = probe.response(body(probe, {"role": "user", "content": "earlier turn"}))
        self.assertEqual((response["content"], finish), (probe.reply, "stop"))

    def test_write_checks_approval_arguments_and_exact_returned_call(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "approved.txt"
            probe = linux.NativeProbe(target=target)
            response, finish = probe.response(body(probe))
            self.assertEqual(finish, "tool_calls")
            call = response["tool_calls"][0]
            metadata = {"requested_channel": "desktop-acp",
                        "arguments": json.loads(call["function"]["arguments"])}
            self.assertTrue(linux.matches_write(metadata, probe))
            metadata["arguments"]["content"] = "unrelated content"
            self.assertFalse(linux.matches_write(metadata, probe))
            with self.assertRaisesRegex(AssertionError, "missing or ambiguous write result"):
                probe.response(body(probe, {"role": "tool", "tool_call_id": "unrelated", "content": "ok"}))
            target.write_text(probe.content)
            response, finish = probe.response(body(probe, {
                "role": "tool", "tool_call_id": call["id"], "content": "ok",
            }))
            self.assertEqual((response["content"], finish), (probe.reply, "stop"))

    def test_hard_deny_rejects_an_apparent_success(self):
        probe = linux.NativeProbe(target=Path("denied.txt"), deny=True)
        response, _ = probe.response(body(probe))
        call_id = response["tool_calls"][0]["id"]
        with self.assertRaisesRegex(AssertionError, "hard denial was not returned"):
            probe.response(body(probe, {"role": "tool", "tool_call_id": call_id, "content": "ok"}))
