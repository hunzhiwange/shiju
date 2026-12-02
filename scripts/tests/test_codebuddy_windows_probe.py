"""Check CodeBuddy candidate identity and fail-closed gateway behavior."""

from contextlib import contextmanager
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
from acp_windows import codebuddy
import verify_acp_windows as verifier


def make_context(architecture, *, command="", accept_session_model=False, verified_platform=None):
    def rejection(reason):
        return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))

    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    context.request = Mock(side_effect=[
        json.dumps({"supported": False, "commands": [],
                    "unavailable_reason": codebuddy.NO_ARTIFACT}),
        rejection(codebuddy.NO_ARTIFACT),
        json.dumps({"codebuddy": {"command": command, "args": []}}),
        json.dumps({"codebuddy": False}),
        json.dumps({
            "connected": False,
            "verified_platform": verified_platform,
            "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")
            ],
        }),
        rejection(codebuddy.NO_MODEL_SOURCE),
        "{}" if accept_session_model else rejection(codebuddy.NO_MODEL_SOURCE),
    ])
    return context


@patch.dict("os.environ", {codebuddy.ARCHIVES_ENV: "", codebuddy.STOCK_NODE_ENV: ""})
class CodeBuddyWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_check_rejections_before_failing_deep(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^codebuddy_reviewed_windows_npm_runtime_unavailable$",
                ):
                    codebuddy.run(context)
                context.request.assert_any_call(codebuddy.INSTALL, None, method="POST")
                for source in ("cli_local", "session_model"):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "coexistence-fixture/selected-model"
                    context.request.assert_any_call(
                        "/session/fixture/acp-model-source" + context.query,
                        {"agent": "codebuddy", "selection": selection},
                        method="PUT",
                    )

    def test_unreviewed_shim_stops_before_selection(self):
        context = make_context("x64", command="codebuddy.cmd")
        with self.assertRaisesRegex(verifier.Failure, "^codebuddy_unreviewed_launch_advertised$"):
            codebuddy.run(context)
        context.new_session.assert_not_called()

    def test_hidden_source_must_also_reject_selection(self):
        context = make_context("arm64", accept_session_model=True)
        with self.assertRaisesRegex(verifier.Failure, "^codebuddy_session_model_selection_not_rejected$"):
            codebuddy.run(context)

    def test_pending_contract_must_not_report_a_verified_platform(self):
        context = make_context("x64", verified_platform={"os": "windows", "arch": "x86_64"})
        with self.assertRaisesRegex(verifier.Failure, "^codebuddy_unreviewed_model_identity_advertised$"):
            codebuddy.run(context)
        context.new_session.assert_not_called()

    def test_stock_requires_the_pinned_archives(self):
        context = make_context("arm64")
        with patch.dict("os.environ", {codebuddy.STOCK_NODE_ENV: r"C:\fixture\node.exe"}):
            with self.assertRaisesRegex(verifier.Failure, "^codebuddy_stock_requires_pinned_archives$"):
                codebuddy.run(context)
        context.request.assert_not_called()

    def test_archive_requires_digest_and_native_helper_machine(self):
        native = bytearray(70)
        native[:2] = b"MZ"
        struct.pack_into("<I", native, 60, 64)
        native[64:68] = b"PE\x00\x00"
        struct.pack_into("<H", native, 68, 0xAA64)
        manifest = json.dumps({"name": "@example/helper", "version": "1.0.0"}).encode()
        files = {"package.json": manifest, "helper.node": bytes(native)}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "fixture.tgz"
            with tarfile.open(path, "w:gz") as archive:
                for name, data in files.items():
                    member = tarfile.TarInfo("package/" + name)
                    member.size = len(data)
                    archive.addfile(member, io.BytesIO(data))
            artifact = {
                "version": "1.0.0",
                "size": path.stat().st_size,
                "sha256": verifier.sha256(path),
                "members": {
                    name: {"sha256": hashlib.sha256(data).hexdigest()}
                    for name, data in files.items()
                },
            }
            member = artifact["members"]["helper.node"]
            member["machine"] = "arm64"
            codebuddy.check_archive(verifier, path, "@example/helper", artifact)
            staged = Path(directory) / "private" / "helper"
            codebuddy.check_archive(verifier, path, "@example/helper", artifact, stock_package=staged)
            self.assertEqual((staged / "helper.node").read_bytes(), bytes(native))
            self.assertFalse((staged.parent / path.name).exists())
            member["machine"] = "x64"
            with self.assertRaisesRegex(verifier.Failure, "^codebuddy_candidate_member_architecture_mismatch$"):
                codebuddy.check_archive(verifier, path, "@example/helper", artifact)
            data = path.read_bytes()
            path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
            with self.assertRaisesRegex(verifier.Failure, "^codebuddy_candidate_archive_digest_mismatch$"):
                codebuddy.check_archive(verifier, path, "@example/helper", artifact)

    def test_stock_staging_rejects_link_traversal_and_windows_aliases(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for index, (name, member_type) in enumerate((
                ("package/link", tarfile.SYMTYPE),
                ("package/../escape", tarfile.REGTYPE),
                ("package/bin/file:stream", tarfile.REGTYPE),
                ("package/bin/NUL.txt", tarfile.REGTYPE),
            )):
                with self.subTest(name=name):
                    archive_path = root / f"fixture-{index}.tgz"
                    with tarfile.open(archive_path, "w:gz") as archive:
                        member = tarfile.TarInfo(name)
                        member.type = member_type
                        member.linkname = "outside"
                        archive.addfile(member)
                    with self.assertRaisesRegex(verifier.Failure, "^codebuddy_stock_unsafe_archive_member$"):
                        codebuddy.stage_stock_package(verifier, archive_path, root / f"out-{index}")
            self.assertFalse((root / "escape").exists())

    def test_stock_uses_node_launcher_and_acp_arguments_in_private_diagnostic(self):
        context = make_context("x64")
        context._report = {}
        context.request = Mock(return_value='"authentication_required"')
        with tempfile.TemporaryDirectory() as directory:
            context.root = Path(directory).resolve()
            node = context.root / "node.exe"
            node.write_bytes(b"node fixture")
            stock = context.root / "CodeBuddy 原版"
            stock.mkdir()
            entry = stock / "codebuddy"
            entry.write_bytes(b"launcher fixture")
            home = stock / "home"
            home.mkdir()
            env = {"HOME": str(home), "SystemRoot": str(context.root)}

            @contextmanager
            def native_process(command, cwd, process_env, log, receipt):
                self.assertEqual(command, [str(node), str(entry), "--version"])
                self.assertEqual(cwd, stock / "项目 工作区")
                self.assertEqual(process_env["CODEBUDDY_CONFIG_DIR"], str(home / "codebuddy-config"))
                log.write_text("2.179.3 (CodeBuddy Code)\n", encoding="utf-8")
                yield Mock(wait=Mock(return_value=0)), None
                receipt["remaining_processes"] = 0

            with (patch.object(verifier, "pe_architecture", return_value="x64"),
                  patch.object(verifier, "native_architecture", return_value="x64"),
                  patch.object(verifier, "private_environment", return_value=env),
                  patch.object(verifier, "native_process", native_process)):
                codebuddy.check_stock_launch(context, verifier, node, entry, ["--acp"])

            context.request.assert_called_once_with(codebuddy.STOCK_DIAGNOSTIC, {
                "command": str(node), "args": [str(entry), "--acp"], "env": env,
            })
            report = context._report["codebuddy_stock"]
            self.assertEqual(report["initialize"], "authentication_required")
            self.assertNotIn(str(context.root), json.dumps(report))
