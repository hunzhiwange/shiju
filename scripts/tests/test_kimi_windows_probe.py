"""Exercise the Kimi Windows candidate identity and gateway rejection probes."""

import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import kimi
import verify_acp_windows as verifier


def rejection(reason, status=400):
    return HTTPError("", status, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(kimi.NO_ARTIFACT),
        json.dumps({kimi.AGENT: {"command": "", "args": []}}),
        json.dumps({kimi.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in kimi.SOURCES
        ]}),
        rejection(kimi.NO_MODEL_SOURCE),
        rejection(kimi.NO_MODEL_SOURCE),
    ]


class KimiWindowsProbeTests(unittest.TestCase):
    def gateway(self, replies):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = replies
        return context

    def test_checks_install_and_both_source_selection_routes(self):
        context = self.gateway(gateway_replies())
        kimi.verify_gateway_gates(context, verifier.check)
        self.assertEqual(context.request.call_count, 7)
        install = context.request.call_args_list[1]
        self.assertEqual(install.args, (kimi.INSTALL, None))
        self.assertEqual(install.kwargs, {"method": "POST"})
        for call, source in zip(context.request.call_args_list[-2:], kimi.SOURCES):
            selection = {"source": source}
            if source == "session_model":
                selection["model"] = "kimi-fixture/kimi-windows"
            self.assertEqual(call.args, (
                "/session/fixture/acp-model-source?directory=workspace",
                {"agent": kimi.AGENT, "selection": selection},
            ))
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_unreviewed_install_launch_and_source_advertisements(self):
        cases = (
            (0, {"supported": True, "commands": []}, "install"),
            (2, {kimi.AGENT: {"command": "kimi.exe", "args": ["acp"]}}, "launch"),
            (4, {"connected": False, "model_source_capabilities": [
                {"source": "cli_local", "status": "supported"},
                {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"},
            ]}, "model_source"),
        )
        for index, reply, gate in cases:
            with self.subTest(gate=gate):
                replies = gateway_replies()
                replies[index] = json.dumps(reply)
                with self.assertRaisesRegex(verifier.Failure, f"^kimi_unreviewed_{gate}_advertised$"):
                    kimi.verify_gateway_gates(self.gateway(replies), verifier.check)

    def test_authentication_error_or_success_isnt_a_model_source_rejection(self):
        replies = gateway_replies()
        replies[-2] = rejection(kimi.NO_MODEL_SOURCE, 401)
        with self.assertRaisesRegex(verifier.Failure, "^kimi_cli_local_not_rejected$"):
            kimi.verify_gateway_gates(self.gateway(replies), verifier.check)
        replies = gateway_replies()
        replies[-1] = "{}"
        with self.assertRaisesRegex(verifier.Failure, "^kimi_session_model_not_rejected$"):
            kimi.verify_gateway_gates(self.gateway(replies), verifier.check)

    def test_candidate_rejects_cross_arch_and_same_size_tampering(self):
        pe = bytearray(200)
        pe[:2] = b"MZ"
        struct.pack_into("<I", pe, 60, 64)
        struct.pack_into("<4sH14xHHH", pe, 64, b"PE\0\0", 0x8664, 112, 2, 0x20B)
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory).resolve() / "kimi.exe"
            entry.write_bytes(pe)
            artifact = {"size": len(pe), "sha256": verifier.sha256(entry)}

            kimi.verify_exe(verifier, entry, artifact, "x64")
            with self.assertRaisesRegex(verifier.Failure, "^kimi_candidate_wrong_architecture$"):
                kimi.verify_exe(verifier, entry, artifact, "arm64")

            pe[-1] ^= 1
            entry.write_bytes(pe)
            with self.assertRaisesRegex(verifier.Failure, "^kimi_candidate_digest_mismatch$"):
                kimi.verify_exe(verifier, entry, artifact, "x64")
