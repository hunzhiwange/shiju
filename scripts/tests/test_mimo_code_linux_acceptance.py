"""Unit tests for the MiMo candidate approval and pinned patch contract."""
import hashlib
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import mimo_code as mimo
from acp_skill_coexistence.mimo_code_linux_acceptance import ASSETS, approval_matches


class MiMoLinuxAcceptanceTests(unittest.TestCase):
    def test_patches_match_the_candidate_receipt(self):
        manifest = json.loads((ASSETS / "linux.json").read_text())
        for name, field in (("stdio-only.patch", "patch_sha256"),
                            ("linux-mcp-approval.patch", "linux_patch_sha256")):
            self.assertEqual(hashlib.sha256((ASSETS / name).read_bytes()).hexdigest(), manifest[field])
        self.assertEqual(set(manifest["targets"]), {"x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"})
        self.assertEqual(len({item["upstream_entry_sha256"] for item in manifest["targets"].values()}), 2)

    def test_approval_binds_tool_arguments_and_original_call_id(self):
        pending = ("mcp", mimo.MCP_TOOL, {"label": "original"}, "call_1")
        call = {"title": mimo.MCP_TOOL, "rawInput": pending[2], "toolCallId": pending[3]}
        self.assertTrue(approval_matches(call, pending))
        self.assertFalse(approval_matches({**call, "rawInput": {"label": "altered"}}, pending))
        self.assertFalse(approval_matches({**call, "toolCallId": "permission_1"}, pending))
        self.assertFalse(approval_matches({**call, "title": "other_tool"}, pending))
        self.assertFalse(approval_matches(call, None))


if __name__ == "__main__":
    unittest.main()
