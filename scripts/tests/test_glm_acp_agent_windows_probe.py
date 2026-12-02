"""Unit checks for GLM Windows discovery and compatibility pins."""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import glm_acp_agent as glm
import verify_acp_windows as verifier


class GlmWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_share_the_fixed_javascript_entry(self):
        with patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_GLM_ARCHIVE": ""}):
            x64 = Mock(architecture="x64", _report={})
            arm64 = Mock(architecture="arm64", _report={})
            self.assertEqual(glm.load_identity(x64, verifier), glm.load_identity(arm64, verifier))
            self.assertEqual(x64._report, arm64._report)

    def test_cold_discovery_requires_both_sources_to_be_unsupported(self):
        context = Mock()
        context.request.side_effect = map(json.dumps, (
            {glm.AGENT: {"command": "", "args": []}},
            {glm.AGENT: False},
            {"model_source_capabilities": [
                {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"},
                {"source": "session_model", "status": "supported"},
            ]},
        ))
        with self.assertRaisesRegex(verifier.Failure, "^glm_model_source_capabilities_mismatch$"):
            glm.discovery(context, verifier.check)

    def test_reviewed_discovery_rejects_npm_arguments(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory).resolve() / "index.js"
            entry.touch()
            context = Mock()
            context.request.side_effect = map(json.dumps, (
                {glm.AGENT: {"command": str(entry), "args": ["-y", "glm-acp-agent@1.17.1"]}},
                {glm.AGENT: True},
            ))
            with self.assertRaisesRegex(verifier.Failure, "^glm_install_discovery_mismatch$"):
                glm.discovery(context, verifier.check, entry)
