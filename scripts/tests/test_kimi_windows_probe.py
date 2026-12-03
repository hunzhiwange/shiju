"""Exercise the Kimi Windows installation, image and model-source assertions."""

from contextlib import contextmanager
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import kimi
import verify_acp_windows as verifier


def rejection(
    status=400,
    message="当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体",
):
    return HTTPError("", status, "", {}, io.BytesIO(
        json.dumps({"error": message}).encode()
    ))


def model_options():
    return {"connected": False, "model_source_capabilities": [
        {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
        for source in kimi.SOURCES
    ]}


def discovery_replies(entry=None):
    spec = {"command": str(entry), "args": ["acp"]} if entry else {"command": "", "args": []}
    return [json.dumps({kimi.AGENT: spec}), json.dumps({kimi.AGENT: entry is not None})]


def pe_fixture(machine):
    pe = bytearray(200)
    pe[:2] = b"MZ"
    struct.pack_into("<I", pe, 60, 64)
    struct.pack_into("<4sH14xHHH", pe, 64, b"PE\0\0", machine, 112, 2, 0x20B)
    return pe


class KimiWindowsProbeTests(unittest.TestCase):
    def test_both_contracts_pin_single_pe_and_disable_model_sources(self):
        for architecture in kimi.TARGETS:
            with self.subTest(architecture=architecture):
                target = kimi.read_contract(verifier, architecture)
                self.assertGreater(target["archive_size"], 0)
                self.assertRegex(target["archive_sha256"], "^[0-9a-f]{64}$")
                self.assertNotIn("original", target)

    def test_cold_install_checks_discovery_idempotency_and_tampering(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runtime = root / "shiju/acp-runtime/windows/kimi-2.5.0-x86_64"
            entry = runtime / "kimi.exe"
            image = pe_fixture(0x8664)
            target = {"bin": entry.name, "args": ["acp"], "archive_size": len(image)}
            context = Mock(architecture="x64", root=root, env={"LOCALAPPDATA": str(root)},
                           url="http://localhost", token="fixture", _report={})
            context.request.side_effect = [
                json.dumps({"supported": True, "commands": []}),
                *discovery_replies(), *discovery_replies(entry), *discovery_replies(),
                *discovery_replies(entry),
            ]

            def install_reply(*_args, **_kwargs):
                if not entry.exists():
                    runtime.mkdir(parents=True)
                    entry.write_bytes(image)
                    target["archive_sha256"] = verifier.sha256(entry)
                    return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                if entry.read_bytes() == image:
                    return json.dumps({"success": True, "steps": []})
                return json.dumps({"success": False, "message": "Windows ACP artifact checksum mismatch"})

            probe_verifier = Mock(wraps=verifier)
            probe_verifier.http_body.side_effect = install_reply
            self.assertEqual(kimi.verify_installation(context, probe_verifier, target), entry)
            self.assertEqual(probe_verifier.http_body.call_count, 3)
            self.assertEqual(entry.read_bytes(), image)
            self.assertTrue(context._report["kimi_install"]["tamper_rejected"])

    def test_tamper_fixture_is_restored_when_gateway_accepts_the_changed_exe(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / "kimi.exe"
            image = pe_fixture(0x8664)
            entry.write_bytes(image)
            context = Mock()
            context.request.side_effect = discovery_replies()
            with self.assertRaisesRegex(verifier.Failure, "^kimi_tampered_install_not_rejected$"):
                kimi.verify_tamper_rejection(context, verifier.check, entry, lambda: {"success": True})
            self.assertEqual(entry.read_bytes(), image)

    def test_stock_version_and_handshake_use_the_same_private_home(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            entry = root / "kimi.exe"
            bash = root / "bash.exe"
            bash.write_bytes(pe_fixture(0xaa64))
            context = Mock(
                root=root, workspace=root, architecture="arm64",
                env={"PATH": "test", "KIMI_SHELL_PATH": str(bash),
                     "KIMI_CODE_NO_AUTO_UPDATE": "0", "KIMI_CODE_HOME": "foreign"}, _report={},
            )
            context.request.return_value = json.dumps("authentication_required")
            child = Mock()
            child.wait.return_value = 0
            launched = Mock()

            @contextmanager
            def native_process(command, cwd, env, log, receipt):
                launched(command, cwd, env)
                log.write_text(kimi.VERSION + "\n", encoding="utf-8")
                yield child, None
                receipt["remaining_processes"] = 0

            probe_verifier = Mock(wraps=verifier)
            probe_verifier.native_process = native_process
            probe_verifier.native_architecture.return_value = "arm64"
            kimi.check_stock_entry(context, probe_verifier, entry, {"args": ["acp"]})

            env = {**kimi.STOCK_ENV, "KIMI_CODE_HOME": str(root / "kimi-stock-home"),
                   "KIMI_SHELL_PATH": str(bash)}
            self.assertTrue(Path(env["KIMI_CODE_HOME"]).is_dir())
            launched.assert_called_once_with([str(entry), "--version"], root, {**context.env, **env})
            context.request.assert_called_once_with(kimi.DIAGNOSTIC, {
                "command": str(entry), "args": ["acp"], "env": env,
            })
            self.assertEqual(context._report["kimi_stock"]["initialize"], "authentication_required")
            self.assertEqual(context._report["kimi_git_bash"], {
                "architecture": "arm64", "sha256": verifier.sha256(bash),
            })

    def test_stock_environment_rejects_relative_or_cross_arch_git_bash(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            bash = root / "bash.exe"
            bash.write_bytes(pe_fixture(0x8664))
            for candidate, failure in (
                ("bash.exe", "kimi_git_bash_not_regular_absolute_exe"),
                (str(bash), "kimi_git_bash_wrong_architecture"),
            ):
                context = Mock(architecture="arm64", env={"KIMI_SHELL_PATH": candidate}, _report={})
                with self.assertRaisesRegex(verifier.Failure, f"^{failure}$"):
                    kimi.stock_environment(context, verifier, root)
                self.assertNotIn("kimi_git_bash", context._report)

    def test_stock_environment_rejects_redirected_git_bash_parent(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            bash = root / "bash.exe"
            bash.write_bytes(pe_fixture(0x8664))
            context = Mock(architecture="x64", env={"KIMI_SHELL_PATH": str(bash)}, _report={})
            probe_verifier = Mock(wraps=verifier)
            probe_verifier.linked.side_effect = lambda path: path == root
            with self.assertRaisesRegex(verifier.Failure, "^kimi_git_bash_not_regular_absolute_exe$"):
                kimi.stock_environment(context, probe_verifier, root)
            probe_verifier.pe_architecture.assert_not_called()
            self.assertEqual(context._report, {})

    def test_stock_environment_requires_explicit_git_bash_instead_of_path_fallback(self):
        context = Mock(env={"PATH": "workspace"}, _report={})
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^kimi_git_bash_identity_unavailable$"):
                kimi.stock_environment(context, verifier, Path("unused-home"))
        self.assertEqual(context._report, {})

    def test_checks_both_source_selection_routes(self):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = [json.dumps(model_options()), rejection(), rejection()]
        kimi.verify_model_gates(context, verifier.check)
        self.assertEqual(context.request.call_count, 3)
        for call, source in zip(context.request.call_args_list[-2:], kimi.SOURCES):
            selection = {"source": source}
            if source == "session_model":
                selection["model"] = "kimi-fixture/kimi-windows"
            self.assertEqual(call.args, (
                "/session/fixture/acp-model-source?directory=workspace",
                {"agent": kimi.AGENT, "selection": selection},
            ))
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_unreviewed_source_or_verified_metadata(self):
        advertised = model_options()
        advertised["model_source_capabilities"][0] = {"source": "cli_local", "status": "supported"}
        metadata = {**model_options(), "verified_platform": "windows-aarch64"}
        for options, code in (
            (advertised, "kimi_unreviewed_model_source_advertised"),
            (metadata, "kimi_unverified_platform_metadata_advertised"),
        ):
            with self.subTest(code=code):
                context = Mock()
                context.request.return_value = json.dumps(options)
                with self.assertRaisesRegex(verifier.Failure, f"^{code}$"):
                    kimi.verify_model_gates(context, verifier.check)
                context.new_session.assert_not_called()

    def test_authentication_error_or_success_isnt_a_model_source_rejection(self):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = [json.dumps(model_options()), rejection(401)]
        with self.assertRaisesRegex(verifier.Failure, "^kimi_cli_local_not_rejected$"):
            kimi.verify_model_gates(context, verifier.check)
        context.request.side_effect = [json.dumps(model_options()), rejection(), "{}"]
        with self.assertRaisesRegex(verifier.Failure, "^kimi_session_model_not_rejected$"):
            kimi.verify_model_gates(context, verifier.check)

    def test_legacy_message_is_not_a_current_model_source_rejection(self):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        legacy = rejection(
            message="This CLI has no verified entry point for the selected model source"
        )
        context.request.side_effect = [json.dumps(model_options()), rejection(), legacy]
        with self.assertRaisesRegex(verifier.Failure, "^kimi_session_model_not_rejected$"):
            kimi.verify_model_gates(context, verifier.check)

    def test_image_rejects_cross_arch_and_same_size_tampering(self):
        image = pe_fixture(0x8664)
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory).resolve() / "kimi.exe"
            entry.write_bytes(image)
            target = {"archive_size": len(image), "archive_sha256": verifier.sha256(entry)}

            kimi.verify_exe(verifier, entry, target, "x64")
            with self.assertRaisesRegex(verifier.Failure, "^kimi_exe_wrong_architecture$"):
                kimi.verify_exe(verifier, entry, target, "arm64")

            image[-1] ^= 1
            entry.write_bytes(image)
            with self.assertRaisesRegex(verifier.Failure, "^kimi_exe_digest_mismatch$"):
                kimi.verify_exe(verifier, entry, target, "x64")
