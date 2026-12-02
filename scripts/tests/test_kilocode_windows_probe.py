"""Cover the Windows Kilo Code probe's release and model-source assertions."""

import io
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import kilocode
import verify_acp_windows as verifier


def model_source_context(
    *,
    rejected=True,
    advertise_managed=False,
    saved_source="cli_local",
    rejection_message="当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体",
):
    context = verifier.Context.__new__(verifier.Context)
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    managed = {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"}
    if advertise_managed:
        managed = {"source": "session_model", "status": "supported"}
    rejection = HTTPError("", 400, "", {}, io.BytesIO(json.dumps({
        "error": rejection_message,
    }).encode()))
    context.request = Mock(side_effect=[
        json.dumps({"model_source_capabilities": [
            {"source": "cli_local", "status": "supported"}, managed,
        ]}),
        json.dumps({"selected_model": {"source": "cli_local"}}),
        rejection if rejected else "{}",
        json.dumps({"acp_model_source": saved_source, "selected_model": {"source": saved_source}}),
    ])
    return context


class KilocodeWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_pin_distinct_original_entrypoints_and_sidecars(self):
        x64, arm64 = (kilocode.release_contract(verifier, arch) for arch in ("x64", "arm64"))
        self.assertEqual(set(x64["files"]), set(arm64["files"]))
        self.assertNotEqual(x64["files"][kilocode.ENTRY], arm64["files"][kilocode.ENTRY])
        self.assertEqual(len(x64["files"]), 408)

    def test_installed_native_selection_and_managed_rejection_are_both_required(self):
        context = model_source_context()
        kilocode.verify_model_sources(context, verifier.check)
        route = "/session/fixture/acp-model-source" + context.query
        for source in ("cli_local", "session_model"):
            context.request.assert_any_call(
                route, {"agent": "kilocode", "selection": {"source": source}}, method="PUT",
            )
        context.request.assert_called_with("/session/fixture/acp-options" + context.query)

    def test_advertised_managed_model_fails_before_selection(self):
        context = model_source_context(advertise_managed=True)
        with self.assertRaisesRegex(verifier.Failure, "^kilocode_model_source_gate_mismatch$"):
            kilocode.verify_model_sources(context, verifier.check)
        context.new_session.assert_not_called()

    def test_hidden_managed_source_must_still_reject_selection(self):
        context = model_source_context(rejected=False)
        with self.assertRaisesRegex(verifier.Failure, "^kilocode_session_model_not_rejected$"):
            kilocode.verify_model_sources(context, verifier.check)

    def test_unrelated_selection_error_does_not_satisfy_model_source_gate(self):
        context = model_source_context(rejection_message="Unknown ACP agent")
        with self.assertRaisesRegex(verifier.Failure, "^kilocode_session_model_wrong_rejection$"):
            kilocode.verify_model_sources(context, verifier.check)

    def test_rejected_managed_selection_must_preserve_local_selection(self):
        context = model_source_context(saved_source="session_model")
        with self.assertRaisesRegex(
            verifier.Failure, "^kilocode_cli_local_selection_changed_after_rejection$",
        ):
            kilocode.verify_model_sources(context, verifier.check)

    def test_initialize_and_install_do_not_count_as_deep_support(self):
        context = model_source_context()
        context.architecture = "x64"
        entry = Path("kilo.exe")
        with patch.object(kilocode, "verify_install", return_value=entry), patch.object(
            kilocode, "verify_stock_entry",
        ) as verify_stock:
            with self.assertRaisesRegex(verifier.Failure, f"^{kilocode.DEEP_BLOCKER}$"):
                kilocode.run(context)
            verify_stock.assert_called_once_with(context, verifier, entry)
