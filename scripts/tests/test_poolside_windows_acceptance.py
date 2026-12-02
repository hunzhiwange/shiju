"""Unit coverage for the Poolside Windows diagnostic and gateway gates."""

from contextlib import contextmanager
from io import BytesIO
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import poolside
import verify_acp_windows as verifier


class PoolsideWindowsTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = {}
        self.context = verifier.Context(
            agent="poolside", model="loopback", architecture="x64", root=root, workspace=root,
            env={"SystemRoot": str(root / "Windows")}, credential_ref=None, report=self.report,
        )

    def test_stock_launch_requires_an_explicit_archive(self):
        with patch.dict(poolside.os.environ, {"SHIJU_ACP_WINDOWS_POOLSIDE_STOCK": "1"}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "poolside_stock_input_invalid"):
                poolside.run(self.context)

    def test_stock_diagnostic_checks_version_and_only_requests_initialize(self):
        entry = self.context.root / "pool-windows-amd64.exe"
        child = Mock()
        child.wait.return_value = 0

        @contextmanager
        def native_process(command, cwd, env, log, receipt):
            self.assertEqual(command, [str(entry), "--version"])
            self.assertEqual(cwd, self.context.workspace)
            self.assertTrue(Path(env["XDG_CONFIG_HOME"]).is_relative_to(self.context.root))
            log.write_text(poolside.VERSION, encoding="utf-8")
            yield child, object()
            receipt["remaining_processes"] = 0

        with (
            patch.object(verifier, "native_process", native_process),
            patch.object(verifier, "native_architecture", return_value="x64"),
            patch.object(self.context, "request", return_value='"authentication_required"') as request,
        ):
            poolside.check_stock_entry(self.context, verifier, entry)

        request.assert_called_once_with(poolside.STOCK_DIAGNOSTIC, {
            "command": str(entry), "args": ["acp", "--sandbox", "required"],
            "env": {
                "XDG_CONFIG_HOME": str(self.context.root / "poolside-stock-config"),
                "PATH": str(Path(self.context.env["SystemRoot"]) / "System32"),
            },
        })
        self.assertEqual(self.report["poolside_stock"]["initialize"], "authentication_required")
        self.assertEqual(self.report["poolside_stock"]["version"], poolside.VERSION)

    def test_closed_sources_must_not_publish_historical_verification_metadata(self):
        def request(route, body=None, method=None):
            if route == poolside.INSTALL:
                if method == "POST":
                    payload = json.dumps({"error": poolside.UNAVAILABLE}).encode()
                    raise HTTPError(route, 400, "unavailable", {}, BytesIO(payload))
                return json.dumps({"supported": False, "commands": [],
                                   "unavailable_reason": poolside.UNAVAILABLE})
            if route == "/global/config/acp/defaults":
                return '{"poolside": {"command": ""}}'
            if route == "/global/config/acp/installed":
                return '{"poolside": false}'
            self.assertEqual(route, "/acp-model-source/poolside")
            return json.dumps({
                "connected": False, "verified_platform": "Darwin arm64",
                "model_source_capabilities": [
                    {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                    for source in ("cli_local", "session_model")
                ],
            })

        with patch.dict(poolside.os.environ, clear=True), patch.object(self.context, "request", request):
            with self.assertRaisesRegex(verifier.Failure, "poolside_unverified_platform_metadata"):
                poolside.run(self.context)
