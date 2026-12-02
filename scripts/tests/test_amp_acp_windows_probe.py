"""Unit coverage for Amp's Windows artifact and production gate checks."""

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
from acp_windows import amp_acp
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def responses():
    return [
        json.dumps({"supported": False, "commands": [], "unavailable_reason": amp_acp.NO_ARTIFACT}),
        rejection(amp_acp.NO_ARTIFACT),
        json.dumps({"amp-acp": {"command": "", "args": []}}),
        json.dumps({"amp-acp": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in amp_acp.MODEL_SOURCES
        ]}),
        rejection(amp_acp.NO_MODEL_SOURCE),
        json.dumps({"connected": False}),
        rejection(amp_acp.NO_MODEL_SOURCE),
        json.dumps({"connected": False}),
    ]


class AmpProbeTests(unittest.TestCase):
    def setUp(self):
        self.context = verifier.Context.__new__(verifier.Context)
        self.context.architecture = "x64"
        self.context.query = "?directory=workspace"
        self.context.new_session = Mock(return_value="amp-fixture")
        self.context._report = {}
        environment = patch.dict("os.environ", {
            name: "" for _, _, name in amp_acp.PACKAGES.values()
        })
        environment.start()
        self.addCleanup(environment.stop)

    def test_expected_rejections_leave_deep_acceptance_pending(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                self.context.architecture = architecture
                self.context.request = Mock(side_effect=responses())
                with self.assertRaisesRegex(verifier.Failure, "^amp_windows_managed_npm_install_unavailable$"):
                    amp_acp.run(self.context)
                route = "/session/amp-fixture/acp-model-source?directory=workspace"
                self.assertEqual(self.context.request.call_args_list[-4:], [
                    call(route, {"agent": "amp-acp", "selection": {"source": "cli_local"}}, method="PUT"),
                    call("/session/amp-fixture/acp-options?directory=workspace"),
                    call(route, {"agent": "amp-acp", "selection": {
                        "source": "session_model", "model": "amp-fixture/selected-model",
                    }}, method="PUT"),
                    call("/session/amp-fixture/acp-options?directory=workspace"),
                ])
                evidence = self.context._report["amp_candidate"]
                self.assertEqual(evidence["archives_checked"], 0)
                self.assertEqual(evidence["rejected_sources"], list(amp_acp.MODEL_SOURCES))

    def test_advertised_default_command_is_rejected(self):
        gateway = responses()
        gateway[2] = json.dumps({"amp-acp": {"command": "amp-acp.cmd", "args": []}})
        self.context.request = Mock(side_effect=gateway)
        with self.assertRaisesRegex(verifier.Failure, "^amp_unreviewed_launch_advertised$"):
            amp_acp.run(self.context)
        self.context.new_session.assert_not_called()

    def test_install_instructions_must_explain_missing_artifact(self):
        self.context.request = Mock(return_value=json.dumps({"supported": False, "commands": []}))
        with self.assertRaisesRegex(verifier.Failure, "^amp_unreviewed_install_advertised$"):
            amp_acp.run(self.context)
        self.context.request.assert_called_once_with(amp_acp.INSTALL)

    def test_accepted_session_model_is_rejected(self):
        gateway = responses()
        gateway[-2] = "{}"
        self.context.request = Mock(side_effect=gateway)
        with self.assertRaisesRegex(verifier.Failure, "^amp_session_model_not_rejected$"):
            amp_acp.run(self.context)

    def test_rejected_model_must_not_be_persisted(self):
        gateway = responses()
        gateway[-1] = json.dumps({
            "connected": False,
            "selected_model": {"source": "session_model", "model": "amp-fixture/selected-model"},
        })
        self.context.request = Mock(side_effect=gateway)
        with self.assertRaisesRegex(verifier.Failure, "^amp_rejected_selection_persisted$"):
            amp_acp.run(self.context)

    def test_cli_local_residue_is_rejected_before_next_selection(self):
        gateway = responses()
        gateway[6] = json.dumps({
            "connected": False, "selected_model": {"source": "cli_local"},
        })
        self.context.request = Mock(side_effect=gateway)
        with self.assertRaisesRegex(verifier.Failure, "^amp_rejected_selection_persisted$"):
            amp_acp.run(self.context)
        self.assertEqual(self.context._report["amp_candidate"]["rejected_sources"], [])
        self.assertEqual(self.context.request.call_count, 7)

    def test_rejected_selection_must_not_establish_a_connection(self):
        for index in (6, 8):
            with self.subTest(response=index):
                gateway = responses()
                gateway[index] = json.dumps({"connected": True})
                self.context.request = Mock(side_effect=gateway)
                with self.assertRaisesRegex(verifier.Failure, "^amp_rejected_selection_persisted$"):
                    amp_acp.run(self.context)
                self.assertEqual(self.context.request.call_count, index + 1)

    def test_darwin_metadata_is_rejected_before_creating_session(self):
        gateway = responses()
        options = json.loads(gateway[4])
        options["verified_platform"] = "Darwin arm64"
        gateway[4] = json.dumps(options)
        self.context.request = Mock(side_effect=gateway)
        with self.assertRaisesRegex(verifier.Failure, "^amp_unverified_platform_metadata_advertised$"):
            amp_acp.run(self.context)
        self.context.new_session.assert_not_called()

    def test_partial_archive_pair_fails_before_gateway_calls(self):
        self.context.request = Mock()
        with patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_AMP_ADAPTER_ARCHIVE": "adapter.tgz"}):
            with self.assertRaisesRegex(verifier.Failure, "^amp_archive_pair_required$"):
                amp_acp.run(self.context)
        self.context.request.assert_not_called()

    def test_archive_identity_and_tamper_checks(self):
        entry = b"// fixture"
        payload = io.BytesIO()
        with tarfile.open(fileobj=payload, mode="w:gz") as archive:
            for name, data in {
                "package/package.json": b'{"name":"amp-acp","version":"0.12.0"}',
                "package/dist/index.js": entry,
            }.items():
                member = tarfile.TarInfo(name)
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))
        data = payload.getvalue()
        package = {
            "size": len(data),
            "sha256": hashlib.sha256(data).hexdigest(),
            "integrity": "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode(),
            "entry": "dist/index.js",
            "entry_sha256": hashlib.sha256(entry).hexdigest(),
            "version": "0.12.0",
        }
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "amp.tgz"
            path.write_bytes(data)
            amp_acp.check_archive(verifier, path, "amp-acp", package)
            with self.assertRaisesRegex(verifier.Failure, "^amp_package_identity_mismatch$"):
                amp_acp.check_archive(verifier, path, "@sourcegraph/amp", package)
            path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
            with self.assertRaisesRegex(verifier.Failure, "^amp_archive_digest_mismatch$"):
                amp_acp.check_archive(verifier, path, "amp-acp", package)
