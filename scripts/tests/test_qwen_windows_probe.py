"""Cover the pinned Qwen Windows inputs, patch bytes and production gates."""

import base64
from contextlib import contextmanager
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
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import qwen
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    selection_error = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
    return [
        json.dumps({"supported": False, "commands": [], "unavailable_reason": qwen.NO_ARTIFACT}),
        rejection(qwen.NO_ARTIFACT),
        '{"qwen":{"command":"","args":[]}}',
        '{"qwen":false}',
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in qwen.SOURCES
        ]}),
        rejection(selection_error),
        rejection(selection_error),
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
    def test_arm64_selects_native_source_and_keeps_managed_source_closed(self):
        for arch in ("arm64",):
            with self.subTest(arch=arch), patch.dict("os.environ", {}, clear=True):
                options = {"connected": False, "model_source_capabilities": [
                    {"source": "cli_local", "status": "supported"},
                    {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"},
                ]}
                selected = {"acp_model_source": "cli_local", "selected_model": {"source": "cli_local"}}
                context = make_context(arch, [json.dumps(options), json.dumps(selected),
                    rejection(qwen.NO_MODEL_SOURCE)])
                qwen.verify_model_gates(context, verifier.check, cli_local=True)
                self.assertEqual(context.request.call_count, 3)
                for call, selection in zip(context.request.call_args_list[-2:], (
                    {"source": "cli_local"},
                    {"source": "session_model", "model": "qwen-fixture/qwen-windows"},
                )):
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": "qwen", "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_fallback_and_unexpected_rejections_fail(self):
        for index, reply, category in (
            (4, '{"connected":false,"model_source_capabilities":[]}',
             "qwen_unreviewed_model_source_advertised"),
            (5, "{}", "qwen_cli_local_not_rejected"),
            (6, rejection("invalid provider"), "qwen_session_model_not_rejected"),
            (6, rejection("This CLI has no verified entry point for the selected model source"),
             "qwen_session_model_not_rejected"),
        ):
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[index] = reply
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    qwen.verify_model_gates(make_context("arm64", replies[4:]), verifier.check)

    def test_darwin_metadata_is_rejected_on_windows(self):
        replies = gateway_replies()
        options = json.loads(replies[4])
        replies[4] = json.dumps({**options, "verified_platform": "Darwin arm64"})
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^qwen_unverified_platform_metadata_advertised$"):
                qwen.verify_model_gates(make_context("arm64", replies[4:]), verifier.check)

    def test_stock_mode_is_explicit_and_requires_pinned_archives(self):
        for env in ({qwen.STOCK_ENV: "1"}, {qwen.STOCK_ENV: "yes", qwen.ARTIFACTS_ENV: "unused"}):
            with self.subTest(env=env), patch.dict("os.environ", env, clear=True):
                context = make_context("x64", [])
                with self.assertRaisesRegex(verifier.Failure, "^qwen_stock_requires_pinned_archives$"):
                    qwen.run(context)
                context.request.assert_not_called()

    def test_stock_staging_uses_only_selected_files_and_checks_traversal_and_aliases(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "node.tgz"
            runtime = root / "runtime"
            node = make_pe(0xAA64)
            artifact = write_archive(path, "bin/node.exe", node, [("package.json", b"{}")])
            qwen.verify_archive(path, artifact, 0xAA64, {}, verifier,
                                stage=(("package/bin/", runtime, "node.exe"),))
            self.assertEqual((runtime / "node.exe").read_bytes(), node)
            self.assertFalse((runtime / "package.json").exists())

            for extra, failure in (
                ("../escape", "qwen_stock_unsafe_archive_member"),
                ("LIB/other.js", "qwen_stock_archive_path_collision"),
                ("lib/NUL.js", "qwen_stock_unsafe_archive_member"),
            ):
                with self.subTest(extra=extra):
                    artifact = write_archive(path, "lib/cli-entry.js", b"fixture", [(extra, b"bad")])
                    destination = Path(tempfile.mkdtemp(dir=root))
                    with self.assertRaisesRegex(verifier.Failure, f"^{failure}$"):
                        qwen.verify_archive(path, artifact, 0xAA64, {}, verifier,
                                            stage=(("package/", destination, None),))
                    self.assertFalse((root / "escape").exists())

    def test_stock_launch_uses_private_node_and_original_arguments(self):
        candidate = {"command": "node.exe", "entry": "cli-entry.js", "args": ["--acp", "--experimental-skills"]}
        with tempfile.TemporaryDirectory() as directory:
            runtime = Path(directory).resolve() / "原版 文件"
            runtime.mkdir()
            node, entry = runtime / "node.exe", runtime / "cli-entry.js"
            node.write_bytes(make_pe(0xAA64))
            entry.write_bytes(b"original")
            context = make_context("arm64", ['"authentication_required"'])
            child = Mock()
            child.wait.return_value = 0

            @contextmanager
            def version_process(command, cwd, env, log, receipt):
                self.assertEqual(command, [str(node), str(entry), "--version"])
                self.assertTrue(cwd.is_dir())
                self.assertTrue(Path(env["QWEN_HOME"], "settings.json").is_file())
                log.write_text(qwen.VERSION + "\n", encoding="utf-8")
                yield child, None
                receipt["remaining_processes"] = 0

            with patch.object(verifier, "native_process", version_process), \
                 patch.object(verifier, "native_architecture", return_value="arm64"), \
                 patch.object(verifier, "private_environment", return_value={"SystemRoot": directory}):
                qwen.check_stock_launch(context, verifier, candidate, runtime)
            route, config = context.request.call_args.args
            self.assertEqual(route, qwen.STOCK_DIAGNOSTIC)
            self.assertEqual(config["command"], str(node))
            self.assertEqual(config["args"], [str(entry), *candidate["args"]])
            self.assertEqual(context._report["qwen_stock"]["initialize"], "authentication_required")

    def test_x64_stock_stages_bundle_and_node_without_the_batch_launcher(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "qwen.zip"
            command = "qwen-code/node/node.exe"
            entry = "qwen-code/lib/cli-entry.js"
            launcher = "qwen-code/bin/qwen.cmd"
            members = {command: make_pe(0x8664), entry: b"original", launcher: b"unused"}
            with zipfile.ZipFile(path, "w") as archive:
                for name, payload in members.items():
                    archive.writestr(name, payload)
            artifact = {"size": path.stat().st_size, "sha256": verifier.sha256(path),
                        "members": {name: hashlib.sha256(data).hexdigest() for name, data in members.items()}}
            runtime = root / "runtime"
            qwen.verify_archive(path, artifact, 0x8664, {}, verifier,
                                stage=qwen.stock_stage({"standalone": artifact}, artifact, runtime))
            self.assertEqual((runtime / command).read_bytes(), members[command])
            self.assertEqual((runtime / entry).read_bytes(), members[entry])
            self.assertFalse((runtime / launcher).exists())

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
