"""Cover Harn's Windows negative baseline without a running gateway."""

import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import harn
from verify_acp_windows import Context, Failure


class HarnWindowsProbeTests(unittest.TestCase):
    def context(self, architecture, *, command="", session_model="unsupported"):
        context = Context.__new__(Context)
        context.architecture = architecture
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            HTTPError(harn.INSTALL, 400, "", {}, io.BytesIO(
                json.dumps({"error": harn.NO_ARTIFACT}).encode("utf-8"),
            )),
            json.dumps({"harn": {"command": command, "args": []}}),
            json.dumps({"model_source_capabilities": [
                {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"},
                {"source": "session_model", "status": session_model, "reason": "unsupported_cli"},
            ]}),
        ])
        return context

    @patch.dict(os.environ, {"SHIJU_ACP_WINDOWS_HARN_CANDIDATE": ""})
    def test_negative_baseline_reports_architecture_specific_blocker(self):
        for arch, blocker in [
            ("x64", "harn_reviewed_windows_launcher_missing"),
            ("arm64", "harn_native_windows_arm64_artifact_missing"),
        ]:
            with self.subTest(arch=arch):
                context = self.context(arch)
                with self.assertRaisesRegex(Failure, f"^{blocker}$"):
                    harn.run(context)
                self.assertEqual(context.request.call_count, 4)

    @patch.dict(os.environ, {"SHIJU_ACP_WINDOWS_HARN_CANDIDATE": ""})
    def test_gateway_must_not_publish_an_unreviewed_command_or_model_source(self):
        with self.assertRaisesRegex(Failure, "^harn_unreviewed_launch_advertised$"):
            harn.run(self.context("x64", command="harn.exe"))
        with self.assertRaisesRegex(Failure, "^harn_unreviewed_model_source_advertised$"):
            harn.run(self.context("x64", session_model="supported"))

    def test_wrong_candidate_size_fails_before_contacting_gateway(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "harn.zip"
            archive.write_bytes(b"wrong archive")
            context = self.context("x64")
            with patch.dict(os.environ, {"SHIJU_ACP_WINDOWS_HARN_CANDIDATE": str(archive)}):
                with self.assertRaisesRegex(Failure, "^harn_candidate_size_mismatch$"):
                    harn.run(context)
            context.request.assert_not_called()
