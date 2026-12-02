"""Check Auggie's pinned archive verification and closed gateway boundaries."""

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
from acp_windows import auggie
import verify_acp_windows as verifier


def make_context(architecture, *, command="", reject_session_model=True):
    def rejection(reason):
        return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))

    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    context.request = Mock(side_effect=[
        json.dumps({"supported": False, "commands": []}),
        rejection(auggie.NO_ARTIFACT),
        json.dumps({"auggie": {"command": command, "args": []}}),
        json.dumps({"auggie": False}),
        json.dumps({
            "connected": False,
            "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")
            ],
        }),
        rejection(auggie.NO_MODEL_SOURCE),
        rejection(auggie.NO_MODEL_SOURCE) if reject_session_model else "{}",
    ])
    return context


@patch.dict("os.environ", {auggie.ARCHIVE_ENV: "", auggie.PTY_ARCHIVE_ENV: ""})
class AuggieWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_require_gateway_rejections_before_failing_deep(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^auggie_reviewed_windows_npm_runtime_unavailable$",
                ):
                    auggie.run(context)
                context.request.assert_any_call(auggie.INSTALL, None, method="POST")
                for source in ("cli_local", "session_model"):
                    context.request.assert_any_call(
                        "/session/fixture/acp-model-source" + context.query,
                        {"agent": "auggie", "selection": {"source": source}},
                        method="PUT",
                    )

    def test_unreviewed_default_stops_before_model_source_selection(self):
        context = make_context("x64", command="npx.cmd")
        with self.assertRaisesRegex(verifier.Failure, "^auggie_unreviewed_launch_advertised$"):
            auggie.run(context)
        context.new_session.assert_not_called()

    def test_hidden_model_source_must_also_reject_selection(self):
        context = make_context("arm64", reject_session_model=False)
        with self.assertRaisesRegex(verifier.Failure, "^auggie_session_model_selection_not_rejected$"):
            auggie.run(context)

    def test_archive_check_rejects_a_same_size_replacement_for_either_package(self):
        data = b"auggie fixture"
        candidate = {"size": len(data), "archive_sha256": hashlib.sha256(data).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "archive.tgz"
            for kind in ("npm_archive", "pty_archive"):
                with self.subTest(kind=kind):
                    archive.write_bytes(data)
                    auggie.check_archive(verifier, archive, candidate, kind)
                    archive.write_bytes(data[:-1] + b"!")
                    with self.assertRaisesRegex(verifier.Failure, f"^auggie_{kind}_digest_mismatch$"):
                        auggie.check_archive(verifier, archive, candidate, kind)
