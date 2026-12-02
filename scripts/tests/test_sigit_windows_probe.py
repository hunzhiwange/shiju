"""Exercise siGit's pending contract against a mocked Windows gateway."""

import hashlib
import io
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import sigit
import verify_acp_windows as verifier


def rejection(message):
    return HTTPError("http://127.0.0.1", 400, "", {}, io.BytesIO(
        json.dumps({"error": message}).encode("utf-8"),
    ))


class SigitWindowsProbeTests(unittest.TestCase):
    def context(self, architecture, *, installed=False, session_status="unsupported"):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = architecture
        context._report = {}
        context.query = "?directory=fixture"
        context.new_session = Mock(return_value="ses_fixture")
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            rejection(sigit.NO_ARTIFACT),
            json.dumps({"sigit": {"command": "", "args": []}}),
            json.dumps({"sigit": installed}),
            json.dumps({"connected": False, "model_source_capabilities": [
                {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"},
                {"source": "session_model", "status": session_status, "reason": "unsupported_cli"},
            ]}),
            rejection(sigit.NO_MODEL_SOURCE),
            rejection(sigit.NO_MODEL_SOURCE),
        ])
        return context

    @patch.dict(os.environ, {sigit.CANDIDATE_ENV: ""})
    def test_both_targets_reject_both_model_sources(self):
        for arch in ("x64", "arm64"):
            with self.subTest(architecture=arch):
                context = self.context(arch)
                with self.assertRaisesRegex(verifier.Failure, "^sigit_reviewed_windows_artifact_unavailable$"):
                    sigit.run(context)
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(
                    [call.args[1]["selection"]["source"] for call in context.request.call_args_list[-2:]],
                    ["cli_local", "session_model"],
                )
                context.new_session.assert_called_once_with()

    @patch.dict(os.environ, {sigit.CANDIDATE_ENV: ""})
    def test_unsafe_discovery_or_model_advertisement_stops_before_session(self):
        cases = [
            (self.context("x64", installed=True), "sigit_unreviewed_launch_advertised"),
            (self.context("arm64", session_status="supported"), "sigit_unreviewed_model_source_advertised"),
        ]
        for context, category in cases:
            with self.subTest(category=category):
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    sigit.run(context)
                context.new_session.assert_not_called()

    def test_incorrect_candidate_size_stops_before_gateway(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "sigit.exe"
            path.write_bytes(b"not a PE image")
            context = self.context("x64")
            with patch.dict(os.environ, {sigit.CANDIDATE_ENV: str(path)}):
                with self.assertRaisesRegex(verifier.Failure, "^sigit_candidate_size_mismatch$"):
                    sigit.run(context)
            context.request.assert_not_called()

    def test_candidate_requires_digest_and_native_pe_architecture(self):
        image = bytearray(90)
        image[:2] = b"MZ"
        struct.pack_into("<I", image, 60, 64)
        struct.pack_into("<4sH14xHHH", image, 64, b"PE\0\0", 0xAA64, 112, 2, 0x20B)
        candidate = {"version": sigit.VERSION, "size": len(image),
                     "sha256": hashlib.sha256(image).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "sigit.exe"
            path.write_bytes(image)
            arm64 = self.context("arm64")
            sigit.check_candidate(arm64, verifier, path, candidate)
            self.assertEqual(arm64._report["sigit_candidate"]["sha256"], candidate["sha256"])
            with self.assertRaisesRegex(verifier.Failure, "^sigit_candidate_architecture_mismatch$"):
                sigit.check_candidate(self.context("x64"), verifier, path, candidate)

            image[2] = 1
            path.write_bytes(image)
            with self.assertRaisesRegex(verifier.Failure, "^sigit_candidate_digest_mismatch$"):
                sigit.check_candidate(arm64, verifier, path, candidate)
