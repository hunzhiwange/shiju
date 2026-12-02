"""Unit coverage for the Codex candidate archive and fail-closed gateway probe."""

import base64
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
from acp_windows import codex
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_responses():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(codex.NO_ARTIFACT),
        json.dumps({"codex": {"command": "", "args": []}}),
        json.dumps({"codex": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in codex.SOURCES
        ]}),
        rejection(codex.NO_MODEL_SOURCE),
        rejection(codex.NO_MODEL_SOURCE),
    ]


class CodexWindowsProbeTests(unittest.TestCase):
    def setUp(self):
        self.context = verifier.Context.__new__(verifier.Context)
        self.context.architecture = "x64"
        self.context.query = "?directory=workspace"
        self.context.new_session = Mock(return_value="codex-fixture")
        self.context._report = {}
        env = patch.dict("os.environ", {name: "" for name in codex.ARCHIVE_ENV.values()})
        env.start()
        self.addCleanup(env.stop)

    def test_current_rejections_preserve_the_install_blocker_on_both_architectures(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                self.context.architecture = architecture
                self.context.request = Mock(side_effect=gateway_responses())
                with self.assertRaisesRegex(
                    verifier.Failure, "^codex_windows_managed_bridge_install_unavailable$"
                ):
                    codex.run(self.context)
                route = "/session/codex-fixture/acp-model-source?directory=workspace"
                self.assertEqual(self.context.request.call_args_list[-2:], [
                    call(route, {"agent": "codex", "selection": {"source": source}}, method="PUT")
                    for source in codex.SOURCES
                ])
                candidate = self.context._report["codex_candidate"]
                self.assertEqual(candidate["archives_checked"], 0)
                self.assertEqual(candidate["archives"]["engine"]["version"],
                                 f"0.165.0-win32-{architecture}")

    def test_ambient_npx_is_detected_as_a_regression(self):
        responses = gateway_responses()
        responses[2] = json.dumps({"codex": {"command": "npx", "args": ["codex-acp"]}})
        self.context.request = Mock(side_effect=responses)
        with self.assertRaisesRegex(verifier.Failure, "^codex_unreviewed_launch_advertised$"):
            codex.run(self.context)
        self.context.new_session.assert_not_called()

    def test_accepted_session_model_is_detected_as_a_regression(self):
        responses = gateway_responses()
        responses[-1] = "{}"
        self.context.request = Mock(side_effect=responses)
        with self.assertRaisesRegex(verifier.Failure, "^codex_session_model_not_rejected$"):
            codex.run(self.context)

    def test_archive_pair_is_required_before_contacting_gateway(self):
        self.context.request = Mock()
        with patch.dict("os.environ", {codex.ARCHIVE_ENV["adapter"]: "adapter.tgz"}):
            with self.assertRaisesRegex(verifier.Failure, "^codex_archive_pair_required$"):
                codex.run(self.context)
        self.context.request.assert_not_called()

    def test_archive_checks_bytes_package_identity_and_pinned_members(self):
        files = {
            "package.json": b'{"name":"codex-fixture","version":"1.0.0"}',
            "dist/index.js": b"// fixture",
        }
        payload = io.BytesIO()
        with tarfile.open(fileobj=payload, mode="w:gz") as archive:
            for name, data in files.items():
                member = tarfile.TarInfo("package/" + name)
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))
        blob = payload.getvalue()
        package = {
            "name": "codex-fixture",
            "version": "1.0.0",
            "size": len(blob),
            "sha256": hashlib.sha256(blob).hexdigest(),
            "integrity": "sha512-" + base64.b64encode(hashlib.sha512(blob).digest()).decode(),
            "files": {name: hashlib.sha256(data).hexdigest() for name, data in files.items()},
        }
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "codex.tgz"
            path.write_bytes(blob)
            codex.check_archive(verifier, path, package)
            with self.assertRaisesRegex(verifier.Failure, "^codex_package_identity_mismatch$"):
                codex.check_archive(verifier, path, dict(package, version="1.0.1"))
            wrong_files = dict(package["files"], **{"dist/index.js": "0" * 64})
            with self.assertRaisesRegex(verifier.Failure, "^codex_archive_member_digest_mismatch$"):
                codex.check_archive(verifier, path, dict(package, files=wrong_files))
            path.write_bytes(blob[:-1] + bytes([blob[-1] ^ 1]))
            with self.assertRaisesRegex(verifier.Failure, "^codex_archive_digest_mismatch$"):
                codex.check_archive(verifier, path, package)
