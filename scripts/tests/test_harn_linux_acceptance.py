"""Unit coverage for the Harn candidate receipt and gateway evidence classification."""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from acp_skill_coexistence import harn_linux, harn_linux_acceptance
from verify_acp_approval import GatewayError


class HarnLinuxAcceptanceTests(unittest.TestCase):
    def test_bad_target_or_changed_launcher_patch_is_rejected_before_staging(self):
        manifest = harn_linux.ROOT / "patches/acp-model-source/harn/linux.json"
        contract = json.loads(manifest.read_text())
        for arch in ("x86_64", "aarch64"):
            for field in ("target", "launcher_patch_sha256", "unix_relay_patch_sha256",
                          "cargo_lock_sha256"):
                with self.subTest(arch=arch, field=field), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    source = root / "source"
                    source.mkdir()
                    receipt = dict(contract, target=f"{arch}-unknown-linux-gnu",
                                   engine_sha256="0" * 64)
                    receipt[field] = "unexpected"
                    (source / "build-receipt.json").write_text(json.dumps(receipt))
                    runtime = root / "runtime"
                    with (patch.object(harn_linux.platform, "system", return_value="Linux"),
                          patch.object(harn_linux.platform, "machine", return_value=arch)):
                        with self.assertRaisesRegex(AssertionError, field):
                            harn_linux.staged_runtime({}, source, runtime)
                    self.assertFalse(runtime.exists())

    def test_gateway_rejection_requires_expected_status_and_reason(self):
        context = Mock()
        for status, reason, expected in ((400, "expected reason", True),
                                         (400, "wrong reason", False),
                                         (404, "expected reason", False)):
            with self.subTest(status=status, reason=reason):
                context.request.side_effect = GatewayError(status, "/install", reason)
                harn_linux_acceptance.reject_gateway(context, "installation", "/install",
                                                    "expected reason", method="POST")
                context.rejection.assert_called_with("installation", expected)

    def test_gateway_uses_draft_selection_to_observe_unsupported_source(self):
        context = Mock(workspace=Path("/fixture"))
        support = {"model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in ("cli_local", "session_model")
        ]}
        disconnected = {"connected": False, "selected_model": None}
        with (
            patch.object(harn_linux_acceptance, "read", side_effect=[
                {"supported": False, "commands": []},
                {"harn": {"command": "", "args": []}},
                {"harn": False},
                {"id": "fixture-session"},
                support, disconnected, support, disconnected,
            ]),
            patch.object(harn_linux_acceptance, "reject_gateway") as reject,
        ):
            query = harn_linux_acceptance.check_gateway(context)
        self.assertEqual(reject.call_args_list[1:], [
            call(context, "cli_local", "/acp-model-source/harn" + query,
                 harn_linux_acceptance.UNSUPPORTED_SOURCE, {"source": "cli_local"}, method="POST"),
            call(context, "session_model", "/acp-model-source/harn" + query,
                 harn_linux_acceptance.UNSUPPORTED_SOURCE,
                 {"source": "session_model", "model": harn_linux_acceptance.MODEL_ID},
                 method="POST"),
        ])

    def test_absent_candidate_leaves_backend_phases_blocked(self):
        context = Mock(architecture="aarch64")
        context.request.return_value = "[]"
        context.cleanup_failed = False
        with tempfile.TemporaryDirectory() as directory, (
            patch.object(harn_linux_acceptance, "ROOT", Path(directory))
        ), patch.object(harn_linux_acceptance, "check_gateway", return_value="?directory=fixture"):
            result = harn_linux_acceptance.run(context)
        self.assertEqual(result["installation"], {"status": "blocked", "reason": "artifact_unavailable"})
        self.assertEqual(result["session_model"], {"status": "blocked", "reason": "source_unverified"})
        self.assertEqual(result["cleanup"], {"status": "passed"})
        context.close_gateway.assert_called_once()
