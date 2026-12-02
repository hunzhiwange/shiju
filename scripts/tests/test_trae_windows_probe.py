"""Cover TRAE's fixed Windows identity and rejection checks."""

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
from acp_windows import trae
import verify_acp_windows as verifier


def rejected(reason="当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def capabilities():
    return json.dumps({
        "connected": False,
        "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in trae.SOURCES
        ],
    })


class TraeWindowsProbeTests(unittest.TestCase):
    def test_contract_pins_distinct_stock_archives_and_entries(self):
        x64 = trae.read_contract("x64", verifier)
        arm64 = trae.read_contract("arm64", verifier)
        self.assertNotEqual(x64["archive_sha256"], arm64["archive_sha256"])
        self.assertNotEqual(x64["files"][trae.ENTRY], arm64["files"][trae.ENTRY])

    def test_discovery_rejects_unmanaged_supplier_alias(self):
        context = Mock()
        context.request.side_effect = [
            json.dumps({trae.AGENT: {"command": "traecli.exe", "args": trae.ARGS}}),
            json.dumps({trae.AGENT: True}),
        ]
        with self.assertRaisesRegex(verifier.Failure, "^trae_unverified_entry_discovered$"):
            trae.verify_discovery(context, verifier.check)

    def test_tampered_entry_is_restored_when_installer_accepts_it(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / trae.ENTRY
            entry.write_bytes(b"original")
            context = Mock()
            context.request.side_effect = [
                json.dumps({trae.AGENT: {"command": "", "args": []}}),
                json.dumps({trae.AGENT: False}),
            ]

            def accept(_context, _verifier):
                self.assertEqual(entry.read_bytes(), b"originam")
                return {"success": True}

            with patch.object(trae, "install", side_effect=accept):
                with self.assertRaisesRegex(verifier.Failure, "^trae_tampered_install_not_rejected$"):
                    trae.verify_tamper_rejection(context, verifier, entry)
            self.assertEqual(entry.read_bytes(), b"original")

    def test_both_model_sources_require_exact_rejection(self):
        context = Mock(query="?directory=fixture")
        context.new_session.return_value = "session"
        context.request.side_effect = [capabilities(), rejected(), rejected()]
        trae.verify_sources(context, verifier.check)
        route = "/session/session/acp-model-source?directory=fixture"
        for call, selection in zip(context.request.call_args_list[1:], [
            {"source": "cli_local"},
            {"source": "session_model", "model": "trae-fixture/trae-windows"},
        ]):
            self.assertEqual(call.args, (route, {"agent": trae.AGENT, "selection": selection}))
            self.assertEqual(call.kwargs, {"method": "PUT"})

        for index, source in enumerate(trae.SOURCES):
            for reply in (
                "{}",
                rejected("Unknown provider"),
                rejected("This CLI has no verified entry point for the selected model source"),
            ):
                with self.subTest(source=source, reply=reply):
                    replies = [rejected(), rejected()]
                    replies[index] = reply
                    context.request.side_effect = [capabilities(), *replies]
                    with self.assertRaisesRegex(
                        verifier.Failure, f"^trae_{source}_selection_not_rejected$"
                    ):
                        trae.verify_sources(context, verifier.check)

    def test_stock_handshake_checks_version_and_reports_authentication_state(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            entry = root / trae.ENTRY
            context = Mock(root=root, architecture="x64", workspace=root, env={})
            child = Mock()
            child.wait.return_value = 0
            evidence = {}

            @contextmanager
            def native_process(command, cwd, env, log, receipt):
                self.assertEqual((command, cwd, env), ([str(entry), "--version"], root, {}))
                log.write_text(version_output, encoding="utf-8")
                yield child, None
                receipt["remaining_processes"] = 0

            context.request.return_value = json.dumps("authentication_required")
            with patch.object(verifier, "native_process", side_effect=native_process), \
                 patch.object(verifier, "native_architecture", return_value="x64"):
                version_output = "trae-cli v0.121.30"
                with self.assertRaisesRegex(verifier.Failure, "^trae_version_mismatch$"):
                    trae.verify_stock_entry(context, verifier, entry, evidence)
                context.request.assert_not_called()

                version_output = "trae-cli v0.121.3"
                trae.verify_stock_entry(context, verifier, entry, evidence)
                self.assertEqual(evidence["diagnostic"], "authentication_required")
                context.request.assert_called_once_with("/desktop/acp-diagnostic/trae-windows", {
                    "command": str(entry), "args": ["acp", "serve"], "env": {},
                })

                context.request.return_value = json.dumps("handshake_failed")
                with self.assertRaisesRegex(verifier.Failure, "^trae_stock_initialize_failed$"):
                    trae.verify_stock_entry(context, verifier, entry, evidence)
                self.assertEqual(evidence["diagnostic"], "handshake_failed")
