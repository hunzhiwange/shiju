"""Check CodeBuddy candidate identity and fail-closed gateway behavior."""

import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import codebuddy
import verify_acp_windows as verifier


def make_context(architecture, *, command="", accept_session_model=False):
    def rejection(reason):
        return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))

    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    context.request = Mock(side_effect=[
        json.dumps({"supported": False, "commands": []}),
        rejection(codebuddy.NO_ARTIFACT),
        json.dumps({"codebuddy": {"command": command, "args": []}}),
        json.dumps({"codebuddy": False}),
        json.dumps({
            "connected": False,
            "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")
            ],
        }),
        rejection(codebuddy.NO_MODEL_SOURCE),
        "{}" if accept_session_model else rejection(codebuddy.NO_MODEL_SOURCE),
    ])
    return context


@patch.dict("os.environ", {codebuddy.ARCHIVES_ENV: ""})
class CodeBuddyWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_check_rejections_before_failing_deep(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^codebuddy_reviewed_windows_npm_runtime_unavailable$",
                ):
                    codebuddy.run(context)
                context.request.assert_any_call(codebuddy.INSTALL, None, method="POST")
                for source in ("cli_local", "session_model"):
                    context.request.assert_any_call(
                        "/session/fixture/acp-model-source" + context.query,
                        {"agent": "codebuddy", "selection": {"source": source}},
                        method="PUT",
                    )

    def test_unreviewed_shim_stops_before_selection(self):
        context = make_context("x64", command="codebuddy.cmd")
        with self.assertRaisesRegex(verifier.Failure, "^codebuddy_unreviewed_launch_advertised$"):
            codebuddy.run(context)
        context.new_session.assert_not_called()

    def test_hidden_source_must_also_reject_selection(self):
        context = make_context("arm64", accept_session_model=True)
        with self.assertRaisesRegex(verifier.Failure, "^codebuddy_session_model_selection_not_rejected$"):
            codebuddy.run(context)

    def test_archive_requires_digest_and_native_helper_machine(self):
        native = bytearray(70)
        native[:2] = b"MZ"
        struct.pack_into("<I", native, 60, 64)
        native[64:68] = b"PE\x00\x00"
        struct.pack_into("<H", native, 68, 0xAA64)
        manifest = json.dumps({"name": "@example/helper", "version": "1.0.0"}).encode()
        files = {"package.json": manifest, "helper.node": bytes(native)}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "fixture.tgz"
            with tarfile.open(path, "w:gz") as archive:
                for name, data in files.items():
                    member = tarfile.TarInfo("package/" + name)
                    member.size = len(data)
                    archive.addfile(member, io.BytesIO(data))
            artifact = {
                "version": "1.0.0",
                "size": path.stat().st_size,
                "sha256": verifier.sha256(path),
                "members": {
                    name: {"sha256": hashlib.sha256(data).hexdigest()}
                    for name, data in files.items()
                },
            }
            member = artifact["members"]["helper.node"]
            member["machine"] = "arm64"
            codebuddy.check_archive(verifier, path, "@example/helper", artifact)
            member["machine"] = "x64"
            with self.assertRaisesRegex(verifier.Failure, "^codebuddy_candidate_member_architecture_mismatch$"):
                codebuddy.check_archive(verifier, path, "@example/helper", artifact)
            data = path.read_bytes()
            path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
            with self.assertRaisesRegex(verifier.Failure, "^codebuddy_candidate_archive_digest_mismatch$"):
                codebuddy.check_archive(verifier, path, "@example/helper", artifact)
