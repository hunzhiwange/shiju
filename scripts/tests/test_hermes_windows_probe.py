"""Unit tests for the Hermes Windows candidate and gateway checks."""

import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, call, patch
from urllib.error import HTTPError
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import hermes
import verify_acp_windows as verifier


def rejection(reason, status=400):
    body = io.BytesIO(json.dumps({"error": reason}).encode())
    return HTTPError("", status, "", {}, body)


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": [], "unavailable_reason": hermes.NO_ARTIFACT}),
        rejection(hermes.NO_ARTIFACT),
        json.dumps({"hermes": {"command": "", "args": []}}),
        json.dumps({"hermes": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in hermes.SOURCES
        ]}),
        rejection(hermes.NO_MODEL_SOURCE),
        rejection(hermes.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    context._report = {}
    return context


class HermesWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_keep_install_and_launch_gated(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{hermes.FIRST_BLOCKER}$"):
                    hermes.run(context)
                self.assertEqual(context.request.call_args_list, [
                    call(hermes.INSTALL),
                    call(hermes.INSTALL, None, method="POST"),
                    call("/global/config/acp/defaults"),
                    call("/global/config/acp/installed"),
                    call("/acp-model-source/hermes"),
                    call("/session/fixture/acp-model-source?directory=fixture",
                         {"agent": "hermes", "selection": {"source": "cli_local"}}, method="PUT"),
                    call("/session/fixture/acp-model-source?directory=fixture",
                         {"agent": "hermes", "selection": {
                             "source": "session_model", "model": "hermes-fixture/selected-model",
                         }}, method="PUT"),
                ])

    def test_install_rejection_requires_the_gateway_contract(self):
        replies = gateway_replies()
        replies[1] = rejection(hermes.NO_ARTIFACT, status=404)
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^hermes_install_not_rejected$"):
                hermes.run(context)
        context.new_session.assert_not_called()

    def test_install_instructions_report_why_the_runtime_is_unavailable(self):
        replies = gateway_replies()
        replies[0] = json.dumps({"supported": False, "commands": []})
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^hermes_install_unavailable_reason_mismatch$"):
                hermes.run(context)
        self.assertEqual(context.request.call_count, 1)

    def test_model_source_must_not_inherit_darwin_verification(self):
        replies = gateway_replies()
        replies[4] = json.dumps({**json.loads(replies[4]), "verified_platform": "Darwin arm64",
                                 "verified_cli_release": "0.19.0"})
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^hermes_unverified_platform_metadata_advertised$"):
                hermes.run(context)
        context.new_session.assert_not_called()

    def test_inherited_path_launch_is_rejected_before_model_selection(self):
        replies = gateway_replies()
        replies[2] = json.dumps({"hermes": {"command": "hermes", "args": ["acp"]}})
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^hermes_unreviewed_launch_advertised$"):
                hermes.run(context)
        context.new_session.assert_not_called()

    def test_successful_session_model_selection_is_flagged(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^hermes_session_model_not_rejected$"):
                hermes.run(make_context("x64", replies))

    def test_missing_mcp_wheel_has_a_specific_diagnostic(self):
        candidate = hermes.candidate_for(verifier, "x64")
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(verifier.Failure, "^hermes_mcp_input_missing_or_linked$"):
                hermes.check_input(verifier, Path(directory), candidate["wheels"]["mcp"], "mcp", "x64")

    def test_same_size_wheel_tampering_changes_the_digest(self):
        original = b"fixture"
        candidate = {"filename": "mcp.whl", "size": len(original),
                     "sha256": hashlib.sha256(original).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            wheel = root / candidate["filename"]
            wheel.write_bytes(original)
            hermes.check_input(verifier, root, candidate, "mcp", "x64")
            wheel.write_bytes(b"changed")
            with self.assertRaisesRegex(verifier.Failure, "^hermes_mcp_input_digest_mismatch$"):
                hermes.check_input(verifier, root, candidate, "mcp", "x64")

    def test_python_archive_checks_entry_digest_and_native_architecture(self):
        image = bytearray(90)
        image[:2] = b"MZ"
        struct.pack_into("<I", image, 60, 64)
        struct.pack_into("<4sH", image, 64, b"PE\0\0", 0x8664)
        struct.pack_into("<HHH", image, 84, 240, 2, 0x20B)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / "python.zip"
            with ZipFile(archive, "w") as package:
                package.writestr("python.exe", image)
            candidate = {"filename": archive.name, "size": archive.stat().st_size,
                         "sha256": verifier.sha256(archive),
                         "exe_sha256": hashlib.sha256(image).hexdigest()}
            hermes.check_input(verifier, root, candidate, "python", "x64")
            with self.assertRaisesRegex(verifier.Failure, "^hermes_python_exe_architecture_mismatch$"):
                hermes.check_input(verifier, root, candidate, "python", "arm64")
            candidate["exe_sha256"] = "0" * 64
            with self.assertRaisesRegex(verifier.Failure, "^hermes_python_exe_digest_mismatch$"):
                hermes.check_input(verifier, root, candidate, "python", "x64")
