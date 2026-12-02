"""Exercise siGit's pending contract against a mocked Windows gateway."""

from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import sigit
import verify_acp_windows as verifier


def rejection(message):
    return HTTPError("http://127.0.0.1", 400, "", {}, io.BytesIO(
        json.dumps({"error": message}).encode("utf-8"),
    ))


def pe_fixture():
    image = bytearray(90)
    image[:2] = b"MZ"
    struct.pack_into("<I", image, 60, 64)
    struct.pack_into("<4sH14xHHH", image, 64, b"PE\0\0", 0xAA64, 112, 2, 0x20B)
    return image, {"version": sigit.VERSION, "size": len(image),
                   "sha256": hashlib.sha256(image).hexdigest(), "bin": "sigit.exe"}


@patch.dict(os.environ, {sigit.STOCK_ENV: ""})
class SigitWindowsProbeTests(unittest.TestCase):
    def context(self, architecture, *, installed=False, session_status="unsupported",
                install_reason=sigit.NO_ARTIFACT, metadata=None):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = architecture
        context._report = {}
        context.query = "?directory=fixture"
        context.new_session = Mock(return_value="ses_fixture")
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": [], "unavailable_reason": install_reason}),
            rejection(sigit.NO_ARTIFACT),
            json.dumps({"sigit": {"command": "", "args": []}}),
            json.dumps({"sigit": installed}),
            json.dumps({"connected": False, "model_source_capabilities": [
                {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"},
                {"source": "session_model", "status": session_status, "reason": "unsupported_cli"},
            ], **(metadata or {})}),
            rejection(sigit.NO_MODEL_SOURCE),
            rejection(sigit.NO_MODEL_SOURCE),
        ])
        return context

    @patch.dict(os.environ, {sigit.CANDIDATE_ENV: ""})
    def test_both_targets_reject_both_model_sources(self):
        for arch in ("x64", "arm64"):
            with self.subTest(architecture=arch):
                context = self.context(arch)
                with self.assertRaisesRegex(verifier.Failure, "^sigit_reviewed_windows_artifact_unavailable$"):
                    sigit.run(context)
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(
                    [call.args[1]["selection"] for call in context.request.call_args_list[-2:]],
                    [{"source": "cli_local"},
                     {"source": "session_model", "model": "sigit-fixture/sigit-windows"}],
                )
                context.new_session.assert_called_once_with()

    @patch.dict(os.environ, {sigit.CANDIDATE_ENV: ""})
    def test_unsafe_discovery_or_model_advertisement_stops_before_session(self):
        cases = [
            (self.context("x64", install_reason=None), "sigit_unreviewed_install_advertised"),
            (self.context("x64", installed=True), "sigit_unreviewed_launch_advertised"),
            (self.context("arm64", session_status="supported"), "sigit_unreviewed_model_source_advertised"),
            (self.context("arm64", metadata={"verified_platform": "Darwin arm64"}),
             "sigit_unverified_platform_metadata_advertised"),
        ]
        for context, category in cases:
            with self.subTest(category=category):
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    sigit.run(context)
                context.new_session.assert_not_called()

    def test_incorrect_candidate_size_stops_before_gateway(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "sigit.exe"
            path.write_bytes(b"not a PE image")
            context = self.context("x64")
            with patch.dict(os.environ, {sigit.CANDIDATE_ENV: str(path)}):
                with self.assertRaisesRegex(verifier.Failure, "^sigit_candidate_size_mismatch$"):
                    sigit.run(context)
            context.request.assert_not_called()

    def test_candidate_requires_digest_and_native_pe_architecture(self):
        image, candidate = pe_fixture()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "sigit.exe"
            path.write_bytes(image)
            arm64 = self.context("arm64")
            sigit.check_candidate(arm64, verifier, path, candidate)
            self.assertEqual(arm64._report["sigit_candidate"]["sha256"], candidate["sha256"])
            with self.assertRaisesRegex(verifier.Failure, "^sigit_candidate_architecture_mismatch$"):
                sigit.check_candidate(self.context("x64"), verifier, path, candidate)

            image[2] = 1
            path.write_bytes(image)
            with self.assertRaisesRegex(verifier.Failure, "^sigit_candidate_digest_mismatch$"):
                sigit.check_candidate(arm64, verifier, path, candidate)

    @patch.dict(os.environ, {sigit.CANDIDATE_ENV: "", sigit.STOCK_ENV: "1"})
    def test_stock_version_requires_explicit_local_candidate(self):
        context = self.context("arm64")
        with self.assertRaisesRegex(verifier.Failure, "^sigit_stock_input_invalid$"):
            sigit.run(context)
        context.request.assert_not_called()

    def test_stock_version_runs_private_verified_copy_and_checks_cleanup(self):
        image, candidate = pe_fixture()
        context = self.context("arm64")
        child = Mock()
        child.wait.return_value = 0
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            source = root / "source.exe"
            source.write_bytes(image)
            context.root = root / "probe"
            context.root.mkdir()
            context.workspace = root / "workspace"
            context.env = {"SystemRoot": str(root / "windows"), "HOME": str(root / "private-home")}

            @contextmanager
            def launch(command, cwd, env, log, receipt):
                self.assertEqual(command, [str(context.root / "sigit.exe"), "--version"])
                self.assertEqual(Path(command[0]).read_bytes(), bytes(image))
                self.assertEqual(cwd, context.workspace)
                self.assertEqual(env["SIGIT_CONFIG_DIR"], str(context.root / "sigit-stock-config"))
                self.assertEqual(env["PATH"], str(root / "windows" / "System32"))
                log.write_text("sigit 1.7.10\n", encoding="utf-8")
                yield child, object()
                receipt["remaining_processes"] = 0

            with patch.object(verifier, "native_process", launch), patch.object(
                verifier, "native_architecture", return_value="arm64"
            ):
                sigit.check_stock_version(context, verifier, source, candidate)
            child.wait.assert_called_once_with(timeout=20)
            self.assertEqual(context._report["sigit_stock_version"]["version"], sigit.VERSION)
