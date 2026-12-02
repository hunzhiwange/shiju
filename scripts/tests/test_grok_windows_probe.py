"""Unit coverage for Grok's Windows supplier and gateway checks."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import grok
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(grok.NO_ARTIFACT),
        json.dumps({grok.AGENT: {"command": "", "args": []}}),
        json.dumps({grok.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in grok.SOURCES
        ]}),
        rejection(grok.NO_MODEL_SOURCE),
        rejection(grok.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


class GrokWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_reject_install_and_source_selection(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{grok.FIRST_BLOCKER}$"):
                    grok.run(context)
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for call, source in zip(context.request.call_args_list[-2:], grok.SOURCES):
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": grok.AGENT, "selection": {"source": source}},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_advertising_pending_entry_stops_before_model_source_selection(self):
        replies = gateway_replies()
        replies[2] = json.dumps({grok.AGENT: {"command": "npx", "args": ["agent", "stdio"]}})
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^grok_unreviewed_launch_advertised$"):
                grok.run(context)
        context.new_session.assert_not_called()

    def test_model_selection_that_succeeds_is_flagged(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^grok_session_model_not_rejected$"):
                grok.run(context)

    def test_candidate_rejects_same_size_tamper_and_wrong_architecture(self):
        original = b"fixture"
        candidate = {"size": len(original), "sha256": hashlib.sha256(original).hexdigest()}
        pe = Mock(return_value="x64")
        checks = SimpleNamespace(check=verifier.check, linked=verifier.linked,
                                 sha256=verifier.sha256, pe_architecture=pe)
        with tempfile.TemporaryDirectory() as directory:
            image = Path(directory) / "grok.exe"
            image.write_bytes(original)
            grok.check_image(checks, image, candidate, "x64")
            with self.assertRaisesRegex(verifier.Failure, "^grok_candidate_architecture_mismatch$"):
                grok.check_image(checks, image, candidate, "arm64")
            pe.reset_mock()
            image.write_bytes(b"changed")
            with self.assertRaisesRegex(verifier.Failure, "^grok_candidate_digest_mismatch$"):
                grok.check_image(checks, image, candidate, "x64")
            pe.assert_not_called()
