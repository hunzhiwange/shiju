"""Check the Cortex Code private-gateway negative baseline."""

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
from acp_windows import cortex_code
import verify_acp_windows as verifier


class CortexCodeWindowsProbeTests(unittest.TestCase):
    def make_context(self, architecture, *, install_status=400, rejected_source=True):
        def reject(message, status=400):
            return HTTPError("", status, "", {}, io.BytesIO(
                json.dumps({"error": message}).encode("utf-8"),
            ))

        context = verifier.Context.__new__(verifier.Context)
        context.architecture = architecture
        context.query = "?directory=fixture"
        context.new_session = Mock(return_value="session-fixture")
        available = [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in ("cli_local", "session_model")
        ]
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            reject(cortex_code.NO_ARTIFACT, install_status),
            json.dumps({cortex_code.AGENT: {"command": "", "args": []}}),
            json.dumps({"connected": False, "model_source_capabilities": available}),
            reject(cortex_code.NO_MODEL_SOURCE),
            reject(cortex_code.NO_MODEL_SOURCE) if rejected_source else "{}",
        ])
        return context

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_both_architectures_fail_deep_after_production_rejections(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = self.make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^cortex_code_managed_vendor_tar_install_unavailable$",
                ):
                    cortex_code.run(context)
                self.assertEqual(context.request.call_count, 6)
                route = "/session/session-fixture/acp-model-source" + context.query
                context.request.assert_any_call(
                    route,
                    {"agent": "cortex-code", "selection": {"source": "cli_local"}},
                    method="PUT",
                )
                context.request.assert_called_with(
                    route,
                    {"agent": "cortex-code", "selection": {"source": "session_model"}},
                    method="PUT",
                )

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_other_install_error_stops_before_source_checks(self):
        context = self.make_context("arm64", install_status=403)
        with self.assertRaisesRegex(verifier.Failure, "^cortex_code_install_not_rejected$"):
            cortex_code.run(context)
        self.assertEqual(context.request.call_count, 2)

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_selected_source_is_checked_even_when_advertisement_is_closed(self):
        context = self.make_context("x64", rejected_source=False)
        with self.assertRaisesRegex(verifier.Failure, "^cortex_code_session_model_not_rejected$"):
            cortex_code.run(context)

    def test_candidate_archive_requires_pinned_size_and_digest(self):
        data = b"archive fixture"
        metadata = {"size": len(data), "archive_sha256": hashlib.sha256(data).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "cortex.tar.gz"
            archive.write_bytes(data)
            cortex_code.check_archive(verifier, archive, metadata)
            archive.write_bytes(data[:-1])
            with self.assertRaisesRegex(verifier.Failure, "^cortex_code_candidate_size_mismatch$"):
                cortex_code.check_archive(verifier, archive, metadata)
            archive.write_bytes(data[:-1] + b"?")
            with self.assertRaisesRegex(verifier.Failure, "^cortex_code_candidate_digest_mismatch$"):
                cortex_code.check_archive(verifier, archive, metadata)
