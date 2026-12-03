import hashlib
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from acp_skill_coexistence.aionrs import ROOT, linux_candidate_identity


class AionrsLinuxCandidateTest(unittest.TestCase):
    def test_receipt_binds_the_call_id_patch_to_the_target(self):
        digest = "d4a571d9455ec21c61bf35359d5ab56aa43740ad78ae1a2295c7309aab22f6a1"
        relay_digest = hashlib.sha256(
            (ROOT / "patches/acp-model-source/aionrs/linux-unix-relay.patch").read_bytes()
        ).hexdigest()
        for machine in ("x86_64", "aarch64"):
            with self.subTest(machine=machine):
                receipt = {"target": f"{machine}-unknown-linux-gnu",
                           "linux_mcp_patch_sha256": digest,
                           "linux_relay_patch_sha256": relay_digest}
                self.assertEqual(linux_candidate_identity(receipt, machine), receipt)

    def test_receipt_rejects_a_missing_or_mismatched_patch(self):
        receipt = {"target": "aarch64-unknown-linux-gnu"}
        with self.assertRaisesRegex(AssertionError, "call-ID patch"):
            linux_candidate_identity(receipt, "aarch64")
        receipt["linux_mcp_patch_sha256"] = "0" * 64
        with self.assertRaisesRegex(AssertionError, "call-ID patch"):
            linux_candidate_identity(receipt, "aarch64")

    def test_receipt_rejects_a_foreign_target(self):
        for target in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-musl"):
            with self.subTest(target=target):
                with self.assertRaisesRegex(AssertionError, "candidate target"):
                    linux_candidate_identity({"target": target}, "aarch64")

    def test_receipt_rejects_a_missing_or_mismatched_unix_relay_patch(self):
        patch = ROOT / "patches/acp-model-source/aionrs/linux-mcp-call-id.patch"
        receipt = {"target": "aarch64-unknown-linux-gnu",
                   "linux_mcp_patch_sha256": hashlib.sha256(patch.read_bytes()).hexdigest()}
        for digest in (None, "0" * 64):
            with self.subTest(digest=digest):
                if digest is not None:
                    receipt["linux_relay_patch_sha256"] = digest
                with self.assertRaisesRegex(AssertionError, "Unix relay patch"):
                    linux_candidate_identity(receipt, "aarch64")
