"""Cover the Cursor Windows artifact checks and the gateway's fail-closed contract."""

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
from zipfile import ZipFile, ZipInfo

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import cursor
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": [], "unavailable_reason": cursor.NO_ARTIFACT}),
        rejection(cursor.NO_ARTIFACT),
        json.dumps({cursor.AGENT: {"command": "", "args": []}}),
        json.dumps({cursor.AGENT: False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in cursor.SOURCES
        ]}),
        rejection(cursor.NO_MODEL_SOURCE),
        rejection(cursor.NO_MODEL_SOURCE),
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


def pe(machine, *, dll=False):
    data = bytearray(90)
    data[:2] = b"MZ"
    struct.pack_into("<I4sH", data, 60, 64, b"PE\0\0", machine)
    struct.pack_into("<HH", data, 86, 0x2002 if dll else 2, 0x20B)
    return bytes(data)


def candidate(path, files, extra=()):
    with ZipFile(path, "w") as archive:
        for name, data in [*files.items(), *extra]:
            archive.writestr(name, data)
    archive_bytes = path.read_bytes()
    return {"size": len(archive_bytes), "sha256": digest(archive_bytes),
            "native_pe": [name for name in files if name.endswith((".exe", ".node"))],
            "files": {name: digest(data) for name, data in files.items()}}


