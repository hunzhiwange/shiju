"""Exercise the pending Dirac contract and its gateway rejection paths."""

import hashlib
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
from acp_windows import dirac
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("http://127.0.0.1", 400, "", {},
                     io.BytesIO(json.dumps({"error": reason}).encode("utf-8")))


class DiracWindowsProbeTests(unittest.TestCase):
    def context(self, arch, *, spec_command="", install_reason=dirac.NO_ARTIFACT):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = arch
        context.query = "?directory=fixture"
        context._report = {}
        context.new_session = Mock(return_value="ses_fixture")
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            rejection(install_reason),
            json.dumps({"dirac": {"command": spec_command, "args": []}}),
            json.dumps({"dirac": False}),
            json.dumps({"connected": False, "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in dirac.SOURCES
            ]}),
            rejection(dirac.NO_MODEL_SOURCE),
            rejection(dirac.NO_MODEL_SOURCE),
        ])
        return context

    @patch.dict(os.environ, {dirac.ARCHIVES_ENV: ""})
    def test_both_architectures_report_first_missing_production_entry(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = self.context(architecture)
                with self.assertRaisesRegex(verifier.Failure, "^dirac_reviewed_windows_node_runtime_unavailable$"):
                    dirac.run(context)
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(
                    [call.args[1]["selection"]["source"] for call in context.request.call_args_list[-2:]],
                    list(dirac.SOURCES),
                )

    @patch.dict(os.environ, {dirac.ARCHIVES_ENV: ""})
    def test_install_reason_and_unverified_path_are_checked(self):
        cases = [
            (self.context("x64", install_reason="generic error"), "dirac_unreviewed_install_rejection"),
            (self.context("arm64", spec_command="npx"), "dirac_unreviewed_launch_advertised"),
        ]
        for context, category in cases:
            with self.subTest(category=category):
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    dirac.run(context)
                context.new_session.assert_not_called()

    def test_archive_check_rejects_same_size_tampering(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "dirac-cli-0.5.24.tgz"
            original = b"original"
            artifact = {"size": len(original), "sha256": hashlib.sha256(original).hexdigest()}
            path.write_bytes(original)
            dirac.check_archive(verifier, path, artifact)
            path.write_bytes(b"modified")
            with self.assertRaisesRegex(verifier.Failure, "^dirac_candidate_archive_digest_mismatch$"):
                dirac.check_archive(verifier, path, artifact)
