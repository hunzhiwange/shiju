"""Cover the Droid Windows gate and restoration of the tamper fixture."""

import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import droid
import verify_acp_windows as verifier


def rejected_selection():
    body = io.BytesIO(json.dumps({"error": droid.NO_MODEL_SOURCE}).encode())
    return HTTPError("", 400, "", {}, body)


def model_options():
    return json.dumps({"connected": False, "model_source_capabilities": [
        {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
        for source in droid.SOURCES
    ]})


def discovery_replies(entry=None):
    spec = {"command": "", "args": []}
    if entry is not None:
        spec = {"command": str(entry), "args": droid.ARGS}
    return [json.dumps({droid.AGENT: spec}), json.dumps({droid.AGENT: entry is not None})]


class DroidWindowsProbeTests(unittest.TestCase):
    def test_model_gates_check_both_sources(self):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = [model_options(), rejected_selection(), rejected_selection()]

        droid.verify_sources(context, verifier.check)

        self.assertEqual(context.request.call_count, 3)
        for call, source in zip(context.request.call_args_list[1:], droid.SOURCES):
            self.assertEqual(call.args, (
                "/session/fixture/acp-model-source?directory=workspace",
                {"agent": "droid", "selection": {"source": source}},
            ))
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_advertised_or_accepted_unreviewed_source(self):
        context = Mock(query="?directory=workspace")
        advertised = json.loads(model_options())
        advertised["model_source_capabilities"][0] = {"source": "cli_local", "status": "supported"}
        context.request.side_effect = [json.dumps(advertised)]
        with self.assertRaisesRegex(verifier.Failure, "^droid_unreviewed_model_source_advertised$"):
            droid.verify_sources(context, verifier.check)

        context.request.side_effect = [model_options(), rejected_selection(), "{}"]
        with self.assertRaisesRegex(verifier.Failure, "^droid_session_model_selection_not_rejected$"):
            droid.verify_sources(context, verifier.check)

    def test_tampered_entry_is_rejected_and_restored_even_on_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory).resolve() / "droid.exe"
            original = b"droid image"
            entry.write_bytes(original)
            for reject in (True, False):
                with self.subTest(reject=reject):
                    context = Mock()
                    context.request.side_effect = discovery_replies() + discovery_replies(entry)

                    def install():
                        self.assertEqual(entry.read_bytes(), original[:-1] + b"d")
                        return {"success": not reject,
                                "message": "Windows ACP artifact checksum mismatch"}

                    if reject:
                        droid.verify_tamper_rejection(context, verifier.check, entry, install)
                        self.assertEqual(context.request.call_count, 4)
                    else:
                        with self.assertRaisesRegex(
                            verifier.Failure, "^droid_tampered_install_not_rejected$",
                        ):
                            droid.verify_tamper_rejection(context, verifier.check, entry, install)
                    self.assertEqual(entry.read_bytes(), original)

    def test_defaults_must_hide_unverified_entry(self):
        context = Mock()
        context.request.side_effect = [
            json.dumps({"droid": {"command": "droid.exe", "args": droid.ARGS}}),
            json.dumps({"droid": False}),
        ]
        with self.assertRaisesRegex(verifier.Failure, "^droid_unverified_entry_discovered$"):
            droid.discovery(context, verifier.check)