class CursorWindowsProbeTests(unittest.TestCase):
    def test_pending_targets_report_launch_blocker_after_both_source_rejections(self):
        for architecture in cursor.TARGETS:
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{cursor.BLOCKER}$"):
                    cursor.run(context)
                self.assertFalse(context._report["cursor_candidate"]["archive_checked"])
                self.assertEqual(context.request.call_count, 7)
                self.assertEqual(context.request.call_args_list[1].kwargs, {"method": "POST"})
                for call, source in zip(context.request.call_args_list[-2:], cursor.SOURCES):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "cursor-fixture/cursor-windows"
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": cursor.AGENT, "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_unreviewed_launcher_and_source_acceptance(self):
        for index, response, category in (
            (2, json.dumps({cursor.AGENT: {"command": "cursor-agent.cmd"}}),
             "cursor_unreviewed_launch_advertised"),
            (6, "{}", "cursor_session_model_not_rejected"),
        ):
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[index] = response
                with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                    cursor.run(make_context("arm64", replies))

    def test_verifies_native_engine_and_rejects_wrong_architecture_or_modified_archive(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "cursor.zip"
            for arch, (_, machine) in cursor.TARGETS.items():
                with self.subTest(arch=arch):
                    manifest = candidate(path, {
                        "dist-package/index.js": b"fixture",
                        "dist-package/node.exe": pe(machine),
                        "dist-package/addon.node": pe(machine, dll=True),
                    })
                    cursor.verify_archive(verifier, path, manifest, machine)
                    other = 0xAA64 if machine == 0x8664 else 0x8664
                    with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_wrong_architecture$"):
                        cursor.verify_archive(verifier, path, manifest, other)
                    archive = path.read_bytes()
                    path.write_bytes(archive[:-1] + bytes([archive[-1] ^ 1]))
                    with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_digest_mismatch$"):
                        cursor.verify_archive(verifier, path, manifest, machine)

    def test_rejects_wrong_member_digest_and_case_alias(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory).resolve() / "cursor.zip"
            files = {"dist-package/index.js": b"fixture"}
            manifest = candidate(path, files)
            manifest["files"]["dist-package/index.js"] = "0" * 64
            with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_member_digest_mismatch$"):
                cursor.verify_archive(verifier, path, manifest, 0x8664)
            manifest = candidate(path, files, [("dist-package/Index.js", b"other")])
            with self.assertRaisesRegex(
                verifier.Failure, "^cursor_archive_member_missing_or_ambiguous$",
            ):
                cursor.verify_archive(verifier, path, manifest, 0x8664)

    def test_extracts_only_pinned_members_and_rejects_unsafe_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "cursor.zip"
            output = root / "stock"
            files = {"dist-package/node_modules/@scope/package/index.js": b"fixture"}
            manifest = candidate(path, files)
            cursor.verify_archive(verifier, path, manifest, 0x8664, output)
            for name, data in files.items():
                self.assertEqual((output / name).read_bytes(), data)
            manifest = candidate(path, files, [("dist-package/extra.js", b"other")])
            with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_file_set_mismatch$"):
                cursor.verify_archive(verifier, path, manifest, 0x8664)
            for name in ("dist-package/../../escape", "dist-package/CON.js",
                         "dist-package/index.js:stream"):
                with self.subTest(name=name):
                    manifest = candidate(path, {name: b"unsafe"})
                    with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_unsafe_member$"):
                        cursor.verify_archive(verifier, path, manifest, 0x8664, output)

    def test_stock_diagnostic_binds_absolute_script_without_supplier_wrapper(self):
        context = make_context("arm64", [json.dumps("authentication_required")])
        child = Mock()
        child.wait.return_value = 0

        @contextmanager
        def process(command, cwd, env, log, receipt):
            self.assertEqual(command, [str(engine), str(entry), "--version"])
            self.assertEqual(cwd, context.workspace)
            self.assertEqual(env["AGENT_CLI_CREDENTIAL_STORE"], "memory")
            log.write_text(cursor.VERSION, encoding="utf-8")
            yield child, None
            receipt["remaining_processes"] = 0

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            stock = root / "Cursor stock"
            context.workspace = root / "project"
            (stock / "state").mkdir(parents=True)
            engine = stock / "dist-package/node.exe"
            entry = stock / "dist-package/index.js"
            with patch.object(verifier, "native_process", process), patch.object(
                verifier, "native_architecture", return_value="arm64",
            ), patch.object(verifier, "private_environment", return_value={"SystemRoot": str(root)}):
                cursor.check_stock_entry(context, verifier, {
                    "engine": "dist-package/node.exe", "entry": "dist-package/index.js",
                    "args": ["acp"],
                }, stock)
            route, config = context.request.call_args.args
            self.assertEqual(route, cursor.STOCK_DIAGNOSTIC)
            self.assertEqual(config["command"], str(engine))
            self.assertEqual(config["args"], [str(entry), "acp"])
            self.assertEqual(context._report["cursor_stock"]["initialize"], "authentication_required")
            self.assertEqual(context._report["cursor_stock"]["version_process"]["remaining_processes"], 0)

    def test_bad_later_member_leaves_destination_untouched(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "cursor.zip"
            output = root / "stock"
            manifest = candidate(path, {
                "dist-package/index.js": b"reviewed",
                "dist-package/later.js": b"modified",
            })
            manifest["files"]["dist-package/later.js"] = "0" * 64
            with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_member_digest_mismatch$"):
                cursor.verify_archive(verifier, path, manifest, 0x8664, output)
            self.assertFalse(output.exists())

    def test_accepts_regular_archive_root_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "cursor.zip"
            entry = ZipInfo("dist-package/")
            entry.create_system = 3
            entry.external_attr = 0o040755 << 16
            manifest = candidate(path, {"dist-package/index.js": b"reviewed"}, [(entry, b"")])
            output = root / "stock"
            cursor.verify_archive(verifier, path, manifest, 0x8664, output)
            self.assertEqual((output / "dist-package/index.js").read_bytes(), b"reviewed")

    def test_rejects_nonempty_and_redirected_extraction_destinations(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "cursor.zip"
            manifest = candidate(path, {"dist-package/index.js": b"reviewed"})
            output = root / "stock"
            output.mkdir()
            sentinel = output / "existing"
            sentinel.write_bytes(b"preserved")
            with self.assertRaisesRegex(verifier.Failure, "^cursor_stock_destination_not_private$"):
                cursor.verify_archive(verifier, path, manifest, 0x8664, output)
            self.assertEqual(sentinel.read_bytes(), b"preserved")
            self.assertFalse((output / "dist-package").exists())
            # Model reparse-point detection without requiring Windows symlink privileges.
            sentinel.unlink()
            original_linked = verifier.linked
            with patch.object(verifier, "linked", side_effect=lambda value:
                              value == output or original_linked(value)):
                with self.assertRaisesRegex(verifier.Failure, "^cursor_stock_destination_not_private$"):
                    cursor.verify_archive(verifier, path, manifest, 0x8664, output)
            self.assertEqual(list(output.iterdir()), [])
            with self.assertRaisesRegex(verifier.Failure, "^cursor_stock_destination_not_private$"):
                cursor.verify_archive(verifier, path, manifest, 0x8664, Path("relative-stock"))

    def test_rejects_unsafe_or_linked_directory_entries_before_extraction(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "cursor.zip"
            for name, mode, category in (
                ("dist-package/../", 0o040755, "cursor_archive_unsafe_member"),
                ("dist-package/linked/", 0o120777, "cursor_archive_member_missing_or_ambiguous"),
            ):
                with self.subTest(name=name):
                    entry = ZipInfo(name)
                    entry.create_system = 3
                    entry.external_attr = mode << 16
                    manifest = candidate(path, {"dist-package/index.js": b"reviewed"}, [(entry, b"")])
                    output = root / "stock"
                    with self.assertRaisesRegex(verifier.Failure, f"^{category}$"):
                        cursor.verify_archive(verifier, path, manifest, 0x8664, output)
                    self.assertFalse(output.exists())
