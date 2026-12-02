"""Cover the OpenClaw Windows candidate and fail-closed gateway probe."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import openclaw
import verify_acp_windows as verifier


def rejection(reason, status=400):
    body = io.BytesIO(json.dumps({"error": reason}).encode())
    return HTTPError("", status, "", {}, body)


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(openclaw.NO_ARTIFACT),
        json.dumps({openclaw.AGENT: {"command": "", "args": []}}),
        json.dumps({openclaw.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in openclaw.SOURCES
        ]}),
        rejection(openclaw.NO_MODEL_SOURCE),
        rejection(openclaw.NO_MODEL_SOURCE),
    ]


class OpenClawWindowsProbeTests(unittest.TestCase):
    def gateway(self, replies):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = replies
        return context

    def test_selects_native_node_dependencies_and_common_cli_archive(self):
        x64 = openclaw.candidate_for(verifier, "x64")
        arm64 = openclaw.candidate_for(verifier, "arm64")
        self.assertEqual(x64["npm"], arm64["npm"])
        self.assertNotEqual(x64["node"]["sha256"], arm64["node"]["sha256"])
        self.assertEqual(len(x64["native_dependencies"]), 4)
        self.assertEqual(len(arm64["native_dependencies"]), 3)

    def test_checks_archives_and_rejects_same_size_tampering(self):
        data = b"candidate"
        artifact = {
            "url": "https://registry.npmjs.org/example/-/example.tgz",
            "size": len(data),
            "sha256": hashlib.sha256(data).hexdigest(),
        }
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary).resolve()
            path = directory / "example.tgz"
            path.write_bytes(data)
            openclaw.verify_inputs(verifier, directory, [artifact])
            path.write_bytes(b"Candidate")
            with self.assertRaisesRegex(verifier.Failure, "^openclaw_input_digest_mismatch$"):
                openclaw.verify_inputs(verifier, directory, [artifact])

    def test_checks_install_and_both_model_source_rejections(self):
        context = self.gateway(gateway_replies())
        openclaw.verify_gateway_gates(context, verifier.check)
        self.assertEqual(context.request.call_count, 7)
        install = context.request.call_args_list[1]
        self.assertEqual(install.args, (openclaw.INSTALL, None))
        self.assertEqual(install.kwargs, {"method": "POST"})
        for call, source in zip(context.request.call_args_list[-2:], openclaw.SOURCES):
            route, update = call.args
            self.assertEqual(route, "/session/fixture/acp-model-source?directory=workspace")
            self.assertEqual(update["agent"], openclaw.AGENT)
            self.assertEqual(update["selection"]["source"], source)
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_incorrect_advertisements(self):
        for index, reply, gate in (
            (0, {"supported": True, "commands": []}, "install"),
            (2, {openclaw.AGENT: {"command": "node.exe", "args": ["acp"]}}, "launch"),
            (3, {openclaw.AGENT: True}, "launch"),
            (4, {"connected": False, "model_source_capabilities": [
                {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"},
                {"source": "session_model", "status": "supported"},
            ]}, "model_source"),
        ):
            with self.subTest(gate=gate):
                replies = gateway_replies()
                replies[index] = json.dumps(reply)
                with self.assertRaisesRegex(verifier.Failure, f"^openclaw_unreviewed_{gate}_advertised$"):
                    openclaw.verify_gateway_gates(self.gateway(replies), verifier.check)

    def test_authentication_failure_does_not_satisfy_model_source_rejection(self):
        replies = gateway_replies()
        replies[-2] = rejection(openclaw.NO_MODEL_SOURCE, 401)
        with self.assertRaisesRegex(verifier.Failure, "^openclaw_cli_local_not_rejected$"):
            openclaw.verify_gateway_gates(self.gateway(replies), verifier.check)
