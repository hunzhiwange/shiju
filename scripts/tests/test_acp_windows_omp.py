"""Regression coverage for OMP's Windows acceptance gate."""

import io
import json
from pathlib import Path
import sys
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
        if route == omp.INSTALL:
            if method == "POST":
                raise self.rejected(omp.UNAVAILABLE)
            return json.dumps({"supported": False, "commands": [], "unavailable_reason": omp.UNAVAILABLE})
        if route == "/global/config/acp/defaults":
            return json.dumps({"omp": {"command": ""}})
        if route == "/global/config/acp/installed":
            return json.dumps({"omp": False})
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
        with patch.dict("os.environ", {}, clear=True), patch.object(
            self.context, "request", side_effect=self.response,
        ):
            with self.assertRaisesRegex(verifier.Failure, "^omp_managed_raw_exe_install_unavailable$"):
                omp.run(self.context)
        self.assertEqual(self.evidence["omp"], {
            "candidate_checked": False, "install_rejected": True,
            "rejected_sources": ["cli_local", "session_model"],
        })

    def test_accepted_selection_cannot_hide_behind_capability_gate(self):
        self.allowed_source = "session_model"
        with patch.dict("os.environ", {}, clear=True), patch.object(
            self.context, "request", side_effect=self.response,
        ):
            with self.assertRaisesRegex(verifier.Failure, "^omp_session_model_not_rejected$"):
                omp.run(self.context)
        self.assertEqual(self.evidence["omp"]["rejected_sources"], ["cli_local"])

    def test_stock_diagnostic_requires_explicit_candidate(self):
        with patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_OMP_STOCK": "1"}, clear=True), patch.object(
            self.context, "request",
        ) as request:
            with self.assertRaisesRegex(verifier.Failure, "^omp_stock_input_invalid$"):
                omp.run(self.context)
        request.assert_not_called()
