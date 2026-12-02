"""Unit coverage for the Corust Windows install and launch assertions."""

import io
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import corust_agent as corust
import verify_acp_windows as verifier


def rejection(reason):
    body = io.BytesIO(json.dumps({"error": reason}).encode())
    return HTTPError("", 400, "", {}, body)


def source_options():
    return {"connected": False, "model_source_capabilities": [
        {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
        for source in corust.SOURCES
    ]}


class CorustWindowsProbeTests(unittest.TestCase):
    def test_arm64_rejects_install_and_both_model_selections(self):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = "arm64"
        context.query = "?directory=workspace"
        context.new_session = Mock(return_value="fixture")
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            json.dumps({corust.AGENT: {"command": "", "args": []}}),
            json.dumps({corust.AGENT: False}),
            rejection(corust.NO_ARTIFACT),
            json.dumps(source_options()),
            rejection(corust.NO_MODEL_SOURCE),
            rejection(corust.NO_MODEL_SOURCE),
        ])
        with self.assertRaisesRegex(verifier.Failure, "^corust_arm64_native_artifact_missing$"):
            corust.run(context)
        self.assertEqual(context.request.call_count, 7)
        for call, source in zip(context.request.call_args_list[-2:], corust.SOURCES):
            self.assertEqual(call.args, (
                "/session/fixture/acp-model-source?directory=workspace",
                {"agent": corust.AGENT, "selection": {"source": source}},
            ))
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_advertising_unreviewed_session_model_fails_before_selection(self):
        options = source_options()
        options["model_source_capabilities"][1] = {"source": "session_model", "status": "supported"}
        context = SimpleNamespace(request=Mock(return_value=json.dumps(options)), new_session=Mock())
        with self.assertRaisesRegex(verifier.Failure, "^corust_unreviewed_model_source_advertised$"):
            corust.check_sources(context, verifier.check)
        context.new_session.assert_not_called()

    def test_x64_records_install_only_after_tamper_rejection_and_restoration(self):
        for exposes_tampered_entry in (False, True):
            with self.subTest(exposes_tampered_entry=exposes_tampered_entry):
                self.check_x64_fixture(exposes_tampered_entry)

    def check_x64_fixture(self, exposes_tampered_entry):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            config = root / "private-config"
            entry = (config / "acp-runtime" / "windows"
                     / f"{corust.AGENT}-{corust.VERSION}-x86_64" / corust.ENTRY)
            original = b"fixture image"
            install_count = 0

            def gateway(route):
                verified = entry.read_bytes() == original
                if route == corust.DEFAULTS:
                    command = str(entry) if verified or exposes_tampered_entry else ""
                    return json.dumps({corust.AGENT: {"command": command, "args": []}})
                self.assertEqual(route, corust.INSTALLED)
                return json.dumps({corust.AGENT: verified})

            def install(url, route, token, *, method, timeout):
                nonlocal install_count
                self.assertEqual((url, route, token, method, timeout),
                                 ("loopback", corust.INSTALL_REPORT, "fixture", "POST", 310))
                install_count += 1
                if install_count == 1:
                    entry.parent.mkdir(parents=True)
                    entry.write_bytes(original)
                    return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                if install_count == 2:
                    return json.dumps({"success": True, "steps": []})
                self.assertNotEqual(entry.read_bytes(), original)
                return json.dumps({"success": False, "message": "Windows ACP artifact checksum mismatch"})

            context = SimpleNamespace(root=root, env={"VIBEWINDOW_CONFIG_DIR": str(config)},
                                      request=gateway, url="loopback", token="fixture", _report={})
            artifact_checks = SimpleNamespace(
                check=verifier.check, pe_architecture=lambda _: "x64", linked=lambda _: False,
                sha256=lambda path: corust.ENTRY_SHA256 if path.read_bytes() == original else "",
                http_body=install,
            )
            if exposes_tampered_entry:
                with self.assertRaisesRegex(verifier.Failure, "^corust_unverified_entry_discovered$"):
                    corust.check_x64_install(context, artifact_checks)
                self.assertEqual(install_count, 2)
                self.assertEqual(context._report, {})
            else:
                corust.check_x64_install(context, artifact_checks)
                self.assertEqual(install_count, 3)
                self.assertEqual(context._report["corust_install"], {
                    "architecture": "x64", "version": corust.VERSION,
                    "entry_sha256": corust.ENTRY_SHA256,
                })
            self.assertEqual(entry.read_bytes(), original)
