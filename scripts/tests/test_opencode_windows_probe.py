"""Exercise OpenCode's pinned artifact and fail-closed Windows probe assertions."""

import hashlib
import io
import json
from contextlib import contextmanager
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import opencode
import verify_acp_windows as verifier


def windows_pe(machine):
    image = bytearray(64 + 24 + 112)
    image[:2] = b"MZ"
    struct.pack_into("<I4sH", image, 60, 64, b"PE\0\0", machine)
    struct.pack_into("<HHH", image, 84, 112, 2, 0x20B)
    return bytes(image)


def rejected(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def capabilities():
    return json.dumps({
        "connected": False,
        "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in opencode.SOURCES
        ],
    })


class OpenCodeWindowsProbeTests(unittest.TestCase):
    def test_contract_pins_native_entry_and_loopback_for_both_architectures(self):
        x64 = opencode.read_contract("x64", verifier)
        arm64 = opencode.read_contract("arm64", verifier)
        self.assertNotEqual(x64["archive_sha256"], arm64["archive_sha256"])
        self.assertNotEqual(x64["files"][opencode.ENTRY], arm64["files"][opencode.ENTRY])

    def test_installed_entry_digest_and_architecture_are_checked(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / opencode.ENTRY
            contents = windows_pe(0xAA64)
            path.write_bytes(contents)
            target = {"files": {opencode.ENTRY: hashlib.sha256(contents).hexdigest()}}
            opencode.verify_identity(path, target, "arm64", verifier)
            with self.assertRaisesRegex(verifier.Failure, "^opencode_wrong_installed_identity$"):
                opencode.verify_identity(path, target, "x64", verifier)
            path.write_bytes(contents + b"tampered")
            with self.assertRaisesRegex(verifier.Failure, "^opencode_wrong_installed_identity$"):
                opencode.verify_identity(path, target, "arm64", verifier)

    def test_tamper_fixture_restores_entry_on_failed_assertion(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / opencode.ENTRY
            path.write_bytes(b"original")
            context = Mock()
            context.request.side_effect = [
                json.dumps({opencode.AGENT: {"command": str(path), "args": opencode.ARGS}}),
                json.dumps({opencode.AGENT: True}),
            ]
            with self.assertRaisesRegex(verifier.Failure, "^opencode_unverified_entry_discovered$"):
                opencode.verify_tamper_rejection(context, path, verifier)
            self.assertEqual(path.read_bytes(), b"original")

    def test_both_model_sources_require_the_exact_unavailable_response(self):
        context = Mock(query="?directory=fixture")
        context.new_session.return_value = "test"
        unavailable = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
        context.request.side_effect = [
            capabilities(), rejected(unavailable), rejected(unavailable),
        ]
        opencode.verify_sources(context, verifier.check)
        route = "/session/test/acp-model-source?directory=fixture"
        for call, source in zip(context.request.call_args_list[1:], opencode.SOURCES):
            self.assertEqual(call.args, (route, {"agent": opencode.AGENT, "selection": {"source": source}}))
            self.assertEqual(call.kwargs, {"method": "PUT"})

        for reply, category in (
            ("{}", "opencode_session_model_not_rejected"),
            (rejected("invalid provider"), "opencode_session_model_wrong_rejection"),
            (
                rejected("This CLI has no verified entry point for the selected model source"),
                "opencode_session_model_wrong_rejection",
            ),
        ):
            with self.subTest(category=category):
                context.request.side_effect = [capabilities(), rejected(unavailable), reply]
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    opencode.verify_sources(context, verifier.check)

    def test_diagnostic_uses_private_state_and_authenticated_loopback(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = Mock(root=root)
            context.request.return_value = json.dumps("connected")
            with patch.object(opencode.secrets, "token_hex", return_value="fixture-secret"):
                self.assertEqual(opencode.verify_initialize(context, root / opencode.ENTRY, verifier),
                                 "connected")
            route, body = context.request.call_args.args
            self.assertEqual(route, "/desktop/acp-diagnostic/opencode-windows")
            self.assertEqual(body["args"], opencode.ARGS)
            self.assertEqual(body["env"]["OPENCODE_SERVER_PASSWORD"], "fixture-secret")
            for kind in ("CONFIG", "CACHE", "DATA", "STATE"):
                path = Path(body["env"][f"XDG_{kind}_HOME"])
                self.assertTrue(path.is_dir() and path.is_relative_to(root))
            config = Path(body["env"]["XDG_CONFIG_HOME"]) / "opencode" / "opencode.json"
            self.assertEqual(body["env"]["OPENCODE_CONFIG"], str(config))
            self.assertEqual(json.loads(config.read_text(encoding="utf-8")),
                             {"autoupdate": False, "share": "disabled"})

    def test_native_initialize_records_capabilities_without_auth_payload(self):
        peer = Mock()
        peer.call.return_value = ({
            "protocolVersion": 1,
            "agentCapabilities": {
                "loadSession": True,
                "sessionCapabilities": {"resume": {}},
                "mcpCapabilities": {"http": True, "sse": False},
            },
            "authMethods": [{"id": "fixture-private-auth"}],
        }, [])
        self.assertEqual(opencode.initialize_receipt(peer, verifier.check), {
            "protocol_version": 1,
            "load_session": True,
            "resume_advertised": True,
            "mcp_http": True,
            "mcp_sse": False,
            "auth_method_count": 1,
        })
        peer.call.assert_called_once_with(
            "initialize", {"protocolVersion": 1, "clientCapabilities": {}})

    def test_native_initialize_rejects_protocol_and_capability_regressions(self):
        for hello, category in (
            ({"protocolVersion": True}, "opencode_native_acp_version_mismatch"),
            ({"protocolVersion": 1}, "opencode_native_acp_load_unavailable"),
            ({"protocolVersion": 1, "agentCapabilities": {
                "loadSession": True, "mcpCapabilities": {"sse": "true"},
            }}, "opencode_native_acp_capabilities_invalid"),
        ):
            with self.subTest(category=category):
                peer = Mock()
                peer.call.return_value = (hello, [])
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    opencode.initialize_receipt(peer, verifier.check)

    def test_native_initialize_requires_job_cleanup_and_keeps_password_out_of_argv(self):
        for remaining in (0, 1):
            with self.subTest(remaining=remaining), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                entry = root / opencode.ENTRY
                context = Mock(root=root, workspace=root, architecture="arm64", env={})
                child = Mock()
                child.wait.return_value = 0

                @contextmanager
                def native_process(command, cwd, env, log, receipt):
                    self.assertEqual(command[-3:], [str(entry), "arm64", str(log.parent)])
                    self.assertEqual(cwd, root)
                    self.assertEqual(env["OPENCODE_SERVER_PASSWORD"], "fixture-password")
                    self.assertNotIn("fixture-password", command)
                    log.write_text('{"protocol_version": 1}', encoding="utf-8")
                    yield child, None
                    receipt["remaining_processes"] = remaining

                with patch.object(verifier, "native_process", native_process), patch.object(
                    opencode.secrets, "token_hex", return_value="fixture-password",
                ):
                    if remaining == 0:
                        self.assertEqual(opencode.verify_native_initialize(context, entry, verifier),
                                         {"protocol_version": 1, "job": {"remaining_processes": 0}})
                    else:
                        with self.assertRaisesRegex(
                            verifier.Failure, "^opencode_native_initialize_cleanup_unverified$",
                        ):
                            opencode.verify_native_initialize(context, entry, verifier)
