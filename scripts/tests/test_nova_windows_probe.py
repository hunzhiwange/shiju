"""Cover the Nova candidate identity and closed production launch boundary."""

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
from acp_windows import nova
import verify_acp_windows as verifier


def make_context(architecture, *, command="", session_model_rejected=True):
    def rejection(reason):
        return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))

    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    context.request = Mock(side_effect=[
        json.dumps({"supported": False, "commands": []}),
        rejection(nova.NO_ARTIFACT),
        json.dumps({"nova": {"command": command, "args": []}}),
        json.dumps({"nova": False}),
        json.dumps({
            "connected": False,
            "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")
            ],
        }),
        rejection(nova.NO_MODEL_SOURCE),
        rejection(nova.NO_MODEL_SOURCE) if session_model_rejected else "{}",
    ])
    return context


@patch.dict("os.environ", {nova.CANDIDATE_ENV: ""})
class NovaWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_fail_deep_after_install_and_source_rejection(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^nova_reviewed_windows_npm_runtime_unavailable$",
                ):
                    nova.run(context)
                self.assertEqual(context.request.call_count, 7)
                for source in ("cli_local", "session_model"):
                    context.request.assert_any_call(
                        "/session/fixture/acp-model-source" + context.query,
                        {"agent": "nova", "selection": {"source": source}},
                        method="PUT",
                    )

    def test_unreviewed_npm_default_stops_probe_before_model_selection(self):
        context = make_context("x64", command="npx.cmd")
        with self.assertRaisesRegex(verifier.Failure, "^nova_unreviewed_launch_advertised$"):
            nova.run(context)
        context.new_session.assert_not_called()

    def test_hidden_source_still_has_to_reject_selection(self):
        context = make_context("arm64", session_model_rejected=False)
        with self.assertRaisesRegex(verifier.Failure, "^nova_session_model_not_rejected$"):
            nova.run(context)

    def test_candidate_hash_mismatch_rejects_same_size_replacement(self):
        data = b"nova fixture"
        candidate = {"size": len(data), "archive_sha256": hashlib.sha256(data).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "nova.tgz"
            archive.write_bytes(data)
            nova.check_candidate(verifier, archive, candidate)
            archive.write_bytes(data[:-1] + b"!")
            with self.assertRaisesRegex(verifier.Failure, "^nova_candidate_digest_mismatch$"):
                nova.check_candidate(verifier, archive, candidate)
