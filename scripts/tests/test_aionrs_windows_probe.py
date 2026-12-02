"""Unit coverage for the AionRS Windows gateway negative baseline."""

import io
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, call
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import aionrs
from verify_acp_windows import Context, Failure


class AionrsProbeTests(unittest.TestCase):
    def context(self, *, advertised=False, install_status=400,
                install_reason=aionrs.NO_ARTIFACT, diagnostic_reason=aionrs.NO_ARTIFACT,
                command="", installed=False, cli_local="unsupported"):
        context = Context.__new__(Context)
        rejection = HTTPError(aionrs.INSTALL, install_status, "", {}, io.BytesIO(
            json.dumps({"error": install_reason}).encode("utf-8"),
        ))
        context.request = Mock(side_effect=[
            json.dumps({"supported": advertised, "commands": [],
                        "unavailable_reason": diagnostic_reason}),
            rejection,
            json.dumps({aionrs.AGENT: {"command": command, "args": []}}),
            json.dumps({aionrs.AGENT: installed}),
            json.dumps({"model_source_capabilities": [
                {"source": "cli_local", "status": cli_local, "reason": "unsupported_cli"},
                {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"},
            ]}),
        ])
        return context

    def test_expected_gates_still_fail_deep_acceptance(self):
        context = self.context()
        with self.assertRaisesRegex(Failure, "^aionrs_reviewed_windows_artifacts_missing$"):
            aionrs.run(context)
        self.assertEqual(context.request.call_args_list, [
            call(aionrs.INSTALL),
            call(aionrs.INSTALL, method="POST"),
            call(aionrs.DEFAULTS),
            call(aionrs.INSTALLED),
            call(aionrs.MODEL_SOURCE),
        ])

    def test_advertised_install_fails_before_post(self):
        context = self.context(advertised=True)
        with self.assertRaisesRegex(Failure, "^aionrs_unreviewed_install_advertised$"):
            aionrs.run(context)
        context.request.assert_called_once_with(aionrs.INSTALL)

    def test_other_install_errors_do_not_count_as_architecture_rejection(self):
        with self.assertRaisesRegex(Failure, "^aionrs_install_rejection_status$"):
            aionrs.run(self.context(install_status=403))
        with self.assertRaisesRegex(Failure, "^aionrs_install_rejection_reason$"):
            aionrs.run(self.context(install_reason="安装失败"))

    def test_install_diagnostic_reports_the_artifact_gate(self):
        context = self.context(diagnostic_reason=None)
        with self.assertRaisesRegex(Failure, "^aionrs_install_diagnostic_reason$"):
            aionrs.run(context)
        context.request.assert_called_once_with(aionrs.INSTALL)

    def test_default_command_does_not_fall_back_to_path(self):
        with self.assertRaisesRegex(Failure, "^aionrs_unreviewed_launch_advertised$"):
            aionrs.run(self.context(command="aionrs-acp"))

    def test_install_discovery_does_not_mark_pending_artifact_installed(self):
        with self.assertRaisesRegex(Failure, "^aionrs_unreviewed_install_discovered$"):
            aionrs.run(self.context(installed=True))

    def test_unreviewed_cli_local_fails(self):
        with self.assertRaisesRegex(Failure, "^aionrs_unreviewed_model_source_advertised$"):
            aionrs.run(self.context(cli_local="supported"))
