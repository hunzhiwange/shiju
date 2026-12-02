"""Cover closed Qoder model sources and restoration of the private tamper fixture."""

import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import qoder
import verify_acp_windows as verifier


def source_options():
    return {"connected": False, "model_source_capabilities": [
        {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
        for source in qoder.SOURCES
    ]}


def rejection(reason="当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def new_source_context(*replies):
    context = Mock(query="?directory=workspace")
    context.new_session.return_value = "fixture"
    context.request.side_effect = [json.dumps(source_options()), *replies]
    return context


def disconnected_session():
    return json.dumps({"connected": False})


def discovery_replies(entry=None):
    spec = {"command": str(entry), "args": qoder.ARGS} if entry else {"command": "", "args": []}
    return [json.dumps({qoder.AGENT: spec}), json.dumps({qoder.AGENT: entry is not None})]


class QoderWindowsProbeTests(unittest.TestCase):
    def test_gate_checks_rejection_for_both_sources(self):
        context = new_source_context(
            rejection(), disconnected_session(), rejection(), disconnected_session(),
        )

        qoder.verify_sources(context, verifier.check)

        self.assertEqual(context.request.call_count, 5)
        for index, selection in zip((1, 3), [
            {"source": "cli_local"},
            {"source": "session_model", "model": "qoder-fixture/qoder-windows"},
        ]):
            call = context.request.call_args_list[index]
            self.assertEqual(call.args, (
                "/session/fixture/acp-model-source?directory=workspace",
                {"agent": qoder.AGENT, "selection": selection},
            ))
            self.assertEqual(call.kwargs, {"method": "PUT"})
            read = context.request.call_args_list[index + 1]
            self.assertEqual(read.args, ("/session/fixture/acp-options?directory=workspace",))
            self.assertEqual(read.kwargs, {})

    def test_gate_rejects_session_changes_after_an_http_rejection(self):
        for state in (
            {"connected": True},
            {"connected": False, "selected_model": {"source": "session_model"}},
        ):
            with self.subTest(state=state):
                context = new_source_context(
                    rejection(), disconnected_session(), rejection(), json.dumps(state),
                )
                with self.assertRaisesRegex(
                    verifier.Failure, "^qoder_session_model_rejected_selection_changed_session$",
                ):
                    qoder.verify_sources(context, verifier.check)

    def test_gate_rejects_unreviewed_advertisement_and_unrelated_http_400(self):
        context = Mock(query="?directory=workspace")
        options = source_options()
        options["model_source_capabilities"][0] = {"source": "cli_local", "status": "supported"}
        context.request.side_effect = [json.dumps(options)]
        with self.assertRaisesRegex(verifier.Failure, "^qoder_unreviewed_source_advertised$"):
            qoder.verify_sources(context, verifier.check)

        for error in (
            "Provider is unavailable",
            "This CLI has no verified entry point for the selected model source",
        ):
            with self.subTest(error=error):
                context = new_source_context(rejection(), disconnected_session(), rejection(error))
                with self.assertRaisesRegex(verifier.Failure, "^qoder_session_model_selection_not_rejected$"):
                    qoder.verify_sources(context, verifier.check)

    def test_discovery_rejects_npx_fallback(self):
        context = Mock()
        context.request.side_effect = [
            json.dumps({qoder.AGENT: {"command": "npx", "args": ["@qoder-ai/qodercli@latest", "--acp"]}}),
            json.dumps({qoder.AGENT: False}),
        ]

        with self.assertRaisesRegex(verifier.Failure, "^qoder_unverified_entry_discovered$"):
            qoder.verify_discovery(context, verifier.check)

    def test_tampered_private_entry_is_restored_even_when_gateway_accepts_it(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory).resolve() / qoder.ENTRY
            original = b"original\x00"
            entry.write_bytes(original)

            for rejected in (True, False):
                with self.subTest(rejected=rejected):
                    context = Mock()
                    context.request.side_effect = discovery_replies() + discovery_replies(entry)

                    def install():
                        self.assertEqual(entry.read_bytes(), original[:-1] + b"\x01")
                        return {"success": not rejected, "message": "Windows ACP artifact checksum mismatch"}

                    if rejected:
                        qoder.verify_tamper_rejection(context, verifier.check, entry, install)
                        self.assertEqual(context.request.call_count, 4)
                    else:
                        with self.assertRaisesRegex(
                            verifier.Failure, "^qoder_tampered_install_not_rejected$",
                        ):
                            qoder.verify_tamper_rejection(context, verifier.check, entry, install)

                    self.assertEqual(entry.read_bytes(), original)
