import io
import json
from pathlib import Path
import sys
import unittest
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import goose


class Gateway:
    query = "?directory=fixture"

    def __init__(self, *, exposed=None, accepted=None, wrong_reason=False):
        self.exposed = exposed
        self.accepted = accepted
        self.wrong_reason = wrong_reason
        self.selections = []

    def new_session(self):
        return "goose-fixture"

    def request(self, route, body=None, method=None):
        if route == "/acp-model-source/goose":
            capabilities = [
                {"source": source, "status": "supported"} if source == self.exposed else
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in goose.SOURCES
            ]
            return json.dumps({"connected": False, "model_source_capabilities": capabilities})
        assert route == "/session/goose-fixture/acp-model-source" + self.query
        assert method == "PUT" and body["agent"] == "goose"
        source = body["selection"]["source"]
        self.selections.append(body["selection"])
        if source == self.accepted:
            return "{}"
        reason = "Model is unavailable" if self.wrong_reason else goose.NO_MODEL_SOURCE
        raise HTTPError(route, 400, "Bad Request", None,
                        io.BytesIO(json.dumps({"error": reason}).encode()))


def check(condition, category):
    if not condition:
        raise AssertionError(category)


class GooseWindowsProbeTests(unittest.TestCase):
    def test_both_source_selections_must_be_rejected(self):
        gateway = Gateway()
        goose.verify_model_gates(gateway, check)
        self.assertEqual(gateway.selections, [
            {"source": "cli_local"},
            {"source": "session_model", "model": "goose-fixture/goose-windows"},
        ])

    def test_probe_rejects_either_premature_advertisement(self):
        for source in goose.SOURCES:
            with self.subTest(source=source):
                with self.assertRaisesRegex(AssertionError, "goose_unreviewed_model_source_advertised"):
                    goose.verify_model_gates(Gateway(exposed=source), check)

    def test_probe_rejects_success_and_unrelated_bad_request(self):
        for source in goose.SOURCES:
            with self.subTest(source=source):
                with self.assertRaisesRegex(AssertionError, f"goose_{source}_selection_not_rejected"):
                    goose.verify_model_gates(Gateway(accepted=source), check)
        with self.assertRaisesRegex(AssertionError, "goose_cli_local_selection_not_rejected"):
            goose.verify_model_gates(Gateway(wrong_reason=True), check)
