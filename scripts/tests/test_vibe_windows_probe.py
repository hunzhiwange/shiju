"""Unit coverage for the Vibe Windows artifact checks and gateway gates."""

import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import vibe
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(vibe.NO_ARTIFACT),
        json.dumps({vibe.AGENT: {"command": "", "args": []}}),
        json.dumps({vibe.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in vibe.SOURCES
        ]}),
        rejection(vibe.NO_MODEL_SOURCE),
        rejection(vibe.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    context._report = {}
    return context


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pe(machine):
    data = bytearray(90)
    data[:2] = b"MZ"
    struct.pack_into("<I4sH", data, 60, 64, b"PE\0\0", machine)
    struct.pack_into("<H", data, 88, 0x20B)
    return bytes(data)


class VibeWindowsProbeTests(unittest.TestCase):
    def test_both_pending_architectures_report_their_blocker(self):
        for architecture, blocker in vibe.BLOCKERS.items():
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{blocker}$"):
                    vibe.run(context)
                self.assertFalse(context._report["vibe_candidate"]["archives_checked"])
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for call, source in zip(context.request.call_args_list[-2:], vibe.SOURCES):
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": vibe.AGENT, "selection": {"source": source}},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_unreviewed_path_launch_fails_before_model_selection(self):
        replies = gateway_replies()
        replies[2] = json.dumps({vibe.AGENT: {"command": "vibe-acp", "args": []}})
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^vibe_unreviewed_launch_advertised$"):
                vibe.run(context)
        context.new_session.assert_not_called()

    def test_unexpected_session_model_selection_fails(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^vibe_session_model_not_rejected$"):
                vibe.run(context)

    def test_archive_digest_and_native_architecture_are_independent(self):
        with tempfile.TemporaryDirectory() as temporary:
            archive = Path(temporary).resolve() / "fixture.zip"
            for machine in (0x8664, 0xAA64):
                with self.subTest(machine=machine):
                    payload = pe(machine)
                    with ZipFile(archive, "w") as output:
                        output.writestr("vibe-acp.exe", payload)
                    original = archive.read_bytes()
                    artifact = {"size": len(original), "sha256": digest(original),
                                "files": {"vibe-acp.exe": digest(payload)}}
                    if machine == 0x8664:
                        vibe.check_archive(verifier, archive, artifact)
                    else:
                        with self.assertRaisesRegex(verifier.Failure, "^vibe_archive_wrong_architecture$"):
                            vibe.check_archive(verifier, archive, artifact)
                    archive.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
                    with self.assertRaisesRegex(verifier.Failure, "^vibe_archive_digest_mismatch$"):
                        vibe.check_archive(verifier, archive, artifact)

    def test_archive_rejects_windows_case_alias(self):
        data = pe(0x8664)
        with tempfile.TemporaryDirectory() as temporary:
            archive = Path(temporary).resolve() / "fixture.zip"
            with ZipFile(archive, "w") as output:
                output.writestr("vibe-acp.exe", data)
                output.writestr("Vibe-ACP.exe", data)
            snapshot = archive.read_bytes()
            with self.assertRaisesRegex(verifier.Failure, "^vibe_archive_member_missing_or_ambiguous$"):
                vibe.check_archive(verifier, archive, {
                    "size": len(snapshot), "sha256": digest(snapshot),
                    "files": {"vibe-acp.exe": digest(data)},
                })
