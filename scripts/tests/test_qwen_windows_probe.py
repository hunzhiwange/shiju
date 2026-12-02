"""Cover the pinned Qwen Windows inputs, patch bytes and production gates."""

import base64
import hashlib
import io
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import qwen
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        '{"supported":false,"commands":[]}',
        rejection(qwen.NO_ARTIFACT),
        '{"qwen":{"command":"","args":[]}}',
        '{"qwen":false}',
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in qwen.SOURCES
        ]}),
        rejection(qwen.NO_MODEL_SOURCE),
        rejection(qwen.NO_MODEL_SOURCE),
    ]


def make_context(arch, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = arch
    context._report = {}
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    return context


def make_pe(machine):
    payload = bytearray(208)
    payload[:2] = b"MZ"
    struct.pack_into("<I4sH", payload, 60, 64, b"PE\0\0", machine)
    struct.pack_into("<HHH", payload, 84, 112, 2, 0x20B)
    return bytes(payload)


def write_archive(path, entry, payload, extra=()):
    with tarfile.open(path, "w:gz") as archive:
        for filename, data in [(entry, payload), *extra]:
            member = tarfile.TarInfo("package/" + filename)
            member.size = len(data)
            archive.addfile(member, io.BytesIO(data))
    data = path.read_bytes()
    return {
        "size": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "integrity": "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode("ascii"),
        "members": {"package/" + entry: hashlib.sha256(payload).hexdigest()},
    }


class QwenWindowsProbeTests(unittest.TestCase):
    def test_pending_contract_reaches_blocker_after_both_model_source_rejections(self):
        for arch in qwen.TARGETS:
            with self.subTest(arch=arch), patch.dict("os.environ", {}, clear=True):
                context = make_context(arch, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{qwen.BLOCKER}$"):
                    qwen.run(context)
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for call, selection in zip(context.request.call_args_list[-2:], (
                    {"source": "cli_local"},
                    {"source": "session_model", "model": "qwen-fixture/qwen-windows"},
                )):
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": "qwen", "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})
                self.assertFalse(context._report["qwen_candidate"]["archives_checked"])

    def test_fallback_and_unexpected_rejections_fail(self):
        for index, reply, category in (
            (2, '{"qwen":{"command":"npx","args":["@qwen-code/qwen-code@latest","--acp"]}}',
             "qwen_unreviewed_launch_advertised"),
            (5, "{}", "qwen_cli_local_not_rejected"),
            (6, rejection("invalid provider"), "qwen_session_model_not_rejected"),
        ):
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[index] = reply
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    qwen.run(make_context("x64", replies))

    def test_archive_requires_exact_integrity_and_native_architecture(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "node.tgz"
            artifact = write_archive(path, "bin/node.exe", make_pe(0xAA64))
            qwen.verify_archive(path, artifact, 0xAA64, {}, verifier)
            with self.assertRaisesRegex(verifier.Failure, "^qwen_candidate_wrong_architecture$"):
                qwen.verify_archive(path, artifact, 0x8664, {}, verifier)
            with self.assertRaisesRegex(verifier.Failure, "^qwen_candidate_integrity_mismatch$"):
                qwen.verify_archive(path, dict(artifact, integrity="sha512-invalid"), 0xAA64, {}, verifier)
            raw = path.read_bytes()
            path.write_bytes(raw[:-1] + bytes([raw[-1] ^ 1]))
            with self.assertRaisesRegex(verifier.Failure, "^qwen_candidate_digest_mismatch$"):
                qwen.verify_archive(path, artifact, 0xAA64, {}, verifier)

    def test_archive_rejects_case_alias_and_changed_patch_output(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "cli.tgz"
            name = "cli-entry.js"
            patch_rule = [("original", "patched")]
            expected = hashlib.sha256(b"patched\n").hexdigest()
            patches = {"package/" + name: (patch_rule, expected)}
            artifact = write_archive(path, name, b"original\n")
            qwen.verify_archive(path, artifact, 0xAA64, patches, verifier)
            with self.assertRaisesRegex(verifier.Failure, "^qwen_patch_output_mismatch$"):
                qwen.verify_archive(path, artifact, 0xAA64,
                                    {"package/" + name: (patch_rule, "wrong")}, verifier)
            artifact = write_archive(path, name, b"original\n", [("CLI-ENTRY.JS", b"alias")])
            with self.assertRaisesRegex(verifier.Failure, "^qwen_candidate_invalid_member$"):
                qwen.verify_archive(path, artifact, 0xAA64, patches, verifier)

    def test_patch_cli_preserves_pinned_utf8_and_lf(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / "apply.py"
            shutil.copyfile((verifier.ROOT / qwen.PATCH).with_name("apply.py"), script)
            (root / "package.json").write_text(
                json.dumps({"name": "@qwen-code/qwen-code", "version": qwen.VERSION}), encoding="utf-8")
            source = root / "cli-entry.js"
            source.write_bytes(b"original\n")
            (root / "patch.json").write_text(json.dumps({"version": qwen.VERSION, "files": [{
                "path": source.name,
                "sha256": hashlib.sha256(b"original\n").hexdigest(),
                "replacements": [["original", "设置\npatched"]],
            }]}, ensure_ascii=False), encoding="utf-8")
            subprocess.run([sys.executable, str(script), str(root)], check=True, capture_output=True)
            self.assertEqual(source.read_bytes(), "设置\npatched\n".encode("utf-8"))
