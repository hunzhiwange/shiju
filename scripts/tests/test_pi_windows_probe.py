"""Exercise Pi Windows candidate identity and the gateway rejection probe."""

import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import pi
import verify_acp_windows as verifier


def rejection(reason, status=400):
    return HTTPError("", status, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(pi.NO_ARTIFACT),
        json.dumps({pi.AGENT: {"command": "", "args": []}}),
        json.dumps({pi.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in pi.SOURCES
        ]}),
        rejection(pi.NO_MODEL_SOURCE),
        rejection(pi.NO_MODEL_SOURCE),
    ]


class PiWindowsProbeTests(unittest.TestCase):
    def gateway(self, replies):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = replies
        return context

    def test_checks_both_architectures_against_reviewed_source_pins(self):
        with patch.dict("os.environ", {pi.INPUTS_ENV: ""}):
            for architecture in pi.TARGETS:
                with self.subTest(architecture=architecture):
                    context = Mock(architecture=architecture, _report={})
                    pi.inspect_candidate(context, verifier)
                    candidate = context._report["pi_candidate"]
                    self.assertEqual(candidate["architecture"], architecture)
                    self.assertEqual(candidate["adapter_version"], "0.0.22")
                    self.assertEqual(candidate["engine_version"], "0.73.1")
                    self.assertFalse(candidate["local_inputs_verified"])

    def test_rejects_same_size_tampering(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "node.exe"
            path.write_bytes(b"original")
            pin = {"size": path.stat().st_size, "sha256": verifier.sha256(path)}
            pi.verify_file(verifier, path, pin, "node")
            path.write_bytes(b"tampered")
            with self.assertRaisesRegex(verifier.Failure, "^pi_node_digest_mismatch$"):
                pi.verify_file(verifier, path, pin, "node")

    def test_checks_install_and_both_model_source_rejections(self):
        context = self.gateway(gateway_replies())
        pi.verify_gateway_gates(context, verifier.check)
        self.assertEqual(context.request.call_count, 7)
        for call, source in zip(context.request.call_args_list[-2:], pi.SOURCES):
            self.assertEqual(call.args[0], "/session/fixture/acp-model-source?directory=workspace")
            self.assertEqual(call.args[1]["selection"]["source"], source)
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_unreviewed_launch_and_wrong_error(self):
        replies = gateway_replies()
        replies[2] = json.dumps({pi.AGENT: {"command": "npx", "args": ["pi-acp"]}})
        with self.assertRaisesRegex(verifier.Failure, "^pi_unreviewed_launch_advertised$"):
            pi.verify_gateway_gates(self.gateway(replies), verifier.check)
        replies = gateway_replies()
        replies[-1] = rejection(pi.NO_MODEL_SOURCE, 401)
        with self.assertRaisesRegex(verifier.Failure, "^pi_session_model_not_rejected$"):
            pi.verify_gateway_gates(self.gateway(replies), verifier.check)
