"""Cover Gemini Windows candidate identity and the pending gateway contract."""

import base64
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
from acp_windows import gemini
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(gemini.NO_ARTIFACT),
        json.dumps({"gemini": {"command": "", "args": []}}),
        json.dumps({"gemini": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in gemini.SOURCES
        ]}),
        rejection(gemini.NO_MODEL_SOURCE),
        rejection(gemini.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context._report = {}
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


def conpty(machine):
    payload = bytearray(90)
    payload[:2] = b"MZ"
    struct.pack_into("<I4sH", payload, 60, 64, b"PE\0\0", machine)
    struct.pack_into("<HH", payload, 86, 0x2002, 0x20b)
    return bytes(payload)


def write_archive(path, member, payload, extra=()):
    with tarfile.open(path, "w:gz") as stream:
        for filename, data in [(member, payload), *extra]:
            info = tarfile.TarInfo("package/" + filename)
            info.size = len(data)
            stream.addfile(info, io.BytesIO(data))
    contents = path.read_bytes()
    return {
        "size": len(contents),
        "sha256": hashlib.sha256(contents).hexdigest(),
        "integrity": "sha512-" + base64.b64encode(hashlib.sha512(contents).digest()).decode("ascii"),
        "members": {member: hashlib.sha256(payload).hexdigest()},
    }


class GeminiWindowsProbeTests(unittest.TestCase):
    def test_pending_contract_reaches_blocker_after_both_source_rejections(self):
        for arch in gemini.TARGETS:
            with self.subTest(arch=arch), patch.dict("os.environ", {}, clear=True):
                context = make_context(arch, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{gemini.BLOCKER}$"):
                    gemini.run(context)
                self.assertFalse(context._report["gemini_candidate"]["artifacts_checked"])
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                self.assertEqual(context.request.call_count, 7)
                for call, source in zip(context.request.call_args_list[-2:], gemini.SOURCES):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "gemini-fixture/gemini-windows"
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": gemini.AGENT, "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_fallback_or_unreviewed_selection(self):
        for index, reply, category in (
            (2, '{"gemini":{"command":"npx","args":["@google/gemini-cli@latest","--experimental-acp"]}}',
             "gemini_unreviewed_launch_advertised"),
            (6, "{}", "gemini_session_model_not_rejected"),
            (6, rejection("invalid provider"), "gemini_session_model_not_rejected"),
        ):
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[index] = reply
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    gemini.run(make_context("x64", replies))

    def test_conpty_archive_requires_original_integrity_and_correct_pe_machine(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "node-pty.tgz"
            for arch, (_, machine) in gemini.TARGETS.items():
                with self.subTest(arch=arch):
                    manifest = write_archive(path, "conpty.node", conpty(machine))
                    gemini.verify_npm(verifier, path, manifest, machine)
                    other = 0xaa64 if machine == 0x8664 else 0x8664
                    with self.assertRaisesRegex(verifier.Failure, "^gemini_conpty_wrong_architecture$"):
                        gemini.verify_npm(verifier, path, manifest, other)

                    incorrect_integrity = dict(manifest, integrity="sha512-invalid")
                    with self.assertRaisesRegex(verifier.Failure, "^gemini_archive_digest_mismatch$"):
                        gemini.verify_npm(verifier, path, incorrect_integrity, machine)
                    original = path.read_bytes()
                    path.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
                    with self.assertRaisesRegex(verifier.Failure, "^gemini_archive_digest_mismatch$"):
                        gemini.verify_npm(verifier, path, manifest, machine)

    def test_rejects_member_digest_mismatch_and_case_alias(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "gemini.tgz"
            manifest = write_archive(path, "bundle/gemini.js", b"original")
            manifest["members"]["bundle/gemini.js"] = hashlib.sha256(b"patched").hexdigest()
            with self.assertRaisesRegex(verifier.Failure, "^gemini_member_digest_mismatch$"):
                gemini.verify_npm(verifier, path, manifest, 0x8664)
            manifest = write_archive(path, "bundle/gemini.js", b"original",
                                     [("bundle/Gemini.js", b"alias")])
            with self.assertRaisesRegex(verifier.Failure, "^gemini_archive_member_invalid$"):
                gemini.verify_npm(verifier, path, manifest, 0x8664)
