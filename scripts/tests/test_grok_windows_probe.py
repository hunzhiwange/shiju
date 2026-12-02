"""Unit coverage for Grok's Windows supplier and gateway checks."""

import hashlib
from contextlib import contextmanager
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
from acp_windows import grok
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in grok.SOURCES
        ]}),
        rejection(grok.NO_MODEL_SOURCE),
        rejection(grok.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


class GrokWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_use_pinned_install_and_reject_source_selection(self):
        for architecture in ("x64", "arm64"):
            with (self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True),
                  patch.object(grok, "check_install", return_value=Path("grok.exe")) as install,
                  patch.object(grok, "check_signature") as signature,
                  patch.object(grok, "check_stock_entry") as stock):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{grok.FIRST_BLOCKER}$"):
                    grok.run(context)
                artifact = install.call_args.args[2]
                target = grok.TARGETS[architecture]
                self.assertTrue(artifact["archive_url"].endswith(f"-windows-{target}.exe"))
                self.assertEqual(artifact["archive_sha256"], artifact["files"]["grok.exe"])
                stock.assert_called_once_with(context, verifier, Path("grok.exe"), ["agent", "stdio"])
                signature.assert_called_once_with(context, verifier, Path("grok.exe"))
                self.assertEqual(context.request.call_count, 3)
                for call, source in zip(context.request.call_args_list[-2:], grok.SOURCES):
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": grok.AGENT, "selection": {"source": source}},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_signature_failure_prevents_execution_of_stock_entry(self):
        context = make_context("x64", gateway_replies())
        with (patch.dict("os.environ", {}, clear=True),
              patch.object(grok, "check_install", return_value=Path("grok.exe")),
              patch.object(grok, "check_signature", side_effect=verifier.Failure("untrusted")),
              patch.object(grok, "check_stock_entry") as stock):
            with self.assertRaisesRegex(verifier.Failure, "^untrusted$"):
                grok.run(context)
        stock.assert_not_called()

    def signature_probe(self, architecture="x64", *, status="Valid", publisher="X Corp.",
                        timestamped=True, remaining=0, exit_code=0, process_architecture=None):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        powershell = root / "System32/WindowsPowerShell/v1.0/powershell.exe"
        powershell.parent.mkdir(parents=True)
        powershell.touch()
        context = make_context(architecture, [])
        context.root = context.workspace = root
        context.env = {"SystemRoot": str(root)}
        context._report = {}
        child = Mock(handle=42)
        child.wait.return_value = exit_code
        calls = []

        @contextmanager
        def native_process(command, cwd, env, log, receipt):
            calls.append((command, cwd, env))
            log.write_text(json.dumps({"status": status, "publisher": publisher,
                                       "timestamped": timestamped}), encoding="utf-8")
            try:
                yield child, None
            finally:
                receipt["remaining_processes"] = remaining

        checks = SimpleNamespace(check=verifier.check, native_process=native_process,
                                 native_architecture=Mock(return_value=process_architecture or architecture))
        return context, checks, child, calls

    def test_signature_verification_uses_system_powershell_and_literal_path(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context, checks, child, calls = self.signature_probe(architecture)
                entry = context.root / "space ' ; $name" / "grok.exe"
                grok.check_signature(context, checks, entry)
                command, cwd, env = calls[0]
                self.assertEqual(command[0], str(Path(context.env["SystemRoot"]) /
                                               "System32/WindowsPowerShell/v1.0/powershell.exe"))
                self.assertEqual(command[1:5], ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
                self.assertNotIn(str(entry), command[-1])
                self.assertIn("-LiteralPath $env:SHIJU_GROK_SIGNATURE_TARGET", command[-1])
                self.assertEqual(env["SHIJU_GROK_SIGNATURE_TARGET"], str(entry))
                self.assertNotIn("SHIJU_GROK_SIGNATURE_TARGET", context.env)
                self.assertEqual(cwd, context.workspace)
                child.wait.assert_called_once_with(timeout=60)
                self.assertEqual(context._report["grok_signature"], {
                    "status": "Valid", "publisher": "X Corp.", "timestamped": True,
                    "process": {"architecture": architecture, "remaining_processes": 0},
                })

    def test_signature_rejects_untrusted_publisher_timestamp_and_process_failures(self):
        cases = [
            ({"status": status}, "grok_signature_not_trusted")
            for status in ("NotSigned", "HashMismatch", "NotTrusted", "UnknownError")
        ] + [
            ({"publisher": "X.AI LLC"}, "grok_signature_publisher_mismatch"),
            ({"timestamped": False}, "grok_signature_timestamp_missing"),
            ({"remaining": 1}, "grok_signature_cleanup_unverified"),
            ({"exit_code": 1}, "grok_signature_verification_failed"),
        ]
        for kwargs, reason in cases:
            with self.subTest(reason=reason, kwargs=kwargs):
                context, checks, _, _ = self.signature_probe(**kwargs)
                with self.assertRaisesRegex(verifier.Failure, f"^{reason}$"):
                    grok.check_signature(context, checks, context.root / "grok.exe")
                self.assertNotIn("grok_signature", context._report)

    def test_missing_system_powershell_rejects_without_launching(self):
        context, checks, _, _ = self.signature_probe()
        Path(context.env["SystemRoot"], "System32/WindowsPowerShell/v1.0/powershell.exe").unlink()
        with patch.object(checks, "native_process") as spawn:
            with self.assertRaisesRegex(verifier.Failure, "^grok_signature_verifier_missing$"):
                grok.check_signature(context, checks, context.root / "grok.exe")
        spawn.assert_not_called()

    def test_advertising_npx_prevents_cold_install(self):
        context = make_context("x64", [
            json.dumps({"supported": True, "commands": []}),
            json.dumps({grok.AGENT: {"command": "npx", "args": []}}),
        ])
        with patch.object(grok, "install") as install:
            with self.assertRaisesRegex(verifier.Failure, "^grok_expected_cold_install$"):
                grok.check_install(context, verifier, {})
        install.assert_not_called()

    def test_model_selection_that_succeeds_is_flagged(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        context = make_context("arm64", replies)
        with self.assertRaisesRegex(verifier.Failure, "^grok_session_model_not_rejected$"):
            grok.check_model_gates(context, verifier.check)

    def test_tamper_probe_restores_image_on_unexpected_discovery(self):
        original = b"fixture"
        artifact = {"bin": "grok.exe", "args": ["agent", "stdio"], "archive_size": len(original),
                    "archive_sha256": hashlib.sha256(original).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            runtime = root / "shiju/acp-runtime/windows/grok-1.0.77-x86_64"
            entry = runtime / artifact["bin"]
            context = make_context("x64", [
                json.dumps({"supported": True, "commands": []}),
                json.dumps({grok.AGENT: {"command": "", "args": []}}),
                json.dumps({grok.AGENT: False}),
                json.dumps({grok.AGENT: {"command": str(entry), "args": artifact["args"]}}),
                json.dumps({grok.AGENT: True}),
                json.dumps({grok.AGENT: True}),
            ])
            context.root = root
            context.env = {"LOCALAPPDATA": directory}

            def first_install():
                runtime.mkdir(parents=True)
                entry.write_bytes(original)
                return {"success": True, "steps": ["发布托管运行时"]}

            responses = iter((first_install, lambda: {"success": True, "steps": []}))
            with (patch.object(verifier, "pe_architecture", return_value="x64"),
                  patch.object(grok, "install", side_effect=lambda *_: next(responses)())):
                with self.assertRaisesRegex(verifier.Failure, "^grok_tampered_entry_discovered$"):
                    grok.check_install(context, verifier, artifact)
            self.assertEqual(entry.read_bytes(), original)

    def test_candidate_rejects_same_size_tamper_and_wrong_architecture(self):
        original = b"fixture"
        candidate = {"archive_size": len(original), "archive_sha256": hashlib.sha256(original).hexdigest()}
        pe = Mock(return_value="x64")
        checks = SimpleNamespace(check=verifier.check, linked=verifier.linked,
                                 sha256=verifier.sha256, pe_architecture=pe)
        with tempfile.TemporaryDirectory() as directory:
            image = Path(directory) / "grok.exe"
            image.write_bytes(original)
            grok.check_image(checks, image, candidate, "x64")
            with self.assertRaisesRegex(verifier.Failure, "^grok_candidate_architecture_mismatch$"):
                grok.check_image(checks, image, candidate, "arm64")
            pe.reset_mock()
            image.write_bytes(b"changed")
            with self.assertRaisesRegex(verifier.Failure, "^grok_candidate_digest_mismatch$"):
                grok.check_image(checks, image, candidate, "x64")
            pe.assert_not_called()
