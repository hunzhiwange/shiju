"""Unit coverage for the Stakpak Windows probe's failure assertions."""

from contextlib import contextmanager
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
from acp_windows import stakpak
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


class StakpakProbeTests(unittest.TestCase):
    def test_arm64_requires_explicit_install_and_model_source_rejections(self):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = "arm64"
        context.query = "?directory=workspace"
        context._report = {}
        context.new_session = Mock(return_value="session")
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": [], "unavailable_reason": stakpak.NO_ARTIFACT}),
            json.dumps({stakpak.AGENT: {"command": "", "args": []}}),
            rejection(stakpak.NO_ARTIFACT),
            json.dumps({"connected": False, "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")
            ]}),
            rejection(stakpak.NO_MODEL_SOURCE),
            rejection(stakpak.NO_MODEL_SOURCE),
        ])
        with self.assertRaisesRegex(verifier.Failure, "^stakpak_arm64_native_artifact_missing$"):
            stakpak.run(context)
        self.assertEqual(context._report["stakpak"], {
            "architecture": "arm64", "install_rejected": True, "model_sources_rejected": True,
        })
        self.assertEqual(context.request.call_count, 6)
        for call, source in zip(context.request.call_args_list[-2:], ("cli_local", "session_model")):
            self.assertEqual(call.args, (
                "/session/session/acp-model-source?directory=workspace",
                {"agent": stakpak.AGENT, "selection": {"source": source}},
            ))
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_x64_restores_private_executable_when_tamper_assertion_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            config = root / "config"
            entry = (config / "acp-runtime/windows"
                     / f"stakpak-{stakpak.VERSION}-x86_64" / stakpak.ENTRY)
            original = b"fixture image"

            def gateway(route):
                if route == stakpak.DEFAULTS:
                    return json.dumps({stakpak.AGENT: {"command": str(entry), "args": ["acp"]}})
                self.assertEqual(route, stakpak.INSTALLED)
                # Simulate discovery wrongly accepting the tampered file.
                return json.dumps({stakpak.AGENT: entry.exists()})

            def install_request(url, route, token, *, method, timeout):
                self.assertEqual((url, route, token), ("gateway", stakpak.INSTALL_REPORT, "token"))
                self.assertEqual((method, timeout), ("POST", stakpak.INSTALL_TIMEOUT))
                if not entry.exists():
                    entry.parent.mkdir(parents=True)
                    entry.write_bytes(original)
                    return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                return json.dumps({"success": True, "steps": []})

            context = SimpleNamespace(
                root=root, env={"LOCALAPPDATA": temp, "VIBEWINDOW_CONFIG_DIR": str(config)},
                url="gateway", token="token", request=gateway,
            )
            artifact_checks = SimpleNamespace(
                check=verifier.check, pe_architecture=lambda _: "x64",
                linked=lambda _: False, sha256=lambda _: stakpak.ENTRY_SHA256,
                http_body=install_request,
            )
            evidence = {}
            with self.assertRaisesRegex(verifier.Failure, "^stakpak_tampered_install_discovered$"):
                stakpak.check_x64_install(context, artifact_checks, evidence)
            self.assertEqual(entry.read_bytes(), original)
            self.assertNotIn("tamper_rejected", evidence)

    def test_stock_diagnostic_requires_matching_version_and_redacts_unexpected_status(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            entry = root / stakpak.ENTRY
            request = Mock()
            context = SimpleNamespace(root=root, workspace=root, env={}, architecture="x64",
                                      request=request)
            child = SimpleNamespace(handle=1, wait=lambda timeout: 0)
            version = "0.3.87"

            @contextmanager
            def native_process(command, cwd, env, log, evidence):
                self.assertEqual(command, [str(entry), "--version"])
                self.assertEqual((cwd, env), (root, {}))
                log.write_text(f"stakpak {version}\n", encoding="utf-8")
                yield child, None
                evidence["remaining_processes"] = 0

            stock_verifier = SimpleNamespace(
                check=verifier.check, native_process=native_process, native_architecture=lambda _: "x64",
            )
            with self.assertRaisesRegex(verifier.Failure, "^stakpak_stock_version_mismatch$"):
                stakpak.check_stock_entry(context, stock_verifier, entry, {})
            request.assert_not_called()

            version = stakpak.VERSION
            evidence = {}
            request.return_value = json.dumps("fixture details")
            with self.assertRaisesRegex(verifier.Failure, "^stakpak_stock_initialize_failed$"):
                stakpak.check_stock_entry(context, stock_verifier, entry, evidence)
            request.assert_called_once_with(stakpak.DIAGNOSTIC, {
                "command": str(entry), "args": ["acp"], "env": {},
            })
            self.assertEqual(evidence["diagnostic"], "unexpected")
            self.assertEqual(evidence["version_process"]["remaining_processes"], 0)

            request.return_value = json.dumps("authentication_required")
            stakpak.check_stock_entry(context, stock_verifier, entry, evidence)
            self.assertEqual(evidence["diagnostic"], "authentication_required")
