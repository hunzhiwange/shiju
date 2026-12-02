"""Check MiMo's Windows probe assertions without starting the gateway."""

import io
import json
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import mimo_code
import verify_acp_windows as verifier


def unsupported_options():
    return {
        "connected": False,
        "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in mimo_code.SOURCES
        ],
    }


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


class MiMoWindowsProbeTests(unittest.TestCase):
    def test_requires_both_unsupported_sources_and_no_foreign_evidence(self):
        options = unsupported_options()
        context = SimpleNamespace(request=Mock(return_value=json.dumps(options)))
        mimo_code.check_sources(context, verifier.check)

        options["verified_platform"] = "Darwin arm64"
        context.request.return_value = json.dumps(options)
        with self.assertRaisesRegex(verifier.Failure, "^mimo_unverified_windows_model_metadata$"):
            mimo_code.check_sources(context, verifier.check)

        options.pop("verified_platform")
        options["model_source_capabilities"][1] = {"source": "session_model", "status": "supported"}
        context.request.return_value = json.dumps(options)
        with self.assertRaisesRegex(verifier.Failure, "^mimo_unreviewed_model_source_advertised$"):
            mimo_code.check_sources(context, verifier.check)

    def test_rejects_actual_selection_for_both_sources(self):
        context = SimpleNamespace(
            new_session=Mock(return_value="fixture"),
            query="?directory=workspace",
            request=Mock(side_effect=[rejection(mimo_code.NO_MODEL_SOURCE) for _ in mimo_code.SOURCES]),
        )
        mimo_code.check_source_rejections(context, verifier.check)
        self.assertEqual(context.request.call_args_list, [
            call("/session/fixture/acp-model-source?directory=workspace",
                 {"agent": "mimo-code", "selection": {"source": source}}, method="PUT")
            for source in mimo_code.SOURCES
        ])

    def test_does_not_count_an_unrelated_gateway_rejection(self):
        context = SimpleNamespace(
            new_session=lambda: "fixture",
            query="?directory=workspace",
            request=Mock(side_effect=rejection("Unknown ACP agent")),
        )
        with self.assertRaisesRegex(verifier.Failure, "^mimo_cli_local_selection_not_rejected$"):
            mimo_code.check_source_rejections(context, verifier.check)

    def test_probe_uses_owning_verifier_failure_class(self):
        run, _ = verifier.load_probe("mimo-code")
        class MainFailure(verifier.Failure):
            pass

        def main_check(condition, category):
            if not condition:
                raise MainFailure(category)

        module = "mimo_probe_main_fixture"
        context = type("Context", (), {"__module__": module})()
        context.model = "real"
        context._report = {}
        with patch.dict(sys.modules, {module: SimpleNamespace(check=main_check)}):
            with self.assertRaisesRegex(MainFailure, "^mimo_native_model_route_unavailable$"):
                run(context)
