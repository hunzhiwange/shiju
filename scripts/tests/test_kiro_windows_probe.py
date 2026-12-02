"""Exercise Kiro's pending gateway contract and artifact checks."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import kiro
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(kiro.NO_ARTIFACT),
        json.dumps({"kiro": {"command": "", "args": []}}),
        json.dumps({"kiro": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in kiro.SOURCES
        ]}),
        rejection(kiro.NO_MODEL_SOURCE),
        rejection(kiro.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context._report = {}
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


class KiroWindowsProbeTests(unittest.TestCase):
    def test_both_gate_paths_and_architecture_specific_blockers(self):
        for architecture, blocker in kiro.BLOCKERS.items():
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{blocker}$"):
                    kiro.run(context)
                report = context._report["kiro_candidate"]
                self.assertIs(report["fixed_release_available"], architecture == "x64")
                self.assertFalse(report["msi_checked"])
                self.assertFalse(report["entry_checked"])
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for source, request in zip(kiro.SOURCES, context.request.call_args_list[-2:]):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "kiro-fixture/kiro-windows"
                    self.assertEqual(
                        request.args,
                        ("/session/fixture/acp-model-source?directory=workspace",
                         {"agent": "kiro", "selection": selection}),
                    )
                    self.assertEqual(request.kwargs, {"method": "PUT"})

    def test_rejects_fallback_or_inexact_denial(self):
        cases = [
            (1, rejection("another installer error"), "kiro_install_not_rejected"),
            (2, '{"kiro":{"command":"kiro-cli","args":["acp"]}}',
             "kiro_unreviewed_launch_advertised"),
            (3, '{"kiro":true}', "kiro_unreviewed_launch_advertised"),
            (6, rejection("provider is unavailable"), "kiro_session_model_not_rejected"),
        ]
        for index, reply, category in cases:
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[index] = reply
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    kiro.run(make_context("x64", replies))

    def test_arm64_cannot_use_x64_diagnostic_input(self):
        context = make_context("arm64", [])
        with patch.dict("os.environ", {kiro.INSTALLER_ENV: "unused.msi"}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^kiro_arm64_candidate_not_pinned$"):
                kiro.run(context)
        context.request.assert_not_called()

    def test_candidate_size_and_digest_must_both_match(self):
        data = b"pinned-fixture"
        expected = {"size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "kiro-cli.exe"
            path.write_bytes(data)
            kiro.verify_file(verifier, path, expected, "entry")
            path.write_bytes(data[:-1])
            with self.assertRaisesRegex(verifier.Failure, "^kiro_entry_size_mismatch$"):
                kiro.verify_file(verifier, path, expected, "entry")
            path.write_bytes(data[:-1] + b"X")
            with self.assertRaisesRegex(verifier.Failure, "^kiro_entry_digest_mismatch$"):
                kiro.verify_file(verifier, path, expected, "entry")
