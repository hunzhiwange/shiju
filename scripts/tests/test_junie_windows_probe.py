"""Unit coverage for the Junie probe's Windows gateway assertions."""

import io
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, call
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import junie
import verify_acp_windows as verifier


def rejection(reason):
    body = io.BytesIO(json.dumps({"error": reason}).encode())
    return HTTPError("", 400, "", {}, body)


def gateway_responses():
    return [
        json.dumps({"supported": False, "commands": []}),
        json.dumps({"junie": {"command": ""}}),
        json.dumps({"junie": False}),
        rejection(junie.NO_ARTIFACT),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in junie.MODEL_SOURCES
        ]}),
        rejection(junie.NO_MODEL_SOURCE),
        rejection(junie.NO_MODEL_SOURCE),
    ]


class JunieProbeTests(unittest.TestCase):
    def setUp(self):
        self.context = verifier.Context.__new__(verifier.Context)
        self.context.query = "?directory=workspace"
        self.context.new_session = Mock(return_value="junie-fixture")

    def test_expected_rejections_still_fail_deep_acceptance(self):
        self.context.request = Mock(side_effect=gateway_responses())
        with self.assertRaisesRegex(verifier.Failure, "^junie_windows_archive_layout_unsupported$"):
            junie.run(self.context)
        route = "/session/junie-fixture/acp-model-source?directory=workspace"
        self.assertEqual(self.context.request.call_args_list[-2:], [
            call(route, {"agent": "junie", "selection": {"source": source}}, method="PUT")
            for source in junie.MODEL_SOURCES
        ])

    def test_unreviewed_launcher_in_defaults_is_reported(self):
        self.context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            json.dumps({"junie": {"command": "junie.exe", "args": ["--acp=true"]}}),
        ])
        with self.assertRaisesRegex(verifier.Failure, "^junie_unverified_launcher_exposed$"):
            junie.run(self.context)
        self.context.new_session.assert_not_called()

    def test_accepted_session_model_is_reported(self):
        responses = gateway_responses()
        responses[-1] = "{}"
        self.context.request = Mock(side_effect=responses)
        with self.assertRaisesRegex(verifier.Failure, "^junie_session_model_not_rejected$"):
            junie.run(self.context)
