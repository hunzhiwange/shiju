import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import iflow
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(iflow.NO_ARTIFACT),
        json.dumps({iflow.AGENT: {"command": "", "args": []}}),
        json.dumps({iflow.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in iflow.SOURCES
        ]}),
        rejection(iflow.NO_SOURCE),
        rejection(iflow.NO_SOURCE),
    ]


def context(architecture, replies):
    result = verifier.Context.__new__(verifier.Context)
    result.architecture = architecture
    result.query = "?directory=workspace"
    result.request = Mock(side_effect=replies)
    result.new_session = Mock(return_value="fixture")
    result._report = {}
    return result


class IFlowWindowsProbeTests(unittest.TestCase):
    @patch.dict("os.environ", {iflow.ARCHIVES_ENV: ""})
    def test_pending_targets_report_the_blocker_after_both_source_rejections(self):
        for architecture in iflow.TARGETS:
            with self.subTest(architecture=architecture):
                gateway = context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{iflow.BLOCKER}$"):
                    iflow.run(gateway)
                self.assertEqual(gateway.request.call_count, 7)
                for call, source in zip(gateway.request.call_args_list[-2:], iflow.SOURCES):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "iflow-fixture/iflow-windows"
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": iflow.AGENT, "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})
                candidate = gateway._report["iflow_candidate"]
                self.assertFalse(candidate["archives_checked"])
                self.assertEqual(candidate["bundled_native_ripgrep"], architecture == "x64")

    @patch.dict("os.environ", {iflow.ARCHIVES_ENV: ""})
    def test_unreviewed_install_or_sources_cannot_be_accepted(self):
        for index, category in (
            (1, "iflow_install_not_rejected"),
            (5, "iflow_cli_local_not_rejected"),
            (6, "iflow_session_model_not_rejected"),
        ):
            with self.subTest(category=category):
                replies = gateway_replies()
                replies[index] = "{}"
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    iflow.run(context("arm64", replies))

    def test_pinned_pty_rejects_wrong_architecture_and_changed_archive(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "fixture.tgz"
            data = bytearray(90)
            data[:2] = b"MZ"
            struct.pack_into("<I4sH", data, 60, 64, b"PE\0\0", 0xAA64)
            struct.pack_into("<HH", data, 86, 0x2002, 0x20B)
            with tarfile.open(path, "w:gz") as archive:
                member = tarfile.TarInfo("package/conpty.node")
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))
            original = path.read_bytes()
            pin = {
                "size": len(original),
                "sha256": hashlib.sha256(original).hexdigest(),
                "members": {"conpty.node": hashlib.sha256(data).hexdigest()},
            }
            machines = {"conpty.node": 0xAA64}
            iflow.verify_archive(verifier, path, pin, machines)
            with self.assertRaisesRegex(verifier.Failure, "^iflow_archive_wrong_architecture$"):
                iflow.verify_archive(verifier, path, pin, {"conpty.node": 0x8664})
            path.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
            with self.assertRaisesRegex(verifier.Failure, "^iflow_archive_digest_mismatch$"):
                iflow.verify_archive(verifier, path, pin, machines)
