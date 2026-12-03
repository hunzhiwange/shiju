"""Unit coverage for the Vibe Windows artifact checks and gateway gates."""

from contextlib import contextmanager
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
        json.dumps({"supported": False, "commands": [], "unavailable_reason": vibe.NO_ARTIFACT}),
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
    def test_pending_arm64_reports_its_native_artifact_blocker(self):
        for architecture, blocker in (("arm64", vibe.BLOCKERS["arm64"]),):
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{blocker}$"):
                    vibe.run(context)
                self.assertFalse(context._report["vibe_candidate"]["archives_checked"])
                self.assertFalse(context._report["vibe_candidate"]["patch_inputs_checked"])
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
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^vibe_unreviewed_launch_advertised$"):
                vibe.run(context)
        context.new_session.assert_not_called()

    def test_stale_install_reason_fails_before_post(self):
        replies = gateway_replies()
        replies[0] = json.dumps({"supported": False, "commands": []})
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^vibe_install_reason_mismatch$"):
                vibe.run(context)
        context.request.assert_called_once_with(vibe.INSTALL)

    def test_unexpected_session_model_selection_fails(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^vibe_session_model_not_rejected$"):
                vibe.run(context)

    def test_x64_installs_stock_but_does_not_advertise_patched_model_capabilities(self):
        context = make_context("x64", gateway_replies()[4:])
        entry = Path("/private/vibe-acp.exe")
        with patch.dict("os.environ", {}, clear=True), patch.object(vibe, "install_stock", return_value=entry) as install:
            with patch.object(vibe, "verify_stock_entry") as stock:
                with self.assertRaisesRegex(verifier.Failure, "^vibe_windows_patched_runtime_unavailable$"):
                    vibe.run(context)
        install.assert_called_once_with(context, verifier)
        stock.assert_called_once_with(context, verifier, entry)
        self.assertEqual(context.request.call_count, 3)

    def test_stock_production_install_rediscovery_idempotence_and_tamper_restoration(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            runtime = root / "config/acp-runtime/windows/vibe-3.0.4-x86_64"
            entry = runtime / "vibe-acp.exe"
            payload = pe(0x8664)
            manifest = root / "contract.json"
            manifest.write_text(json.dumps({"x86_64": {
                "bin": "vibe-acp.exe", "files": {"vibe-acp.exe": digest(payload)},
            }}))
            context = make_context("x64", [
                json.dumps({"supported": True, "commands": []}),
                json.dumps({"vibe": {"command": str(entry), "args": []}}),
                json.dumps({"vibe": True}),
            ])
            context.root = root
            context.env = {"VIBEWINDOW_CONFIG_DIR": str(root / "config")}
            context.url, context.token = "http://127.0.0.1:1", "private-fixture"
            calls = []

            def install(*args, **kwargs):
                calls.append((args, kwargs))
                if len(calls) == 1:
                    runtime.mkdir(parents=True)
                    entry.write_bytes(payload)
                    return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                if len(calls) == 2:
                    return json.dumps({"success": True, "steps": []})
                self.assertNotEqual(entry.read_bytes(), payload)
                return json.dumps({"success": False, "message": "Windows ACP artifact checksum mismatch"})

            with patch.object(vibe, "CONTRACT", str(manifest)), patch.object(verifier, "http_body", side_effect=install):
                self.assertEqual(vibe.install_stock(context, verifier), entry)
            self.assertEqual(entry.read_bytes(), payload)
            self.assertEqual(len(calls), 3)
            self.assertTrue(context._report["vibe_install"]["tamper_rejected"])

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

    def test_wheel_patch_baseline_normalizes_only_crlf_and_requires_absent_binding(self):
        source = "vibe/acp/entrypoint.py"
        binding = "vibe/core/config/session_model_binding.py"
        baseline = b"def main():\n    pass\n"
        cases = (
            ([(source, baseline)], None),
            ([(source, baseline.replace(b"\n", b"\r\n"))], None),
            ([(source, baseline.replace(b"pass", b"exit()"))], "vibe_patch_input_digest_mismatch"),
            ([(source, baseline.replace(b"\n", b"\r"))], "vibe_patch_input_digest_mismatch"),
            ([], "vibe_patch_input_missing_or_ambiguous"),
            ([(source.upper(), baseline)], "vibe_patch_input_missing_or_ambiguous"),
            ([(source, baseline), (source.upper(), baseline)], "vibe_patch_input_missing_or_ambiguous"),
            ([(source, baseline), (binding.upper(), b"")], "vibe_patch_input_must_be_absent"),
        )
        for members, failure in cases:
            with self.subTest(members=[name for name, _ in members], failure=failure):
                with tempfile.TemporaryDirectory() as temporary:
                    archive = Path(temporary).resolve() / "fixture.whl"
                    with ZipFile(archive, "w") as output:
                        for name, data in members:
                            output.writestr(name, data)
                    snapshot = archive.read_bytes()
                    artifact = {"size": len(snapshot), "sha256": digest(snapshot), "files": {},
                                "patch_inputs_lf": {source: digest(baseline), binding: None}}
                    if failure:
                        with self.assertRaisesRegex(verifier.Failure, f"^{failure}$"):
                            vibe.check_archive(verifier, archive, artifact)
                    else:
                        vibe.check_archive(verifier, archive, artifact)
                    self.assertEqual(archive.read_bytes(), snapshot)

    def test_stock_staging_allows_pinned_internal_spaces_and_rejects_traversal(self):
        payload = pe(0x8664)
        for member in ("_internal/Lorem ipsum.txt", "../outside.txt"):
            with self.subTest(member=member), tempfile.TemporaryDirectory() as temporary:
                context = make_context("x64", [])
                context.root = Path(temporary).resolve()
                original = context.root / "fixture.zip"
                with ZipFile(original, "w") as output:
                    output.writestr("vibe-acp.exe", payload)
                    output.writestr(member, b"resource")
                raw = original.read_bytes()
                artifact = {"size": len(raw), "sha256": digest(raw), "entry": "vibe-acp.exe",
                            "files": {"vibe-acp.exe": digest(payload)}}
                if member.startswith(".."):
                    with self.assertRaisesRegex(verifier.Failure, "^vibe_stock_archive_unsafe_path$"):
                        vibe.stage_stock_entry(context, verifier, original, artifact)
                    self.assertFalse((context.root / "outside.txt").exists())
                else:
                    entry = vibe.stage_stock_entry(context, verifier, original, artifact)
                    self.assertEqual(entry.read_bytes(), payload)
                    self.assertEqual((entry.parent / member).read_bytes(), b"resource")

    def test_stock_checks_architecture_flag_and_gateway_initialize(self):
        for machine, flag_status, failure in (
            ("x64", 2, None),
            ("arm64", 2, "vibe_stock_wrong_process_architecture"),
            ("x64", 0, "vibe_stock_binding_flag_not_rejected"),
        ):
            with self.subTest(machine=machine, flag_status=flag_status), tempfile.TemporaryDirectory() as tmp:
                context = make_context("x64", [json.dumps("authentication_required")])
                context.root = context.workspace = Path(tmp).resolve()
                context.env = {"HOME": tmp}
                entry = context.root / "vibe-acp.exe"

                @contextmanager
                def native_process(command, cwd, env, log, receipt):
                    self.assertEqual(command[0], str(entry))
                    self.assertEqual(cwd, context.workspace)
                    self.assertEqual(env["PYTHON_KEYRING_BACKEND"], "keyring.backends.null.Keyring")
                    flag = command[1] == "--session-model-config"
                    if flag:
                        self.assertEqual(command[2], str(Path(env["VIBE_HOME"]) / "absent.toml"))
                    log.write_text(
                        "vibe-acp: error: unrecognized arguments: --session-model-config absent.toml"
                        if flag else "vibe-acp 3.0.4", encoding="utf-8",
                    )
                    try:
                        yield Mock(handle=123, wait=Mock(return_value=flag_status if flag else 0)), None
                    finally:
                        receipt["remaining_processes"] = 0

                with patch.object(verifier, "native_process", native_process), patch.object(
                    verifier, "native_architecture", return_value=machine,
                ):
                    if failure:
                        with self.assertRaisesRegex(verifier.Failure, f"^{failure}$"):
                            vibe.verify_stock_entry(context, verifier, entry)
                        context.request.assert_not_called()
                    else:
                        vibe.verify_stock_entry(context, verifier, entry)
                        evidence = context._report["vibe_stock"]
                        self.assertEqual(evidence["binding_flag"]["exit_code"], 2)
                        self.assertEqual(evidence["diagnostic"], "authentication_required")
                        route, body = context.request.call_args.args
                        self.assertEqual(route, vibe.DIAGNOSTIC)
                        self.assertEqual(body["args"], [])
                        self.assertEqual(body["command"], str(entry))
                        self.assertEqual(body["env"]["VIBE_HOME"], str(context.root / "vibe-stock-home"))
