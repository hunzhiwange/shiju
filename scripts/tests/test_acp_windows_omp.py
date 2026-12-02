"""Regression coverage for OMP's Windows acceptance gate."""

import io
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_windows as verifier
from acp_windows import omp


class GatewayGateTests(unittest.TestCase):
    def setUp(self):
        self.evidence = {}
        self.context = verifier.Context(
            agent=omp.AGENT, model="loopback", architecture="x64", root=Path("."),
            workspace=Path("."), env={}, credential_ref=None, report=self.evidence,
        )

    @staticmethod
    def rejected(reason):
        return HTTPError(None, 400, None, None, io.BytesIO(json.dumps({"error": reason}).encode()))

    def response(self, route, body=None, method=None):
        if route == "/acp-model-source/omp":
            return json.dumps({"connected": False, "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in omp.SOURCES
            ]})
        if route == "/session" + self.context.query:
            return json.dumps({"id": "fixture"})
        if route == "/session/fixture/acp-model-source" + self.context.query and method == "PUT":
            self.assertEqual(body["agent"], "omp")
            if body["selection"]["source"] == self.allowed_source:
                return "{}"
            raise self.rejected(omp.NO_MODEL_SOURCE)
        self.fail(f"Unexpected gateway request: {method} {route}")

    def test_rejections_do_not_satisfy_deep_acceptance(self):
        self.allowed_source = None
        with patch.dict("os.environ", {}, clear=True), patch.object(omp, "check_install"), patch.object(
            self.context, "request", side_effect=self.response,
        ):
            with self.assertRaisesRegex(verifier.Failure, "^omp_reviewed_windows_isolation_missing$"):
                omp.run(self.context)
        self.assertEqual(self.evidence["omp"]["rejected_sources"], ["cli_local", "session_model"])

    def test_accepted_selection_cannot_hide_behind_capability_gate(self):
        self.allowed_source = "session_model"
        with patch.dict("os.environ", {}, clear=True), patch.object(omp, "check_install"), patch.object(
            self.context, "request", side_effect=self.response,
        ):
            with self.assertRaisesRegex(verifier.Failure, "^omp_session_model_not_rejected$"):
                omp.run(self.context)
        self.assertEqual(self.evidence["omp"]["rejected_sources"], ["cli_local"])

    def test_refuses_invalid_stock_switch_before_installation(self):
        with patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_OMP_STOCK": "0"}, clear=True), patch.object(
            self.context, "request",
        ) as request:
            with self.assertRaisesRegex(verifier.Failure, "^omp_stock_input_invalid$"):
                omp.run(self.context)
        request.assert_not_called()

    def test_installation_restores_tampered_private_fixture(self):
        root = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.context.root = root
        self.context.env["VIBEWINDOW_CONFIG_DIR"] = str(root / "config")
        runtime = root / "config" / "acp-runtime" / "windows" / "omp-18.22.0-x86_64"
        entry = runtime / "omp.exe"
        original = b"PE fixture"

        def installed():
            return entry.is_file() and entry.read_bytes() == original

        def request(route):
            if route == omp.INSTALL:
                return json.dumps({"supported": True, "commands": []})
            if route == omp.DEFAULTS:
                spec = {"command": str(entry), "args": ["acp"]} if installed() else {"command": ""}
                return json.dumps({"omp": spec})
            if route == omp.INSTALLED:
                return json.dumps({"omp": installed()})
            self.fail(f"Unexpected gateway route: {route}")

        def install(url, route, token, *, method, timeout):
            self.assertEqual((route, method), (omp.INSTALL + "?report=true", "POST"))
            if installed():
                return json.dumps({"success": True, "steps": []})
            if entry.exists():
                return json.dumps({"success": False, "message": "Windows ACP artifact checksum mismatch"})
            runtime.mkdir(parents=True)
            entry.write_bytes(original)
            return json.dumps({"success": True, "steps": ["发布托管运行时"]})

        evidence = {}
        with patch.object(self.context, "request", side_effect=request), patch.object(
            verifier, "http_body", side_effect=install,
        ), patch.object(omp, "check_candidate") as identity:
            target = {"bin": "omp.exe", "args": ["acp"]}
            self.assertEqual(omp.check_install(self.context, verifier, target, "x86_64", evidence), entry)
            identity.assert_called_once_with(verifier, entry, target, "x64")
        self.assertEqual(evidence, {"cold_install": True, "idempotent": True, "tamper_rejected": True})
        self.assertEqual(entry.read_bytes(), original)
