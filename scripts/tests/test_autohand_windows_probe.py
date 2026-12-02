"""Exercise AutoHand's Windows probe without a gateway or vendor executable."""

import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import autohand
import verify_acp_windows as verifier


def context_with_sources(*, rejected=True, cli_local_confirmed=True):
    context = verifier.Context.__new__(verifier.Context)
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    rejection = HTTPError("", 400, "", {}, io.BytesIO(json.dumps({
        "error": autohand.NO_MODEL_SOURCE,
    }).encode()))
    context.request = Mock(side_effect=[
        json.dumps({"model_source_capabilities": [
            {"source": "cli_local", "status": "supported"},
            {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"},
        ]}),
        json.dumps({"selected_model": {"source": "cli_local"} if cli_local_confirmed else None}),
        rejection if rejected else "{}",
    ])
    return context


class AutoHandWindowsProbeTests(unittest.TestCase):
    def test_install_rejects_tampering_and_restores_entry_on_both_architectures(self):
        image = b"native fixture"
        for architecture, target in (("x64", "x86_64"), ("arm64", "aarch64")):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as directory:
                context = verifier.Context.__new__(verifier.Context)
                context.architecture = architecture
                context.root = Path(directory).resolve()
                context.env = {"LOCALAPPDATA": str(context.root)}
                context._report = {}
                entry = (context.root / "shiju/acp-runtime/windows"
                         / f"autohand-{autohand.VERSION}-{target}" / "autohand.exe")

                def request(route, method=None):
                    if route == autohand.INSTALL:
                        return json.dumps({"supported": True, "commands": []})
                    if route == autohand.DEFAULTS:
                        return json.dumps({"autohand": {
                            "command": str(entry) if entry.exists() else "",
                            "args": ["--acp"] if entry.exists() else [],
                            "env": autohand.OPTIONAL_INSTALL_ENV,
                        }})
                    if route == autohand.INSTALLED:
                        return json.dumps({"autohand": entry.read_bytes() == image})
                    self.assertEqual((route, method), (autohand.INSTALL_REPORT, "POST"))
                    if not entry.exists():
                        entry.parent.mkdir(parents=True)
                        entry.write_bytes(image)
                        return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                    if entry.read_bytes() == image:
                        return json.dumps({"success": True, "steps": []})
                    return json.dumps({
                        "success": False, "message": "Windows ACP artifact checksum mismatch",
                    })

                contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                                 / "windows/autohand.json")
                contract = json.loads(contract_path.read_text(encoding="utf-8"))[target]
                digest = contract["files"]["autohand.exe"]
                context.request = Mock(side_effect=request)
                with (patch.object(verifier, "pe_architecture", return_value=architecture),
                      patch.object(verifier, "sha256", return_value=digest)):
                    autohand.verify_install(context, verifier)
                self.assertEqual(entry.read_bytes(), image)
                self.assertEqual(context._report["autohand_install"]["entry_sha256"], digest)
                self.assertEqual(context.request.call_count, 9)

    def test_install_and_local_selection_do_not_pass_deep_acceptance(self):
        context = context_with_sources()
        with (
            patch.object(autohand, "verify_install") as install,
            self.assertRaisesRegex(
                verifier.Failure, "^autohand_windows_reviewed_session_model_unavailable$",
            ),
        ):
            autohand.run(context)
        install.assert_called_once_with(context, verifier)
        route = "/session/fixture/acp-model-source" + context.query
        for source in ("cli_local", "session_model"):
            context.request.assert_any_call(
                route, {"agent": "autohand", "selection": {"source": source}},
                method="PUT",
            )

    def test_unconfirmed_cli_local_selection_stops_before_session_model(self):
        context = context_with_sources(cli_local_confirmed=False)
        with self.assertRaisesRegex(verifier.Failure, "^autohand_cli_local_selection_not_confirmed$"):
            autohand.verify_sources(context, verifier.check)
        self.assertEqual(context.request.call_count, 2)

    def test_hidden_session_model_still_rejects_direct_selection(self):
        context = context_with_sources(rejected=False)
        with self.assertRaisesRegex(verifier.Failure, "^autohand_session_model_not_rejected$"):
            autohand.verify_sources(context, verifier.check)
