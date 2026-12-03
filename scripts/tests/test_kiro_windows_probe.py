"""Exercise Kiro's pending gateway contract and artifact checks."""

from contextlib import contextmanager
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
from acp_windows import kiro
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": [], "unavailable_reason": kiro.NO_ARTIFACT}),
        rejection(kiro.NO_ARTIFACT),
        json.dumps({"kiro": {"command": "", "args": []}}),
        json.dumps({"kiro": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in kiro.SOURCES
        ]}),
        rejection(kiro.NO_MODEL_SOURCE),
        rejection(kiro.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context._report = {}
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


class KiroWindowsProbeTests(unittest.TestCase):
    def test_both_gate_paths_and_architecture_specific_blockers(self):
        for architecture, blocker in kiro.BLOCKERS.items():
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                context = make_context(architecture, replies[4:] if architecture == "x64" else replies)
                with patch.object(kiro, "check_install") as install, self.assertRaisesRegex(verifier.Failure, f"^{blocker}$"):
                    kiro.run(context)
                self.assertEqual(install.call_count, int(architecture == "x64"))
                report = context._report["kiro_candidate"]
                self.assertIs(report["fixed_release_available"], architecture == "x64")
                self.assertFalse(report["msi_checked"])
                self.assertFalse(report["entry_checked"])
                self.assertEqual(context.request.call_count, 3 if architecture == "x64" else 7)
                if architecture == "arm64":
                    self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for source, request in zip(kiro.SOURCES, context.request.call_args_list[-2:]):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "kiro-fixture/kiro-windows"
                    self.assertEqual(
                        request.args,
                        ("/session/fixture/acp-model-source?directory=workspace",
                         {"agent": "kiro", "selection": selection}),
                    )
                    self.assertEqual(request.kwargs, {"method": "PUT"})

    def test_rejects_fallback_or_inexact_denial(self):
        cases = [
            (0, '{"supported":false,"commands":[]}', "kiro_install_capability_reason_mismatch"),
            (1, rejection("another installer error"), "kiro_install_not_rejected"),
            (2, '{"kiro":{"command":"kiro-cli","args":["acp"]}}',
             "kiro_unreviewed_launch_advertised"),
            (3, '{"kiro":true}', "kiro_unreviewed_launch_advertised"),
            (6, rejection("provider is unavailable"), "kiro_session_model_not_rejected"),
        ]
        for index, reply, category in cases:
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[index] = reply
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    kiro.run(make_context("arm64", replies))

    def test_x64_install_does_not_enable_either_model_source(self):
        replies = gateway_replies()[4:]
        replies[-1] = rejection("unexpected fallback")
        with patch.dict("os.environ", {}, clear=True), patch.object(kiro, "check_install"):
            with self.assertRaisesRegex(verifier.Failure, "^kiro_session_model_not_rejected$"):
                kiro.run(make_context("x64", replies))

    def test_x64_probe_cold_install_idempotence_and_tamper_restore(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            config = root / "config"
            runtime = config / "acp-runtime/windows/kiro-3.0.0-x86_64"
            entry = runtime / "kiro-cli.exe"
            data = b"fixed-fixture-PE"
            contract = {"bin": "kiro-cli.exe", "msi": {"file_size": len(data)},
                        "files": {"kiro-cli.exe": hashlib.sha256(data).hexdigest()}}
            identity = root / "crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json"
            identity.parent.mkdir(parents=True)
            identity.write_text(json.dumps({"x86_64": contract}))
            calls = []

            def request(route):
                if route == kiro.INSTALL:
                    return json.dumps({"supported": True, "commands": []})
                if route.endswith("/defaults"):
                    return json.dumps({"kiro": {"command": str(entry) if entry.exists() else "",
                                                "args": kiro.STOCK_ARGS if entry.exists() else []}})
                return json.dumps({"kiro": entry.exists() and entry.read_bytes() == data})

            def install(url, route, token, **kwargs):
                calls.append((url, route, token, kwargs))
                if not runtime.exists():
                    runtime.mkdir(parents=True)
                    entry.write_bytes(data)
                    result = {"success": True, "steps": ["发布托管运行时"]}
                elif entry.read_bytes() == data:
                    result = {"success": True, "steps": []}
                else:
                    result = {"success": False, "message": "Windows ACP artifact checksum mismatch"}
                return json.dumps(result)

            context = SimpleNamespace(root=root, env={"VIBEWINDOW_CONFIG_DIR": str(config)},
                                      url="http://fixture", token="fixture", request=request, _report={})
            stock_verifier = SimpleNamespace(ROOT=root, check=verifier.check, linked=verifier.linked,
                                             pe_architecture=lambda _: "x64", http_body=install)
            kiro.check_install(context, stock_verifier)
            self.assertEqual(entry.read_bytes(), data)
            self.assertEqual(len(calls), 3)
            self.assertTrue(all(call[1] == kiro.INSTALL + "?report=true" and call[3] == {
                "method": "POST", "timeout": 600} for call in calls))
            self.assertTrue(context._report["kiro_install"]["tamper_rejected"])

    def test_arm64_cannot_use_x64_diagnostic_input(self):
        context = make_context("arm64", [])
        with patch.dict("os.environ", {kiro.INSTALLER_ENV: "unused.msi"}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^kiro_arm64_candidate_not_pinned$"):
                kiro.run(context)
        context.request.assert_not_called()

    def test_stock_diagnostic_requires_explicit_executable_input(self):
        context = make_context("x64", [])
        with patch.dict("os.environ", {kiro.STOCK_ENV: "1"}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^kiro_stock_input_invalid$"):
                kiro.run(context)
        context.request.assert_not_called()

    def test_candidate_size_and_digest_must_both_match(self):
        data = b"pinned-fixture"
        expected = {"size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "kiro-cli.exe"
            path.write_bytes(data)
            kiro.verify_file(verifier, path, expected, "entry")
            path.write_bytes(data[:-1])
            with self.assertRaisesRegex(verifier.Failure, "^kiro_entry_size_mismatch$"):
                kiro.verify_file(verifier, path, expected, "entry")
            path.write_bytes(data[:-1] + b"X")
            with self.assertRaisesRegex(verifier.Failure, "^kiro_entry_digest_mismatch$"):
                kiro.verify_file(verifier, path, expected, "entry")

    def test_stock_version_and_initialize_use_verified_private_copy(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = Path(directory).resolve()
            root = fixture / "private"
            root.mkdir()
            image = fixture / "kiro-cli.exe"
            data = b"fixed executable"
            image.write_bytes(data)
            expected = {
                "name": image.name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest(),
            }
            entry = root / "Kiro stock" / image.name
            windows = fixture / "Windows"
            overrides = {
                "KIRO_HOME": str(entry.parent / "home"),
                "KIRO_RUNTIME_DIR": str(entry.parent / "runtime"),
                "KIRO_NO_AUTO_UPDATE": "1",
                "PATH": str(windows / "System32"),
            }
            context = SimpleNamespace(
                root=root, workspace=root, architecture="x64",
                env={"SystemRoot": str(windows), "PATH": "unexpected-path"},
                request=Mock(return_value=json.dumps("authentication_required")),
            )
            child = SimpleNamespace(handle=1, wait=Mock(return_value=0))

            @contextmanager
            def native_process(command, cwd, env, log, evidence):
                self.assertEqual(command, [str(entry), "--version"])
                self.assertEqual(entry.read_bytes(), data)
                self.assertEqual(cwd, root)
                self.assertEqual(env, {"SystemRoot": str(windows), **overrides})
                log.write_text("kiro-cli 3.0.0\n", encoding="utf-8")
                yield child, None
                evidence["remaining_processes"] = 0

            stock_verifier = SimpleNamespace(
                check=verifier.check, linked=verifier.linked, pe_architecture=lambda _: "x64",
                native_process=native_process, native_architecture=lambda _: "x64",
            )
            receipt = {}
            kiro.check_stock_entry(context, stock_verifier, image, expected, receipt)
            child.wait.assert_called_once_with(timeout=20)
            context.request.assert_called_once_with(kiro.STOCK_DIAGNOSTIC, {
                "command": str(entry), "args": kiro.STOCK_ARGS, "env": overrides,
            })
            self.assertEqual(receipt, {"stock": {
                "version_process": {"architecture": "x64", "remaining_processes": 0},
                "initialize": "authentication_required",
            }})

    def test_stock_copy_digest_mismatch_never_starts_candidate(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            image = root / "kiro-cli.exe"
            image.write_bytes(b"changed")
            expected = {
                "name": image.name, "size": 7, "sha256": hashlib.sha256(b"correct").hexdigest(),
            }
            context = SimpleNamespace(root=root, request=Mock())
            stock_verifier = SimpleNamespace(
                check=verifier.check, linked=verifier.linked, native_process=Mock(),
            )
            with self.assertRaisesRegex(verifier.Failure, "^kiro_stock_entry_digest_mismatch$"):
                kiro.check_stock_entry(context, stock_verifier, image, expected, {})
            stock_verifier.native_process.assert_not_called()
            context.request.assert_not_called()
