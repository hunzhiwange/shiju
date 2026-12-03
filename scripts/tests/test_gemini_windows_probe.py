"""Cover Gemini Windows installation identity and separate model-source gates."""

import base64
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
from acp_windows import gemini
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": True, "commands": []}),
        json.dumps({"gemini": {"command": "fixed/node.exe", "args": ["fixed/entry.js"]}}),
        json.dumps({"gemini": True}),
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
    context.root = Path.cwd()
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
    def test_installed_identity_binds_absolute_script_and_complete_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            node, script = root / "node.exe", root / "bundle/gemini.js"
            script.parent.mkdir()
            node.write_bytes(b"node fixture")
            script.write_bytes(b"entry fixture")
            target = {"bin": "node.exe", "script": "bundle/gemini.js", "args": ["--experimental-acp"],
                      "files": {name: verifier.sha256(root / name)
                                for name in ("node.exe", "bundle/gemini.js")}}
            default = {"command": str(node), "args": [str(script), "--experimental-acp"]}
            with patch.object(verifier, "pe_architecture", return_value="x64"):
                self.assertEqual(gemini.verify_installed_runtime(default, target, "x64", verifier), root)
                bad = dict(default, args=["bundle/gemini.js", "--experimental-acp"])
                with self.assertRaisesRegex(verifier.Failure, "gemini_installed_launch_identity_mismatch"):
                    gemini.verify_installed_runtime(bad, target, "x64", verifier)
                script.write_bytes(b"tampered")
                with self.assertRaisesRegex(verifier.Failure, "gemini_installed_file_mismatch"):
                    gemini.verify_installed_runtime(default, target, "x64", verifier)

    def test_exact_patch_supports_repeated_file_sections_and_keeps_stock_bytes(self):
        originals = {"bundle/main.js": b"first\nsecond\nthird\n", "bundle/entry.js": b"entry\n"}
        patch_bytes = (
            b"--- a/bundle/main.js\n+++ b/bundle/main.js\n"
            b"@@ -1,2 +1,3 @@\n first\n+inserted\n second\n"
            b"--- a/bundle/main.js\n+++ b/bundle/main.js\n"
            b"@@ -3,2 +3,2 @@\n second\n-third\n+changed\n"
        )
        expected_bytes = dict(originals, **{"bundle/main.js": b"first\ninserted\nsecond\nchanged\n"})
        hashes = {name: hashlib.sha256(data).hexdigest() for name, data in expected_bytes.items()}
        self.assertEqual(gemini.apply_reviewed_patch(verifier.check, originals, patch_bytes, hashes),
                         expected_bytes)
        self.assertEqual(originals["bundle/main.js"], b"first\nsecond\nthird\n")
        for modified, category in (
            (patch_bytes.replace(b" first\n", b" wrong\n"), "gemini_patch_context_mismatch"),
            (patch_bytes.replace(b"-1,2", b"-1,3"), "gemini_patch_format_invalid"),
            (patch_bytes.replace(b"+changed", b"+tampered"), "gemini_patch_output_mismatch"),
            (patch_bytes.replace(b"+++ b/bundle/main.js", b"+++ b/../escape.js"),
             "gemini_patch_format_invalid"),
        ):
            with self.subTest(category=category), self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                gemini.apply_reviewed_patch(verifier.check, originals, modified, hashes)

    def test_archive_preflight_checks_real_patch_outputs_without_changing_stock(self):
        original = b"original\n"
        patch_bytes = (b"--- a/bundle/gemini.js\n+++ b/bundle/gemini.js\n"
                       b"@@ -1,1 +1,1 @@\n-original\n+managed\n")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "gemini.tgz"
            manifest = write_archive(path, "bundle/gemini.js", original)
            expected = {"bundle/gemini.js": hashlib.sha256(b"managed\n").hexdigest()}
            destination = root / "stock"
            gemini.verify_npm(verifier, path, manifest, 0x8664, destination=destination,
                              reviewed_patch=(patch_bytes, expected))
            self.assertEqual((destination / "bundle/gemini.js").read_bytes(), original)
            with self.assertRaisesRegex(verifier.Failure, "^gemini_patch_output_mismatch$"):
                gemini.verify_npm(verifier, path, manifest, 0x8664,
                                  reviewed_patch=(patch_bytes, manifest["members"]))

    def test_component_install_keeps_both_source_rejections(self):
        for arch in gemini.TARGETS:
            with self.subTest(arch=arch), patch.dict("os.environ", {}, clear=True), \
                    patch.object(gemini, "install_runtime", return_value={"success": True, "steps": []}) as install, \
                    patch.object(gemini, "verify_installed_runtime", return_value=Path.cwd()):
                context = make_context(arch, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{gemini.BLOCKER}$"):
                    gemini.run(context)
                self.assertFalse(context._report["gemini_candidate"]["artifacts_checked"])
                self.assertFalse(context._report["gemini_candidate"]["patch_outputs_checked"])
                self.assertEqual(install.call_count, 2)
                self.assertEqual(context.request.call_count, 6)
                self.assertEqual(context._report["gemini_install"]["files"], 475)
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
            (0, '{"supported":false,"commands":[]}', "gemini_install_unavailable"),
            (2, '{"gemini":false}', "gemini_installed_runtime_not_discovered"),
            (3, json.dumps(dict(json.loads(gateway_replies()[3]), verified_platform="Darwin arm64")),
             "gemini_unreviewed_identity_advertised"),
            (5, "{}", "gemini_session_model_not_rejected"),
            (5, rejection("invalid provider"), "gemini_session_model_not_rejected"),
        ):
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True), \
                    patch.object(gemini, "install_runtime", return_value={"success": True, "steps": []}), \
                    patch.object(gemini, "verify_installed_runtime", return_value=Path.cwd()):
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

    def test_stock_switch_requires_artifacts_and_explicit_opt_in(self):
        for env in ({gemini.STOCK_ENV: "1"},
                    {gemini.STOCK_ENV: "true", gemini.ARCHIVES_ENV: "fixture"}):
            with patch.dict("os.environ", env, clear=True):
                context = make_context("x64", gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, "^gemini_stock_input_invalid$"):
                    gemini.run(context)
                context.request.assert_not_called()

    def test_stages_verified_package_and_rejects_path_aliases_and_traversal(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "gemini.tgz"
            manifest = write_archive(path, "bundle/gemini.js", b"original",
                                     [("bundle/chunk.js", b"dependency")])
            runtime = root / "pkg"
            gemini.verify_npm(verifier, path, manifest, 0x8664, destination=runtime)
            self.assertEqual((runtime / "bundle/chunk.js").read_bytes(), b"dependency")

            for index, (member, category) in enumerate((
                ("Bundle/chunk.js", "gemini_stock_archive_path_alias"),
                ("../outside.js", "gemini_stock_archive_path_invalid"),
                ("bundle/COM1.js", "gemini_stock_archive_path_invalid"),
            )):
                manifest = write_archive(path, "bundle/gemini.js", b"original", [(member, b"unsafe")])
                with self.subTest(member=member), self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    gemini.verify_npm(verifier, path, manifest, 0x8664,
                                      destination=root / f"pkg-{index}")
            self.assertFalse((root / "outside.js").exists())

    def test_stock_diagnostic_uses_private_node_and_unmodified_entry(self):
        context = make_context("arm64", [json.dumps("authentication_required")])
        commands = []

        @contextmanager
        def process(command, cwd, env, log, receipt):
            commands.append(command)
            if command[-1] == "--version":
                log.write_text(gemini.VERSION + "\n", encoding="utf-8")
                status = 0
            else:
                log.write_text("Unknown argument: shiju-model-source\n", encoding="utf-8")
                status = 1
            yield Mock(handle=8, **{"wait.return_value": status}), None
            receipt["remaining_processes"] = 0

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context.workspace = root / "private project"
            env = {"HOME": directory, "SystemRoot": r"C:\Windows"}
            candidate = {"entry": "bundle/gemini.js", "args": ["--experimental-acp"]}
            with patch.object(verifier, "private_environment", return_value=env), \
                    patch.object(verifier, "native_process", side_effect=process), \
                    patch.object(verifier, "native_architecture", return_value="arm64"):
                gemini.verify_stock(context, verifier, root, candidate)

            command = [str(root / "node.exe"), str(root / "node_modules" / gemini.CLI / candidate["entry"])]
            self.assertEqual(commands, [[*command, "--version"],
                                        [*command, "--experimental-acp", "--shiju-model-source"]])
            context.request.assert_called_once_with(gemini.STOCK_DIAGNOSTIC, {
                "command": command[0], "args": [command[1], "--experimental-acp"], "env": env,
            })
            self.assertEqual(context._report["gemini_stock"]["initialize"], "authentication_required")
