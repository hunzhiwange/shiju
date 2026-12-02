"""VT Code stock diagnostics and negative gates are not deep acceptance."""

from contextlib import contextmanager
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import vtcode
import verify_acp_windows as verifier


def options(**extra):
    return json.dumps({
        "connected": False,
        "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in ("cli_local", "session_model")
        ],
        **extra,
    })


def rejected(message=vtcode.NO_MODEL_SOURCE, status=400):
    return HTTPError("", status, "", {}, io.BytesIO(json.dumps({"error": message}).encode()))


class VtcodeWindowsProbeTests(unittest.TestCase):
    def test_install_and_negative_gates_cannot_pass_deep_acceptance(self):
        for architecture, category in (
            ("x64", "vtcode_windows_reviewed_isolated_launch_missing"),
            ("arm64", "vtcode_arm64_native_artifact_missing"),
        ):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                context = verifier.Context(agent=vtcode.AGENT, model="loopback",
                                           architecture=architecture, root=root, workspace=root,
                                           env={}, credential_ref=None, report={})
                x64 = architecture == "x64"
                context.request = Mock(side_effect=[
                    json.dumps({"supported": x64, "commands": [],
                                "unavailable_reason": None if x64 else vtcode.NO_ARTIFACT}),
                    json.dumps({vtcode.AGENT: {"command": "", "args": []}}),
                    rejected(vtcode.NO_ARTIFACT),
                ])
                with patch.object(vtcode, "check_x64_install") as install, \
                     patch.object(vtcode, "check_model_sources") as sources:
                    with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                        vtcode.run(context)
                    sources.assert_called_once_with(context, verifier.check)
                    self.assertEqual(install.call_count, int(x64))

    def test_both_sources_require_current_gateway_rejection(self):
        context = Mock(query="?directory=fixture")
        context.new_session.return_value = "session"
        context.request.side_effect = [options(), rejected(), rejected()]
        vtcode.check_model_sources(context, verifier.check)
        route = "/session/session/acp-model-source?directory=fixture"
        for call, selection in zip(context.request.call_args_list[1:], [
            {"source": "cli_local"},
            {"source": "session_model", "model": "vtcode-fixture/vtcode-windows"},
        ]):
            self.assertEqual(call.args, (route, {"agent": vtcode.AGENT, "selection": selection}))
            self.assertEqual(call.kwargs, {"method": "PUT"})

        for index in range(2):
            for reply in ("{}", rejected("Unknown provider"), rejected(status=500),
                          rejected("This CLI has no verified entry point for the selected model source")):
                with self.subTest(source=index, reply=reply):
                    replies = [rejected(), rejected()]
                    replies[index] = reply
                    context.request.side_effect = [options(), *replies]
                    with self.assertRaisesRegex(verifier.Failure, "^vtcode_model_source_not_rejected$"):
                        vtcode.check_model_sources(context, verifier.check)

    def test_historical_platform_and_release_are_not_windows_evidence(self):
        context = Mock()
        for fields in ({"verified_platform": "Darwin arm64"}, {"verified_cli_release": "0.183.0"}):
            with self.subTest(fields=fields):
                context.request.return_value = options(**fields)
                with self.assertRaisesRegex(verifier.Failure, "^vtcode_historical_release_advertised$"):
                    vtcode.check_model_sources(context, verifier.check)
        context.new_session.assert_not_called()

    def test_install_uses_bounded_download_timeout(self):
        context = Mock(url="http://127.0.0.1:1", token="fixture")
        with patch.object(verifier, "http_body", return_value='{"success":true}') as request:
            self.assertTrue(vtcode.install(context, verifier)["success"])
        request.assert_called_once_with(context.url, vtcode.INSTALL + "?report=true", context.token,
                                        method="POST", timeout=320)

    def test_altered_entry_is_restored_after_acceptance_or_discovery_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / "vtcode.exe"
            for discovered, command, result, category in (
                (True, "", False, "vtcode_altered_entry_discovered"),
                (False, str(entry), False, "vtcode_altered_entry_exposed"),
                (False, "", True, "vtcode_altered_entry_not_rejected"),
                (False, "", False, None),
            ):
                with self.subTest(category=category):
                    entry.write_bytes(b"original")
                    context = Mock()
                    context.request.side_effect = [
                        json.dumps({vtcode.AGENT: discovered}),
                        json.dumps({vtcode.AGENT: {"command": command, "args": []}}),
                        json.dumps({vtcode.AGENT: True}),
                    ]
                    report = {"success": result, "message": "Windows ACP artifact checksum mismatch"}
                    with patch.object(verifier, "pe_architecture", return_value="arm64"), \
                         patch.object(verifier, "sha256", return_value=vtcode.EXE_SHA256), \
                         patch.object(vtcode, "install", return_value=report):
                        if category:
                            with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                                vtcode.check_altered_entry(context, verifier, entry, 0, b"X", "arm64")
                        else:
                            vtcode.check_altered_entry(context, verifier, entry, 0, b"X", "arm64")
                    self.assertEqual(entry.read_bytes(), b"original")

    def test_stock_entry_checks_version_architecture_cleanup_and_handshake(self):
        cases = (
            ("vtcode 0.183.0", "x64", 0, "connected", None),
            ("vtcode v0.183.0", "x64", 0, "authentication_required", None),
            ("vtcode 0.183.01", "x64", 0, "connected", "vtcode_version_mismatch"),
            ("vtcode 0.183.0", "arm64", 0, "connected", "vtcode_version_wrong_process_architecture"),
            ("vtcode 0.183.0", "x64", 1, "connected", "vtcode_version_cleanup_unverified"),
            ("vtcode 0.183.0", "x64", 0, "handshake_failed", "vtcode_stock_initialize_failed"),
        )
        for output, arch, remaining, diagnostic, category in cases:
            with self.subTest(category=category), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                entry = root / "vtcode.exe"
                context = Mock(root=root, workspace=root, env={}, architecture="x64")
                context.request.return_value = json.dumps(diagnostic)
                child = Mock()
                child.wait.return_value = 0
                evidence = {}

                @contextmanager
                def native_process(command, cwd, env, log, receipt):
                    self.assertEqual((command, cwd, env), ([str(entry), "--version"], root, {}))
                    log.write_text(output, encoding="utf-8")
                    try:
                        yield child, None
                    finally:
                        receipt["remaining_processes"] = remaining

                with patch.object(verifier, "native_process", side_effect=native_process), \
                     patch.object(verifier, "native_architecture", return_value=arch):
                    if category:
                        with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                            vtcode.check_stock_entry(context, verifier, entry, evidence)
                    else:
                        vtcode.check_stock_entry(context, verifier, entry, evidence)
                if category is None or category == "vtcode_stock_initialize_failed":
                    context.request.assert_called_once_with("/desktop/acp-diagnostic/vtcode-windows", {
                        "command": str(entry), "args": ["acp"],
                        "env": {"VT_ACP_ENABLED": "1", "VT_ACP_ZED_ENABLED": "1"},
                    })
                    self.assertEqual(evidence["diagnostic"], diagnostic)
                else:
                    context.request.assert_not_called()
