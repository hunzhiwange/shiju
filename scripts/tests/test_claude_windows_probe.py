"""Unit coverage for the Claude Windows candidate and gateway gates."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import claude
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(claude.NO_ARTIFACT),
        json.dumps({claude.AGENT: {"command": "", "args": []}}),
        json.dumps({claude.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in claude.SOURCES
        ]}),
        rejection(claude.NO_MODEL_SOURCE),
        rejection(claude.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


class ClaudeWindowsProbeTests(unittest.TestCase):
    def test_pending_architectures_reject_install_and_model_sources(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{claude.FIRST_BLOCKER}$"):
                    claude.run(context)
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for call, source in zip(context.request.call_args_list[-2:], claude.SOURCES):
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": claude.AGENT, "selection": {"source": source}},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_pending_npx_entry_is_detected_before_model_selection(self):
        replies = gateway_replies()
        replies[2] = json.dumps({claude.AGENT: {
            "command": "npx", "args": ["-y", "@agentclientprotocol/claude-agent-acp@^0.26.0"],
        }})
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^claude_unreviewed_launch_advertised$"):
                claude.run(context)
        context.new_session.assert_not_called()

    def test_successful_session_model_selection_is_detected(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^claude_session_model_not_rejected$"):
                claude.run(context)

    def test_effort_candidate_rejects_conversion_and_wrong_engine_architecture(self):
        contract = json.loads((verifier.ROOT / claude.CONTRACT).read_text(encoding="utf-8"))
        for field, value in (
            ("protocols", ["converted_chat", "native_messages"]),
            ("engine", contract["x86_64"]["candidate"]["effort"]["engine"]),
        ):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                path = root / claude.CONTRACT
                path.parent.mkdir(parents=True)
                candidate = contract["aarch64"]["candidate"]["effort"]
                changed = dict(candidate, **{field: value})
                arm = dict(contract["aarch64"], candidate={
                    **contract["aarch64"]["candidate"], "effort": changed,
                })
                path.write_text(json.dumps(dict(contract, aarch64=arm)), encoding="utf-8")
                checks = SimpleNamespace(ROOT=root, check=verifier.check)
                with self.assertRaisesRegex(verifier.Failure, "^claude_candidate_route_or_identity_changed$"):
                    claude.candidate_artifacts(checks, "arm64")

    def test_candidate_archive_rejects_same_size_tamper(self):
        original = b"fixture"
        artifact = {"url": "https://example.invalid/fixture.tgz", "size": len(original),
                    "sha256": hashlib.sha256(original).hexdigest()}
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary).resolve()
            archive = directory / "fixture.tgz"
            archive.write_bytes(original)
            claude.check_archives(verifier, directory, [artifact])
            archive.write_bytes(b"changed")
            with self.assertRaisesRegex(verifier.Failure, "^claude_candidate_archive_digest_mismatch$"):
                claude.check_archives(verifier, directory, [artifact])
