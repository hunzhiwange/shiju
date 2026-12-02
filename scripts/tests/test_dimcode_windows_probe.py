"""Unit coverage for the DimCode Windows probe's artifact and gateway gates."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, call, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import dimcode
import verify_acp_windows as verifier


def rejection(message):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": message}).encode()))


def gateway_responses():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(dimcode.NO_ARTIFACT),
        json.dumps({"dimcode": {"command": "", "args": []}}),
        json.dumps({"dimcode": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in dimcode.SOURCES
        ]}),
        rejection(dimcode.NO_MODEL_SOURCE),
        rejection(dimcode.NO_MODEL_SOURCE),
    ]


class DimCodeProbeTests(unittest.TestCase):
    def setUp(self):
        self.context = verifier.Context.__new__(verifier.Context)
        self.context.architecture = "x64"
        self.context.query = "?directory=workspace"
        self.context.new_session = Mock(return_value="fixture-session")
        self.context._report = {}
        environment = patch.dict("os.environ", {dimcode.ARCHIVE_ENV: ""})
        environment.start()
        self.addCleanup(environment.stop)

    def test_reports_first_deep_blocker_after_rejecting_both_sources(self):
        for architecture, blocker in [
            ("x64", "dimcode_reviewed_tgz_install_unavailable"),
            ("arm64", "dimcode_arm64_native_artifact_missing"),
        ]:
            with self.subTest(architecture=architecture):
                self.context.architecture = architecture
                self.context.request = Mock(side_effect=gateway_responses())
                with self.assertRaisesRegex(verifier.Failure, f"^{blocker}$"):
                    dimcode.run(self.context)
                route = "/session/fixture-session/acp-model-source?directory=workspace"
                self.assertEqual(self.context.request.call_args_list[-2:], [
                    call(route, {"agent": "dimcode", "selection": {"source": source}},
                         method="PUT") for source in dimcode.SOURCES
                ])

    def test_rejects_npm_fallback(self):
        responses = gateway_responses()
        responses[2] = json.dumps({"dimcode": {"command": "npx.cmd", "args": ["acp"]}})
        self.context.request = Mock(side_effect=responses)
        with self.assertRaisesRegex(verifier.Failure, "^dimcode_unreviewed_launch_advertised$"):
            dimcode.run(self.context)
        self.context.new_session.assert_not_called()

    def test_archive_requires_pinned_package_and_entry_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "fixture.tgz"
            payload = b"fixture entry"
            metadata = json.dumps({
                "name": dimcode.PACKAGE, "version": dimcode.VERSION, "os": ["win32"], "cpu": ["x64"],
            }).encode()
            with tarfile.open(path, "w:gz") as archive:
                for name, data in [("package/package.json", metadata), (dimcode.MEMBER, payload)]:
                    member = tarfile.TarInfo(name)
                    member.size = len(data)
                    archive.addfile(member, io.BytesIO(data))
            candidate = {
                "archive_size": path.stat().st_size,
                "archive_sha256": verifier.sha256(path),
                "source_sha256": hashlib.sha256(payload).hexdigest(),
            }
            dimcode.check_archive(verifier, path, candidate)
            with self.assertRaisesRegex(verifier.Failure, "^dimcode_entry_digest_mismatch$"):
                dimcode.check_archive(verifier, path, {**candidate, "source_sha256": "0" * 64})
            archive_bytes = path.read_bytes()
            path.write_bytes(bytes([archive_bytes[0] ^ 1]) + archive_bytes[1:])
            with self.assertRaisesRegex(verifier.Failure, "^dimcode_archive_digest_mismatch$"):
                dimcode.check_archive(verifier, path, candidate)
