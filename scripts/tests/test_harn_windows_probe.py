"""Cover Harn's Windows negative baseline without a running gateway."""

import hashlib
import io
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_windows as verifier
from acp_windows import harn
from verify_acp_windows import Context, Failure


class HarnWindowsProbeTests(unittest.TestCase):
    def context(self, architecture, *, command="", session_model="unsupported"):
        context = Context.__new__(Context)
        context.architecture = architecture
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": []}),
            HTTPError(harn.INSTALL, 400, "", {}, io.BytesIO(
                json.dumps({"error": harn.NO_ARTIFACT}).encode("utf-8"),
            )),
            json.dumps({"harn": {"command": command, "args": []}}),
            json.dumps({"model_source_capabilities": [
                {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"},
                {"source": "session_model", "status": session_model, "reason": "unsupported_cli"},
            ]}),
        ])
        return context

    @patch.dict(os.environ, {"SHIJU_ACP_WINDOWS_HARN_CANDIDATE": ""})
    def test_negative_baseline_reports_architecture_specific_blocker(self):
        for arch, blocker in [
            ("x64", "harn_reviewed_windows_launcher_missing"),
            ("arm64", "harn_native_windows_arm64_artifact_missing"),
        ]:
            with self.subTest(arch=arch):
                context = self.context(arch)
                with self.assertRaisesRegex(Failure, f"^{blocker}$"):
                    harn.run(context)
                self.assertEqual(context.request.call_count, 4)

    @patch.dict(os.environ, {"SHIJU_ACP_WINDOWS_HARN_CANDIDATE": ""})
    def test_gateway_must_not_publish_an_unreviewed_command_or_model_source(self):
        with self.assertRaisesRegex(Failure, "^harn_unreviewed_launch_advertised$"):
            harn.run(self.context("x64", command="harn.exe"))
        with self.assertRaisesRegex(Failure, "^harn_unreviewed_model_source_advertised$"):
            harn.run(self.context("x64", session_model="supported"))

    def test_wrong_candidate_size_fails_before_contacting_gateway(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "harn.zip"
            archive.write_bytes(b"wrong archive")
            context = self.context("x64")
            with patch.dict(os.environ, {"SHIJU_ACP_WINDOWS_HARN_CANDIDATE": str(archive)}):
                with self.assertRaisesRegex(Failure, "^harn_candidate_size_mismatch$"):
                    harn.run(context)
            context.request.assert_not_called()

    def test_candidate_verifies_embedded_engine_without_extracting_it(self):
        for member, machine, digest_matches, failure in [
            ("harn.exe", 0x8664, True, None),
            ("other.exe", 0x8664, True, "harn_candidate_engine_missing_or_duplicate"),
            ("harn.exe", 0xAA64, True, "harn_candidate_engine_architecture_mismatch"),
            ("harn.exe", 0x8664, False, "harn_candidate_engine_digest_mismatch"),
        ]:
            with self.subTest(member=member, machine=machine, digest_matches=digest_matches):
                with tempfile.TemporaryDirectory() as directory:
                    archive = Path(directory).resolve() / "harn.zip"
                    engine = bytearray(90)
                    engine[:2] = b"MZ"
                    struct.pack_into("<I", engine, 60, 64)
                    struct.pack_into("<4sH14xHHH", engine, 64, b"PE\0\0", machine, 112, 2, 0x20B)
                    with ZipFile(archive, "w") as bundle:
                        bundle.writestr(member, engine)
                    candidate = {
                        "size": archive.stat().st_size,
                        "sha256": verifier.sha256(archive),
                        "engine_sha256": hashlib.sha256(engine if digest_matches else b"other").hexdigest(),
                    }
                    if failure:
                        with self.assertRaisesRegex(Failure, f"^{failure}$"):
                            harn.verify_candidate(archive, candidate, verifier)
                    else:
                        harn.verify_candidate(archive, candidate, verifier)
                    self.assertEqual(list(archive.parent.iterdir()), [archive])
