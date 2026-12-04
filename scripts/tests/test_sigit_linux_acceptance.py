"""Keep the Linux HTTP projection out of the macOS stdio probe."""
from contextlib import redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from acp_skill_coexistence import sigit
import verify_sigit_linux_reviewed_gateway as readonly


class SigitLinuxAcceptanceTests(unittest.TestCase):
    @patch.dict(os.environ, {"ACP_SIGIT_REVIEWED_DIR": "/fixture/v6"})
    @patch.object(sigit.platform, "system", return_value="Linux")
    @patch.object(sigit.platform, "machine", return_value="aarch64")
    @patch.object(sigit.subprocess, "run")
    def test_generic_stdio_probe_rejects_linux_before_starting_any_process(
        self, run, _machine, _system,
    ):
        with self.assertRaisesRegex(AssertionError, "dedicated .* --agent sigit"):
            sigit.launch({})
        run.assert_not_called()

    def test_v7_requires_the_paired_same_architecture_receipt_and_rejects_v6(self):
        recipe, arm = readonly.review_inputs()
        self.assertEqual(arm["runtime"]["target"], "aarch64-unknown-linux-gnu")
        approval = readonly.EVIDENCE / "sigit-arm64-v7-experiment.json"
        with self.assertRaisesRegex(AssertionError, "provide both"):
            readonly.review_inputs(approval)
        with self.assertRaisesRegex(AssertionError, "target review"):
            readonly.review_inputs(approval, readonly.EVIDENCE / "sigit-arm64-v6-native-isolation.json")
        self.assertEqual(recipe["reviewed_runtimes"], {})

    def test_amd64_v7_stamps_its_own_target_and_refuses_a_peer_approval(self):
        target = "x86_64-unknown-linux-gnu"
        recipe, review = readonly.review_inputs()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            receipt = json.loads((readonly.EVIDENCE / "sigit-arm64-v7-native.json").read_text())
            receipt.update(architecture="x86_64", elf_machine=62,
                           elf_interpreter="/lib64/ld-linux-x86-64.so.2")
            # The synthetic receipt checks dispatch and stamping. Real AMD64
            # artifact bytes are inspected independently by the native runner.
            isolated = root / "isolation.json"
            isolated.write_text(json.dumps(receipt))
            approval = root / "experiment.json"
            amd = dict(review, runtime=dict(review["runtime"], target=target),
                       isolation_receipt_sha256=readonly.sha256(isolated))
            approval.write_text(json.dumps({"experimental_only": True, "reviewed_runtime": amd,
                                            "source_tree_sha256": receipt["source_tree_sha256"]}))
            manifest = root / readonly.RECIPE
            manifest.parent.mkdir(parents=True)
            manifest.write_text(json.dumps(recipe))
            for relative in readonly.PEER_TABLES:
                (root / relative).write_text(json.dumps({"reviewed_runtimes": {}}))
            peer = root / readonly.PEER_TABLES[0]
            peer.write_text(json.dumps({"reviewed_runtimes": {target: {}}}))
            with self.assertRaisesRegex(AssertionError, "peer siGit approvals"):
                readonly.prepare(root, approval, isolated)
            self.assertEqual(json.loads(manifest.read_text()), recipe)
            peer.write_text(json.dumps({"reviewed_runtimes": {}}))
            with redirect_stdout(StringIO()):
                readonly.prepare(root, approval, isolated)
            self.assertEqual(json.loads(manifest.read_text())["reviewed_runtimes"], {target: amd})
            self.assertTrue(all(json.loads((root / relative).read_text())["reviewed_runtimes"] == {}
                                for relative in readonly.PEER_TABLES))
